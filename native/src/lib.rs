use mlua::serde::SerializeOptions;
use mlua::{AnyUserData, Function, Lua, LuaSerdeExt, ObjectLike, Result, Table, Value};
use mlua_ir::ir::{Param, Returns, Ty, TypeBody};
use mlua_ir::{FromLuaArg, IntoLuaRet, Registry, Shape};

#[cfg_attr(feature = "native-module", mlua::lua_module)]
pub fn toml(lua: &Lua) -> Result<Table> {
    api::__mlua_ir_install(lua)
}

/// Interface and runtime versions for hosts that check the NeoC native ABI.
#[unsafe(no_mangle)]
pub extern "C" fn neoc_module_abi() -> *const std::ffi::c_char {
    concat!(env!("TOML_MODULE_ABI"), "\0").as_ptr().cast()
}

/// The declaration generator reflects the same module that luaopen_toml installs.
pub fn schema() -> mlua_ir::ir::Ir {
    mlua_ir::schema(env!("CARGO_PKG_VERSION"))
}

/// The line and column (both from 1) of byte `offset` in `text`.
fn place(text: &str, offset: usize) -> (u32, u32) {
    let before = &text[..text.floor_char_boundary(offset.min(text.len()))];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |last| last.chars().count())
        + 1;
    (
        u32::try_from(line).unwrap_or(u32::MAX),
        u32::try_from(column).unwrap_or(u32::MAX),
    )
}

/// The plain-data representation of a TOML value.
struct Plain<'a>(&'a toml_parser::Value);

impl serde::Serialize for Plain<'_> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use toml_parser::Value;
        match self.0 {
            Value::String(text) => serializer.serialize_str(text),
            Value::Integer(number) => serializer.serialize_i64(*number),
            Value::Float(number) if number.is_finite() => serializer.serialize_f64(*number),
            Value::Float(_) => serializer.serialize_unit(),
            Value::Boolean(flag) => serializer.serialize_bool(*flag),
            Value::Datetime(datetime) => serializer.collect_str(datetime),
            Value::Array(items) => serializer.collect_seq(items.iter().map(Plain)),
            Value::Table(entries) => {
                serializer.collect_map(entries.iter().map(|(key, item)| (key, Plain(item))))
            }
        }
    }
}
#[cfg(test)]
mod tests;

// Collect map and sequence members separately so mixed keys, sparse arrays and cycles cannot
// silently become valid but different TOML. Limit traversal before recursive calls.
fn document_value(value: Value, depth: usize) -> Result<toml_parser::Value> {
    use toml_parser::Value as Toml;
    Ok(match value {
        Value::String(s) => Toml::String(s.to_str()?.to_owned()),
        Value::Boolean(b) => Toml::Boolean(b),
        Value::Integer(n) => Toml::Integer(n.into()),
        Value::Number(n) => Toml::Float(n),
        Value::Table(t) if depth < 128 => {
            let mut map = toml_parser::Table::new();
            let mut array = Vec::new();
            t.for_each::<Value, Value>(|key, value| {
                let item = document_value(value, depth + 1)?;
                match key {
                    Value::String(key) => {
                        map.insert(key.to_str()?.to_owned(), item);
                    }
                    Value::Integer(i) if depth > 0 && i > 0 => array.push((i, item)),
                    _ => return Err(mlua::Error::runtime("expected string keys or an array")),
                }
                Ok(())
            })?;
            if array.is_empty() {
                Toml::Table(map)
            } else {
                array.sort_unstable_by_key(|(i, _)| *i);
                if !map.is_empty()
                    || array
                        .iter()
                        .enumerate()
                        .any(|(i, (k, _))| *k as usize != i + 1)
                {
                    return Err(mlua::Error::runtime("expected a dense array"));
                }
                Toml::Array(array.into_iter().map(|(_, item)| item).collect())
            }
        }
        _ => {
            return Err(mlua::Error::runtime(
                "expected plain TOML data within the nesting limit",
            ));
        }
    })
}

fn contains_nonfinite(doc: &toml_parser::Value) -> bool {
    use toml_parser::Value as Toml;
    match doc {
        Toml::Table(map) => map.values().any(contains_nonfinite),
        Toml::Array(items) => items.iter().any(contains_nonfinite),
        Toml::Float(n) => !n.is_finite(),
        _ => false,
    }
}

/// TOML 1.1 document encoding and decoding.
#[mlua_ir::module("toml")]
mod api {
    use super::*;
    use mlua_ir::LuaError;
    use serde::Serialize;
    /// Why a text is not TOML.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error, LuaError)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    pub enum DecodeError {
        /// The text breaks TOML's grammar, or says something twice (a key, a table).
        #[error("line {line}, column {column}: {reason}")]
        Syntax {
            /// The line the parser stopped on, counting from 1.
            line: u32,
            /// The column, counting from 1.
            column: u32,
            /// What is wrong.
            reason: String,
        },
    }

    /// Why a value cannot be written as TOML.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error, LuaError)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    pub enum EncodeError {
        /// The document holds something TOML has no form for (a number that is not finite, say).
        #[error("{reason}")]
        Unsupported {
            /// What the encoder said.
            reason: String,
        },
    }

    /// Why a reader does not give a TOML document.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error, LuaError)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    pub enum ReadError {
        /// The reader failed.
        #[error("{reason}")]
        Io {
            /// What the reader said.
            reason: String,
        },
        /// What was read is not UTF-8.
        #[error("the text is not UTF-8 from byte {offset}")]
        InvalidUtf8 {
            /// How many bytes from the start are valid UTF-8.
            offset: u32,
        },
        /// The text breaks TOML's grammar, or says something twice (a key, a table).
        #[error("line {line}, column {column}: {reason}")]
        Syntax {
            /// The line the parser stopped on, counting from 1.
            line: u32,
            /// The column, counting from 1.
            column: u32,
            /// What is wrong.
            reason: String,
        },
    }

    impl From<DecodeError> for ReadError {
        fn from(error: DecodeError) -> Self {
            match error {
                DecodeError::Syntax {
                    line,
                    column,
                    reason,
                } => ReadError::Syntax {
                    line,
                    column,
                    reason,
                },
            }
        }
    }

    /// Why a value was not written to a writer as TOML.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error, LuaError)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    pub enum WriteError {
        /// The writer failed.
        #[error("{reason}")]
        Io {
            /// What the writer said.
            reason: String,
        },
        /// The document holds something TOML has no form for (a number that is not finite, say).
        #[error("{reason}")]
        Unsupported {
            /// What the encoder said.
            reason: String,
        },
    }

    impl From<EncodeError> for WriteError {
        fn from(error: EncodeError) -> Self {
            match error {
                EncodeError::Unsupported { reason } => WriteError::Unsupported { reason },
            }
        }
    }

    /// Parse text into a document. Dates and times are returned as strings.
    ///
    /// ```luau
    /// local doc, err = toml.decode_string('day = 1979-05-27')
    /// assert(err == nil and doc ~= nil and doc.day == "1979-05-27")
    /// local bad, syntax = toml.decode_string("name = 'first'\nname = 'second'")
    /// assert(bad == nil and syntax ~= nil and syntax.kind == "syntax" and syntax.line == 2)
    /// ```
    pub fn decode_string(text: String) -> std::result::Result<Document, DecodeError> {
        parse(&text)
    }

    /// Consume the remaining bytes from a host reader.
    ///
    /// ```luau
    /// -- reader(bytes) supplies host-owned userdata in the standalone test host.
    /// local source = reader("retries = 3")
    /// local doc, err = toml.decode(source)
    /// assert(err == nil and doc ~= nil and doc.retries == 3)
    /// assert(source:read_all() == "")
    /// local bad, problem = toml.decode(reader("x=1\n\255"))
    /// assert(bad == nil and problem ~= nil and problem.kind == "invalid_utf8" and problem.offset == 4)
    /// ```
    pub fn decode(reader: Reader) -> Result<std::result::Result<Document, ReadError>> {
        let read: Function = reader.0.get("read_all")?;
        let bytes = match read.call::<(Value, Value)>(reader.0) {
            Ok((Value::String(bytes), _)) => bytes,
            Ok((_, err)) => {
                return Ok(Err(ReadError::Io {
                    reason: err.to_string()?,
                }));
            }
            Err(err) => {
                return Ok(Err(ReadError::Io {
                    reason: err.to_string(),
                }));
            }
        };
        Ok(match std::str::from_utf8(&bytes.as_bytes()) {
            Ok(text) => parse(text).map_err(ReadError::from),
            Err(err) => Err(ReadError::InvalidUtf8 {
                offset: err.valid_up_to().try_into().unwrap_or(u32::MAX),
            }),
        })
    }

    /// Serialize a document using compact array formatting.
    ///
    /// ```luau
    /// local text, err = toml.encode({ name = "demo" })
    /// assert(err == nil and text == 'name = "demo"\n')
    /// local bad, problem = toml.encode({ limit = math.huge })
    /// assert(bad == nil and problem ~= nil and problem.kind == "unsupported")
    /// ```
    pub fn encode(value: Document) -> Result<std::result::Result<String, EncodeError>> {
        render(value, false)
    }

    /// Serialize a document with multiline array formatting.
    ///
    /// ```luau
    /// local text, err = toml.encode_pretty({ ports = { 80, 443 } })
    /// assert(err == nil and text == "ports = [\n    80,\n    443,\n]\n")
    /// ```
    pub fn encode_pretty(value: Document) -> Result<std::result::Result<String, EncodeError>> {
        render(value, true)
    }

    /// Write compact TOML to a host writer. Encoding completes before the write.
    ///
    /// ```luau
    /// -- writer() supplies an in-memory sink in the standalone test host.
    /// local sink = writer()
    /// local ok, err = toml.encode_to({ enabled = true }, sink)
    /// assert(ok == true and err == nil)
    /// assert(sink:contents() == "enabled = true\n")
    /// ```
    pub fn encode_to(
        value: Document,
        writer: Writer,
    ) -> Result<std::result::Result<(), WriteError>> {
        let write: Function = writer.0.get("write")?;
        let text = match render(value, false)? {
            Ok(text) => text,
            Err(err) => return Ok(Err(err.into())),
        };
        Ok(match write.call::<(Value, Value)>((writer.0, text)) {
            Ok((_, Value::Nil)) => Ok(()),
            Ok((_, err)) => Err(WriteError::Io {
                reason: err.to_string()?,
            }),
            Err(err) => Err(WriteError::Io {
                reason: err.to_string(),
            }),
        })
    }
}

struct Document(toml_parser::Value);

impl Shape for Document {
    fn shape(_: &mut Registry) -> Ty {
        Ty::Map {
            key: Box::new(Ty::String),
            value: Box::new(Ty::Unknown {
                reason: "Each key's type depends on the document".into(),
            }),
        }
    }
}

impl FromLuaArg for Document {
    fn from_lua_arg(value: Value, _: &Lua) -> std::result::Result<Self, String> {
        if !value.is_table() {
            return Err("expected a document table".into());
        }
        document_value(value, 0)
            .map(Self)
            .map_err(|e| e.to_string())
    }
}

impl IntoLuaRet for Document {
    fn into_lua_ret(self, lua: &Lua, _: &'static str) -> Result<Value> {
        lua.to_value_with(
            &Plain(&self.0),
            SerializeOptions::new().serialize_unit_to_null(false),
        )
    }
}

fn parse(text: &str) -> std::result::Result<Document, api::DecodeError> {
    toml_parser::from_str::<toml_parser::Table>(text)
        .map(|table| Document(toml_parser::Value::Table(table)))
        .map_err(|err| {
            let (line, column) = place(text, err.span().map_or(0, |span| span.start));
            api::DecodeError::Syntax {
                line,
                column,
                reason: err.message().to_owned(),
            }
        })
}

fn render(doc: Document, pretty: bool) -> Result<std::result::Result<String, api::EncodeError>> {
    if contains_nonfinite(&doc.0) {
        return Ok(Err(api::EncodeError::Unsupported {
            reason: "non-finite number".into(),
        }));
    }
    let output = if pretty {
        toml_parser::to_string_pretty(&doc.0)
    } else {
        toml_parser::to_string(&doc.0)
    };
    Ok(Ok(output.map_err(mlua::Error::external)?))
}

// These handles belong to the embedding host. Describe the methods this plugin calls,
// and use the host's userdata directly across the native boundary.
macro_rules! stream_handle {
    ($name:ident, $method:literal, [$($param:literal),*], $ok:expr) => {
        struct $name(AnyUserData);
        impl FromLuaArg for $name {
            fn from_lua_arg(value: Value, _: &Lua) -> std::result::Result<Self, String> {
                match value {
                    Value::UserData(handle) => Ok(Self(handle)),
                    _ => Err(concat!("expected host ", stringify!($name), " userdata").into()),
                }
            }
        }
        impl Shape for $name {
            fn shape(reg: &mut Registry) -> Ty {
                reg.named(stringify!($name), Some("toml"), stringify!($name), |_| {
                    let method = mlua_ir::ir::Function {
                        name: $method.into(), doc: None,
                        params: vec![$(Param { name: $param.into(), ty: Ty::String, optional: false, variadic: false }),*],
                        returns: Returns::Fallible { ok: $ok, err: Ty::Unknown { reason: "Host I/O error".into() } },
                        raises: None, is_async: false,
                    };
                    mlua_ir::Definition { doc: Some("A byte stream supplied by the host.".into()),
                        body: TypeBody::Object { fields: vec![], methods: vec![method], statics: vec![] } }
                })
            }
        }
    };
}

stream_handle!(Reader, "read_all", [], Ty::String);
stream_handle!(Writer, "write", ["data"], Ty::Boolean);

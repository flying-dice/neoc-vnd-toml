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
            Value::Float(number) => serializer.serialize_f64(*number),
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

/// Nesting deeper than this is refused, which also stops a table that contains itself.
const MAX_DEPTH: usize = 128;

/// The most values one document may visit. A sub-table reached by several paths is visited once
/// per path, so a few lines of Luau can describe an exponentially large document; this bounds the
/// work (and the output) instead of hanging the host.
const MAX_VALUES: usize = 1_000_000;

/// The most string and key bytes one document may copy, counted the same way: a shared string is
/// charged on every visit, so memory stays bounded before the value limit is reached.
const MAX_BYTES: usize = 64 * 1024 * 1024;

/// What an encode may still spend.
struct Budget {
    values: usize,
    bytes: usize,
}

impl Budget {
    const fn new() -> Self {
        Self {
            values: MAX_VALUES,
            bytes: MAX_BYTES,
        }
    }

    fn take_value(&mut self) -> std::result::Result<(), String> {
        self.values = self
            .values
            .checked_sub(1)
            .ok_or_else(|| format!("the document has more than {MAX_VALUES} values"))?;
        Ok(())
    }

    /// Charge `text` before it is copied, and hand it back for the copy.
    fn take_text<'a>(&mut self, text: &'a str) -> std::result::Result<&'a str, String> {
        self.bytes = self
            .bytes
            .checked_sub(text.len())
            .ok_or_else(|| format!("the document's strings and keys exceed {MAX_BYTES} bytes"))?;
        Ok(text)
    }
}

/// The registry entry where a host publishes the metatable that marks its arrays. The host and
/// this module each link their own mlua, so each has its own array metatable; the registry is
/// the one place both see.
pub const HOST_ARRAY_METATABLE: &str = "neoc.array_metatable";

/// The metatables that mark a table as an array: ours, and the one the host published.
struct ArrayMarkers {
    own: Table,
    host: Option<Table>,
}

impl ArrayMarkers {
    fn of(lua: &Lua) -> Self {
        Self {
            own: lua.array_metatable(),
            host: lua
                .named_registry_value(HOST_ARRAY_METATABLE)
                .ok()
                .flatten(),
        }
    }

    /// Whether `mt` is one of the markers, by identity: a script's own metatable, even one hidden
    /// with `__metatable = false`, never makes its table an array.
    fn marks(&self, mt: &Table) -> bool {
        *mt == self.own || self.host.as_ref() == Some(mt)
    }
}

/// A short description of a value a reader or writer gave as its error.
fn describe(value: &Value) -> String {
    value.to_string().unwrap_or_else(|err| err.to_string())
}

// Collect map and sequence members separately so mixed keys, sparse arrays and cycles cannot
// silently become valid but different TOML. Limit traversal before recursive calls. An empty
// table is a TOML table unless it carries mlua's array marker, which decoded arrays have.
fn document_value(
    value: Value,
    depth: usize,
    markers: &ArrayMarkers,
    budget: &mut Budget,
) -> std::result::Result<toml_parser::Value, String> {
    use toml_parser::Value as Toml;
    budget.take_value()?;
    Ok(match value {
        Value::String(s) => {
            let text = s.to_str().map_err(|_| "a string is not UTF-8".to_owned())?;
            Toml::String(budget.take_text(&text)?.to_owned())
        }
        Value::Boolean(b) => Toml::Boolean(b),
        Value::Integer(n) => Toml::Integer(n),
        Value::Number(n) => Toml::Float(n),
        Value::Table(t) if depth < MAX_DEPTH => {
            let mut map = toml_parser::Table::new();
            let mut array = Vec::new();
            let mut failure = None;
            let walked = t.for_each::<Value, Value>(|key, value| {
                let entry =
                    document_value(value, depth + 1, markers, budget).and_then(|item| match key {
                        Value::String(key) => {
                            let key = key.to_str().map_err(|_| "a key is not UTF-8".to_owned())?;
                            map.insert(budget.take_text(&key)?.to_owned(), item);
                            Ok(())
                        }
                        Value::Integer(i) if depth > 0 && i > 0 => {
                            array.push((i, item));
                            Ok(())
                        }
                        _ => Err("expected string keys or an array".to_owned()),
                    });
                entry.map_err(|reason| {
                    failure = Some(reason);
                    mlua::Error::runtime("unsupported")
                })
            });
            if let Err(err) = walked {
                return Err(failure.unwrap_or(err.to_string()));
            }
            // Only an empty table needs the marker, so look up its metatable only then.
            let empty_marked = array.is_empty()
                && map.is_empty()
                && depth > 0
                && t.metatable().is_some_and(|mt| markers.marks(&mt));
            if array.is_empty() && !empty_marked {
                Toml::Table(map)
            } else {
                array.sort_unstable_by_key(|(i, _)| *i);
                if !map.is_empty()
                    || array
                        .iter()
                        .enumerate()
                        .any(|(i, (k, _))| *k as usize != i + 1)
                {
                    return Err("expected a dense array".into());
                }
                Toml::Array(array.into_iter().map(|(_, item)| item).collect())
            }
        }
        Value::Table(_) => return Err(format!("nesting deeper than {MAX_DEPTH} levels")),
        other => return Err(format!("TOML has no form for a {}", other.type_name())),
    })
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
        /// The document holds a value TOML has no form for: a function, a buffer or other userdata,
        /// a sparse or mixed table, a key that is not a string, text that is not UTF-8, or nesting
        /// past 128 levels (which includes a table that contains itself), or more than a million
        /// values or 64 MiB of string and key bytes, counting a shared sub-table once per path.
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
        /// The document holds a value TOML has no form for: a function, a buffer or other userdata,
        /// a sparse or mixed table, a key that is not a string, text that is not UTF-8, or nesting
        /// past 128 levels (which includes a table that contains itself), or more than a million
        /// values or 64 MiB of string and key bytes, counting a shared sub-table once per path.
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

    /// Parse text into a document. Dates and times are returned as strings; `inf` and `nan` as
    /// Luau's infinite and NaN numbers. An empty array stays an array when encoded again.
    /// `text` must be UTF-8: other bytes raise as a wrong argument. To get `invalid_utf8` back as
    /// a value instead, read the bytes with `decode(reader)`.
    ///
    /// ```luau
    /// local doc, err = toml.decode_string('day = 1979-05-27\nlimit = inf\nports = []')
    /// assert(err == nil and doc ~= nil and doc.day == "1979-05-27" and doc.limit == math.huge)
    /// assert(toml.encode(doc) == 'day = "1979-05-27"\nlimit = inf\nports = []\n')
    /// local bad, syntax = toml.decode_string("name = 'first'\nname = 'second'")
    /// assert(bad == nil and syntax ~= nil and syntax.kind == "syntax" and syntax.line == 2)
    /// assert(not pcall(toml.decode_string, "x = '\255'"))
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
        let reason = match read.call::<(Value, Value)>(reader.0) {
            Ok((Value::String(bytes), _)) => {
                return Ok(match std::str::from_utf8(&bytes.as_bytes()) {
                    Ok(text) => parse(text).map_err(ReadError::from),
                    Err(err) => Err(ReadError::InvalidUtf8 {
                        offset: err.valid_up_to().try_into().unwrap_or(u32::MAX),
                    }),
                });
            }
            Ok((_, Value::Nil)) => "the reader returned neither text nor an error".to_owned(),
            Ok((_, err)) => describe(&err),
            Err(err) => err.to_string(),
        };
        Ok(Err(ReadError::Io { reason }))
    }

    /// Serialize a document using compact array formatting. A value TOML cannot hold is returned
    /// as an `unsupported` error; only an argument that is not a table raises. An empty Luau table
    /// is written as a table, and an empty array decoded by this module as an array.
    ///
    /// ```luau
    /// local text, err = toml.encode({ name = "demo", limit = math.huge })
    /// assert(err == nil and text == 'limit = inf\nname = "demo"\n')
    /// local bad, problem = toml.encode({ handler = print })
    /// assert(bad == nil and problem ~= nil and problem.kind == "unsupported")
    /// ```
    pub fn encode(value: Input) -> std::result::Result<String, EncodeError> {
        render(value, false)
    }

    /// Serialize a document with multiline array formatting.
    ///
    /// ```luau
    /// local text, err = toml.encode_pretty({ ports = { 80, 443 } })
    /// assert(err == nil and text == "ports = [\n    80,\n    443,\n]\n")
    /// ```
    pub fn encode_pretty(value: Input) -> std::result::Result<String, EncodeError> {
        render(value, true)
    }

    /// Write compact TOML to a host writer. Encoding completes before the write, so nothing is
    /// written when the document is `unsupported`. A writer that returns neither a true value nor
    /// an error has failed.
    ///
    /// ```luau
    /// -- writer() supplies an in-memory sink in the standalone test host.
    /// local sink = writer()
    /// local ok, err = toml.encode_to({ enabled = true }, sink)
    /// assert(ok == true and err == nil)
    /// assert(sink:contents() == "enabled = true\n")
    /// ```
    pub fn encode_to(value: Input, writer: Writer) -> Result<std::result::Result<(), WriteError>> {
        let write: Function = writer.0.get("write")?;
        let text = match render(value, false) {
            Ok(text) => text,
            Err(err) => return Ok(Err(err.into())),
        };
        let reason = match write.call::<(Value, Value)>((writer.0, text)) {
            Ok((Value::Nil | Value::Boolean(false), Value::Nil)) => {
                "the writer returned neither success nor an error".to_owned()
            }
            Ok((_, Value::Nil)) => return Ok(Ok(())),
            Ok((_, err)) => describe(&err),
            Err(err) => err.to_string(),
        };
        Ok(Err(WriteError::Io { reason }))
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

/// A document a script passes in. Its contents are checked when it is encoded, so a value TOML
/// cannot hold is an `unsupported` error rather than an argument error.
struct Input {
    table: Table,
    markers: ArrayMarkers,
}

impl Shape for Input {
    fn shape(reg: &mut Registry) -> Ty {
        Document::shape(reg)
    }
}

impl FromLuaArg for Input {
    fn from_lua_arg(value: Value, lua: &Lua) -> std::result::Result<Self, String> {
        match value {
            Value::Table(table) => Ok(Self {
                table,
                markers: ArrayMarkers::of(lua),
            }),
            _ => Err("expected a document table".into()),
        }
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

fn render(input: Input, pretty: bool) -> std::result::Result<String, api::EncodeError> {
    let unsupported = |reason: String| api::EncodeError::Unsupported { reason };
    let mut budget = Budget::new();
    let doc = document_value(Value::Table(input.table), 0, &input.markers, &mut budget)
        .map_err(unsupported)?;
    serialize(&doc, pretty)
}

/// Write TOML. The serializer's own refusal is an `unsupported` error too.
fn serialize(
    doc: &toml_parser::Value,
    pretty: bool,
) -> std::result::Result<String, api::EncodeError> {
    let output = if pretty {
        toml_parser::to_string_pretty(doc)
    } else {
        toml_parser::to_string(doc)
    };
    output.map_err(|err| api::EncodeError::Unsupported {
        reason: err.to_string(),
    })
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

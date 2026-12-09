//! `require("toml")`: TOML 1.1 documents for neoc, over the toml crate.
//!
//! The API is an mlua-ir module, so its declarations are generated from these signatures. Decoding parses the text with
//! the toml crate and hands the document to neoc-module's serde bridge, which pushes it straight onto the Lua stack;
//! encoding walks the Luau table into toml's own value tree (with the limits of a document a script can build), which
//! the crate writes with its keys in order.

use neoc_module::{mlua, mlua_ir};

mod emit;
mod parse;
mod stream;

/// The TOML module: documents for neoc, over the toml crate.
#[mlua_ir::module("toml")]
mod api {
    use super::stream::{Reader, Writer, describe};
    use super::{emit, mlua, mlua_ir, parse};
    use mlua::{Function, Lua, ObjectLike, Value};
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
    pub fn decode_string(
        lua: &Lua,
        text: String,
    ) -> mlua::Result<Result<parse::Document, DecodeError>> {
        parse::document(lua, &text)
    }

    /// Consume the remaining bytes of a reader (a `@neoc/io` reader, or anything with a `read_all()`
    /// that returns the text, or `nil` and an error) and parse them as `decode_string` does.
    ///
    /// ```luau
    /// -- any value with read_all() is a reader: io.from_string("retries = 3") is one under neoc
    /// local source = newproxy(true)
    /// local text = "retries = 3"
    /// getmetatable(source).__index = {
    ///     read_all = function()
    ///         local all = text
    ///         text = ""
    ///         return all
    ///     end,
    /// }
    /// local doc, err = toml.decode(source)
    /// assert(err == nil and doc ~= nil and doc.retries == 3)
    /// assert((source :: any):read_all() == "")
    /// text = "x=1\n\255"
    /// local bad, problem = toml.decode(source)
    /// assert(bad == nil and problem ~= nil and problem.kind == "invalid_utf8" and problem.offset == 4)
    /// ```
    pub fn decode(lua: &Lua, reader: Reader) -> mlua::Result<Result<parse::Document, ReadError>> {
        let read: Function = reader.0.get("read_all")?;
        let reason = match read.call::<(Value, Value)>(reader.0) {
            Ok((Value::String(bytes), _)) => {
                return Ok(match std::str::from_utf8(&bytes.as_bytes()) {
                    Ok(text) => parse::document(lua, text)?.map_err(ReadError::from),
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

    /// Serialize a document using compact array formatting, its keys in order. A value TOML cannot
    /// hold is returned as an `unsupported` error; only an argument that is not a table raises. An
    /// empty Luau table is written as a table, and an empty array decoded by this module as an array.
    ///
    /// ```luau
    /// local text, err = toml.encode({ name = "demo", limit = math.huge })
    /// assert(err == nil and text == 'limit = inf\nname = "demo"\n')
    /// local bad, problem = toml.encode({ handler = print })
    /// assert(bad == nil and problem ~= nil and problem.kind == "unsupported")
    /// ```
    pub fn encode(value: emit::Input) -> mlua::Result<Result<String, EncodeError>> {
        emit::render(value, false)
    }

    /// Serialize a document with multiline array formatting.
    ///
    /// ```luau
    /// local text, err = toml.encode_pretty({ ports = { 80, 443 } })
    /// assert(err == nil and text == "ports = [\n    80,\n    443,\n]\n")
    /// ```
    pub fn encode_pretty(value: emit::Input) -> mlua::Result<Result<String, EncodeError>> {
        emit::render(value, true)
    }

    /// Write compact TOML to a writer (a `@neoc/io` writer, or anything with a `write(text)` that
    /// returns a true value, or `nil` and an error). Encoding completes before the write, so nothing
    /// is written when the document is `unsupported`. A writer that returns neither a true value
    /// nor an error has failed.
    ///
    /// ```luau
    /// -- any value with write() is a writer: io.buffer() is one under neoc
    /// local written = ""
    /// local sink = newproxy(true)
    /// getmetatable(sink).__index = {
    ///     write = function(_, data: string)
    ///         written ..= data
    ///         return true
    ///     end,
    /// }
    /// local ok, err = toml.encode_to({ enabled = true }, sink)
    /// assert(ok == true and err == nil)
    /// assert(written == "enabled = true\n")
    /// ```
    pub fn encode_to(value: emit::Input, writer: Writer) -> mlua::Result<Result<(), WriteError>> {
        let write: Function = writer.0.get("write")?;
        let text = match emit::render(value, false)? {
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

neoc_module::module!(toml, api);

#[cfg(all(test, not(feature = "module")))]
#[path = "lib_tests.rs"]
mod tests;

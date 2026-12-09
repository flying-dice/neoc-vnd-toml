//! TOML text to a Lua document: the toml crate parses (and locates its refusals), and neoc-module's serde bridge
//! pushes the document straight onto the Lua stack.

use neoc_module::mlua::Result;
use neoc_module::mlua::{Lua, Value};
use neoc_module::mlua_ir::ir::Ty;
use neoc_module::mlua_ir::{IntoLuaRet, Registry, Shape, Unknown};
use neoc_module::serde::{self as bridge, NonFinite, Null, Options};
use std::collections::BTreeMap;

use crate::api::DecodeError;

neoc_module::mlua_ir::unknown_reason!(
    /// Why a decoded value has no declared shape.
    TomlText =
        "whatever the TOML text holds under this key: its shape is the text's, not this API's"
);

/// TOML's rules for the bridge: no null, and `nan` and the infinities are numbers.
const TOML: Options = Options {
    non_finite: NonFinite::Allow,
    null: Null::Refuse,
    ..Options::JSON
};

/// A decoded TOML document: a table of whatever the text holds.
pub struct Document(Value);

impl Shape for Document {
    fn shape(registry: &mut Registry) -> Ty {
        BTreeMap::<String, Unknown<TomlText>>::shape(registry)
    }
}

impl IntoLuaRet for Document {
    fn into_lua_ret(self, _: &Lua, _: &'static str) -> Result<Value> {
        Ok(self.0)
    }
}

/// The line and column (both from 1) of byte `offset` in `text`.
pub fn place(text: &str, offset: usize) -> (u32, u32) {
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

/// A date or time is its text, wherever it sits in the document.
fn dates_as_text(value: &mut toml_parser::Value) {
    use toml_parser::Value;
    match value {
        Value::Datetime(datetime) => *value = Value::String(datetime.to_string()),
        Value::Array(items) => items.iter_mut().for_each(dates_as_text),
        Value::Table(entries) => entries.iter_mut().for_each(|(_, item)| dates_as_text(item)),
        Value::String(_) | Value::Integer(_) | Value::Float(_) | Value::Boolean(_) => {}
    }
}

/// Push a parsed document onto the Lua stack. The outer error is Lua failing (out of memory); the inner one is the
/// bridge refusing the document, which it does only past its own nesting limit, deeper than the parser reads.
fn push(
    lua: &Lua,
    document: toml_parser::Value,
) -> Result<std::result::Result<Document, DecodeError>> {
    let pushed = bridge::decode(lua, &TOML, |push| push.value(document))?;
    Ok(pushed.map(Document).map_err(|reason| DecodeError::Syntax {
        line: 1,
        column: 1,
        reason,
    }))
}

/// Parse `text` as a document. The outer error is Lua failing (out of memory); the inner one is the text.
pub fn document(lua: &Lua, text: &str) -> Result<std::result::Result<Document, DecodeError>> {
    let table = match toml_parser::from_str::<toml_parser::Table>(text) {
        Ok(table) => table,
        Err(error) => {
            let (line, column) = place(text, error.span().map_or(0, |span| span.start));
            return Ok(Err(DecodeError::Syntax {
                line,
                column,
                reason: error.message().to_owned(),
            }));
        }
    };
    let mut document = toml_parser::Value::Table(table);
    dates_as_text(&mut document);
    push(lua, document)
}

#[cfg(all(test, not(feature = "module")))]
#[path = "parse_tests.rs"]
mod tests;

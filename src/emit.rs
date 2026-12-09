//! A Lua document to TOML text: the table is walked where it lies into the toml crate's own value tree, with the
//! limits a document a script can build needs, and the crate writes it with its keys in order.

use neoc_module::mlua::{Lua, LuaSerdeExt, Result, Table, Value};
use neoc_module::mlua_ir::ir::Ty;
use neoc_module::mlua_ir::{FromLuaArg, Registry, Shape, Unknown};
use std::collections::BTreeMap;

use crate::api::EncodeError;

neoc_module::mlua_ir::unknown_reason!(
    /// Why a document to encode has no declared shape.
    PlainData = "any plain data a script built (tables, strings, numbers, booleans): a TOML document holds whatever it is given"
);

/// Nesting deeper than this is refused, which also stops a table that contains itself.
const MAX_NESTING: usize = 128;

/// The most values one document may visit. A sub-table reached by several paths is visited once
/// per path, so a few lines of Luau can describe an exponentially large document; this bounds the
/// work (and the output) instead of hanging the host.
const MAX_VALUES: usize = 1_000_000;

/// The most string and key bytes one document may copy, counted the same way: a shared string is
/// charged on every visit, so memory stays bounded before the value limit is reached.
const MAX_BYTES: usize = 64 * 1024 * 1024;

/// What an encode may still spend.
pub struct Budget {
    pub values: usize,
    pub bytes: usize,
}

impl Budget {
    pub const fn new() -> Self {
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

/// The metatables that mark a table as an array: this module's, and the one neoc published.
pub struct ArrayMarkers {
    own: Table,
    host: Option<Table>,
}

impl ArrayMarkers {
    pub fn of(lua: &Lua) -> Self {
        Self {
            own: lua.array_metatable(),
            host: lua
                .named_registry_value(neoc_module::ARRAY_METATABLE)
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

/// The value tree of `value`. Map and sequence members are collected separately so mixed keys, sparse
/// arrays and cycles cannot silently become valid but different TOML. An empty table is a TOML table
/// unless it carries the array marker, which decoded arrays have. The outer error is Lua failing (out of
/// memory); the inner one is why the document cannot be TOML.
pub fn document_value(
    value: Value,
    depth: usize,
    markers: &ArrayMarkers,
    budget: &mut Budget,
) -> Result<std::result::Result<toml_parser::Value, String>> {
    use toml_parser::Value as Toml;
    if let Err(reason) = budget.take_value() {
        return Ok(Err(reason));
    }
    Ok(Ok(match value {
        Value::String(s) => {
            let Ok(text) = s.to_str() else {
                return Ok(Err("a string is not UTF-8".to_owned()));
            };
            match budget.take_text(&text) {
                Ok(text) => Toml::String(text.to_owned()),
                Err(reason) => return Ok(Err(reason)),
            }
        }
        Value::Boolean(b) => Toml::Boolean(b),
        Value::Integer(n) => Toml::Integer(n),
        Value::Number(n) => Toml::Float(n),
        Value::Table(t) if depth < MAX_NESTING => match table_value(&t, depth, markers, budget)? {
            Ok(table) => table,
            Err(reason) => return Ok(Err(reason)),
        },
        Value::Table(_) => return Ok(Err(format!("nesting deeper than {MAX_NESTING} levels"))),
        other => return Ok(Err(format!("TOML has no form for a {}", other.type_name()))),
    }))
}

/// One member of a table: a string key makes a map entry, a positive number key an array item.
fn member(
    (key, value): (Value, Value),
    depth: usize,
    markers: &ArrayMarkers,
    budget: &mut Budget,
    (map, array): (&mut toml_parser::Table, &mut Vec<(i64, toml_parser::Value)>),
) -> Result<std::result::Result<(), String>> {
    let item = match document_value(value, depth + 1, markers, budget)? {
        Ok(item) => item,
        Err(reason) => return Ok(Err(reason)),
    };
    Ok(match key {
        Value::String(key) => {
            let Ok(key) = key.to_str() else {
                return Ok(Err("a key is not UTF-8".to_owned()));
            };
            budget.take_text(&key).map(|key| {
                map.insert(key.to_owned(), item);
            })
        }
        Value::Integer(i) if depth > 0 && i > 0 => {
            array.push((i, item));
            Ok(())
        }
        _ => Err("expected string keys or an array".to_owned()),
    })
}

fn table_value(
    t: &Table,
    depth: usize,
    markers: &ArrayMarkers,
    budget: &mut Budget,
) -> Result<std::result::Result<toml_parser::Value, String>> {
    use toml_parser::Value as Toml;
    let mut map = toml_parser::Table::new();
    let mut array = Vec::new();
    let mut refusal = None;
    let walked = t.for_each::<Value, Value>(|key, value| {
        match member((key, value), depth, markers, budget, (&mut map, &mut array))? {
            Ok(()) => Ok(()),
            Err(reason) => {
                refusal = Some(reason);
                Err(neoc_module::mlua::Error::runtime("the document is refused"))
            }
        }
    });
    if let Some(reason) = refusal {
        return Ok(Err(reason));
    }
    walked?;
    // Only an empty table needs the marker, so look up its metatable only then.
    let empty_marked = array.is_empty()
        && map.is_empty()
        && depth > 0
        && t.metatable().is_some_and(|mt| markers.marks(&mt));
    if array.is_empty() && !empty_marked {
        return Ok(Ok(Toml::Table(map)));
    }
    array.sort_unstable_by_key(|(i, _)| *i);
    let dense = array
        .iter()
        .enumerate()
        .all(|(i, (k, _))| *k as usize == i + 1);
    if !map.is_empty() || !dense {
        return Ok(Err("expected a dense array".into()));
    }
    Ok(Ok(Toml::Array(
        array.into_iter().map(|(_, item)| item).collect(),
    )))
}

/// A document a script passes in. Its contents are checked when it is encoded, so a value TOML
/// cannot hold is an `unsupported` error rather than an argument error.
pub struct Input {
    table: Table,
    markers: ArrayMarkers,
}

impl Shape for Input {
    fn shape(registry: &mut Registry) -> Ty {
        BTreeMap::<String, Unknown<PlainData>>::shape(registry)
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

/// Write the document as TOML, compactly or with arrays one item to a line. The outer error is Lua failing (out of
/// memory); the inner one is why the document cannot be TOML.
pub fn render(input: Input, pretty: bool) -> Result<std::result::Result<String, EncodeError>> {
    let mut budget = Budget::new();
    let document = match document_value(Value::Table(input.table), 0, &input.markers, &mut budget)?
    {
        Ok(document) => document,
        Err(reason) => return Ok(Err(EncodeError::Unsupported { reason })),
    };
    Ok(serialize(&document, pretty))
}

/// Write TOML. The serializer's own refusal is an `unsupported` error too.
pub fn serialize(
    document: &toml_parser::Value,
    pretty: bool,
) -> std::result::Result<String, EncodeError> {
    let output = if pretty {
        toml_parser::to_string_pretty(document)
    } else {
        toml_parser::to_string(document)
    };
    output.map_err(|err| EncodeError::Unsupported {
        reason: err.to_string(),
    })
}

#[cfg(all(test, not(feature = "module")))]
#[path = "emit_tests.rs"]
mod tests;

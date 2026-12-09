//! Unit tests of the emit half, with Luau embedded: the budget, the markers and the serializer's refusal.

use super::*;
use neoc_module::mlua::LuaSerdeExt;

fn walk(
    lua: &Lua,
    code: &str,
    budget: &mut Budget,
) -> std::result::Result<toml_parser::Value, String> {
    let doc: Value = lua.load(code).eval().unwrap();
    document_value(doc, 0, &ArrayMarkers::of(lua), budget).unwrap()
}

#[test]
fn string_and_key_bytes_are_bounded() {
    let lua = neoc_module::testing::lua();
    // One key byte and eight string bytes: nine fit, eight do not.
    let mut fits = Budget {
        values: 10,
        bytes: 9,
    };
    assert!(walk(&lua, r#"return { k = "12345678" }"#, &mut fits).is_ok());
    assert_eq!(fits.bytes, 0);
    let mut short = Budget {
        values: 10,
        bytes: 8,
    };
    let err = walk(&lua, r#"return { k = "12345678" }"#, &mut short).unwrap_err();
    assert!(err.contains("bytes"), "{err}");
}

#[test]
fn values_are_bounded() {
    let lua = neoc_module::testing::lua();
    let mut budget = Budget {
        values: 2,
        bytes: 100,
    };
    // The table is one value and `a` another; `b` is the third.
    let err = walk(&lua, "return { a = 1, b = 2 }", &mut budget).unwrap_err();
    assert!(err.contains("more than"), "{err}");
}

#[test]
fn a_serializer_refusal_is_unsupported() {
    // The walk only builds tables, but a refusal from the serializer still maps to a value.
    for pretty in [false, true] {
        let err = serialize(&toml_parser::Value::Integer(1), pretty).unwrap_err();
        assert!(matches!(err, EncodeError::Unsupported { reason } if !reason.is_empty()));
    }
}

#[test]
fn a_value_without_a_form_names_its_type() {
    let lua = neoc_module::testing::lua();
    let err = walk(&lua, "return { f = print }", &mut Budget::new()).unwrap_err();
    assert!(err.contains("function"), "{err}");
}

#[test]
fn only_the_published_or_own_metatable_marks_an_array() {
    let lua = neoc_module::testing::lua();
    let markers = ArrayMarkers::of(&lua);
    assert!(markers.marks(&lua.array_metatable()));
    assert!(!markers.marks(&lua.create_table().unwrap()));
}

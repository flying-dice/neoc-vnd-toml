//! Unit tests of the parse half, with Luau embedded: where an error is, and what a document holds.

use super::*;

#[test]
fn a_place_is_a_line_and_a_column() {
    assert_eq!(place("", 0), (1, 1));
    assert_eq!(place("ab\ncd", 1), (1, 2));
    assert_eq!(place("ab\ncd", 3), (2, 1));
    assert_eq!(place("ab\ncé!", 6), (2, 3), "columns count characters");
    assert_eq!(place("x\né!", 3), (2, 1));
    assert_eq!(place("ab", 99), (1, 3), "past the end is the end");
}

#[test]
fn a_document_is_a_table_of_what_the_text_holds() {
    let lua = neoc_module::testing::lua();
    let Ok(Document(Value::Table(table))) = document(&lua, "a = 1\n[b]\nc = 1979-05-27").unwrap()
    else {
        panic!("a document is a table");
    };
    assert_eq!(table.get::<i64>("a").unwrap(), 1);
    assert_eq!(
        table
            .get::<neoc_module::mlua::Table>("b")
            .unwrap()
            .get::<String>("c")
            .unwrap(),
        "1979-05-27"
    );
}

#[test]
fn a_refused_text_is_a_located_syntax_error() {
    let lua = neoc_module::testing::lua();
    let Err(DecodeError::Syntax {
        line,
        column,
        reason,
    }) = document(&lua, "ok = 1\nbad = [unclosed").unwrap()
    else {
        panic!("the text is not TOML");
    };
    assert_eq!(line, 2);
    assert!(column > 1 && !reason.is_empty(), "{column}: {reason}");
}

#[test]
fn a_document_deeper_than_the_bridge_reads_is_refused_not_overflowed() {
    // The parser stops well short of this, so no text reaches it; the bridge's own limit still holds.
    let lua = neoc_module::testing::lua();
    let mut deep = toml_parser::Value::Integer(1);
    for _ in 0..200 {
        deep = toml_parser::Value::Array(vec![deep]);
    }
    let Err(DecodeError::Syntax { reason, .. }) = push(&lua, deep).unwrap() else {
        panic!("the bridge reads only so deep");
    };
    assert!(reason.contains("deeper"), "{reason}");
}

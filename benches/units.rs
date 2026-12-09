//! Unit benches: instructions per call of the module's own functions, counted by callgrind (gungraun), with Luau
//! embedded. Deterministic, so a change of 1% shows. The neoc module kit runs them (`kit units`, and
//! `-- --save-baseline=NAME` / `-- --baseline=NAME` to compare).
//!
//! The documents are bench/workloads.lua's, the ones the kit's bench times against the reference. Each bench builds its
//! Lua state and input in a setup that is not counted, and returns the state, so that dropping it is not counted either.

use std::hint::black_box;

use gungraun::prelude::*;
use neoc_module::mlua::prelude::*;

/// A document of bench/workloads.lua, by its size's name.
fn document(size: &str) -> String {
    let lua = Lua::new();
    let workloads: LuaTable = lua
        .load(include_str!("../bench/workloads.lua"))
        .eval()
        .expect("workloads.lua runs");
    let bytes: f64 = workloads
        .get::<LuaTable>("sizes")
        .unwrap()
        .get(size)
        .unwrap();
    workloads
        .get::<LuaFunction>("document")
        .unwrap()
        .call(bytes)
        .unwrap()
}

/// A Lua state as neoc sets one up, and the module's table in it.
fn module() -> (Lua, LuaTable) {
    let lua = neoc_module::testing::lua();
    let exports = toml::toml(&lua).unwrap();
    (lua, exports)
}

fn decoding(text: String) -> (Lua, LuaFunction, LuaString) {
    let (lua, exports) = module();
    let text = lua.create_string(text).unwrap();
    (lua, exports.get("decode_string").unwrap(), text)
}

fn encoding(text: String) -> (Lua, LuaTable, LuaFunction, LuaValue) {
    let (lua, exports) = module();
    let document = exports
        .get::<LuaFunction>("decode_string")
        .unwrap()
        .call(text)
        .unwrap();
    (
        lua,
        exports.clone(),
        exports.get("encode").unwrap(),
        document,
    )
}

fn pretty_encoding(text: String) -> (Lua, LuaTable, LuaFunction, LuaValue) {
    let (lua, exports, _, document) = encoding(text);
    let encode = exports.get("encode_pretty").unwrap();
    (lua, exports, encode, document)
}

// decode_string: TOML text to Lua values, through the module's C function.
#[library_benchmark]
#[bench::small(args = (document("small")), setup = decoding)]
#[bench::large(args = (document("large")), setup = decoding)]
fn decode_string((lua, decode, text): (Lua, LuaFunction, LuaString)) -> (Lua, LuaValue) {
    let value: LuaValue = black_box(&decode).call(black_box(text)).unwrap();
    (lua, value)
}

// encode: Lua values to compact TOML text, through the module's C function.
#[library_benchmark]
#[bench::small(args = (document("small")), setup = encoding)]
#[bench::large(args = (document("large")), setup = encoding)]
fn encode(
    (lua, exports, encode, document): (Lua, LuaTable, LuaFunction, LuaValue),
) -> (Lua, LuaTable, LuaValue) {
    let text: LuaValue = black_box(&encode).call(black_box(document)).unwrap();
    (lua, exports, text)
}

// encode_pretty: the same with arrays one item to a line.
#[library_benchmark]
#[bench::small(args = (document("small")), setup = pretty_encoding)]
#[bench::large(args = (document("large")), setup = pretty_encoding)]
fn encode_pretty(
    (lua, exports, encode, document): (Lua, LuaTable, LuaFunction, LuaValue),
) -> (Lua, LuaTable, LuaValue) {
    let text: LuaValue = black_box(&encode).call(black_box(document)).unwrap();
    (lua, exports, text)
}

// The toml crate alone, parsing without building anything: the floor decode_string can approach.
#[library_benchmark]
#[bench::small(document("small"))]
#[bench::large(document("large"))]
fn parse_only(text: String) -> String {
    let _ = toml_parser::from_str::<toml_parser::Table>(black_box(&text)).unwrap();
    text
}

// The crate alone, writing a parsed document: the floor encode can approach.
#[library_benchmark]
#[bench::small(args = (document("small")), setup = parsed)]
#[bench::large(args = (document("large")), setup = parsed)]
fn serialize_only(table: toml_parser::Table) -> toml_parser::Table {
    let _ = toml_parser::to_string(black_box(&table)).unwrap();
    table
}

fn parsed(text: String) -> toml_parser::Table {
    toml_parser::from_str(&text).unwrap()
}

library_benchmark_group!(
    name = units,
    benchmarks = [
        decode_string,
        encode,
        encode_pretty,
        parse_only,
        serialize_only
    ]
);
main!(library_benchmark_groups = units);

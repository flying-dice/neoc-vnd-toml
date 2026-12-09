//! Unit tests of the API in lib.rs, run with Luau embedded (`cargo test --lib --no-default-features`); kept out of
//! lib.rs so that coverage measures the module, not its tests. `neoc_module::module!` adds the declarations and
//! doc-example tests.

use neoc_module::mlua::prelude::*;

/// An in-memory `@neoc/io` reader: `read_all()` gives what is left.
struct Source(Vec<u8>);

impl LuaUserData for Source {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("read_all", |lua, reader, ()| {
            lua.create_string(std::mem::take(&mut reader.0))
        });
    }
}

/// An in-memory `@neoc/io` writer: `write(text)` keeps the bytes, `contents()` gives them back.
struct Sink(Vec<u8>);

impl LuaUserData for Sink {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("write", |_, writer, text: LuaString| {
            writer.0.extend_from_slice(&text.as_bytes());
            Ok(true)
        });
        methods.add_method("contents", |lua, writer, ()| lua.create_string(&writer.0));
    }
}

/// A Lua state as neoc sets one up, with the module as `toml` and `reader(text)`, `writer()` for the streams.
fn state() -> Lua {
    let lua = neoc_module::testing::lua();
    lua.globals()
        .set("toml", crate::toml(&lua).unwrap())
        .unwrap();
    lua.globals()
        .set(
            "reader",
            lua.create_function(|_, text: LuaString| Ok(Source(text.as_bytes().to_vec())))
                .unwrap(),
        )
        .unwrap();
    lua.globals()
        .set(
            "writer",
            lua.create_function(|_, ()| Ok(Sink(Vec::new()))).unwrap(),
        )
        .unwrap();
    lua
}

/// Runs Luau in a [`state`]; a failed assert is a failed test.
fn run(code: &str) {
    state().load(code).exec().unwrap();
}

#[test]
fn decoded_document_preserves_luau_values() {
    run(r#"
        local d, err = toml.decode_string([[name = "job"
count = 3
ratio = 0.5
enabled = true
day = 2024-02-29
values = [1, 2]
missing = nan
[server]
port = 8080]])
        assert(err == nil and d.name == "job" and d.count == 3 and d.ratio == 0.5)
        assert(d.enabled and d.day == "2024-02-29" and d.values[2] == 2)
        assert(d.missing ~= d.missing and d.server.port == 8080)
        assert(next(toml.decode_string("")) == nil)
    "#);
}

#[test]
fn every_kind_of_value_decodes() {
    run(r#"
        local d = assert(toml.decode_string([==[
text = "Zoë \"quoted\" \\ \u00e9"
literal = 'C:\path'
multi = """
two
lines"""
negative = -42
hex = 0xff
fraction = 1.5e3
yes = true
list = [1, "two", 3.5, [true], { a = 1 }]
when = 1979-05-27T07:32:00Z
local_when = 1979-05-27T07:32:00.5
local_day = 1979-05-27
local_time = 07:32
[a.b]
c = 1
[[jobs]]
id = 1
[[jobs]]
id = 2
]==]))
        assert(d.text == 'Zoë "quoted" \\ é' and d.literal == "C:\\path" and d.multi == "two\nlines")
        assert(d.negative == -42 and d.hex == 255 and d.fraction == 1500 and d.yes == true)
        assert(d.list[2] == "two" and d.list[4][1] == true and d.list[5].a == 1)
        assert(d.when == "1979-05-27T07:32:00Z" and d.local_when == "1979-05-27T07:32:00.5")
        assert(d.local_day == "1979-05-27" and d.local_time == "07:32")
        assert(d.a.b.c == 1 and #d.jobs == 2 and d.jobs[2].id == 2)
    "#);
}

#[test]
fn a_date_inside_a_nested_document_is_its_text() {
    run(r#"
        local d = assert(toml.decode_string("list = [ 1979-05-27, [ 07:32 ] ]\n[t]\nat = 1979-05-27T07:32:00Z\n[[a]]\nday = 2024-02-29"))
        assert(d.list[1] == "1979-05-27" and d.list[2][1] == "07:32")
        assert(d.t.at == "1979-05-27T07:32:00Z" and d.a[1].day == "2024-02-29")
    "#);
}

#[test]
fn toml_1_1_is_read() {
    run(r#"
        local tables = assert(toml.decode_string("x = {\n  a = 1,\n  b = 2,\n}\n"))
        local escape = assert(toml.decode_string('x = "\\e"'))
        assert(tables.x.a == 1 and tables.x.b == 2 and escape.x == "\27")
    "#);
}

#[test]
fn repeated_key_returns_a_located_error() {
    run(r#"
        local doc, err = toml.decode_string("key = 1\nkey = 2")
        assert(doc == nil and err.kind == "syntax" and err.line == 2 and err.column == 1)
        assert(err.op == "toml.decode_string" and #err.reason > 0)
        assert(tostring(err):find("line 2, column 1", 1, true))
    "#);
}

#[test]
fn a_syntax_error_is_located_in_characters() {
    run(r#"
        local _, err = toml.decode_string("é = 1\nname = [unclosed")
        assert(err.kind == "syntax" and err.line == 2 and err.column > 1)
    "#);
}

#[test]
fn deeply_nested_toml_is_an_error_not_a_stack_overflow() {
    run(r#"
        local N = 100000
        for _, text in {
            "a = " .. ("["):rep(N) .. ("]"):rep(N),
            "a = " .. ("{b = "):rep(N) .. "1" .. ("}"):rep(N),
            "a = " .. ("[1,"):rep(N),
        } do
            local doc, err = toml.decode_string(text)
            assert(doc == nil and err.kind == "syntax" and err.reason:find("recursion", 1, true), err and err.reason)
        end
    "#);
}

#[test]
fn what_the_parser_allows_the_bridge_reads() {
    // Every nesting the toml crate accepts reaches the Lua stack: the first refusal is the parser's own.
    run(r#"
        local accepted = 0
        for n = 1, 300 do
            for _, text in { "a = " .. ("["):rep(n) .. ("]"):rep(n), "a = " .. ("{b = "):rep(n) .. "1" .. ("}"):rep(n) } do
                local doc, err = toml.decode_string(text)
                if doc ~= nil then
                    accepted = math.max(accepted, n)
                else
                    assert(err.reason:find("recursion", 1, true), err.reason)
                end
            end
        end
        assert(accepted >= 50, accepted)
    "#);
}

#[test]
fn a_non_utf8_string_is_a_wrong_argument() {
    run(r#"
        assert(not pcall(toml.decode_string, "x = '\255'"))
        assert(not pcall(toml.decode_string, 42))
        assert(not pcall(toml.decode_string))
    "#);
}

#[test]
fn exports_and_stream_contract() {
    run(r#"
        local exports = {}
        for k in pairs(toml) do table.insert(exports, k) end
        table.sort(exports)
        assert(table.concat(exports, ",") == "decode,decode_string,encode,encode_pretty,encode_to")
        local doc = { flags = { true, false }, x = 1.5, n = 42, name = "a" }
        local compact, err = toml.encode(doc)
        assert(err == nil and compact == 'flags = [true, false]\nn = 42\nname = "a"\nx = 1.5\n')
        assert(toml.encode_pretty(doc):find("flags = [\n    true,\n    false,\n]", 1, true))
        local w = writer()
        assert(toml.encode_to(doc, w) and w:contents() == compact)
        local r = reader(compact)
        assert(toml.decode(r).flags[2] == false and r:read_all() == "")
        local _, syntax = toml.decode(reader("a = ["))
        assert(syntax.kind == "syntax" and syntax.op == "toml.decode" and tostring(syntax):find("line 1"))
        assert(not pcall(toml.encode, false))
        assert(not pcall(toml.decode, "a = 1"))
        assert(not pcall(toml.encode_to, {}, {}))
        local _, nested = toml.decode_string("a = " .. ("["):rep(1024) .. ("]"):rep(1024))
        assert(nested.kind == "syntax")
        local t = assert(toml.decode_string("t = 07:32\ninline = {\nx = 1,\n}"))
        assert(t.t == "07:32" and t.inline.x == 1)
        for _, name in { "encode", "encode_pretty" } do
            local _, err = toml[name]({ x = print })
            assert(err.op == "toml." .. name and err.kind == "unsupported")
        end
        local _, utf8 = toml.decode(reader("a = 1\n\255"))
        assert(utf8.kind == "invalid_utf8" and utf8.offset == 6 and tostring(utf8):find("byte 6"))
        assert(toml.encode({}) == "")
    "#);
}

#[test]
fn a_document_toml_cannot_hold_is_unsupported() {
    run(r#"
        local cycle = {}; cycle.self = cycle
        for _, bad in { { 1, 2 }, { f = print }, { v = buffer.create(2) }, cycle,
                        { xs = { [2] = "sparse" } }, { xs = { [1] = true, a = true } },
                        { [true] = 1 }, { [1.5] = 1 }, { n = coroutine.create(print) } } do
            local text, e = toml.encode(bad)
            assert(text == nil and e.kind == "unsupported", tostring(e))
        end
        local _, deep = toml.encode(cycle)
        assert(deep.reason:find("128"))
        local _, keys = toml.encode({ ["\255"] = 1 })
        assert(keys.reason:find("key is not UTF-8", 1, true), keys.reason)
        local _, text = toml.encode({ v = "\255" })
        assert(text.reason:find("string is not UTF-8", 1, true))
    "#);
}

#[test]
fn a_stream_that_fails_is_an_io_error() {
    run(r#"
        for _, method in { "read_all", "write" } do
            local obj = newproxy(true)
            local function call()
                if method == "read_all" then return toml.decode(obj) end
                return toml.encode_to({}, obj)
            end
            for _, fail in { function() return nil, "broken" end, function() error("broken") end } do
                getmetatable(obj).__index = { [method] = fail }
                local val, e = call()
                assert(val == nil and e.kind == "io" and string.find(e.reason, "broken"))
            end
            -- Neither a result nor an error is a failure, not success and not the text "nil".
            for _, silent in { function() return nil, nil end, function() return false end } do
                getmetatable(obj).__index = { [method] = silent }
                local val, e = call()
                assert(val == nil and e.kind == "io" and string.find(e.reason, "neither"), e and e.reason)
            end
            -- An error value whose __tostring fails is still described.
            local odd = setmetatable({}, { __tostring = function() error("no text") end })
            getmetatable(obj).__index = { [method] = function() return nil, odd end }
            local val, e = call()
            assert(val == nil and e.kind == "io" and string.find(e.reason, "no text"), e and e.reason)
        end
    "#);
}

#[test]
fn a_stream_without_its_method_raises() {
    run(r#"
        local bare = newproxy(true)
        getmetatable(bare).__index = {}
        assert(not pcall(toml.decode, bare))
        assert(not pcall(toml.encode_to, {}, bare))
    "#);
}

#[test]
fn a_reader_is_a_reader_and_a_writer_a_writer() {
    run(r#"
        local w = writer()
        local r = reader("a = 1")
        local ok1, not_reader = pcall(toml.decode, "a = 1")
        local ok2, not_writer = pcall(toml.encode_to, { a = 1 }, "sink")
        assert(not ok1 and not ok2)
        assert(tostring(not_reader):find("argument #1 'reader'", 1, true), tostring(not_reader))
        assert(tostring(not_writer):find("argument #2 'writer'", 1, true), tostring(not_writer))
        -- A reader has no write and a writer no read_all.
        assert(not pcall(toml.decode, w) and not pcall(toml.encode_to, {}, r))
    "#);
}

#[test]
fn a_failed_encode_to_writes_nothing() {
    run(r#"
        local w = writer()
        local ok, err = toml.encode_to({ f = print }, w)
        assert(ok == nil and err.kind == "unsupported" and err.op == "toml.encode_to" and w:contents() == "")
        assert(toml.encode_to({ a = 1 }, w) == true and w:contents() == "a = 1\n")
    "#);
}

#[test]
fn empty_arrays_and_non_finite_numbers_round_trip() {
    run(r#"
        local text = "nested = [[], [1]]\nports = []\nvalues = [1, inf, -inf, 3]\nx = nan\n\n[table]\n"
        local doc = assert(toml.decode_string(text))
        assert(#doc.ports == 0 and doc.values[2] == math.huge and doc.values[3] == -math.huge)
        assert(doc.x ~= doc.x and next(doc.table) == nil)
        assert(toml.encode(doc) == text, toml.encode(doc))
        assert(toml.encode_pretty(doc):find("ports = []", 1, true))
        -- A table built in Luau carries no array marker, so an empty one is a TOML table.
        assert(toml.encode({ ports = {} }) == "[ports]\n")
        -- The marker on a decoded empty table never turns the document itself into an array.
        local top = assert(toml.decode_string("ports = []")).ports
        assert(toml.encode({ inner = top }) == "inner = []\n")
        -- A document is always a table, so a marked empty array passed as one is an empty document.
        assert(toml.encode(top) == "")
    "#);
}

#[test]
fn a_shared_sub_table_cannot_make_encoding_exponential() {
    let start = std::time::Instant::now();
    run(r#"
        -- Each level refers to the one below twice: 2^40 paths, though only 40 tables.
        local t = { leaf = 1 }
        for _ = 1, 40 do t = { a = t, b = t } end
        local text, err = toml.encode(t)
        assert(text == nil and err.kind == "unsupported" and err.reason:find("1000000 values", 1, true), err and err.reason)
        -- Sharing is fine while the document stays within the limit.
        local shared = { x = 1 }
        assert(toml.encode({ a = shared, b = shared }) == "[a]\nx = 1\n\n[b]\nx = 1\n")
    "#);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn string_and_key_bytes_are_bounded_through_the_module() {
    run(r#"
        -- A shared string is charged on every visit.
        local big = string.rep("x", 1024 * 1024)
        local t = { big }
        for _ = 1, 7 do t = { a = t, b = t } end
        local text, err = toml.encode({ t = t })
        assert(text == nil and err.kind == "unsupported" and err.reason:find("bytes", 1, true), err and err.reason)
    "#);
}

#[test]
fn the_hosts_published_array_marker_is_an_array() {
    let lua = state();
    // neoc and the module link their own mlua, so neoc's array metatable is not the module's: it publishes it by name.
    let host_marker = lua.create_table().unwrap();
    host_marker.raw_set("__metatable", false).unwrap();
    lua.set_named_registry_value(neoc_module::ARRAY_METATABLE, &host_marker)
        .unwrap();
    lua.globals().set("host_array_mt", host_marker).unwrap();
    lua.load(
        r#"
        assert(toml.encode({ ports = setmetatable({}, host_array_mt) }) == "ports = []\n")
        -- A document decoded here carries the host's marker, and encodes back as it was.
        local doc = assert(toml.decode_string("ports = []\nnames = []"))
        assert(#doc.ports == 0)
        assert(toml.encode(doc) == "names = []\nports = []\n")
        -- A dictionary whose metatable is hidden the usual way stays a table when emptied.
        local settings = setmetatable({ workers = 2 }, { __metatable = false })
        assert(toml.encode({ settings = settings }) == "[settings]\nworkers = 2\n")
        settings.workers = nil
        assert(toml.encode({ settings = settings }) == "[settings]\n")
        assert(toml.encode({ ports = setmetatable({}, {}) }) == "[ports]\n")
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn a_state_without_the_marker_still_decodes_and_encodes() {
    // Not as neoc sets a state up: nothing published, so an empty array has no marker to carry.
    let lua = Lua::new();
    lua.globals()
        .set("toml", crate::toml(&lua).unwrap())
        .unwrap();
    lua.load(
        r#"
        local doc, err = toml.decode_string("ports = [80]\nnone = []")
        assert(doc ~= nil, err and err.message)
        assert(doc.ports[1] == 80, "ports")
        assert(#doc.none == 0, "none")
        local text, why = toml.encode(doc)
        assert(text == "ports = [80]\n\n[none]\n", tostring(text) .. tostring(why and why.message))
    "#,
    )
    .exec()
    .unwrap();
}

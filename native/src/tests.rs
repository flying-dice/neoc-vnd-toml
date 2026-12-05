use super::*;

#[test]
fn decoded_document_preserves_luau_values() {
    let lua = Lua::new();
    lua.globals().set("toml", toml(&lua).unwrap()).unwrap();
    lua.load(
        r#"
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
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn repeated_key_returns_a_located_error() {
    let lua = Lua::new();
    let decode: Function = toml(&lua).unwrap().get("decode_string").unwrap();
    let (doc, err): (Value, Value) = decode.call("key = 1\nkey = 2").unwrap();
    assert!(doc.is_nil());
    let err = err.as_table().unwrap();
    assert_eq!(err.get::<String>("kind").unwrap(), "syntax");
    assert_eq!(err.get::<u32>("line").unwrap(), 2);
    assert_eq!(err.get::<u32>("column").unwrap(), 1);
    assert!(!err.get::<String>("reason").unwrap().is_empty());
    assert_eq!(place("x\né!", 3), (2, 1));
}

#[test]
#[ignore = "release-mode stage benchmark"]
fn codec_stages() {
    use std::{hint::black_box, time::Instant};
    let text: String = (1..=96).map(|i| format!("[[jobs]]\nid = {i}\nname = \"job-{i}\"\nenabled = true\ntags = [\"build\", \"release\"]\n")).collect();
    let lua = Lua::new();
    let parsed = toml_parser::Value::Table(toml_parser::from_str(&text).unwrap());
    let count = 500;
    let measure = |label: &str, mut operation: Box<dyn FnMut() + '_>| {
        let start = Instant::now();
        for _ in 0..count {
            operation();
        }
        println!(
            "{label}: {:.0} ns/call",
            start.elapsed().as_nanos() as f64 / count as f64
        );
    };
    let options = SerializeOptions::new().serialize_unit_to_null(false);
    let table = lua.to_value_with(&Plain(&parsed), options).unwrap();
    measure(
        "parse",
        Box::new(|| {
            black_box(toml_parser::from_str::<toml_parser::Table>(black_box(&text)).unwrap());
        }),
    );
    measure(
        "convert to Luau",
        Box::new(|| {
            black_box(
                lua.to_value_with(black_box(&Plain(&parsed)), options)
                    .unwrap(),
            );
        }),
    );
    measure(
        "convert from Luau",
        Box::new(|| {
            black_box(
                document_value(
                    black_box(table.clone()),
                    0,
                    &ArrayMarkers::of(&lua),
                    &mut Budget::new(),
                )
                .unwrap(),
            );
        }),
    );
    measure(
        "serialize compact TOML",
        Box::new(|| {
            black_box(toml_parser::to_string(black_box(&parsed)).unwrap());
        }),
    );
    measure(
        "serialize pretty TOML",
        Box::new(|| {
            black_box(toml_parser::to_string_pretty(black_box(&parsed)).unwrap());
        }),
    );
}

#[path = "../host/src/streams.rs"]
mod streams;

#[test]
fn exports_and_stream_contract() {
    let lua = Lua::new();
    streams::install(&lua).unwrap();
    lua.globals().set("toml", toml(&lua).unwrap()).unwrap();
    lua.load(
        r#"
        local exports = {}
        for k in pairs(toml) do table.insert(exports,k) end
        table.sort(exports)
        assert(table.concat(exports,",") == "decode,decode_string,encode,encode_pretty,encode_to")
        local doc = { flags = {true,false}, x = 1.5, n = 42, name = "a" }
        local compact, err = toml.encode(doc)
        assert(err == nil and compact == 'flags = [true, false]\nn = 42\nname = "a"\nx = 1.5\n')
        assert(toml.encode_pretty(doc):find("flags = [\n    true,\n    false,\n]",1,true))
        local w = writer()
        assert(toml.encode_to(doc,w) and w:contents() == compact)
        local r = reader(compact)
        assert(toml.decode(r).flags[2] == false and r:read_all() == "")
        local _, syntax = toml.decode(reader("a = ["))
        assert(syntax.kind == "syntax" and syntax.op == "toml.decode" and tostring(syntax):find("line 1"))
        assert(not pcall(toml.decode_string,42))
        assert(not pcall(toml.encode,false))
        assert(not pcall(toml.decode,"a = 1"))
        assert(not pcall(toml.encode_to,{},{}))
        local _, repeated = toml.decode_string("key = 1\nkey = 2")
        assert(repeated.op == "toml.decode_string" and repeated.line == 2)
        local _, nested = toml.decode_string("a = " .. ("["):rep(1024) .. ("]"):rep(1024))
        assert(nested.kind == "syntax")
        local t = assert(toml.decode_string("t = 07:32\ninline = {\nx = 1,\n}"))
        assert(t.t == "07:32" and t.inline.x == 1)
        for _, name in {"encode","encode_pretty"} do
            local _, err = toml[name]({x = print})
            assert(err.op == "toml." .. name and err.kind == "unsupported")
        end
        local _, utf8 = toml.decode(reader("a = 1\n\255"))
        assert(utf8.kind == "invalid_utf8" and utf8.offset == 6 and tostring(utf8):find("byte 6"))
        assert(toml.encode({}) == "")
        local cycle = {}; cycle.self = cycle
        for _, bad in { {1,2}, {f=print}, {v=buffer.create(2)}, cycle,
                        {xs={[2]="sparse"}}, {xs={[1]=true,a=true}} } do
            local text, e = toml.encode(bad)
            assert(text == nil and e.kind == "unsupported", tostring(e))
        end
        local _, deep = toml.encode(cycle)
        assert(deep.reason:find("128"))
        local _, keys = toml.encode({["\255"] = 1})
        assert(keys.reason:find("key is not UTF-8", 1, true), keys.reason)
        local _, text = toml.encode({v = "\255"})
        assert(text.reason:find("string is not UTF-8", 1, true))
        local _, bad = toml.encode_to({f=print},w)
        assert(tostring(bad):find("toml.encode_to") and bad.kind == "unsupported" and w:contents() == compact)
        assert(not pcall(toml.encode_to,{},r) and not pcall(toml.decode,w))
        for _, method in {"read_all","write"} do
            local obj = newproxy(true)
            local function run()
                if method == "read_all" then return toml.decode(obj) end
                return toml.encode_to({},obj)
            end
            for _, fail in {function() return nil, "broken" end, function() error("broken") end} do
                getmetatable(obj).__index = {[method]=fail}
                local val, e = run()
                assert(val == nil and e.kind == "io" and string.find(e.reason,"broken"))
            end
            -- Neither a result nor an error is a failure, not success and not the text "nil".
            for _, silent in {function() return nil, nil end, function() return false end} do
                getmetatable(obj).__index = {[method]=silent}
                local val, e = run()
                assert(val == nil and e.kind == "io" and string.find(e.reason,"neither"), e and e.reason)
            end
            -- An error value whose __tostring fails is still described.
            local odd = setmetatable({}, {__tostring = function() error("no text") end})
            getmetatable(obj).__index = {[method]=function() return nil, odd end}
            local val, e = run()
            assert(val == nil and e.kind == "io" and string.find(e.reason,"no text"), e and e.reason)
        end
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn declarations_match_the_installed_module() {
    // The exported ABI pointer is valid for the lifetime of the library.
    let abi = unsafe { std::ffi::CStr::from_ptr(neoc_module_abi()) };
    assert_eq!(abi.to_str().unwrap(), env!("TOML_MODULE_ABI"));
    let ir = schema();
    assert_eq!(
        mlua_ir_gen::luau::file(&ir),
        include_str!("../types/toml.d.luau")
    );
    let [module] = ir.modules.as_slice() else {
        panic!("expected one module");
    };
    assert_eq!(module.name, "toml");
    let lua = Lua::new();
    let exports = toml(&lua).unwrap();
    let names = exports
        .pairs::<String, Function>()
        .map(|pair| pair.unwrap().0)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        names,
        module.functions.iter().map(|f| f.name.clone()).collect()
    );
}

#[test]
fn empty_arrays_and_non_finite_numbers_round_trip() {
    let lua = Lua::new();
    lua.globals().set("toml", toml(&lua).unwrap()).unwrap();
    lua.load(
        r#"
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
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn a_serializer_refusal_is_unsupported() {
    // The encoder only passes tables, but a refusal from the serializer still maps to a value.
    let err = serialize(&toml_parser::Value::Integer(1), false).unwrap_err();
    assert!(matches!(err, api::EncodeError::Unsupported { reason } if !reason.is_empty()));
}

#[test]
fn a_shared_sub_table_cannot_make_encoding_exponential() {
    let lua = Lua::new();
    lua.globals().set("toml", toml(&lua).unwrap()).unwrap();
    let start = std::time::Instant::now();
    lua.load(
        r#"
        -- Each level refers to the one below twice: 2^40 paths, though only 40 tables.
        local t = { leaf = 1 }
        for _ = 1, 40 do t = { a = t, b = t } end
        local text, err = toml.encode(t)
        assert(text == nil and err.kind == "unsupported" and err.reason:find("1000000 values", 1, true), err and err.reason)
        -- Sharing is fine while the document stays within the limit.
        local shared = { x = 1 }
        assert(toml.encode({ a = shared, b = shared }) == "[a]\nx = 1\n\n[b]\nx = 1\n")
    "#,
    )
    .exec()
    .unwrap();
    assert!(
        start.elapsed() < std::time::Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn string_and_key_bytes_are_bounded() {
    let lua = Lua::new();
    let doc: Value = lua.load(r#"return { k = "12345678" }"#).eval().unwrap();
    let marker = ArrayMarkers::of(&lua);
    // One key byte and eight string bytes: nine fit, eight do not.
    let mut fits = Budget {
        values: 10,
        bytes: 9,
    };
    assert!(document_value(doc.clone(), 0, &marker, &mut fits).is_ok());
    assert_eq!(fits.bytes, 0);
    let mut short = Budget {
        values: 10,
        bytes: 8,
    };
    let err = document_value(doc, 0, &marker, &mut short).unwrap_err();
    assert!(err.contains("bytes"), "{err}");
    // A shared string is charged on every visit, through the module as well.
    lua.globals().set("toml", toml(&lua).unwrap()).unwrap();
    lua.load(
        r#"
        local big = string.rep("x", 1024 * 1024)
        local t = { big }
        for _ = 1, 7 do t = { a = t, b = t } end
        local text, err = toml.encode({ t = t })
        assert(text == nil and err.kind == "unsupported" and err.reason:find("bytes", 1, true), err and err.reason)
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn the_hosts_published_array_marker_is_an_array() {
    let lua = Lua::new();
    // A host links its own mlua, so its array metatable is not ours; it publishes it by name.
    let host_marker = lua.create_table().unwrap();
    host_marker.raw_set("__metatable", false).unwrap();
    lua.set_named_registry_value(HOST_ARRAY_METATABLE, &host_marker)
        .unwrap();
    lua.globals().set("host_array_mt", host_marker).unwrap();
    lua.globals().set("toml", toml(&lua).unwrap()).unwrap();
    lua.load(
        r#"
        assert(toml.encode({ ports = setmetatable({}, host_array_mt) }) == "ports = []\n")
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

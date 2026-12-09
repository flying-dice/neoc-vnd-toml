//! The executable spec: the Gherkin features in `features/`, plus the standard ones neoc-module-spec ships (require,
//! types, performance), run against the built module as a black box by the neoc module kit (`neoc-kit spec`).
//!
//! Luau values are compared in Luau; TOML is parsed independently of the module by the toml crate's own reader where a
//! step needs to; streams are `@neoc/io`'s own, granted to the script beside the module.

use cucumber::gherkin::Step;
use cucumber::{then, when};
use neoc_module_spec::{HELPERS, Spec, library, luau_text, neoc, run_script, scratch};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Named inputs a table cell cannot spell, beyond the ones every module has (`neoc_module_spec::fixture`).
fn fixture(name: &str) -> Option<String> {
    match name {
        "a document nested 200 levels deep" => Some(r#""a = " .. string.rep("[", 200) .. string.rep("]", 200)"#.into()),
        "a buffer" => Some("{ data = buffer.create(2) }".into()),
        "a sparse array" => Some("{ list = { [1] = 1, [3] = 3 } }".into()),
        "a table with a number key" => Some("{ [1.5] = true }".into()),
        "a list" => Some("{ 1, 2, 3 }".into()),
        "a document that shares a table 40 levels deep" => Some(
            "(function() local t = { leaf = 1 } for _ = 1, 40 do t = { a = t, b = t } end return t end)()".into(),
        ),
        "a document that shares a megabyte string 7 levels deep" => Some(
            r#"(function() local t = { string.rep("x", 1024 * 1024) } for _ = 1, 7 do t = { a = t, b = t } end return { t = t } end)()"#.into(),
        ),
        "a document with a key that is not UTF-8" => Some(r#"{ ["\255"] = 1 }"#.into()),
        "a document with a value that is not UTF-8" => Some(r#"{ value = "\255" }"#.into()),
        _ => neoc_module_spec::fixture(name),
    }
}

// ---------------------------------------------------------------- decode and encode

/// `I decode <text>`, or `I decode this TOML:` with the document in a docstring. The stream steps are worded
/// `I read ... from a reader` and `I write ... to a writer`, so no other step shares these prefixes.
#[when(regex = r"^I decode (.+)$")]
fn decode(world: &mut Spec, text: String, step: &Step) {
    let source = match (text.as_str(), step.docstring.as_ref()) {
        ("this TOML:", Some(block)) => luau_text(block),
        ("this TOML:", None) => panic!("the step has no docstring"),
        _ => fixture(&text).unwrap_or_else(|| luau_text(&text)),
    };
    world.call = Some(format!("toml.decode_string({source})"));
}

#[when(regex = r"^I encode (.+)$")]
fn encode(world: &mut Spec, value: String) {
    world.call = Some(format!("toml.encode({})", fixture(&value).unwrap_or(value)));
}

#[when(regex = r"^I pretty-encode (.+)$")]
fn pretty_encode(world: &mut Spec, value: String) {
    world.call = Some(format!(
        "toml.encode_pretty({})",
        fixture(&value).unwrap_or(value)
    ));
}

#[when(regex = r"^the TOML (.+) is decoded and encoded again$")]
fn decode_encode(world: &mut Spec, toml: String) {
    world.call = Some(format!(
        "toml.encode((toml.decode_string({})))",
        luau_text(&toml)
    ));
}

#[when(regex = r"^the value (.+) is encoded and decoded again$")]
fn encode_decode(world: &mut Spec, value: String) {
    world.call = Some(format!("toml.decode_string((toml.encode({value})))"));
}

#[when(regex = r"^I pass the number (\d+) to (decode_string|encode)$")]
fn wrong_argument(world: &mut Spec, number: String, function: String) {
    world.call = Some(format!("toml.{function}({number})"));
}

// ---------------------------------------------------------------- readers and writers: @neoc/io's own

/// What a stream scenario did so far: the Luau that made the call, leaving `value` and `err` (and `source` or `sink`).
#[derive(Default)]
struct Streamed {
    setup: String,
}

static SCRIPTS: AtomicUsize = AtomicUsize::new(0);

/// Runs a script under neoc with the module and `@neoc/io` granted, and returns its last line of output.
fn run_with_io(body: &str) -> String {
    let module = &neoc_module_spec::config().module;
    let script = format!(
        "local toml = require(\"{module}\")
local io = require(\"@neoc/io\")
{HELPERS}
{body}
"
    );
    let file = scratch("stream-scripts").join(format!(
        "stream{}.luau",
        SCRIPTS.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&file, script).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let library = library();
    let ext = library.extension().unwrap_or_default().to_string_lossy();
    let output = Command::new(neoc())
        .args([
            "run",
            "--no-prompt",
            "--allow",
            &format!("{module},@neoc/io"),
        ])
        .env(
            "LUA_CPATH",
            format!(
                "{}/neoc-?.{ext}",
                library
                    .parent()
                    .unwrap_or(std::path::Path::new("."))
                    .display()
            ),
        )
        .arg(&file)
        .output()
        .unwrap_or_else(|e| panic!("cannot run NEOC: {e}"));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "neoc failed: {}
{stdout}",
        String::from_utf8_lossy(&output.stderr)
    );
    stdout.lines().last().unwrap_or_default().to_owned()
}

/// Runs the scenario's call, then `check`, which prints `ok` or what it saw instead.
fn judge(world: &mut Spec, check: &str) {
    let setup = world.state::<Streamed>().setup.clone();
    let line = run_with_io(&format!(
        "{setup}
{check}"
    ));
    assert_eq!(line, "ok", "{line}");
}

#[when(regex = r"^I read a document from a reader holding (.+)$")]
fn decode_reader(world: &mut Spec, held: String) {
    let held = fixture(&held).unwrap_or(held);
    world.state::<Streamed>().setup = format!(
        "local source = io.from_string({held})
local value, err = toml.decode(source)"
    );
}

#[when(regex = r"^I write (.+) to a writer$")]
fn encode_writer(world: &mut Spec, value: String) {
    let value = fixture(&value).unwrap_or(value);
    world.state::<Streamed>().setup = format!(
        "local sink = io.buffer()
local value, err = toml.encode_to({value}, sink)"
    );
}

/// A stream that misbehaves: userdata with the one method the module calls, whose body is `body`.
fn rogue(method: &str, body: &str) -> String {
    format!(
        "local rogue = newproxy(true)\ngetmetatable(rogue).__index = {{ {method} = function() {body} end }}\n"
    )
}

/// What a misbehaving stream does, in Luau.
fn misbehaviour(how: &str) -> String {
    match how {
        "returns nothing" => "return nil, nil".to_owned(),
        "returns an error that cannot be described" => {
            r#"return nil, setmetatable({}, { __tostring = function() error("no text") end })"#
                .to_owned()
        }
        raises if raises.starts_with("raises ") => format!("error({})", &raises["raises ".len()..]),
        returns => format!("return nil, {}", &returns["returns the error ".len()..]),
    }
}

#[when(
    regex = r#"^I read a document from a reader that (returns nothing|returns an error that cannot be described|raises ".+"|returns the error ".+")$"#
)]
fn decode_rogue_reader(world: &mut Spec, how: String) {
    world.state::<Streamed>().setup = format!(
        "{}local value, err = toml.decode(rogue)",
        rogue("read_all", &misbehaviour(&how))
    );
}

#[when(
    regex = r#"^I write (.+) to a writer that (returns nothing|returns an error that cannot be described|raises ".+"|returns the error ".+")$"#
)]
fn encode_rogue_writer(world: &mut Spec, value: String, how: String) {
    let value = fixture(&value).unwrap_or(value);
    world.state::<Streamed>().setup = format!(
        "{}local value, err = toml.encode_to({value}, rogue)",
        rogue("write", &misbehaviour(&how))
    );
}

#[then(regex = r#"^the failure says "(.+)"$"#)]
fn failure_says(world: &mut Spec, words: String) {
    judge(
        world,
        &format!(
            r#"print(if value == nil and string.find(err.reason, "{words}", 1, true) then "ok" else "got " .. show(err))"#
        ),
    );
}

#[then(regex = r"^the reader gives the value (.+)$")]
fn reader_gives(world: &mut Spec, expected: String) {
    judge(
        world,
        &format!(
            "print(if value ~= nil and equal(value, ({expected})) then \"ok\" else \"got \" .. show(value) .. \" \" .. show(err))"
        ),
    );
}

#[then(regex = r"^the reader is read to its end$")]
fn reader_consumed(world: &mut Spec) {
    judge(
        world,
        "print(if source:read_all() == \"\" then \"ok\" else \"the reader still holds text\")",
    );
}

#[then(regex = r#"^the stream fails with kind "(.+)"$"#)]
fn stream_fails(world: &mut Spec, kind: String) {
    judge(
        world,
        &format!(
            "print(if value == nil and err.kind == \"{kind}\" then \"ok\" else \"got \" .. show(value) .. \" \" .. show(err))"
        ),
    );
}

#[then(regex = r"^the writer holds (.+)$")]
fn writer_holds(world: &mut Spec, expected: String) {
    judge(
        world,
        &format!(
            "print(if value == true and err == nil and sink:contents() == ({expected}) then \"ok\" else \"got \" .. show(sink:contents()) .. \" \" .. show(err))"
        ),
    );
}

#[then(regex = r"^the writer is empty$")]
fn writer_empty(world: &mut Spec) {
    judge(
        world,
        "print(if value == nil and sink:contents() == \"\" then \"ok\" else \"got \" .. show(sink:contents()))",
    );
}

// ---------------------------------------------------------------- queues of every size

/// A sized queue: the bytes asked for, and what decoding, encoding and decoding it again made of it.
#[derive(Default)]
struct Queue {
    bytes: usize,
    size: usize,
    outcome: String,
}

/// bench/workloads.lua: the documents the benches time, built here at any size.
const WORKLOADS: &str = include_str!("../bench/workloads.lua");

#[when(
    regex = r"^a build queue of at least (\d+) (KB|MB) holding every kind of TOML value is decoded, encoded and decoded again$"
)]
fn sized_queue(world: &mut Spec, amount: usize, unit: String) {
    let bytes = amount * if unit == "MB" { 1 << 20 } else { 1 << 10 };
    let script = format!(
        "local workloads = (function()\n{WORKLOADS}\nend)()\n\
         local toml = require(\"toml\")\n{HELPERS}\n\
         local text = workloads.document({bytes})\n\
         local first, err = toml.decode_string(text)\n\
         assert(first ~= nil, err and err.message)\n\
         local written, encode_err = toml.encode(first)\n\
         assert(written ~= nil, encode_err and encode_err.message)\n\
         local second, again_err = toml.decode_string(written)\n\
         assert(second ~= nil, again_err and again_err.message)\n\
         print(#text, if equal(first, second) then \"equal\" else \"differs\", #first.jobs)\n"
    );
    let output = run_script(&script);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("UTF-8 output");
    let mut fields = stdout.trim().split('\t');
    let size = fields
        .next()
        .and_then(|n| n.parse().ok())
        .expect("the size of the queue");
    let outcome = format!(
        "{} {}",
        fields.next().unwrap_or("?"),
        fields.next().unwrap_or("?")
    );
    *world.state() = Queue {
        bytes,
        size,
        outcome,
    };
}

#[then(regex = r"^the queue is the same after decoding it again$")]
fn queue_same(world: &mut Spec) {
    let queue = world.state::<Queue>();
    assert!(
        queue.size >= queue.bytes,
        "the document is {} bytes, under {}",
        queue.size,
        queue.bytes
    );
    assert!(
        queue.outcome.starts_with("equal "),
        "the queue changed on its way through encode and decode: {}",
        queue.outcome
    );
    let jobs: usize = queue
        .outcome
        .trim_start_matches("equal ")
        .parse()
        .expect("the job count");
    assert!(jobs > 0, "the queue holds jobs");
}

fn main() {
    neoc_module_spec::run(env!("CARGO_MANIFEST_DIR"));
}

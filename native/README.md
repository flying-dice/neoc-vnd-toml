# Native TOML module

Start with the [build queue story](features/jobs.feature). Its acceptance criteria define what a consumer gets from `toml.decode_string` and how fast the complete RPC must be. Add the Karate story or criterion before implementing a new user-visible behavior.

This standalone directory produces a Rust shared library exporting `luaopen_toml`. The test host embeds Luau, finds the library through `LUA_CPATH`, and calls the entry point for `require("toml")`. The host and plugin lockfiles pin Luau 740 and mlua 0.12.2. All five public functions are installed by the same `#[mlua_ir::module("toml")]` definition that supplies the declaration schema. The shared-library entry point uses mlua. Both builds are independent of NeoC. The module exports `decode_string`, `decode(reader)`, `encode`, `encode_pretty`, and `encode_to(document, writer)`. The stream calls accept host-owned userdata implementing `read_all()` or `write(bytes)`. The standalone host supplies in-memory userdata for the tests.

## How the API behaves

- **Errors.** A wrong argument raises, as with any mlua-ir module: a document that is not a table, or a reader or writer that is not host userdata with a `read_all` or `write` method. `decode_string` also raises when its text is not UTF-8, because its argument is a Luau string that must be text; `decode(reader)` reads bytes and returns `nil, invalid_utf8` for the same input. Everything else is returned as `nil, err`: a syntax error, text that is not UTF-8, a reader or writer failure (`io`), and a document holding something TOML cannot (`unsupported`: a function, userdata or buffer, a sparse or mixed table, a non-string key, nesting past 128 levels, which includes a table that contains itself, more than a million values or 64 MiB of string and key bytes, where a sub-table shared by several keys counts once per path, so a few lines of Luau cannot make encoding exponential).
- **Numbers.** TOML's `inf`, `-inf` and `nan` decode to `math.huge`, `-math.huge` and NaN, and encode back the same way.
- **Empty arrays.** Decoded arrays carry mlua's array metatable, so `ports = []` decodes and encodes back as `ports = []`. A host links its own mlua, with its own array metatable, so a host that builds arrays publishes that metatable in the Lua registry under `neoc.array_metatable` (the test host does at start). The module treats an empty table as an array only when its metatable is, by identity, its own array metatable or the published one; a dictionary whose metatable is hidden with `__metatable = false` stays a table when emptied. An empty table built in Luau has no marker and encodes as a TOML table.
- **Streams.** `read_all()` returns the text, or `nil, err`. `write(data)` returns a true value, or `nil, err`. A call that returns neither is an `io` error.
- **ABI marker.** The library exports `neoc_module_abi()`, a string such as `neoc-module/1 luau/740 mlua/0.12.2` derived from its lockfile. The test host derives its own marker from its lockfile and refuses a library whose marker differs, or which has none, before calling `luaopen_toml`. `toml-test-host --module-abi LIBRARY` prints the checked marker, and `package.py` writes that value into `manifest.json`.

## Relation to the linked `vnd:toml` crate

The repository root still holds the crate NeoC links as `vnd:toml`. It stays only until NeoC's [native plugin cutover](https://github.com/flying-dice/neoc/blob/main/crates/neoc/requirements/designs/007-vendored-native-plugins.md) loads this library in its place, and is then removed. Until then it is frozen: behaviour changes land here. This module already differs from it on purpose: `inf` and `nan` decode to numbers rather than `nil`, empty arrays round-trip, a document TOML cannot hold is returned as `unsupported` rather than raised, and `decode`/`encode_to` take any host stream with `read_all`/`write` rather than `std:io` objects. The cutover records these differences as the caller migration.

## Release artifacts and declarations

Each target archive contains the loadable `toml.so` (Linux) or `toml.dylib` (macOS), the generated [toml.d.luau](types/toml.d.luau), and `manifest.json` with the target and dependency versions. The release includes a SHA-256 checksum alongside each archive. Configure the consumer’s `LUA_CPATH` to find the library and load the declarations in luau-lsp with `--definitions:@toml=/install/path/toml.d.luau`.

Regenerate declarations after changing the Rust API:

```sh
cargo run --locked --no-default-features --example declarations > types/toml.d.luau
```

With luau-lsp 1.70.1 on PATH and Python 3.12+, run `python3 package.py` from this directory. Packaging regenerates declarations, compares them with the committed file, and checks a strict Luau consumer against the unpacked copy. The tiny host exercises all five exports using the unpacked library. Output goes to `target/dist/`.

The [release workflow](../.github/workflows/release.yml) builds and verifies archives on native Linux and macOS runners for x86-64 and arm64 on every push to main, for a version tag and on a manual run, each uploading Actions artifacts. A pull request that changes `native/` packages and verifies the Linux x86-64 archive only. A version tag matching Cargo.toml (e.g. `v0.1.0`) attaches all four archives and checksums to its GitHub Release after the matrix succeeds.

## Run the module checks

From this directory on Linux or macOS with Rust, a C++ compiler and Python 3:

```sh
./check.sh
rustup component add llvm-tools-preview
python3 coverage.py
cargo test --release --locked --no-default-features codec_stages -- --ignored --nocapture
```

The shell runner builds both release artifacts, tests discovery and grants in a temporary install directory, checks decoded values and syntax errors, and runs the cucumber-rs loading suite. It also times first require and repeated small-document decoding in a fresh host. The Rust stage benchmark times TOML parsing, conversion to and from Luau, and compact and pretty serialization for the 96-job document.

The coverage gate requires every executable line of the shipping Rust source under `src/` (excluding the unit-test file) to run in Rust unit tests. Unit tests embed Luau by disabling the shared-library entry-point feature. The installed-library checks exercise the exported entry point.

### Tests in function docstrings

Put a fenced `luau` example with assertions in the Rust `///` comment on each exported function. `mlua_ir_gen::examples` extracts the examples from the reflected schema and supplies the strict-mode prelude and `require("toml")`. The normal module check runs each example in a fresh tiny host. Packaging repeats the tests with the unpacked library and type-checks the examples against the packaged declarations and the host’s stream constructors. Missing examples fail both checks. Regenerate the declarations after changing an example so readers get the same code the tests executed.

## Check that a new reader can use the module from its docs

The docstring tests prove the examples run; they do not show that someone new can solve a task from the documentation alone. [The documentation study](eval/README.md) gives a fresh reader one held-out task with the README alone, the declarations alone, or both, and grades the first attempt against the release archive with `python3 eval/run.py prepare` and `grade`.

## Run the executable spec

Install OpenResty with Lua CJSON, Java 17 or later, Python 3.11 or newer, and the [Karate 1.5.2 standalone release jar](https://github.com/karatelabs/karate/releases/tag/v1.5.2). The reference binding is [lua-rtoml](https://github.com/lblasc/lua-rtoml/tree/aedc4030912e1c86a1490428dc547f35a1a99be6), compiled for OpenResty’s LuaJIT. Build it in a separate checkout:

```sh
reference_patch="$PWD/features/openresty-pretty.patch"
git clone https://github.com/lblasc/lua-rtoml
git -C lua-rtoml checkout --detach aedc4030912e1c86a1490428dc547f35a1a99be6
git -C lua-rtoml apply "$reference_patch"
(cd lua-rtoml && cargo build --release --locked --features luajit)
export OPENRESTY_TOML_LIB="$PWD/lua-rtoml/target/release/libtoml.so"
```

The patch adds one LuaJIT binding to the pinned TOML crate’s existing `to_string_pretty`; upstream exposes only `load` and `dump`. The OpenResty stream adapters call the native codec with in-memory source and sink adapters.

These reference build steps were tested on Linux. OpenResty opens the specified shared library at startup, verifies the native decode callback and logs the path. After building the Luau side with `./check.sh`, run:

```sh
KARATE_JAR=/path/to/karate-1.5.2.jar python3 features/compare.py
```

Set `OPENRESTY_BIN` when the executable is outside PATH. The runner honors `LUA_PATH` and `LUA_CPATH` for OpenResty. It starts two loopback services on ephemeral ports, installs the native library for the tiny host, runs the catalog, and stops both services. Karate writes its HTML report under `target/karate/karate-reports/`.

Both services accept `POST /rpc` with a request ID:

```json
{"jsonrpc":"2.0","id":1,"method":"toml.decode_string","params":{"text":"port = 8080"}}
```

The shared RPC adapter normalizes parser failures. Each runtime parses the TOML with its own implementation. The 96-job fixture follows the [reference workload](https://github.com/flying-dice/neoc/blob/146f19c59c784da329df219c8db9fd95c56c125f/crates/neocloud/benchmarks/features/references/libraries.csv). The acceptance test validates every decoded job in order. The performance criterion uses fresh measurements on the same machine: ten warmups per service, eight paired trials of 25 sequential requests per service over persistent connections, with the first service alternating. Each observation includes request transmission through response-body receipt. Response validation is outside the timer. Karate requires the median of the eight native/OpenResty full-RPC ratios to be at most **1.0** for every operation. Beside it, the report gives the codec ratio left after subtracting each side's cached-result control from the same trial, which removes the HTTP server and JSON handling, labelled with the [performance-baseline](https://github.com/flying-dice/neoc/blob/main/.agents/skills/performance-baseline/SKILL.md) 15% band. The test host builds request tables directly on the Lua stack, as cjson does for OpenResty, so the criterion compares like with like.

Each operation has its own 1.0× acceptance criterion and three host controls: return 1 with an empty request, return 1 with the full request, and return a warmed result for the full request. Encode responses are parsed with Python’s independent TOML parser and compared to the entire queue after timing. The [publish story](features/publish.feature) also checks the formatting and stream behavior. The runner compares measured operations with the installed library’s public function names and writes `target/karate/api-coverage.json` and a `timings.md` table (also the job summary in CI) on each run.

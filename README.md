# toml for neoc

[![Live CI status](https://github.com/flying-dice/neoc-vnd-toml/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/flying-dice/neoc-vnd-toml/actions/workflows/ci.yml)

<a href="https://github.com/flying-dice/neoc-vnd-toml/actions/workflows/ci.yml">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/flying-dice/neoc-vnd-toml/metrics/dashboard.dark.svg">
    <img alt="Module health dashboard: feature coverage, unit coverage and benchmark timings from CI. See CI for details." src="https://raw.githubusercontent.com/flying-dice/neoc-vnd-toml/metrics/dashboard.light.svg" width="420">
  </picture>
</a>

Feature coverage measures Rust source lines executed through the Gherkin `.feature` files; unit coverage measures the
same source lines independently through Rust unit tests; performance shows this module's measured timings against its
reference. The dashboard is read from the repository's dedicated `metrics` branch, which the shared native-module CI
workflow updates after each push or manual run on `main`; a measurement that CI could not collect is shown as
unavailable. The CI badge above is live.

TOML 1.1 documents for [NeoC](https://github.com/flying-dice/neoc), over the [toml](https://crates.io/crates/toml)
crate, as a native module: a shared library (`neoc-toml.so`, `.dylib` on macOS) that `neoc` loads with
`require("@toml")` through a `.luaurc` alias and a grant by the library's name, `toml`. It reads text into plain Luau
values and writes tables back as text, from strings and from the readers and writers `@neoc/io` gives a script.

```luau
local toml = require("@toml")   -- an alias for the library, see "Get the library"
local doc = assert(toml.decode_string('name = "ada"\nports = [80, 443]\nstarted = 1979-05-27T07:32:00Z'))
assert(doc.name == "ada" and doc.ports[2] == 443 and doc.started == "1979-05-27T07:32:00Z")
print(toml.encode({ name = "ada", ports = { 80, 443 } }))
```

## API

| function | |
|---|---|
| `decode_string(text)` | parse TOML text into a document: a table of whatever the text holds |
| `decode(reader)` | read a reader to its end (`read_all()`) and parse what it gave as `decode_string` does |
| `encode(document)` | write a document as TOML, compactly, its keys in order |
| `encode_pretty(document)` | the same with arrays one item to a line |
| `encode_to(document, writer)` | write `encode`'s text to a writer (`write(text)`); nothing is written when the document cannot be encoded |

The declarations, `types/toml.d.luau`, are generated from the Rust signatures and shipped in each release archive.

**How it behaves**

- **Errors are values.** A failure comes back as `nil, err`, with `err.kind` one of: `syntax` (with `line` and `column`
  from 1, and `reason`), `invalid_utf8` (`decode(reader)`, with the `offset` of the first bad byte), `io` (a reader or
  writer failed or returned neither a result nor an error) and `unsupported` (a document TOML cannot hold). A wrong
  argument raises: a document that is not a table, a reader or writer that is not userdata with the method, and a
  `decode_string` text that is not UTF-8 (read the bytes with `decode(reader)` to get `invalid_utf8` back as a value).
- **Dates and times** decode to their text (`"1979-05-27T07:32:00Z"`, `"07:32"`), and are written back as strings.
- **Numbers.** `inf`, `-inf` and `nan` decode to `math.huge`, `-math.huge` and NaN, and encode back the same. Luau has
  one number type, so an integer past 2^53 is not exact.
- **Empty arrays** carry neoc's array marker, so `ports = []` decodes and encodes back as `ports = []`. An empty table
  built in Luau has no marker and is written as a TOML table; a marked empty array passed as the whole document is an
  empty document. A table is an empty array only when its metatable is, by identity, the marker neoc publishes
  (`neoc.array_metatable`) or the module's own; a dictionary whose metatable is hidden with `__metatable = false` stays
  a table when emptied.
- **What cannot be written** is reported as `unsupported`: a function, thread, buffer or other userdata, a sparse or
  mixed table, a key that is not a string, text that is not UTF-8, nesting past 128 levels (a table that contains itself
  too), and more than a million values or 64 MiB of string and key bytes, where a sub-table shared by several keys counts
  once per path, so a few lines of Luau cannot make encoding exponential.
- **Reading is bounded too:** the parser refuses deep nesting as a `syntax` error whose reason names the recursion limit.
- **Streams.** `@neoc/io` readers and writers are userdata with methods, and the module takes them as they are:
  `decode` calls `read_all()` (the text, or `nil` and an error) and `encode_to` calls `write(text)` (a true value, or `nil`
  and an error). A file from `@neoc/fs`, or any userdata with those methods, works too.

```luau
local io = require("@neoc/io")          -- grant it too: neoc run --allow toml,@neoc/io main.luau
local doc = assert(toml.decode(io.from_string('retries = 3\n')))
local sink = io.buffer()
assert(toml.encode_to(doc, sink))
assert(sink:contents() == "retries = 3\n")
```

## Get the library

Each release has one archive per machine, with a `.sha256` next to it. Nothing fetches it for you: Lute's `lute pkg
install` gets this repository's source, not the library. Download it once per machine, into a `native/` folder in your
project:

| machine | `t` | `e` |
|---|---|---|
| Linux x86-64 | `x86_64-unknown-linux-gnu` | `so` |
| Linux arm64 | `aarch64-unknown-linux-gnu` | `so` |
| macOS arm64 | `aarch64-apple-darwin` | `dylib` |
| macOS x86-64 | `x86_64-apple-darwin` | `dylib` |

```sh
v=0.2.0 t=x86_64-unknown-linux-gnu e=so   # your machine's row
a=neoc-toml-$v-$t.tar.gz
u=https://github.com/flying-dice/neoc-vnd-toml/releases/download/v$v
curl -fsSLO "$u/$a" && curl -fsSLO "$u/$a.sha256" && shasum -a 256 -c "$a.sha256" &&
  mkdir -p native && tar xzf "$a" -C native "neoc-toml.$e" "types/toml.d.luau" &&
  mv "native/neoc-toml.$e" "native/toml.$e" && rm "$a" "$a.sha256"
```

Nothing is unpacked unless both downloads succeed and `shasum` prints `OK`. Alias the library in your project's
`.luaurc` (`{ "aliases": { "toml": "./native/toml" } }`), require it as `require("@toml")`, and grant it by its library
name, in the project's `neoc.json` (`{ "allow": ["toml"] }`) or on the command line: `neoc run --allow toml main.luau`.
The older bare-name lookup (`require("toml")` with `LUA_CPATH`) still works in NeoC v0.3.2 but is deprecated and retired
after it. Don't commit `native/`. Native modules aren't supported on Windows.
[NeoC's native-modules guide for v0.3.2](https://github.com/flying-dice/neoc/blob/v0.3.2/_docs/native-modules/neoc.md)
has the rest.

**What the grant means.** A native library has the process's full power: a script that holds `toml` can do anything the
process can. This module only parses and writes the text and tables it is given, and calls `read_all` and `write` on the
reader and writer a script hands it; it opens no files, sockets or processes of its own. Give the grant only to the apps
that need it, and trust where the file came from (the `.sha256` checks the archive against its download, not its
publisher).

The archive's declarations, now at `native/types/toml.d.luau`, declare `require("toml")` only, so luau-lsp rejects
`require("@toml")` with them as they are. Leave that file as it is and give luau-lsp a copy that also accepts the alias,
in place of it:

```sh
awk '{ print } $0 == "declare require: ((path: \"toml\") -> toml)" { printf "\t& ((path: \"@toml\") -> toml)\n" }' \
  native/types/toml.d.luau > toml.alias.d.luau
```

## Moving from the earlier releases and from `vnd:toml`

This repository carried two earlier forms of the module, and their code is in git history (the commit that moved it into
`_legacy/` is `425a25d`; `git show 425a25d^:<path>` and `git log -- _legacy` keep every file):

- **`vnd:toml`**, the crate NeoC linked in as a built-in (`require("vnd:toml")`), and
- **the standalone `toml` library**, released as `toml-<version>-<target>.tar.gz` (`toml.so`, a `LUA_CPATH` lookup, a
  checked ABI marker of `neoc-module/1 luau/740 mlua/0.12.2`).

This version is the standalone library's API on NeoC v0.3.2's module SDK, so it is the standalone library's behaviour,
which differs from `vnd:toml` on purpose (the differences are the old repository's, kept):

| | `vnd:toml` | this module |
|---|---|---|
| name | `require("vnd:toml")` | `require("@toml")`, a `.luaurc` alias, granted as `toml` |
| `inf`, `nan` | decode to `nil` | decode to numbers and encode back |
| empty array | comes back as an empty table, which is written as a table | round-trips as an array |
| a document TOML cannot hold | a list, a buffer or another bad value anywhere in it raises as a wrong argument; `unsupported` is for what the encoder itself refuses | only an argument that is not a table raises; everything else TOML cannot hold is `unsupported`, returned |
| reader and writer | `std:io` objects | `@neoc/io`'s objects, or any userdata with `read_all()` / `write(text)` |

Callers change from `std:io` and `vnd:toml` to `@neoc/io` and `@toml`, and grant the library by name
(`--allow toml,@neoc/io`).

**Releases.** The reusable release workflow packages `neoc-toml-<version>-<target>.tar.gz` with its `.sha256` for the four
targets above. That is a new asset name, so it never replaces a `toml-<version>-<target>.tar.gz` from an earlier release:
releases already published keep their assets, and this repository's history keeps their source. `Cargo.toml`'s version is
`0.2.0`; tag the next version no release has used (`v0.2.0` if none has), as `release.yml` requires the tag to equal
`Cargo.toml`'s version. Running `release.yml` by hand against `main` is a packaging rehearsal that publishes nothing.

## Develop

Every check runs in the neoc module kit, the image of the NeoC version this module builds against, from the repository
root. It builds what it tests and writes reports to `bench/out/`:

```sh
kit() { docker run --rm -v "$PWD:/work" -v neoc-kit-cache:/cache ghcr.io/flying-dice/neoc-module-kit:0.3.2 "$@"; }
kit doctor --strict             # the pins and the DRY rules, as CI checks them; builds nothing
kit spec                        # bench against tinytoml, then every feature against the built library
kit spec --coverage --no-bench  # feature coverage, through the features alone
kit coverage-units              # unit coverage, through the unit tests alone
kit lint                        # rustfmt's default style and clippy -D warnings
kit units -- --save-baseline=before                      # instructions per call; then -- --baseline=before
kit profile decode_large --side neoc --save-baseline before   # per-function cost in neoc; then --baseline before
```

The bench times `decode_string` and `encode` over the build-queue documents in `bench/workloads.lua`, in small and large
sizes, against [tinytoml](https://github.com/FourierTransformer/tinytoml) 1.0.1, a pure-Lua TOML 1.1 parser and encoder,
under OpenResty's LuaJIT at the revision pinned in `bench/kit.toml`; each side's results must agree. The readers and
writers have no counterpart there, so `decode` and `encode_to` are specified by the features but not benched against it.
Numbers are measured by CI and by those commands, not recorded here.

`NEOC_REGENERATE=1 cargo test --no-default-features --lib` rewrites the declarations after an API change, and `cargo fmt`
formats in the style `lint` checks. CI runs the same checks on Linux amd64 and arm64, and the spec on macOS for a NeoC
release. CI's two coverage gates hold 100% of `src/` lines. The unit gate does; the feature gate does not yet: the
declaration code only the schema runs (the `Shape` implementations) and the defensive error paths no TOML text can reach
(the serializer's refusal of a table, the serde bridge's own nesting limit) are reached by the unit tests alone, and
`kit spec --coverage --no-bench` lists them.

Two agent skills come with the repository (`git clone --recurse-submodules`, or `git submodule update --init` in a
clone), linked for Claude Code from `.claude/skills/`: [neoc-module-dev](.agents/skills/neoc-module-dev/SKILL.md), how to
change a module (the story first, baselines before, numbers after), and
[fd-build](.agents/skills/fd-build/SKILL.md), how to build, starting with the Gherkin in `features/` written from the user stories.

## NeoC version

This module builds against NeoC v0.3.2, pinned in four places that the kit refuses to see differ: `neoc-module` and
`neoc-module-spec` in `Cargo.toml` (`tag = "v0.3.2"`, locked in `Cargo.lock`), `ci.yml` (`native-module-ci.yml@v0.3.2`
with `neoc: 0.3.2`), `release.yml` (`native-module-release.yml@v0.3.2` with `neoc: 0.3.2`) and the kit image (`:0.3.2`,
above). To move to a newer NeoC, change all of them together and run `cargo update -p neoc-module -p neoc-module-spec`,
then regenerate the declarations and run every check.

## Licence

MIT or Apache-2.0, at your option, as NeoC: [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE).

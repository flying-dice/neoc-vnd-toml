# TOML for Luau

The [standalone native module](native/README.md) loads with `require("toml")`. Its [executable build-queue story](native/features/jobs.feature) defines functional and latency acceptance criteria against OpenResty over `POST /rpc`.

## Linked NeoC crate

Implements `require("vnd:toml")` in the [NeoC Luau runtime](https://github.com/flying-dice/neoc).
This crate is frozen until NeoC's native plugin cutover replaces it with the standalone module, and is
then removed. See [the plan and the known differences](native/README.md#relation-to-the-linked-vndtoml-crate).
The crate shares NeoC's Cargo workspace, toolchain and lockfile. NeoC tracks this repository at
`crates/neoc-vm-vnd/toml`.

### Develop and test the linked crate

Clone [NeoC](https://github.com/flying-dice/neoc) with `--recurse-submodules`, or run
`git submodule update --init --recursive` in an existing clone. Work on this crate from
`crates/neoc-vm-vnd/toml`. Run its tests from the NeoC root.

```sh
cargo test --locked -p neoc-vm-vnd-toml
```

Push module changes to this repository first, then update the module commit in NeoC.
See the [vendor plugin migration requirements](https://github.com/flying-dice/neoc/blob/main/crates/neoc/requirements/designs/007-vendored-native-plugins.md).

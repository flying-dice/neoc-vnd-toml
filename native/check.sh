#!/bin/sh
set -eu
cd "$(dirname "$0")"
case "$(uname -s)" in
    Linux) ext=so ;;
    Darwin) ext=dylib ;;
    *) echo "requires Linux or macOS" >&2; exit 1 ;;
esac
install_dir=$(mktemp -d)
trap 'rm -rf "$install_dir"' EXIT
cargo build --release --locked --target-dir target
cargo build --manifest-path host/Cargo.toml --release --locked --target-dir host/target
cargo test --manifest-path host/Cargo.toml --release --locked --target-dir host/target
host=host/target/release/toml-test-host
"$host" --module-abi "target/release/libtoml.$ext"
export LUA_CPATH="$install_dir/?.$ext"
"$host" --allow-toml checks/missing.luau
cp "target/release/libtoml.$ext" "$install_dir/toml.$ext"
./checks/docstrings.sh
cargo test --manifest-path bdd/Cargo.toml --locked
"$host" checks/denied.luau
"$host" --allow-toml checks/smoke.luau
"$host" --allow-toml checks/perf.luau

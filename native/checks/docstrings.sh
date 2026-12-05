#!/bin/sh
# LUA_CPATH points to the installed module. Pass its declarations for a strict check.
set -eu
docs_dir=$(mktemp -d)
trap 'rm -rf "$docs_dir"' EXIT
cargo run --quiet --locked --no-default-features --example docstrings -- "$docs_dir"
for example in "$docs_dir"/*.luau; do
    echo "Testing $(basename "$example")"
    host/target/release/toml-test-host --allow-toml "$example"
done
if [ "$#" -eq 1 ]; then
    luau-lsp analyze --platform=standard --formatter=plain \
        "--definitions:@toml=$1" --definitions:@host=checks/host.d.luau "$docs_dir"/*.luau
fi

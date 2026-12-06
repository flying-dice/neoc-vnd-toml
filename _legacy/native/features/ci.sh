#!/usr/bin/env bash
# Reproduce the Linux x86-64 reference runtime used for the paired measurements.
set -euo pipefail
cd "$(dirname "$0")/.."
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
fetch() {
    local url=$1 output=$2 checksum=$3
    curl --retry 3 -fsSL "$url" -o "$output"
    echo "$checksum  $output" | sha256sum -c -
}
install_deb() {
    local name=$1 version=$2 checksum=$3
    local file="${name}_${version}~bookworm1_amd64.deb"
    fetch "https://openresty.org/package/debian/pool/openresty/o/$name/$file" "$stage/$file" "$checksum"
    dpkg-deb -x "$stage/$file" "$stage/openresty"
}
install_deb openresty 1.31.9.1-1 c4455c2ed79371992773e12691f9ee1c5312fdc218c061bd1f94ee5dc9da72ee
install_deb openresty-openssl3 3.5.9-1 716e5df5beb0e17b7ae95215971faf24c9466b78dc3c9dcbc0c6543859dcaa46
install_deb openresty-pcre2 10.49-1 0173dc831e4763b7946c8edbd2e6b1a8e3901bdf8c49658c9b448c53f9c23960
install_deb openresty-zlib 1.3.2-2 5c0f0f756218a1f5b926694f910f648707c13b7249a7b68a71a31aa77cbf17ea
export KARATE_JAR="$stage/karate.jar"
fetch https://github.com/karatelabs/karate/releases/download/v1.5.2/karate-1.5.2.jar "$KARATE_JAR" ccf4740c64a154c4c2457d6f0fd19a8f37902c29d32aac4e23012e0a878614be
git clone -q https://github.com/lblasc/lua-rtoml "$stage/reference"
git -C "$stage/reference" checkout --detach aedc4030912e1c86a1490428dc547f35a1a99be6
git -C "$stage/reference" apply "$PWD/features/openresty-pretty.patch"
cargo build --manifest-path "$stage/reference/Cargo.toml" --locked --release --features luajit --target-dir "$stage/build"
cargo build --release --locked --target-dir target
cargo build --manifest-path host/Cargo.toml --release --locked --target-dir host/target
base="$stage/openresty/usr/local/openresty"
export OPENRESTY_BIN="$base/nginx/sbin/nginx" OPENRESTY_TOML_LIB="$stage/build/release/libtoml.so"
export LD_LIBRARY_PATH="$base/openssl3/lib:$base/pcre2/lib:$base/zlib/lib:$base/luajit/lib"
export LUA_PATH="$base/lualib/?.lua;$base/lualib/?/init.lua;;" LUA_CPATH="$base/lualib/?.so;;"
python3 features/compare.py

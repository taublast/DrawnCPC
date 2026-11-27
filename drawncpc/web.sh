#!/usr/bin/env bash
# The browser build: dist/ holds the page, drawncpc.js / .wasm, the assets and drawnui_host.js.
# Needs emsdk's tools on PATH first (source emsdk_env.sh) and `rustup target add wasm32-unknown-emscripten`.
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-emscripten
built=target/wasm32-unknown-emscripten/release
mkdir -p dist
cp "$built/drawncpc.js" "$built/drawncpc.wasm" dist/
cp -r web/* assets dist/
# The page script of the drawnui version this build linked: it and the wasm speak one protocol.
manifest=$(cargo metadata --format-version 1 | grep -o '"manifest_path":"[^"]*drawnui[/\\]Cargo.toml"' | head -1 | cut -d'"' -f4)
cp "$(dirname "$manifest")/web/drawnui_host.js" dist/
# Version stamps: each code file's address changes with its content, so a browser never runs a
# cached script against a new wasm (the glue, the host script and the wasm speak one protocol).
stamp() { sha256sum "dist/$1" | cut -c1-12; }
grep -q '"drawncpc.wasm"' dist/drawncpc.js || { echo "the glue no longer names drawncpc.wasm" >&2; exit 1; }
sed -i "s|\"drawncpc.wasm\"|\"drawncpc.wasm?v=$(stamp drawncpc.wasm)\"|" dist/drawncpc.js
sed -i -e "s|src=\"drawncpc.js\"|src=\"drawncpc.js?v=$(stamp drawncpc.js)\"|"        -e "s|src=\"drawnui_host.js\"|src=\"drawnui_host.js?v=$(stamp drawnui_host.js)\"|" dist/index.html
echo "web build: $(pwd)/dist (serve it over http)"

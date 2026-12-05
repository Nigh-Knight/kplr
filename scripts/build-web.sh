#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Run inside `nix develop` for the pinned Rust + wasm-bindgen toolchain.
command -v wasm-bindgen >/dev/null || { echo 'Use: nix develop --command bash scripts/build-web.sh' >&2; exit 1; }
cargo build --locked --release -p kplr-wasm --target wasm32-unknown-unknown
mkdir -p web/pkg
wasm-bindgen --target web --out-dir web/pkg --out-name kplr_wasm target/wasm32-unknown-unknown/release/kplr_wasm.wasm
# Explicit asset allowlist: never publish repository/config/test output.
[[ ! -L dist ]] || { echo 'Refusing symlinked dist directory' >&2; exit 1; }
mkdir -p dist
find dist -mindepth 1 -maxdepth 1 -exec rm -rf -- {} +
for asset in index.html app.js safety.js styles.css manifest.webmanifest sw.js icon.svg _headers; do
  if [[ -f "web/$asset" ]]; then cp "web/$asset" dist/; fi
done
mkdir -p dist/pkg dist/icons
cp web/icons/ui.svg dist/icons/
cp web/pkg/kplr_wasm.js web/pkg/kplr_wasm_bg.wasm dist/pkg/
python3 scripts/check-bundle.py
printf '\nStatic assets ready in dist/. No deployment performed.\n'

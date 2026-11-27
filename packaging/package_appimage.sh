#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "==> 1. Building daylight-core release binaries..."
cargo build --release -p daylight-core

echo "==> 2. Building Firefox WebExtension..."
(cd extensions/firefox && npm install && npm run typecheck && npm run build)

echo "==> 3. Building React + Vite frontend..."
npm install
npm run build

echo "==> 4. Building Tauri AppImage bundle..."
npm run tauri build -- --bundles appimage

echo "==> Done! AppImage output is in target/release/bundle/appimage/"

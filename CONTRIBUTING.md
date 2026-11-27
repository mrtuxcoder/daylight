# Contributing to Daylight

Thank you for your interest in contributing to Daylight!

## Prerequisites

See [docs/SETUP.md](docs/SETUP.md) for system dependencies (Rust 1.80+, Node.js 20+, and Tauri Linux `-devel` packages).

## Development Checks

Before opening a pull request, please run the relevant checks locally:

```bash
# Rust core tests & formatting
cargo fmt --all -- --check
cargo test -p daylight-core
cargo build --release -p daylight-core
cargo clippy --workspace --all-targets -- -D warnings

# Frontend (React + TypeScript + Vite)
npm ci
npm run build

# Firefox WebExtension
cd extensions/firefox
npm ci
npm run typecheck
npm run build
```

## Guidelines

- Keep changes focused and well-scoped.
- Add or update integration tests in `crates/daylight-core/tests/` when modifying tracking, persistence, idle handling, or analytics behavior.
- Preserve Daylight's local-first privacy guarantees (no network calls, no telemetry, no incognito/background tab tracking).

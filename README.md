# Daylight v0.1

**Daylight** is a privacy-first, local-only Linux desktop screen time and digital activity tracker designed for **KDE Plasma (Wayland)** and **GNOME (Wayland)** across Linux distributions.

## Core Principles

- **100% Local-First:** All tracking data is stored in `~/.local/share/daylight/daylight.db` (SQLite WAL).
- **Zero Surveillance:** No accounts, no cloud sync, no telemetry, no keystroke/password logging, no screenshots, no page-content scraping.
- **Accurate Tracking:**
  - KWin 6.8.3 compositor script bridge (`org.daylight.Tracker`) for reliable active window detection (`desktopFileName`, `resourceClass`, `caption`, `pid`).
  - Wayland `ext_idle_notifier_v1` idle detection (configurable threshold, default 60s).
  - Independent screen lock (`org.freedesktop.ScreenSaver`) and suspend/resume (`org.freedesktop.login1`) handling.
  - Monotonic duration measurement (`std::time::Instant`) immune to sleep/NTP wall-clock jumps.
  - Nested Firefox website accounting (website durations are subdivisions of browser app time, never double-counted).

## Project Structure

- `crates/daylight-core/` — Rust tracking engine, KWin Wayland provider, Wayland/logind idle supervisor, SQLite migrations & repository, analytics engine, `daylightd` daemon, `daylight-ctl`, `daylight-diag`, and `daylight-native-host`.
- `src-tauri/` — Tauri 2 desktop backend, IPC commands, and system tray integration.
- `src/` — React + TypeScript + Tailwind CSS + Recharts desktop UI.
- `extensions/firefox/` — TypeScript Firefox WebExtension (`tabs`, `idle`, `nativeMessaging`).
- `packaging/` — Desktop entry, AppStream metadata, systemd user unit template, and AppImage build script.

## Quickstart

See [docs/SETUP.md](docs/SETUP.md) for full build, Fedora dependency, systemd user service, Firefox extension, and AppImage packaging instructions.

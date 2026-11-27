# Daylight

**Privacy-first, local-only Linux screen time and digital activity tracker for KDE Plasma Wayland and GNOME Wayland.**

[![Latest Release](https://img.shields.io/github/v/release/mrtuxcoder/daylight?style=flat-square)](https://github.com/mrtuxcoder/daylight/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg?style=flat-square)](LICENSE)
[![Platform: Linux Wayland](https://img.shields.io/badge/Platform-Linux%20%C2%B7%20Wayland-informational?style=flat-square)](#download)
[![Rust: 1.80+](https://img.shields.io/badge/Rust-1.80%2B-orange?style=flat-square)](#build-from-source)

<!-- Screenshots will be added in docs/screenshots/ -->

---

## Download

Grab the latest AppImage from the [GitHub Releases](https://github.com/mrtuxcoder/daylight/releases/latest) page and run:

```bash
chmod +x Daylight_*_amd64.AppImage && ./Daylight_*_amd64.AppImage
```

`daylightd` and `daylight-native-host` are bundled inside the AppImage, so tracking starts automatically when you launch Daylight. To keep tracking in the background after closing the window, enable **Start on Login** in **Settings** (which installs a `systemd --user` service into `~/.local/bin`).

If you prefer standalone CLI binaries (`daylightd`, `daylight-ctl`, `daylight-diag`, `daylight-native-host`) without the AppImage, download the `.tar.gz` release archive and see [docs/SETUP.md](docs/SETUP.md).

---

## Features

- **Today Dashboard:** Total active screen time, idle time, app switches, yesterday comparison, hourly activity chart, category breakdown, top apps, and most-used websites.
- **Accurate Wayland Tracking:**
  - **KDE Plasma 6+ Wayland:** Dynamically loads a lightweight KWin script over `org.kde.kwin.Scripting` and streams active window focus & title changes to `org.daylight.Tracker`.
  - **GNOME Wayland (45+):** Auto-detects GNOME and bridges focus/title events via an embedded GNOME Shell extension (`daylight@daylight.local`) over the same D-Bus contract.
- **Applications & Websites:** Sortable tables with drill-down history, inline category assignment, custom categories, display-name renaming, and per-app / per-domain exclusions.
- **Timeline & Reports:** Chronological activity stream (apps, websites, idle intervals) and multi-range reports (Today, Yesterday, 7d, 30d, This Week, This Month, Custom) with local-timezone midnight slicing.
- **Nested Firefox Browser Tracking:** Minimal-permission TypeScript WebExtension (`tabs`, `idle`, `nativeMessaging`) communicating via `daylight-native-host` over a `0600` Unix domain socket (`$XDG_RUNTIME_DIR/daylight/browser.sock`). Tracks only foreground, focused, non-incognito tabs and nests website durations inside browser app usage (never double-counted).

---

## Privacy Guarantees

- **100% Local-First:** All activity data is stored locally in `~/.local/share/daylight/daylight.db` (SQLite WAL).
- **Zero Surveillance:** No accounts, no cloud sync, no telemetry, no ads, no keystroke/password logging, no screenshots, and no page-content scraping.
- **True Idle, Lock & Sleep Exclusion:** Uses Wayland's `ext_idle_notifier_v1` protocol (configurable threshold, default 60s), monitors `org.freedesktop.ScreenSaver` (`ActiveChanged`) and `org.freedesktop.login1.Manager` (`PrepareForSleep`), and measures active slices using monotonic time (`std::time::Instant`) so sleep or clock jumps never inflate screen time.
- **Full Data Control & Clean Uninstaller:** Domain-only URL mode, incognito exclusion, atomic SQLite `VACUUM INTO` backups, JSON export, full data wipe, and one-click removal via **Settings → Uninstall Daylight** (or `daylight-ctl uninstall`).

> *Developed with heavy AI pairing; every subsystem is covered by an integration test suite (`crates/daylight-core/tests/` — session lifecycle, DB persistence, browser tracking, GNOME provider, daemon/service, and settings/categories).*

---

## Build from Source

See [docs/SETUP.md](docs/SETUP.md) for Linux dependencies, `systemd --user` service setup, Firefox WebExtension installation, and AppImage build instructions.

### Project Structure

- `crates/daylight-core/` — Rust tracking engine, KWin & GNOME Wayland providers, Wayland/logind idle supervisor, SQLite migrations & repository, analytics engine, `daylightd` daemon, `daylight-ctl`, `daylight-diag`, and `daylight-native-host`.
- `src-tauri/` — Tauri 2 desktop backend, IPC commands, auto-daemon startup, and system tray.
- `src/` — React + TypeScript + Tailwind CSS + Recharts desktop UI.
- `extensions/firefox/` — TypeScript Firefox WebExtension.
- `packaging/` — Desktop entry, AppStream metadata, SVG icon, systemd user unit template, and AppImage build script.
- `.github/workflows/` — CI (`ci.yml`) and automated AppImage/tarball release pipeline (`release.yml`).

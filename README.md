# Daylight

**Daylight** is a privacy-first, local-only Linux desktop screen time and digital activity tracker built for **KDE Plasma (Wayland)** and **GNOME (Wayland)**.

> *Note: This project was **vibe coded** from the ground up with AI pair-programming—designed, iterated, and tested live on Fedora KDE Plasma Wayland.*

---

## Why Daylight?

Most screen-time tools either rely on legacy X11 polling (which breaks on Wayland) or send your activity to third-party cloud servers. Daylight is built from scratch for modern Wayland desktops with a strict local-first architecture:

- **100% Local-First:** All activity data is stored locally in `~/.local/share/daylight/daylight.db` (SQLite WAL).
- **Zero Surveillance:** No accounts, no cloud sync, no telemetry, no ads, no keystroke/password logging, no screenshots, and no page-content scraping.
- **Accurate Wayland Tracking:**
  - **KDE Plasma 6 Wayland:** Dynamically loads a lightweight KWin script over `org.kde.kwin.Scripting` and streams active window focus & title changes to `org.daylight.Tracker`.
  - **GNOME Wayland (45+):** Auto-detects GNOME and bridges focus/title events via an embedded GNOME Shell extension (`daylight@daylight.local`) over the same DBus contract.
- **True Idle, Lock & Sleep Exclusion:**
  - Uses Wayland's `ext_idle_notifier_v1` protocol (configurable threshold, default 60s).
  - Monitors `org.freedesktop.ScreenSaver` (`ActiveChanged`) and `org.freedesktop.login1.Manager` (`PrepareForSleep`).
  - Measures active slices using monotonic time (`std::time::Instant`) so system sleep or NTP clock jumps never inflate screen time.
- **Nested Firefox Browser Tracking:**
  - Minimal-permission TypeScript WebExtension (`tabs`, `idle`, `nativeMessaging`) communicating via `daylight-native-host` over a `0600` Unix domain socket (`$XDG_RUNTIME_DIR/daylight/browser.sock`).
  - Tracks only foreground, focused, non-incognito tabs. Website durations are stored separately and **nested** inside browser app usage (never double-counted).
- **Headless Background Daemon & Clean Uninstaller:**
  - `daylightd` runs independently of the dashboard via `systemd --user`, recovers interrupted sessions on crash/reboot, and can be cleanly removed in one click from **Settings → Uninstall Daylight** (or `daylight-ctl uninstall`).

---

## Features

- **Today Dashboard:** Total active screen time, idle time, app switches, yesterday comparison, hourly activity chart, category breakdown, top apps, and most-used websites.
- **Applications & Websites:** Sortable tables with drill-down history, inline category assignment, custom categories, display-name renaming, and per-app / per-domain exclusions.
- **Timeline & Reports:** Chronological activity stream (apps, websites, idle intervals) and multi-range reports (Today, Yesterday, 7d, 30d, This Week, This Month, Custom) with local-timezone midnight slicing.
- **Privacy & Data Control:** Domain-only URL mode, incognito exclusion, atomic SQLite `VACUUM INTO` backups, JSON export, and full data wipe.

---

## Project Structure

- `crates/daylight-core/` — Rust tracking engine, KWin & GNOME Wayland providers, Wayland/logind idle supervisor, SQLite migrations & repository, analytics engine, `daylightd` daemon, `daylight-ctl`, `daylight-diag`, and `daylight-native-host`.
- `src-tauri/` — Tauri 2 desktop backend, IPC commands, auto-daemon startup, and system tray.
- `src/` — React + TypeScript + Tailwind CSS + Recharts desktop UI.
- `extensions/firefox/` — TypeScript Firefox WebExtension.
- `packaging/` — Desktop entry, AppStream metadata, SVG icon, systemd user unit template, and AppImage build script.
- `.github/workflows/release.yml` — Automated GitHub Actions release pipeline building `.AppImage`, Linux binary tarball, and source zip on every `v*` tag.

---

## Setup & Building

See [docs/SETUP.md](docs/SETUP.md) for Fedora/Linux dependencies, `systemd --user` service setup, Firefox WebExtension installation, and AppImage build instructions.

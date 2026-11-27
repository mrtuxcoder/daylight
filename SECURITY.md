# Security Policy

## Supported Versions

| Version | Supported |
|---|---|
| `0.1.x` | :white_check_mark: |

## Security & Privacy Model

Daylight is designed as a **100% local-first** application:

- All tracking data is stored locally in `~/.local/share/daylight/daylight.db` (SQLite WAL).
- No network servers, cloud sync, or telemetry endpoints are used.
- `daylight-native-host` communicates with `daylightd` over a `0600` user-only Unix domain socket (`$XDG_RUNTIME_DIR/daylight/browser.sock`).

## Reporting a Vulnerability

If you discover a security or privacy issue (for example, socket permission flaws, unintended data collection, or privilege/IPC issues), please **do not** open a public issue.

Instead, report it privately via [GitHub Security Advisories](https://github.com/mrtuxcoder/daylight/security/advisories/new). Please include:

- Steps to reproduce or a proof of concept
- The affected component (`daylightd`, `daylight-desktop`, `daylight-native-host`, or `extensions/firefox`)
- Your Linux distribution, desktop environment (KDE Plasma / GNOME), and Daylight version

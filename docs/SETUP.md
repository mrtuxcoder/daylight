# Daylight Setup, Packaging & Verification Guide

## 1. Environment Requirements (Fedora KDE Plasma Wayland)

- **OS:** Fedora Linux (tested on Fedora 45)
- **Desktop:** KDE Plasma 6.8.3 (`kwin_wayland`)
- **Runtime:** `webkit2gtk4.1`, `gtk3`, `systemd --user`
- **Build-Time System Packages (for Tauri 2 Desktop & AppImage):**
  ```bash
  sudo dnf install -y \
    dbus-devel \
    webkit2gtk4.1-devel \
    gtk3-devel \
    libayatana-appindicator-gtk3-devel \
    pkgconf-pkg-config
  ```
- **Toolchains:** Rust (`cargo` / `rustc` 1.80+) and Node.js (v20+ / `npm`).

---

## 2. Building & Testing Core Binaries

```bash
export PATH="$HOME/.cargo/bin:$PATH"

# Run the complete unit and integration test suite
cargo test -p daylight-core

# Build release binaries: daylightd, daylight-ctl, daylight-native-host, daylight-diag
cargo build --release -p daylight-core
```

---

## 3. Background Tracking Service (`daylightd`)

`daylightd` runs headlessly without requiring the dashboard window to be open.

```bash
# Start manually in the foreground or background
./target/release/daylightd

# Control or inspect the running daemon
./target/release/daylight-ctl status
./target/release/daylight-ctl pause
./target/release/daylight-ctl resume
./target/release/daylight-ctl stop
```

### Enable Automatic Startup on Login (`systemd --user`)

No root permissions are required:

```bash
./target/release/daylight-ctl install-service --start
```

To remove the user service:

```bash
./target/release/daylight-ctl uninstall-service
```

---

## 4. Firefox Browser Integration

AppImage packaging does **not** automatically install browser extensions or native messaging manifests into your Firefox profile. Set them up once with:

1. **Build the Firefox WebExtension:**
   ```bash
   cd extensions/firefox
   npm install
   npm run typecheck
   npm run build
   cd ../..
   ```

2. **Install the Firefox Native Messaging Host Manifest:**
   ```bash
   ./target/release/daylight-ctl install-browser-host
   ```
   This writes `~/.mozilla/native-messaging-hosts/org.daylight.browser.json` pointing to `daylight-native-host`.

3. **Load the Extension in Firefox:**
   - Open `about:debugging#/runtime/this-firefox`
   - Click **Load Temporary Add-on...**
   - Select `extensions/firefox/manifest.json`

Private/Incognito windows and background tabs are excluded automatically.

---

## 5. Building the AppImage

Once the Fedora `-devel` packages from Section 1 are installed:

```bash
chmod +x packaging/package_appimage.sh
./packaging/package_appimage.sh
```

Or run Tauri directly:

```bash
npm install
npm run tauri build -- --bundles appimage
```

The generated `.AppImage` will be written under `target/release/bundle/appimage/`.

---

## 6. Known Limitations (v0.1)

- **KDE Plasma Wayland Only:** Active-window tracking implements KWin 6.8.3 Wayland scripting in v0.1; GNOME Wayland, Hyprland, Sway, and X11 providers are designed for future milestones via `TrackingProvider`.
- **Unsigned Firefox Add-on:** During development, the Firefox WebExtension is loaded via `about:debugging`.
- **Unprivileged Wayland Confinement:** `daylightd` must run inside the user's graphical session with access to the session D-Bus and Wayland display.

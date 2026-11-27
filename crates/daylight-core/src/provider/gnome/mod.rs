use async_trait::async_trait;
use chrono::Utc;
use std::path::{Path, PathBuf};
use std::process::Command;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};
use zbus::interface;

use crate::error::{DaylightError, Result};
use crate::model::{ProviderType, WindowEvent};
use crate::provider::TrackingProvider;

pub const GNOME_EXTENSION_UUID: &str = "daylight@daylight.local";
const METADATA_JSON: &str = include_str!("extension/metadata.json");
const EXTENSION_JS: &str = include_str!("extension/extension.js");
const DBUS_SERVICE_NAME: &str = "org.daylight.Tracker";
const DBUS_OBJECT_PATH: &str = "/org/daylight/Tracker";

struct GnomeTrackerDbus {
    tx: mpsc::Sender<WindowEvent>,
}

#[interface(name = "org.daylight.Tracker")]
impl GnomeTrackerDbus {
    #[zbus(name = "WindowChanged")]
    async fn window_changed(
        &self,
        desktop_file: String,
        resource_class: String,
        caption: String,
        pid: i32,
    ) -> String {
        debug!(
            "Received GNOME window_changed: app='{}', class='{}', title='{}', pid={}",
            desktop_file, resource_class, caption, pid
        );

        let event = WindowEvent {
            app_id: if !desktop_file.is_empty() {
                desktop_file
            } else if !resource_class.is_empty() {
                resource_class.clone()
            } else {
                "unknown".to_string()
            },
            window_title: caption,
            resource_class,
            pid: if pid > 0 { Some(pid as u32) } else { None },
            timestamp: Utc::now(),
            provider: ProviderType::GnomeWayland,
        };

        if let Err(e) = self.tx.send(event).await {
            warn!("Failed to forward GNOME window event to channel: {}", e);
        }

        "ok".to_string()
    }
}

pub fn default_gnome_extension_dir() -> PathBuf {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    data_home
        .join("gnome-shell/extensions")
        .join(GNOME_EXTENSION_UUID)
}

/// Installs or updates the GNOME Shell extension files in `ext_dir`.
/// Returns `Ok(true)` if files were written/updated, `Ok(false)` if already up to date.
pub fn install_extension_to_dir(ext_dir: &Path) -> Result<bool> {
    std::fs::create_dir_all(ext_dir)?;
    let meta_path = ext_dir.join("metadata.json");
    let js_path = ext_dir.join("extension.js");

    let meta_same = std::fs::read_to_string(&meta_path)
        .map(|s| s == METADATA_JSON)
        .unwrap_or(false);
    let js_same = std::fs::read_to_string(&js_path)
        .map(|s| s == EXTENSION_JS)
        .unwrap_or(false);

    if meta_same && js_same {
        return Ok(false);
    }

    std::fs::write(&meta_path, METADATA_JSON)?;
    std::fs::write(&js_path, EXTENSION_JS)?;
    Ok(true)
}

pub struct GnomeWaylandProvider {
    ext_dir: PathBuf,
    dbus_connection: Option<zbus::Connection>,
    is_running: bool,
}

impl Default for GnomeWaylandProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl GnomeWaylandProvider {
    pub fn new() -> Self {
        Self {
            ext_dir: default_gnome_extension_dir(),
            dbus_connection: None,
            is_running: false,
        }
    }

    pub fn with_extension_dir(ext_dir: PathBuf) -> Self {
        Self {
            ext_dir,
            dbus_connection: None,
            is_running: false,
        }
    }

    fn try_enable_extension(&self) {
        match Command::new("gnome-extensions")
            .args(["enable", GNOME_EXTENSION_UUID])
            .output()
        {
            Ok(out) if out.status.success() => {
                info!("Enabled GNOME Shell extension '{}'", GNOME_EXTENSION_UUID);
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr);
                warn!(
                    "Could not enable GNOME Shell extension yet ({}). If this is your first install on Wayland, please log out and back in once.",
                    err.trim()
                );
            }
            Err(e) => {
                warn!(
                    "gnome-extensions CLI not found ({}); ensure '{}' is enabled manually",
                    e, GNOME_EXTENSION_UUID
                );
            }
        }
    }
}

#[async_trait]
impl TrackingProvider for GnomeWaylandProvider {
    fn provider_type(&self) -> ProviderType {
        ProviderType::GnomeWayland
    }

    fn name(&self) -> &'static str {
        "GNOME Shell Wayland Provider"
    }

    async fn start(&mut self) -> Result<mpsc::Receiver<WindowEvent>> {
        if self.is_running {
            return Err(DaylightError::Provider(
                "GNOME provider is already running".to_string(),
            ));
        }

        info!("Starting GNOME Wayland tracking provider...");
        match install_extension_to_dir(&self.ext_dir) {
            Ok(true) => info!("Installed GNOME Shell extension to {:?}", self.ext_dir),
            Ok(false) => debug!("GNOME Shell extension already up to date"),
            Err(e) => warn!("Failed to write GNOME Shell extension files: {}", e),
        }

        self.try_enable_extension();

        let (tx, rx) = mpsc::channel(128);
        let dbus_service = GnomeTrackerDbus { tx };

        let connection = zbus::connection::Builder::session()?
            .name(DBUS_SERVICE_NAME)?
            .serve_at(DBUS_OBJECT_PATH, dbus_service)?
            .build()
            .await?;

        info!(
            "Registered DBus service '{}' for GNOME Shell bridge",
            DBUS_SERVICE_NAME
        );

        self.dbus_connection = Some(connection);
        self.is_running = true;

        Ok(rx)
    }

    async fn stop(&mut self) -> Result<()> {
        if !self.is_running {
            return Ok(());
        }
        info!("Stopping GNOME Wayland tracking provider...");
        self.dbus_connection = None;
        self.is_running = false;
        Ok(())
    }
}

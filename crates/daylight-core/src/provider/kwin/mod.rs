use async_trait::async_trait;
use chrono::Utc;
use std::path::PathBuf;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};
use zbus::interface;

use crate::error::{DaylightError, Result};
use crate::model::{ProviderType, WindowEvent};
use crate::provider::TrackingProvider;

const KWIN_SCRIPT_CONTENT: &str = include_str!("script.js");
const DBUS_SERVICE_NAME: &str = "org.daylight.Tracker";
const DBUS_OBJECT_PATH: &str = "/org/daylight/Tracker";

#[zbus::proxy(
    default_service = "org.kde.KWin",
    default_path = "/Scripting",
    interface = "org.kde.kwin.Scripting"
)]
trait KWinScripting {
    #[zbus(name = "loadScript")]
    async fn load_script(&self, path: &str) -> zbus::Result<i32>;

    #[zbus(name = "isScriptLoaded")]
    async fn is_script_loaded(&self, name: &str) -> zbus::Result<bool>;

    #[zbus(name = "unloadScript")]
    async fn unload_script(&self, path: &str) -> zbus::Result<bool>;
}

#[zbus::proxy(default_service = "org.kde.KWin", interface = "org.kde.kwin.Script")]
trait KWinScript {
    #[zbus(name = "run")]
    async fn run(&self) -> zbus::Result<()>;

    #[zbus(name = "stop")]
    async fn stop(&self) -> zbus::Result<()>;
}

struct DaylightTrackerDbus {
    tx: mpsc::Sender<WindowEvent>,
}

#[interface(name = "org.daylight.Tracker")]
impl DaylightTrackerDbus {
    #[zbus(name = "WindowChanged")]
    async fn window_changed(
        &self,
        desktop_file: String,
        resource_class: String,
        caption: String,
        pid: i32,
    ) -> String {
        debug!(
            "Received KWin window_changed: app='{}', class='{}', title='{}', pid={}",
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
            provider: ProviderType::KWinWayland,
        };

        if let Err(e) = self.tx.send(event).await {
            warn!("Failed to forward window event to channel: {}", e);
        }

        "ok".to_string()
    }
}

pub struct KWinWaylandProvider {
    script_path: PathBuf,
    script_id: Option<i32>,
    dbus_connection: Option<zbus::Connection>,
    is_running: bool,
}

impl KWinWaylandProvider {
    pub fn new() -> Self {
        let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let daylight_dir = runtime_dir.join("daylight");
        let script_path = daylight_dir.join("kwin_active_window.js");

        Self {
            script_path,
            script_id: None,
            dbus_connection: None,
            is_running: false,
        }
    }

    fn write_script_file(&self) -> Result<()> {
        if let Some(parent) = self.script_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&self.script_path, KWIN_SCRIPT_CONTENT)?;
        debug!("Wrote KWin script to {:?}", self.script_path);
        Ok(())
    }
}

impl Default for KWinWaylandProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl TrackingProvider for KWinWaylandProvider {
    fn provider_type(&self) -> ProviderType {
        ProviderType::KWinWayland
    }

    fn name(&self) -> &'static str {
        "KDE Plasma 6 KWin Wayland Provider"
    }

    async fn start(&mut self) -> Result<mpsc::Receiver<WindowEvent>> {
        if self.is_running {
            return Err(DaylightError::Provider(
                "KWin provider is already running".to_string(),
            ));
        }

        info!("Starting KWin Wayland tracking provider...");
        self.write_script_file()?;

        let script_path_str = self
            .script_path
            .to_str()
            .ok_or_else(|| DaylightError::Provider("Invalid script path".to_string()))?;

        let (tx, rx) = mpsc::channel(128);
        let dbus_service = DaylightTrackerDbus { tx };

        // 1. Establish session bus connection and register org.daylight.Tracker
        let connection = zbus::connection::Builder::session()?
            .name(DBUS_SERVICE_NAME)?
            .serve_at(DBUS_OBJECT_PATH, dbus_service)?
            .build()
            .await?;

        info!(
            "Registered DBus service '{}' on session bus",
            DBUS_SERVICE_NAME
        );

        // 2. Connect to KWin Scripting interface
        let kwin_scripting = KWinScriptingProxy::new(&connection).await?;

        // Unload old script if currently present
        let _ = kwin_scripting.unload_script(script_path_str).await;

        // Load our script into KWin
        let script_id = kwin_scripting.load_script(script_path_str).await?;
        info!("Loaded KWin script into compositor with ID: {}", script_id);
        self.script_id = Some(script_id);

        // 3. Trigger script execution via its dynamic DBus object
        let script_object_path = format!("/Scripting/Script{}", script_id);
        let script_proxy = KWinScriptProxy::builder(&connection)
            .path(script_object_path)?
            .build()
            .await?;

        script_proxy.run().await?;
        info!("KWin tracking script started successfully.");

        self.dbus_connection = Some(connection);
        self.is_running = true;

        Ok(rx)
    }

    async fn stop(&mut self) -> Result<()> {
        if !self.is_running {
            return Ok(());
        }

        info!("Stopping KWin Wayland tracking provider...");

        let script_path_str = self.script_path.to_str().unwrap_or_default();

        if let Some(conn) = &self.dbus_connection {
            if let Ok(kwin_scripting) = KWinScriptingProxy::new(conn).await {
                match kwin_scripting.unload_script(script_path_str).await {
                    Ok(unloaded) => {
                        debug!("KWin unload_script returned: {}", unloaded);
                    }
                    Err(e) => {
                        warn!("Failed to unload KWin script: {}", e);
                    }
                }
            }
        }

        if self.script_path.exists() {
            let _ = std::fs::remove_file(&self.script_path);
        }

        self.dbus_connection = None;
        self.script_id = None;
        self.is_running = false;
        info!("KWin Wayland tracking provider stopped cleanly.");

        Ok(())
    }
}

impl Drop for KWinWaylandProvider {
    fn drop(&mut self) {
        if self.is_running {
            warn!("KWinWaylandProvider dropped while running; cleaning up script file");
            let _ = std::fs::remove_file(&self.script_path);
        }
    }
}

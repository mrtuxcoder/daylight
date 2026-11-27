pub mod service;

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tokio::signal;
use tokio::sync::{mpsc, watch};
use tracing::{info, warn};
use zbus::interface;

use crate::browser::socket::{default_browser_socket_path, spawn_browser_socket_server};
use crate::db::repository::StorageRepository;
use crate::db::Database;
use crate::engine::{EngineCommand, EngineConfig, EngineStatusSnapshot, TrackingEngine};
use crate::error::{DaylightError, Result};
use crate::provider::kwin::KWinWaylandProvider;

pub const DAEMON_DBUS_SERVICE: &str = "org.daylight.Daemon";
pub const DAEMON_DBUS_PATH: &str = "/org/daylight/Daemon";

/// Exclusive advisory file lock (`flock`) ensuring only one `daylightd` instance runs per user.
pub struct InstanceLock {
    file: File,
    path: PathBuf,
}

impl InstanceLock {
    pub fn default_lock_path() -> PathBuf {
        let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        runtime_dir.join("daylight").join("daylightd.lock")
    }

    pub fn acquire_default() -> Result<Self> {
        Self::acquire(&Self::default_lock_path())
    }

    pub fn acquire(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)?;

        let ret = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if ret != 0 {
            return Err(DaylightError::Provider(format!(
                "Another daylightd instance is already running (lock held on {:?})",
                path
            )));
        }

        let _ = file.set_len(0);
        let _ = writeln!(file, "{}", std::process::id());
        let _ = file.flush();

        Ok(Self {
            file,
            path: path.to_path_buf(),
        })
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

#[zbus::proxy(
    default_service = "org.daylight.Daemon",
    default_path = "/org/daylight/Daemon",
    interface = "org.daylight.Daemon"
)]
pub trait DaemonControl {
    #[zbus(name = "GetStatus")]
    async fn get_status(&self) -> zbus::Result<String>;

    #[zbus(name = "Pause")]
    async fn pause(&self) -> zbus::Result<bool>;

    #[zbus(name = "Resume")]
    async fn resume(&self) -> zbus::Result<bool>;

    #[zbus(name = "Stop")]
    async fn stop(&self) -> zbus::Result<bool>;
}

struct DaemonControlDbus {
    status: Arc<RwLock<EngineStatusSnapshot>>,
    cmd_tx: mpsc::Sender<EngineCommand>,
    shutdown_tx: watch::Sender<bool>,
}

#[interface(name = "org.daylight.Daemon")]
impl DaemonControlDbus {
    #[zbus(name = "GetStatus")]
    async fn get_status(&self) -> String {
        let snap = self.status.read().unwrap().clone();
        serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string())
    }

    #[zbus(name = "Pause")]
    async fn pause(&self) -> bool {
        self.cmd_tx.send(EngineCommand::Pause).await.is_ok()
    }

    #[zbus(name = "Resume")]
    async fn resume(&self) -> bool {
        self.cmd_tx.send(EngineCommand::Resume).await.is_ok()
    }

    #[zbus(name = "Stop")]
    async fn stop(&self) -> bool {
        self.shutdown_tx.send(true).is_ok()
    }
}

/// Runs the headless background tracking daemon until terminated.
pub async fn run_daemon(db_path: Option<PathBuf>) -> Result<()> {
    let _lock = InstanceLock::acquire_default()?;
    info!("Acquired single-instance lock for daylightd");

    let db = match db_path {
        Some(ref p) => Database::open(p)?,
        None => Database::open_default()?,
    };
    let repo = StorageRepository::new(db);
    let settings = repo.get_settings()?;

    let (event_tx, mut event_rx) = mpsc::channel(128);
    let (cmd_tx, cmd_rx) = mpsc::channel(16);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let status_snapshot = Arc::new(RwLock::new(EngineStatusSnapshot::default()));

    // Drain engine events in background task (persistence happens inside engine)
    tokio::spawn(async move {
        while let Some(_ev) = event_rx.recv().await {}
    });

    // Expose DBus control interface
    let control_dbus = DaemonControlDbus {
        status: status_snapshot.clone(),
        cmd_tx: cmd_tx.clone(),
        shutdown_tx: shutdown_tx.clone(),
    };
    let _daemon_conn = zbus::connection::Builder::session()?
        .name(DAEMON_DBUS_SERVICE)?
        .serve_at(DAEMON_DBUS_PATH, control_dbus)?
        .build()
        .await?;
    info!("Registered daemon control DBus service '{}'", DAEMON_DBUS_SERVICE);

    if !settings.tracking_enabled {
        warn!("Tracking is disabled in user_settings; starting in paused state");
        let _ = cmd_tx.send(EngineCommand::Pause).await;
    }

    let browser_sock_path = default_browser_socket_path();
    let _browser_handle = spawn_browser_socket_server(
        &browser_sock_path,
        repo.clone(),
        status_snapshot.clone(),
        shutdown_rx.clone(),
    )
    .await?;

    let provider = KWinWaylandProvider::new();
    let config = EngineConfig {
        idle_threshold_seconds: settings.idle_threshold_seconds,
    };

    let mut engine_handle = tokio::spawn(async move {
        TrackingEngine::run_with_controls(
            provider,
            config,
            Some(repo),
            event_tx,
            cmd_rx,
            shutdown_rx,
            status_snapshot,
        )
        .await
    });

    #[cfg(unix)]
    let mut sigterm = signal::unix::signal(signal::unix::SignalKind::terminate())?;

    tokio::select! {
        _ = signal::ctrl_c() => {
            info!("daylightd received SIGINT");
            let _ = shutdown_tx.send(true);
        }
        _ = sigterm.recv() => {
            info!("daylightd received SIGTERM");
            let _ = shutdown_tx.send(true);
        }
        res = &mut engine_handle => {
            match res {
                Ok(Ok(_)) => info!("Engine exited normally"),
                Ok(Err(e)) => return Err(e),
                Err(e) => return Err(DaylightError::Provider(format!("Engine task panicked: {}", e))),
            }
            return Ok(());
        }
    }

    let _ = engine_handle.await;
    info!("daylightd exited cleanly");
    Ok(())
}

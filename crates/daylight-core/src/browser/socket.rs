use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::UnixListener;
use tokio::sync::watch;
use tracing::{debug, info, warn};

use crate::browser::{BrowserEvent, BrowserTracker};
use crate::db::repository::StorageRepository;
use crate::engine::EngineStatusSnapshot;
use crate::error::Result;
use crate::session::TimePoint;

pub fn default_browser_socket_path() -> PathBuf {
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    runtime_dir.join("daylight").join("browser.sock")
}

/// Spawns the user-restricted Unix domain socket server for browser native messaging hosts.
pub async fn spawn_browser_socket_server(
    socket_path: &Path,
    repo: StorageRepository,
    status_snapshot: Arc<RwLock<EngineStatusSnapshot>>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> Result<tokio::task::JoinHandle<()>> {
    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if socket_path.exists() {
        let _ = std::fs::remove_file(socket_path);
    }

    let listener = UnixListener::bind(socket_path)?;
    // Restrict socket to current user only (rw-------)
    std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))?;
    info!("Browser UDS listener bound at {:?}", socket_path);

    let sock_path_owned = socket_path.to_path_buf();

    let handle = tokio::spawn(async move {
        let settings = repo.get_settings().unwrap_or_default();
        let mut tracker = BrowserTracker::new("firefox", settings.privacy_preferences);

        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                accept_res = listener.accept() => {
                    match accept_res {
                        Ok((stream, _addr)) => {
                            {
                                let mut snap = status_snapshot.write().unwrap();
                                snap.browser_connected = true;
                            }
                            let mut reader = BufReader::new(stream);
                            let mut line = String::new();
                            loop {
                                line.clear();
                                tokio::select! {
                                    _ = shutdown_rx.changed() => {
                                        if *shutdown_rx.borrow() {
                                            break;
                                        }
                                    }
                                    read_res = reader.read_line(&mut line) => {
                                        match read_res {
                                            Ok(0) => break, // EOF
                                            Ok(_) => {
                                                let trimmed = line.trim();
                                                if trimmed.is_empty() {
                                                    continue;
                                                }
                                                match serde_json::from_str::<BrowserEvent>(trimmed) {
                                                    Ok(ev) => {
                                                        let current_settings = repo.get_settings().unwrap_or_default();
                                                        tracker.set_privacy(current_settings.privacy_preferences);
                                                        if !current_settings.browser_tracking_enabled
                                                            || !current_settings.tracking_enabled
                                                        {
                                                            if let Some(visit) = tracker.finalize(TimePoint::now()) {
                                                                let _ = repo.record_website_visit(&visit);
                                                            }
                                                            continue;
                                                        }

                                                        let update = tracker.process_event(&ev, TimePoint::now());
                                                        if let Some(visit) = update.finalized_visit {
                                                            debug!(
                                                                "Persisted website visit: {} ({}s)",
                                                                visit.domain, visit.duration_seconds
                                                            );
                                                            if let Err(e) = repo.record_website_visit(&visit) {
                                                                warn!("Failed to record website visit: {}", e);
                                                            }
                                                        }
                                                    }
                                                    Err(e) => {
                                                        warn!("Invalid browser event JSON: {}", e);
                                                    }
                                                }
                                            }
                                            Err(e) => {
                                                warn!("Browser socket read error: {}", e);
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some(visit) = tracker.finalize(TimePoint::now()) {
                                let _ = repo.record_website_visit(&visit);
                            }
                            {
                                let mut snap = status_snapshot.write().unwrap();
                                snap.browser_connected = false;
                            }
                        }
                        Err(e) => {
                            warn!("Browser socket accept error: {}", e);
                        }
                    }
                }
            }
        }

        if let Some(visit) = tracker.finalize(TimePoint::now()) {
            let _ = repo.record_website_visit(&visit);
        }
        let _ = std::fs::remove_file(&sock_path_owned);
        debug!("Browser UDS listener exited cleanly");
    });

    Ok(handle)
}

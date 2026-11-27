use futures_util::StreamExt;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};
use zbus::Connection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemLifecycleEvent {
    ScreenLocked,
    ScreenUnlocked,
    Suspending,
    Resumed,
}

#[zbus::proxy(
    default_service = "org.freedesktop.ScreenSaver",
    default_path = "/ScreenSaver",
    interface = "org.freedesktop.ScreenSaver"
)]
trait ScreenSaver {
    #[zbus(name = "GetActive")]
    async fn get_active(&self) -> zbus::Result<bool>;

    #[zbus(signal, name = "ActiveChanged")]
    fn active_changed(&self, active: bool) -> zbus::Result<()>;
}

#[zbus::proxy(
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1",
    interface = "org.freedesktop.login1.Manager"
)]
trait Login1Manager {
    #[zbus(signal, name = "PrepareForSleep")]
    fn prepare_for_sleep(&self, start: bool) -> zbus::Result<()>;
}

/// Spawns async tasks monitoring ScreenSaver lock/unlock and systemd-logind PrepareForSleep.
pub async fn spawn_system_lifecycle_listeners(
    tx: mpsc::Sender<SystemLifecycleEvent>,
) -> Vec<tokio::task::JoinHandle<()>> {
    let mut handles = Vec::new();

    // 1. Session ScreenSaver lock/unlock listener
    let tx_lock = tx.clone();
    handles.push(tokio::spawn(async move {
        match Connection::session().await {
            Ok(conn) => match ScreenSaverProxy::new(&conn).await {
                Ok(proxy) => {
                    if let Ok(is_locked) = proxy.get_active().await {
                        if is_locked {
                            let _ = tx_lock.send(SystemLifecycleEvent::ScreenLocked).await;
                        }
                    }

                    match proxy.receive_active_changed().await {
                        Ok(mut stream) => {
                            info!(
                                "Listening for org.freedesktop.ScreenSaver ActiveChanged signals"
                            );
                            while let Some(signal) = stream.next().await {
                                if let Ok(args) = signal.args() {
                                    let ev = if *args.active() {
                                        debug!("ScreenSaver ActiveChanged(true) -> ScreenLocked");
                                        SystemLifecycleEvent::ScreenLocked
                                    } else {
                                        debug!(
                                            "ScreenSaver ActiveChanged(false) -> ScreenUnlocked"
                                        );
                                        SystemLifecycleEvent::ScreenUnlocked
                                    };
                                    if tx_lock.send(ev).await.is_err() {
                                        break;
                                    }
                                }
                            }
                        }
                        Err(e) => warn!("Failed to subscribe to ScreenSaver.ActiveChanged: {}", e),
                    }
                }
                Err(e) => warn!("Failed to create ScreenSaverProxy: {}", e),
            },
            Err(e) => warn!("Failed to connect to session bus for ScreenSaver: {}", e),
        }
    }));

    // 2. System logind PrepareForSleep listener
    let tx_sleep = tx;
    handles.push(tokio::spawn(async move {
        match Connection::system().await {
            Ok(conn) => match Login1ManagerProxy::new(&conn).await {
                Ok(proxy) => match proxy.receive_prepare_for_sleep().await {
                    Ok(mut stream) => {
                        info!("Listening for systemd-logind PrepareForSleep signals");
                        while let Some(signal) = stream.next().await {
                            if let Ok(args) = signal.args() {
                                let ev = if *args.start() {
                                    debug!("PrepareForSleep(true) -> Suspending");
                                    SystemLifecycleEvent::Suspending
                                } else {
                                    debug!("PrepareForSleep(false) -> Resumed");
                                    SystemLifecycleEvent::Resumed
                                };
                                if tx_sleep.send(ev).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    Err(e) => warn!("Failed to subscribe to PrepareForSleep: {}", e),
                },
                Err(e) => warn!("Failed to create Login1ManagerProxy: {}", e),
            },
            Err(e) => warn!("Failed to connect to system bus for logind: {}", e),
        }
    }));

    handles
}

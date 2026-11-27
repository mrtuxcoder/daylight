use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1, ext_idle_notifier_v1,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaylandIdleEvent {
    Idled,
    Resumed,
}

struct IdleWaylandState {
    seat: Option<wl_seat::WlSeat>,
    idle_notifier: Option<ext_idle_notifier_v1::ExtIdleNotifierV1>,
    notification: Option<ext_idle_notification_v1::ExtIdleNotificationV1>,
    timeout_ms: u32,
    tx: mpsc::Sender<WaylandIdleEvent>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for IdleWaylandState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            if interface == "wl_seat" && state.seat.is_none() {
                let seat = registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(1), qh, ());
                state.seat = Some(seat);
            } else if interface == "ext_idle_notifier_v1" && state.idle_notifier.is_none() {
                let notifier = registry.bind::<ext_idle_notifier_v1::ExtIdleNotifierV1, _, _>(
                    name,
                    version.min(1),
                    qh,
                    (),
                );
                state.idle_notifier = Some(notifier);
            }

            if state.notification.is_none() {
                if let (Some(notifier), Some(seat)) = (&state.idle_notifier, &state.seat) {
                    let notif = notifier.get_idle_notification(state.timeout_ms, seat, qh, ());
                    state.notification = Some(notif);
                    info!(
                        "Registered Wayland ext_idle_notifier_v1 with {}ms threshold",
                        state.timeout_ms
                    );
                }
            }
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for IdleWaylandState {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ext_idle_notifier_v1::ExtIdleNotifierV1, ()> for IdleWaylandState {
    fn event(
        _: &mut Self,
        _: &ext_idle_notifier_v1::ExtIdleNotifierV1,
        _: ext_idle_notifier_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ext_idle_notification_v1::ExtIdleNotificationV1, ()> for IdleWaylandState {
    fn event(
        state: &mut Self,
        _: &ext_idle_notification_v1::ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => {
                debug!("Wayland idle notification: Idled");
                let _ = state.tx.blocking_send(WaylandIdleEvent::Idled);
            }
            ext_idle_notification_v1::Event::Resumed => {
                debug!("Wayland idle notification: Resumed");
                let _ = state.tx.blocking_send(WaylandIdleEvent::Resumed);
            }
            _ => {}
        }
    }
}

pub struct WaylandIdleHandle {
    stop_flag: Arc<AtomicBool>,
}

impl WaylandIdleHandle {
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

/// Spawns a dedicated thread running the Wayland `ext_idle_notifier_v1` event loop.
/// Returns a handle to stop it and a receiver for idle/resume events.
pub fn spawn_wayland_idle_listener(
    idle_threshold_secs: u64,
) -> std::result::Result<(WaylandIdleHandle, mpsc::Receiver<WaylandIdleEvent>), String> {
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("Failed to connect to Wayland display: {}", e))?;

    let (tx, rx) = mpsc::channel(32);
    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop_clone = stop_flag.clone();

    let timeout_ms = (idle_threshold_secs * 1000).min(u32::MAX as u64) as u32;

    std::thread::Builder::new()
        .name("daylight-wayland-idle".to_string())
        .spawn(move || {
            let display = conn.display();
            let mut event_queue = conn.new_event_queue();
            let qh = event_queue.handle();

            let _registry = display.get_registry(&qh, ());

            let mut state = IdleWaylandState {
                seat: None,
                idle_notifier: None,
                notification: None,
                timeout_ms,
                tx,
            };

            if let Err(e) = event_queue.roundtrip(&mut state) {
                error!("Wayland idle initial roundtrip failed: {}", e);
                return;
            }

            if state.idle_notifier.is_none() {
                warn!("Compositor does not advertise ext_idle_notifier_v1; Wayland idle detection unavailable");
                return;
            }

            while !stop_clone.load(Ordering::SeqCst) {
                // Flush outgoing requests
                if let Err(e) = conn.flush() {
                    error!("Wayland flush error: {}", e);
                    break;
                }

                // Dispatch any pending events
                if let Err(e) = event_queue.dispatch_pending(&mut state) {
                    error!("Wayland dispatch_pending error: {}", e);
                    break;
                }

                // Poll the Wayland fd with a 250ms timeout so we can check stop_flag regularly
                if let Some(guard) = conn.prepare_read() {
                    use std::os::fd::AsRawFd;
                    let fd = guard.connection_fd().as_raw_fd();
                    let mut pollfd = libc_pollfd(fd);
                    let ret = poll_fd(&mut pollfd, 250);
                    if ret > 0 {
                        if let Err(e) = guard.read() {
                            error!("Wayland read error: {}", e);
                            break;
                        }
                        if let Err(e) = event_queue.dispatch_pending(&mut state) {
                            error!("Wayland dispatch error: {}", e);
                            break;
                        }
                    } else {
                        drop(guard);
                    }
                }
            }

            if let Some(notif) = state.notification.take() {
                notif.destroy();
                let _ = conn.flush();
            }
            debug!("Wayland idle listener thread exited cleanly");
        })
        .map_err(|e| format!("Failed to spawn Wayland idle thread: {}", e))?;

    Ok((WaylandIdleHandle { stop_flag }, rx))
}

fn libc_pollfd(fd: std::os::fd::RawFd) -> libc::pollfd {
    libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    }
}

fn poll_fd(pollfd: &mut libc::pollfd, timeout_ms: i32) -> i32 {
    // SAFETY: pollfd points to a valid single pollfd struct for a valid Wayland connection fd
    unsafe { libc::poll(pollfd as *mut libc::pollfd, 1, timeout_ms) }
}

pub mod systemd;
pub mod wayland;

use tokio::sync::mpsc;
use tracing::info;

use systemd::{spawn_system_lifecycle_listeners, SystemLifecycleEvent};
use wayland::{spawn_wayland_idle_listener, WaylandIdleEvent, WaylandIdleHandle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemState {
    Active,
    Idle,
    Locked,
    Suspended,
}

impl SystemState {
    pub fn is_active(&self) -> bool {
        matches!(self, SystemState::Active)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawInactivityInput {
    WaylandIdle,
    WaylandActive,
    ScreenLocked,
    ScreenUnlocked,
    Suspending,
    Resumed,
}

/// Pure, deterministic state machine that prevents double-counting or premature resuming
/// when lock, idle, and sleep events overlap.
#[derive(Debug, Default)]
pub struct InactivityStateMachine {
    is_idle: bool,
    is_locked: bool,
    is_suspended: bool,
}

impl InactivityStateMachine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn current_state(&self) -> SystemState {
        if self.is_suspended {
            SystemState::Suspended
        } else if self.is_locked {
            SystemState::Locked
        } else if self.is_idle {
            SystemState::Idle
        } else {
            SystemState::Active
        }
    }

    /// Apply a raw input and return `Some(new_state)` only if the effective `SystemState` changed.
    pub fn apply(&mut self, input: RawInactivityInput) -> Option<SystemState> {
        let prev = self.current_state();

        match input {
            RawInactivityInput::WaylandIdle => self.is_idle = true,
            RawInactivityInput::WaylandActive => self.is_idle = false,
            RawInactivityInput::ScreenLocked => self.is_locked = true,
            RawInactivityInput::ScreenUnlocked => {
                self.is_locked = false;
                // Unlocking implies user presence
                self.is_idle = false;
            }
            RawInactivityInput::Suspending => self.is_suspended = true,
            RawInactivityInput::Resumed => self.is_suspended = false,
        }

        let next = self.current_state();
        if next != prev {
            Some(next)
        } else {
            None
        }
    }
}

pub struct IdleSupervisor {
    wayland_handle: Option<WaylandIdleHandle>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl IdleSupervisor {
    /// Start monitoring Wayland idle, ScreenSaver lock, and systemd-logind sleep/resume.
    pub async fn start(idle_threshold_secs: u64) -> (Self, mpsc::Receiver<SystemState>) {
        let (state_tx, state_rx) = mpsc::channel(32);
        let (sys_tx, mut sys_rx) = mpsc::channel(32);

        let wayland_handle = match spawn_wayland_idle_listener(idle_threshold_secs) {
            Ok((handle, mut wl_rx)) => {
                let stx = state_tx.clone();
                let (merged_tx, mut merged_rx) = mpsc::channel::<RawInactivityInput>(64);

                let mtx1 = merged_tx.clone();
                let wl_task = tokio::spawn(async move {
                    while let Some(ev) = wl_rx.recv().await {
                        let input = match ev {
                            WaylandIdleEvent::Idled => RawInactivityInput::WaylandIdle,
                            WaylandIdleEvent::Resumed => RawInactivityInput::WaylandActive,
                        };
                        if mtx1.send(input).await.is_err() {
                            break;
                        }
                    }
                });

                let mtx2 = merged_tx;
                let sys_task = tokio::spawn(async move {
                    while let Some(ev) = sys_rx.recv().await {
                        let input = match ev {
                            SystemLifecycleEvent::ScreenLocked => RawInactivityInput::ScreenLocked,
                            SystemLifecycleEvent::ScreenUnlocked => {
                                RawInactivityInput::ScreenUnlocked
                            }
                            SystemLifecycleEvent::Suspending => RawInactivityInput::Suspending,
                            SystemLifecycleEvent::Resumed => RawInactivityInput::Resumed,
                        };
                        if mtx2.send(input).await.is_err() {
                            break;
                        }
                    }
                });

                let mut tasks = spawn_system_lifecycle_listeners(sys_tx).await;
                tasks.push(wl_task);
                tasks.push(sys_task);

                let agg_task = tokio::spawn(async move {
                    let mut sm = InactivityStateMachine::new();
                    while let Some(input) = merged_rx.recv().await {
                        if let Some(new_state) = sm.apply(input) {
                            info!("System activity state changed -> {:?}", new_state);
                            if stx.send(new_state).await.is_err() {
                                break;
                            }
                        }
                    }
                });
                tasks.push(agg_task);

                return (
                    Self {
                        wayland_handle: Some(handle),
                        tasks,
                    },
                    state_rx,
                );
            }
            Err(e) => {
                tracing::warn!("Wayland idle listener unavailable ({}); falling back to lock/sleep monitoring only", e);
                None
            }
        };

        // Fallback if Wayland display wasn't available (e.g., headless tests)
        let mut tasks = spawn_system_lifecycle_listeners(sys_tx).await;
        let agg_task = tokio::spawn(async move {
            let mut sm = InactivityStateMachine::new();
            while let Some(ev) = sys_rx.recv().await {
                let input = match ev {
                    SystemLifecycleEvent::ScreenLocked => RawInactivityInput::ScreenLocked,
                    SystemLifecycleEvent::ScreenUnlocked => RawInactivityInput::ScreenUnlocked,
                    SystemLifecycleEvent::Suspending => RawInactivityInput::Suspending,
                    SystemLifecycleEvent::Resumed => RawInactivityInput::Resumed,
                };
                if let Some(new_state) = sm.apply(input) {
                    if state_tx.send(new_state).await.is_err() {
                        break;
                    }
                }
            }
        });
        tasks.push(agg_task);

        (
            Self {
                wayland_handle,
                tasks,
            },
            state_rx,
        )
    }

    pub fn stop(self) {
        if let Some(handle) = self.wayland_handle {
            handle.stop();
        }
        for t in self.tasks {
            t.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_overlapping_lock_and_suspend() {
        let mut sm = InactivityStateMachine::new();
        assert_eq!(sm.current_state(), SystemState::Active);

        // Screen locks first
        assert_eq!(
            sm.apply(RawInactivityInput::ScreenLocked),
            Some(SystemState::Locked)
        );
        // Then system suspends
        assert_eq!(
            sm.apply(RawInactivityInput::Suspending),
            Some(SystemState::Suspended)
        );
        // Wayland idle fires while suspended -> state remains Suspended (no duplicate event)
        assert_eq!(sm.apply(RawInactivityInput::WaylandIdle), None);
        // System resumes -> still Locked because screen hasn't been unlocked yet!
        assert_eq!(
            sm.apply(RawInactivityInput::Resumed),
            Some(SystemState::Locked)
        );
        // User unlocks -> back to Active (even if WaylandIdle was set before)
        assert_eq!(
            sm.apply(RawInactivityInput::ScreenUnlocked),
            Some(SystemState::Active)
        );
    }

    #[test]
    fn test_idle_and_resume() {
        let mut sm = InactivityStateMachine::new();
        assert_eq!(
            sm.apply(RawInactivityInput::WaylandIdle),
            Some(SystemState::Idle)
        );
        // Duplicate idle does not emit
        assert_eq!(sm.apply(RawInactivityInput::WaylandIdle), None);
        assert_eq!(
            sm.apply(RawInactivityInput::WaylandActive),
            Some(SystemState::Active)
        );
    }
}

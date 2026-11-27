pub mod interval;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::time::Instant;
use uuid::Uuid;

use crate::identity::ApplicationIdentity;
use crate::idle::SystemState;
use crate::model::{ProviderType, WindowEvent};
use interval::{ActivityInterval, IdleInterval, InactivityReason};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SessionStatus {
    Active,
    Paused,
    Completed,
    Interrupted,
}

/// Captures both wall-clock UTC time (for historical records) and monotonic Instant
/// (for accurate active duration measurement immune to wall-clock jumps/sleep).
#[derive(Debug, Clone, Copy)]
pub struct TimePoint {
    pub wall: DateTime<Utc>,
    pub mono: Instant,
}

impl TimePoint {
    pub fn now() -> Self {
        Self {
            wall: Utc::now(),
            mono: Instant::now(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplicationSession {
    pub id: Uuid,
    pub app_identifier: String,
    pub display_name: String,
    pub executable: Option<String>,
    pub icon_name: Option<String>,
    pub window_title: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    /// Accumulated active usage duration in seconds (excludes idle, locked, suspended)
    pub duration_seconds: u64,
    pub active_intervals: Vec<ActivityInterval>,
    pub idle_intervals: Vec<IdleInterval>,
    pub provider: ProviderType,
    pub status: SessionStatus,
}

#[derive(Debug)]
struct ActiveSlice {
    id: Uuid,
    started_at: DateTime<Utc>,
    start_mono: Instant,
}

#[derive(Debug)]
struct OpenIdleSlice {
    id: Uuid,
    reason: InactivityReason,
    started_at: DateTime<Utc>,
    start_mono: Instant,
}

#[derive(Debug, Default)]
pub struct SessionUpdate {
    pub finalized_session: Option<ApplicationSession>,
    pub completed_interval: Option<ActivityInterval>,
    pub completed_idle: Option<IdleInterval>,
}

pub struct SessionManager {
    current_session: Option<ApplicationSession>,
    current_active_slice: Option<ActiveSlice>,
    current_idle_slice: Option<OpenIdleSlice>,
    system_state: SystemState,
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            current_session: None,
            current_active_slice: None,
            current_idle_slice: None,
            system_state: SystemState::Active,
        }
    }

    pub fn current_session(&self) -> Option<&ApplicationSession> {
        self.current_session.as_ref()
    }

    pub fn system_state(&self) -> SystemState {
        self.system_state
    }

    /// Process a new window focus/title event.
    pub fn on_window_event(
        &mut self,
        event: &WindowEvent,
        identity: &ApplicationIdentity,
        now: TimePoint,
    ) -> SessionUpdate {
        let mut update = SessionUpdate::default();

        if let Some(ref mut current) = self.current_session {
            // Check if same application is already active
            if current.app_identifier == identity.app_identifier {
                if current.window_title == event.window_title {
                    // Exact duplicate event — ignore cleanly
                    return update;
                }
                // Same app, different window title (e.g. tab switch in browser or editor)
                current.window_title = event.window_title.clone();
                return update;
            }

            // Different application: finalize previous session cleanly (no overlap)
            if let Some(slice) = self.current_active_slice.take() {
                let completed_interval = close_active_slice(slice, current.id, now);
                current.duration_seconds += completed_interval.duration_seconds;
                current.active_intervals.push(completed_interval.clone());
                update.completed_interval = Some(completed_interval);
            }

            let mut finished = self.current_session.take().unwrap();
            finished.ended_at = Some(now.wall);
            finished.status = SessionStatus::Completed;
            update.finalized_session = Some(finished);
        }

        // Start new session for the new application
        let session_id = Uuid::new_v4();
        let status = if self.system_state.is_active() {
            SessionStatus::Active
        } else {
            SessionStatus::Paused
        };

        let new_session = ApplicationSession {
            id: session_id,
            app_identifier: identity.app_identifier.clone(),
            display_name: identity.display_name.clone(),
            executable: identity.executable.clone(),
            icon_name: identity.icon_name.clone(),
            window_title: event.window_title.clone(),
            started_at: now.wall,
            ended_at: None,
            duration_seconds: 0,
            active_intervals: Vec::new(),
            idle_intervals: Vec::new(),
            provider: event.provider.clone(),
            status,
        };

        if self.system_state.is_active() {
            self.current_active_slice = Some(ActiveSlice {
                id: Uuid::new_v4(),
                started_at: now.wall,
                start_mono: now.mono,
            });
        }

        self.current_session = Some(new_session);
        update
    }

    /// Process a system state change (Active <-> Idle / Locked / Suspended).
    pub fn on_system_state_change(
        &mut self,
        new_state: SystemState,
        now: TimePoint,
    ) -> SessionUpdate {
        let mut update = SessionUpdate::default();
        if new_state == self.system_state {
            return update;
        }

        let was_active = self.system_state.is_active();
        let will_be_active = new_state.is_active();
        self.system_state = new_state;

        // 1. If transitioning out of Active -> close active interval & pause session
        if was_active && !will_be_active {
            if let Some(slice) = self.current_active_slice.take() {
                let session_id = self
                    .current_session
                    .as_ref()
                    .map(|s| s.id)
                    .unwrap_or_else(Uuid::nil);
                let completed = close_active_slice(slice, session_id, now);
                if let Some(ref mut session) = self.current_session {
                    session.duration_seconds += completed.duration_seconds;
                    session.active_intervals.push(completed.clone());
                    session.status = SessionStatus::Paused;
                }
                update.completed_interval = Some(completed);
            } else if let Some(ref mut session) = self.current_session {
                session.status = SessionStatus::Paused;
            }
        }

        // 2. If we had an open idle slice (e.g. Idle -> Locked or Locked -> Active), close it
        if let Some(idle_slice) = self.current_idle_slice.take() {
            let duration_seconds = now
                .mono
                .saturating_duration_since(idle_slice.start_mono)
                .as_secs();
            let completed_idle = IdleInterval {
                id: idle_slice.id,
                reason: idle_slice.reason,
                started_at: idle_slice.started_at,
                ended_at: now.wall,
                duration_seconds,
            };
            if let Some(ref mut session) = self.current_session {
                session.idle_intervals.push(completed_idle.clone());
            }
            update.completed_idle = Some(completed_idle);
        }

        // 3. Open new idle slice if entering an inactive state, OR resume active slice
        if let Some(reason) = state_to_inactivity_reason(new_state) {
            self.current_idle_slice = Some(OpenIdleSlice {
                id: Uuid::new_v4(),
                reason,
                started_at: now.wall,
                start_mono: now.mono,
            });
        } else if will_be_active {
            if let Some(ref mut session) = self.current_session {
                session.status = SessionStatus::Active;
                self.current_active_slice = Some(ActiveSlice {
                    id: Uuid::new_v4(),
                    started_at: now.wall,
                    start_mono: now.mono,
                });
            }
        }

        update
    }

    /// Snapshot current active duration including any currently open active slice.
    pub fn current_active_duration_seconds(&self, now_mono: Instant) -> u64 {
        let base = self
            .current_session
            .as_ref()
            .map(|s| s.duration_seconds)
            .unwrap_or(0);
        let open = self
            .current_active_slice
            .as_ref()
            .map(|s| now_mono.saturating_duration_since(s.start_mono).as_secs())
            .unwrap_or(0);
        base + open
    }

    /// Cleanly finalize any open session and idle slice (e.g. on shutdown).
    pub fn finalize(&mut self, now: TimePoint, interrupted: bool) -> SessionUpdate {
        let mut update = SessionUpdate::default();

        if let Some(slice) = self.current_active_slice.take() {
            let session_id = self
                .current_session
                .as_ref()
                .map(|s| s.id)
                .unwrap_or_else(Uuid::nil);
            let completed = close_active_slice(slice, session_id, now);
            if let Some(ref mut session) = self.current_session {
                session.duration_seconds += completed.duration_seconds;
                session.active_intervals.push(completed.clone());
            }
            update.completed_interval = Some(completed);
        }

        if let Some(idle_slice) = self.current_idle_slice.take() {
            let duration_seconds = now
                .mono
                .saturating_duration_since(idle_slice.start_mono)
                .as_secs();
            let completed_idle = IdleInterval {
                id: idle_slice.id,
                reason: idle_slice.reason,
                started_at: idle_slice.started_at,
                ended_at: now.wall,
                duration_seconds,
            };
            if let Some(ref mut session) = self.current_session {
                session.idle_intervals.push(completed_idle.clone());
            }
            update.completed_idle = Some(completed_idle);
        }

        if let Some(mut session) = self.current_session.take() {
            session.ended_at = Some(now.wall);
            session.status = if interrupted {
                SessionStatus::Interrupted
            } else {
                SessionStatus::Completed
            };
            update.finalized_session = Some(session);
        }

        update
    }
}

fn close_active_slice(slice: ActiveSlice, session_id: Uuid, now: TimePoint) -> ActivityInterval {
    let duration_seconds = now
        .mono
        .saturating_duration_since(slice.start_mono)
        .as_secs();
    ActivityInterval {
        id: slice.id,
        session_id,
        started_at: slice.started_at,
        ended_at: now.wall,
        duration_seconds,
    }
}

fn state_to_inactivity_reason(state: SystemState) -> Option<InactivityReason> {
    match state {
        SystemState::Active => None,
        SystemState::Idle => Some(InactivityReason::Idle),
        SystemState::Locked => Some(InactivityReason::Locked),
        SystemState::Suspended => Some(InactivityReason::Suspended),
    }
}

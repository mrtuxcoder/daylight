use serde::{Deserialize, Serialize};
use std::sync::{Arc, RwLock};
use std::time::Instant;
use tokio::sync::{mpsc, watch};
use tracing::{debug, info, warn};

use crate::db::repository::StorageRepository;
use crate::error::Result;
use crate::identity::IdentityResolver;
use crate::idle::{IdleSupervisor, SystemState};
use crate::provider::TrackingProvider;
use crate::session::interval::{ActivityInterval, IdleInterval};
use crate::session::{ApplicationSession, SessionManager, TimePoint};

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub idle_threshold_seconds: u64,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            idle_threshold_seconds: 60,
        }
    }
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    SessionStarted {
        app_identifier: String,
        display_name: String,
        window_title: String,
    },
    SessionCompleted(ApplicationSession),
    IntervalCompleted(ActivityInterval),
    IdleRecorded(IdleInterval),
    SystemStateChanged(SystemState),
    TrackingPaused,
    TrackingResumed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineCommand {
    Pause,
    Resume,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatusSnapshot {
    pub running: bool,
    pub paused: bool,
    pub active_app: Option<String>,
    pub active_display_name: Option<String>,
    pub active_window_title: Option<String>,
    pub system_state: String,
    pub uptime_seconds: u64,
    #[serde(default)]
    pub browser_connected: bool,
}

impl Default for EngineStatusSnapshot {
    fn default() -> Self {
        Self {
            running: false,
            paused: false,
            active_app: None,
            active_display_name: None,
            active_window_title: None,
            system_state: "Active".to_string(),
            uptime_seconds: 0,
            browser_connected: false,
        }
    }
}

pub struct TrackingEngine;

impl TrackingEngine {
    /// Run the tracking engine loop without persistence (useful for diagnostics/testing).
    pub async fn run<P: TrackingProvider>(
        provider: P,
        config: EngineConfig,
        event_tx: mpsc::Sender<EngineEvent>,
        shutdown_rx: watch::Receiver<bool>,
    ) -> Result<SessionManager> {
        Self::run_with_storage(provider, config, None, event_tx, shutdown_rx).await
    }

    /// Run the tracking engine loop with optional SQLite persistence and crash recovery.
    pub async fn run_with_storage<P: TrackingProvider>(
        provider: P,
        config: EngineConfig,
        storage: Option<StorageRepository>,
        event_tx: mpsc::Sender<EngineEvent>,
        shutdown_rx: watch::Receiver<bool>,
    ) -> Result<SessionManager> {
        let (_cmd_tx, cmd_rx) = mpsc::channel(8);
        let status = Arc::new(RwLock::new(EngineStatusSnapshot::default()));
        Self::run_with_controls(
            provider,
            config,
            storage,
            event_tx,
            cmd_rx,
            shutdown_rx,
            status,
        )
        .await
    }

    /// Full tracking engine loop with persistence, pause/resume commands, and live status snapshot.
    pub async fn run_with_controls<P: TrackingProvider>(
        mut provider: P,
        config: EngineConfig,
        storage: Option<StorageRepository>,
        event_tx: mpsc::Sender<EngineEvent>,
        mut cmd_rx: mpsc::Receiver<EngineCommand>,
        mut shutdown_rx: watch::Receiver<bool>,
        status_snapshot: Arc<RwLock<EngineStatusSnapshot>>,
    ) -> Result<SessionManager> {
        let started_mono = Instant::now();
        let provider_key = format!("{:?}", provider.provider_type());
        if let Some(ref repo) = storage {
            if let Err(e) = repo.recover_interrupted_sessions() {
                warn!("Crash recovery check failed: {}", e);
            }
            let _ = repo.upsert_tracking_provider(&provider_key, provider.name(), true);
        }

        let mut window_rx = provider.start().await?;
        let (idle_supervisor, mut state_rx) =
            IdleSupervisor::start(config.idle_threshold_seconds).await;

        let mut identity_resolver = IdentityResolver::new();
        let mut session_manager = SessionManager::new();
        let mut is_paused = false;

        {
            let mut snap = status_snapshot.write().unwrap();
            snap.running = true;
            snap.paused = false;
            snap.system_state = format!("{:?}", session_manager.system_state());
            snap.uptime_seconds = 0;
        }

        info!(
            "TrackingEngine running (provider='{}', idle_threshold={}s, persistence={})",
            provider.name(),
            config.idle_threshold_seconds,
            storage.is_some()
        );

        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        info!("TrackingEngine received shutdown signal");
                        break;
                    }
                }
                Some(cmd) = cmd_rx.recv() => {
                    match cmd {
                        EngineCommand::Pause if !is_paused => {
                            is_paused = true;
                            let update = session_manager.finalize(TimePoint::now(), false);
                            Self::persist_and_emit_update(&storage, &event_tx, update).await;
                            let _ = event_tx.send(EngineEvent::TrackingPaused).await;
                            info!("Tracking paused by control command");
                        }
                        EngineCommand::Resume if is_paused => {
                            is_paused = false;
                            let _ = event_tx.send(EngineEvent::TrackingResumed).await;
                            info!("Tracking resumed by control command");
                        }
                        _ => {}
                    }
                    Self::sync_snapshot(&status_snapshot, &session_manager, is_paused, started_mono);
                }
                Some(win_event) = window_rx.recv() => {
                    if is_paused {
                        continue;
                    }
                    let identity = identity_resolver.resolve(
                        &win_event.app_id,
                        &win_event.resource_class,
                        win_event.pid,
                    );
                    let prev_app = session_manager
                        .current_session()
                        .map(|s| s.app_identifier.clone());
                    let prev_title = session_manager
                        .current_session()
                        .map(|s| s.window_title.clone());

                    let update = session_manager.on_window_event(&win_event, &identity, TimePoint::now());
                    Self::persist_and_emit_update(&storage, &event_tx, update).await;

                    if prev_app.as_deref() != Some(&identity.app_identifier) {
                        if let (Some(ref repo), Some(current)) = (&storage, session_manager.current_session()) {
                            if let Err(e) = repo.save_session_start(current) {
                                warn!("Failed to persist new session start: {}", e);
                            }
                        }
                        let _ = event_tx.send(EngineEvent::SessionStarted {
                            app_identifier: identity.app_identifier,
                            display_name: identity.display_name,
                            window_title: win_event.window_title,
                        }).await;
                    } else if prev_title.as_deref() != Some(&win_event.window_title) {
                        if let (Some(ref repo), Some(current)) = (&storage, session_manager.current_session()) {
                            let _ = repo.update_session_title(current.id, &current.window_title);
                        }
                    }
                    Self::sync_snapshot(&status_snapshot, &session_manager, is_paused, started_mono);
                }
                Some(new_state) = state_rx.recv() => {
                    if is_paused {
                        continue;
                    }
                    let update = session_manager.on_system_state_change(new_state, TimePoint::now());
                    let _ = event_tx.send(EngineEvent::SystemStateChanged(new_state)).await;
                    Self::persist_and_emit_update(&storage, &event_tx, update).await;

                    if let (Some(ref repo), Some(current)) = (&storage, session_manager.current_session()) {
                        let _ = repo.update_session_status(current.id, current.status);
                    }
                    Self::sync_snapshot(&status_snapshot, &session_manager, is_paused, started_mono);
                }
            }
        }

        // Clean shutdown
        let final_update = session_manager.finalize(TimePoint::now(), false);
        Self::persist_and_emit_update(&storage, &event_tx, final_update).await;

        if let Some(ref repo) = storage {
            let _ = repo.upsert_tracking_provider(&provider_key, provider.name(), false);
        }

        {
            let mut snap = status_snapshot.write().unwrap();
            snap.running = false;
            snap.active_app = None;
            snap.active_display_name = None;
            snap.active_window_title = None;
        }

        idle_supervisor.stop();
        provider.stop().await?;
        info!("TrackingEngine stopped cleanly");

        Ok(session_manager)
    }

    async fn persist_and_emit_update(
        storage: &Option<StorageRepository>,
        event_tx: &mpsc::Sender<EngineEvent>,
        update: crate::session::SessionUpdate,
    ) {
        if let Some(interval) = update.completed_interval {
            if let Some(ref repo) = storage {
                if let Err(e) = repo.record_activity_interval(&interval) {
                    warn!("Failed to persist activity interval: {}", e);
                }
            }
            let _ = event_tx
                .send(EngineEvent::IntervalCompleted(interval))
                .await;
        }
        if let Some(idle) = update.completed_idle {
            if let Some(ref repo) = storage {
                let _ = repo.record_idle_interval(None, &idle);
            }
            let _ = event_tx.send(EngineEvent::IdleRecorded(idle)).await;
        }
        if let Some(finalized) = update.finalized_session {
            debug!(
                "Finalized session for '{}' ({}s)",
                finalized.display_name, finalized.duration_seconds
            );
            if let Some(ref repo) = storage {
                if let Err(e) = repo.finalize_session(&finalized) {
                    warn!("Failed to persist finalized session: {}", e);
                }
            }
            let _ = event_tx
                .send(EngineEvent::SessionCompleted(finalized))
                .await;
        }
    }

    fn sync_snapshot(
        status_snapshot: &Arc<RwLock<EngineStatusSnapshot>>,
        session_manager: &SessionManager,
        is_paused: bool,
        started_mono: Instant,
    ) {
        let mut snap = status_snapshot.write().unwrap();
        snap.paused = is_paused;
        snap.system_state = format!("{:?}", session_manager.system_state());
        snap.uptime_seconds = started_mono.elapsed().as_secs();
        if let Some(s) = session_manager.current_session() {
            snap.active_app = Some(s.app_identifier.clone());
            snap.active_display_name = Some(s.display_name.clone());
            snap.active_window_title = Some(s.window_title.clone());
        } else {
            snap.active_app = None;
            snap.active_display_name = None;
            snap.active_window_title = None;
        }
    }
}

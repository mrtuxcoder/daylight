use async_trait::async_trait;
use chrono::{Duration, Local, NaiveDate, TimeZone, Utc};
use std::time::{Duration as StdDuration, Instant};
use tokio::sync::{mpsc, watch};

use daylight_core::{
    split_at_local_midnight, ApplicationIdentity, EngineConfig, EngineEvent, IdentityResolver,
    InactivityReason, InactivityStateMachine, ProviderType, RawInactivityInput, Result,
    SessionManager, SessionStatus, SystemState, TimePoint, TrackingEngine, TrackingProvider,
    WindowEvent,
};

fn make_event(app_id: &str, title: &str, wall: chrono::DateTime<Utc>) -> WindowEvent {
    WindowEvent {
        app_id: app_id.to_string(),
        window_title: title.to_string(),
        resource_class: app_id.to_string(),
        pid: None,
        timestamp: wall,
        provider: ProviderType::KWinWayland,
    }
}

fn make_identity(app_id: &str, name: &str) -> ApplicationIdentity {
    ApplicationIdentity {
        app_identifier: app_id.to_string(),
        display_name: name.to_string(),
        executable: Some(format!("/usr/bin/{}", app_id)),
        icon_name: Some(app_id.to_string()),
        desktop_file_path: None,
    }
}

#[test]
fn test_application_switching_no_overlap() {
    let mut sm = SessionManager::new();
    let t0_mono = Instant::now();
    let t0_wall = Utc::now();

    let ev1 = make_event("firefox", "Mozilla Firefox", t0_wall);
    let id1 = make_identity("firefox", "Firefox");
    let u1 = sm.on_window_event(
        &ev1,
        &id1,
        TimePoint {
            wall: t0_wall,
            mono: t0_mono,
        },
    );
    assert!(u1.finalized_session.is_none());

    // Switch to VS Code after 45 seconds
    let t1_mono = t0_mono + StdDuration::from_secs(45);
    let t1_wall = t0_wall + Duration::seconds(45);
    let ev2 = make_event("code", "main.rs - Visual Studio Code", t1_wall);
    let id2 = make_identity("code", "Visual Studio Code");
    let u2 = sm.on_window_event(
        &ev2,
        &id2,
        TimePoint {
            wall: t1_wall,
            mono: t1_mono,
        },
    );

    let finalized = u2
        .finalized_session
        .expect("Firefox session should finalize");
    assert_eq!(finalized.app_identifier, "firefox");
    assert_eq!(finalized.duration_seconds, 45);
    assert_eq!(finalized.started_at, t0_wall);
    assert_eq!(finalized.ended_at, Some(t1_wall));
    assert_eq!(finalized.status, SessionStatus::Completed);

    // New session starts at exact t1_wall (zero overlap)
    let current = sm.current_session().unwrap();
    assert_eq!(current.app_identifier, "code");
    assert_eq!(current.started_at, t1_wall);
    assert_eq!(current.status, SessionStatus::Active);
}

#[test]
fn test_duplicate_and_title_update_events() {
    let mut sm = SessionManager::new();
    let t0_mono = Instant::now();
    let t0_wall = Utc::now();

    let ev1 = make_event("firefox", "GitHub", t0_wall);
    let id1 = make_identity("firefox", "Firefox");
    sm.on_window_event(
        &ev1,
        &id1,
        TimePoint {
            wall: t0_wall,
            mono: t0_mono,
        },
    );

    // Exact duplicate 5 seconds later
    let t1_mono = t0_mono + StdDuration::from_secs(5);
    let t1_wall = t0_wall + Duration::seconds(5);
    let u_dup = sm.on_window_event(
        &make_event("firefox", "GitHub", t1_wall),
        &id1,
        TimePoint {
            wall: t1_wall,
            mono: t1_mono,
        },
    );
    assert!(u_dup.finalized_session.is_none());
    assert!(u_dup.completed_interval.is_none());

    // Tab switch (same app_id, different window title) 10 seconds later
    let t2_mono = t0_mono + StdDuration::from_secs(15);
    let t2_wall = t0_wall + Duration::seconds(15);
    let u_tab = sm.on_window_event(
        &make_event("firefox", "Rust Docs", t2_wall),
        &id1,
        TimePoint {
            wall: t2_wall,
            mono: t2_mono,
        },
    );
    assert!(u_tab.finalized_session.is_none());
    assert_eq!(sm.current_session().unwrap().window_title, "Rust Docs");

    // Finalize at t=30s -> total active duration must be 30s
    let t3_mono = t0_mono + StdDuration::from_secs(30);
    let t3_wall = t0_wall + Duration::seconds(30);
    let u_end = sm.finalize(
        TimePoint {
            wall: t3_wall,
            mono: t3_mono,
        },
        false,
    );
    assert_eq!(u_end.finalized_session.unwrap().duration_seconds, 30);
}

#[test]
fn test_idle_excludes_inactive_time_from_session() {
    let mut sm = SessionManager::new();
    let t0_mono = Instant::now();
    let t0_wall = Utc::now();

    sm.on_window_event(
        &make_event("org.kde.konsole", "bash", t0_wall),
        &make_identity("org.kde.konsole", "Konsole"),
        TimePoint {
            wall: t0_wall,
            mono: t0_mono,
        },
    );

    // Active for 60s, then becomes Idle
    let t1 = TimePoint {
        wall: t0_wall + Duration::seconds(60),
        mono: t0_mono + StdDuration::from_secs(60),
    };
    let u_idle = sm.on_system_state_change(SystemState::Idle, t1);
    assert_eq!(u_idle.completed_interval.unwrap().duration_seconds, 60);
    assert_eq!(sm.current_session().unwrap().status, SessionStatus::Paused);

    // User stays idle for 180s, then resumes
    let t2 = TimePoint {
        wall: t0_wall + Duration::seconds(240),
        mono: t0_mono + StdDuration::from_secs(240),
    };
    let u_res = sm.on_system_state_change(SystemState::Active, t2);
    let idle_rec = u_res.completed_idle.expect("Should record idle interval");
    assert_eq!(idle_rec.duration_seconds, 180);
    assert_eq!(idle_rec.reason, InactivityReason::Idle);
    assert_eq!(sm.current_session().unwrap().status, SessionStatus::Active);

    // Active for another 30s, then finalize
    let t3 = TimePoint {
        wall: t0_wall + Duration::seconds(270),
        mono: t0_mono + StdDuration::from_secs(270),
    };
    let u_fin = sm.finalize(t3, false).finalized_session.unwrap();
    // 60s + 30s = 90s active (180s idle excluded!)
    assert_eq!(u_fin.duration_seconds, 90);
    assert_eq!(u_fin.active_intervals.len(), 2);
    assert_eq!(u_fin.idle_intervals.len(), 1);
}

#[test]
fn test_sleep_and_resume_wall_clock_jump_ignored() {
    let mut sm = SessionManager::new();
    let t0_mono = Instant::now();
    let t0_wall = Utc::now();

    sm.on_window_event(
        &make_event("org.kde.kwrite", "notes.txt", t0_wall),
        &make_identity("org.kde.kwrite", "KWrite"),
        TimePoint {
            wall: t0_wall,
            mono: t0_mono,
        },
    );

    // Active for 120s, then system suspends
    let t1 = TimePoint {
        wall: t0_wall + Duration::seconds(120),
        mono: t0_mono + StdDuration::from_secs(120),
    };
    sm.on_system_state_change(SystemState::Suspended, t1);

    // System sleeps for 8 hours (wall clock jumps +28800s, monotonic clock freezes or advances slightly)
    let t2 = TimePoint {
        wall: t0_wall + Duration::seconds(120 + 28800),
        mono: t0_mono + StdDuration::from_secs(125),
    };
    let u_resume = sm.on_system_state_change(SystemState::Active, t2);
    assert_eq!(
        u_resume.completed_idle.unwrap().reason,
        InactivityReason::Suspended
    );

    // Active for 60s after wake
    let t3 = TimePoint {
        wall: t0_wall + Duration::seconds(120 + 28800 + 60),
        mono: t0_mono + StdDuration::from_secs(185),
    };
    let finalized = sm.finalize(t3, false).finalized_session.unwrap();
    // Active duration is strictly 120 + 60 = 180s, NOT 28980s!
    assert_eq!(finalized.duration_seconds, 180);
}

#[test]
fn test_midnight_boundary_slicing() {
    let day1 = NaiveDate::from_ymd_opt(2026, 11, 25).unwrap();
    let start_local = Local
        .from_local_datetime(&day1.and_hms_opt(23, 50, 0).unwrap())
        .unwrap();
    let start_utc = start_local.with_timezone(&Utc);
    let end_utc = start_utc + Duration::minutes(25); // 10 min on day1, 15 min on day2

    let slices = split_at_local_midnight(start_utc, end_utc, 25 * 60);
    assert_eq!(slices.len(), 2);
    assert_eq!(slices[0].date, day1);
    assert_eq!(slices[0].duration_seconds, 10 * 60);
    assert_eq!(slices[1].date, day1.succ_opt().unwrap());
    assert_eq!(slices[1].duration_seconds, 15 * 60);
}

#[test]
fn test_crash_interrupted_finalize() {
    let mut sm = SessionManager::new();
    let t0 = TimePoint::now();
    sm.on_window_event(
        &make_event("firefox", "Home", t0.wall),
        &make_identity("firefox", "Firefox"),
        t0,
    );

    let t1 = TimePoint {
        wall: t0.wall + Duration::seconds(12),
        mono: t0.mono + StdDuration::from_secs(12),
    };
    let finalized = sm.finalize(t1, true).finalized_session.unwrap();
    assert_eq!(finalized.status, SessionStatus::Interrupted);
    assert_eq!(finalized.duration_seconds, 12);
}

struct MockTrackingProvider {
    events: Vec<WindowEvent>,
}

#[async_trait]
impl TrackingProvider for MockTrackingProvider {
    fn provider_type(&self) -> ProviderType {
        ProviderType::KWinWayland
    }

    fn name(&self) -> &'static str {
        "Simulated Test Harness Provider"
    }

    async fn start(&mut self) -> Result<mpsc::Receiver<WindowEvent>> {
        let (tx, rx) = mpsc::channel(16);
        let events = std::mem::take(&mut self.events);
        tokio::spawn(async move {
            for ev in events {
                let _ = tx.send(ev).await;
                tokio::time::sleep(StdDuration::from_millis(20)).await;
            }
        });
        Ok(rx)
    }

    async fn stop(&mut self) -> Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn test_tracking_engine_with_simulated_provider() {
    let now = Utc::now();
    let provider = MockTrackingProvider {
        events: vec![
            make_event("firefox", "Tab 1", now),
            make_event("org.kde.konsole", "Terminal", now),
        ],
    };

    let (event_tx, mut event_rx) = mpsc::channel(32);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let handle = tokio::spawn(async move {
        TrackingEngine::run(
            provider,
            EngineConfig {
                idle_threshold_seconds: 60,
            },
            event_tx,
            shutdown_rx,
        )
        .await
    });

    tokio::time::sleep(StdDuration::from_millis(120)).await;
    let _ = shutdown_tx.send(true);
    let res = handle.await.unwrap();
    assert!(res.is_ok());

    let mut started = Vec::new();
    let mut completed = Vec::new();
    while let Ok(ev) = event_rx.try_recv() {
        match ev {
            EngineEvent::SessionStarted { app_identifier, .. } => started.push(app_identifier),
            EngineEvent::SessionCompleted(s) => completed.push(s.app_identifier),
            _ => {}
        }
    }

    assert_eq!(started, vec!["firefox", "org.kde.konsole"]);
    assert_eq!(completed, vec!["firefox", "org.kde.konsole"]);
}

#[test]
fn test_inactivity_state_machine_exhaustively() {
    let mut sm = InactivityStateMachine::new();
    assert_eq!(
        sm.apply(RawInactivityInput::WaylandIdle),
        Some(SystemState::Idle)
    );
    assert_eq!(
        sm.apply(RawInactivityInput::ScreenLocked),
        Some(SystemState::Locked)
    );
    assert_eq!(
        sm.apply(RawInactivityInput::Suspending),
        Some(SystemState::Suspended)
    );
    assert_eq!(
        sm.apply(RawInactivityInput::Resumed),
        Some(SystemState::Locked)
    );
    assert_eq!(
        sm.apply(RawInactivityInput::ScreenUnlocked),
        Some(SystemState::Active)
    );
}

#[test]
fn test_identity_resolver_real_xdg_lookup_does_not_panic() {
    let mut resolver = IdentityResolver::new();
    let id = resolver.resolve("org.kde.kcalc", "kcalc", Some(std::process::id()));
    assert_eq!(id.app_identifier, "org.kde.kcalc");
    assert!(id.executable.is_some());
}

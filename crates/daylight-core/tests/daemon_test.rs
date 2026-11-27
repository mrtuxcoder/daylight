use async_trait::async_trait;
use chrono::Utc;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration as StdDuration;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use daylight_core::{
    generate_systemd_unit, uninstall_daylight_in_dirs, EngineCommand, EngineConfig, EngineEvent,
    EngineStatusSnapshot, InstanceLock, ProviderType, Result, TrackingEngine, TrackingProvider,
    UninstallOptions, WindowEvent,
};

#[test]
fn test_single_instance_lock_prevents_duplicates() {
    let lock_path = std::env::temp_dir().join(format!("daylight_lock_{}.lock", Uuid::new_v4()));

    let lock1 = InstanceLock::acquire(&lock_path).expect("First lock must succeed");
    assert!(lock_path.exists());

    let lock2 = InstanceLock::acquire(&lock_path);
    assert!(lock2.is_err(), "Second lock must fail while first is held");

    drop(lock1);
    assert!(!lock_path.exists());

    // After drop, acquiring again must succeed
    let lock3 = InstanceLock::acquire(&lock_path).expect("Lock after drop must succeed");
    drop(lock3);
}

#[test]
fn test_systemd_unit_generation() {
    let unit = generate_systemd_unit(&PathBuf::from("/usr/local/bin/daylightd"));
    assert!(unit.contains("ExecStart=/usr/local/bin/daylightd"));
    assert!(unit.contains("Restart=on-failure"));
    assert!(unit.contains("WantedBy=graphical-session.target"));
}

struct PausableMockProvider {
    rx: Option<mpsc::Receiver<WindowEvent>>,
}

#[async_trait]
impl TrackingProvider for PausableMockProvider {
    fn provider_type(&self) -> ProviderType {
        ProviderType::KWinWayland
    }
    fn name(&self) -> &'static str {
        "PausableMock"
    }
    async fn start(&mut self) -> Result<mpsc::Receiver<WindowEvent>> {
        Ok(self.rx.take().unwrap())
    }
    async fn stop(&mut self) -> Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn test_engine_pause_resume_ignores_events_while_paused() {
    let (win_tx, win_rx) = mpsc::channel(16);
    let provider = PausableMockProvider { rx: Some(win_rx) };
    let (event_tx, mut event_rx) = mpsc::channel(32);
    let (cmd_tx, cmd_rx) = mpsc::channel(8);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let snapshot = Arc::new(RwLock::new(EngineStatusSnapshot::default()));
    let snap_clone = snapshot.clone();

    let handle = tokio::spawn(async move {
        TrackingEngine::run_with_controls(
            provider,
            EngineConfig {
                idle_threshold_seconds: 60,
            },
            None,
            event_tx,
            cmd_rx,
            shutdown_rx,
            snap_clone,
        )
        .await
    });

    // 1. Send firefox event
    win_tx
        .send(WindowEvent {
            app_id: "firefox".into(),
            window_title: "Home".into(),
            resource_class: "firefox".into(),
            pid: None,
            timestamp: Utc::now(),
            provider: ProviderType::KWinWayland,
        })
        .await
        .unwrap();
    tokio::time::sleep(StdDuration::from_millis(40)).await;
    assert_eq!(
        snapshot.read().unwrap().active_app.as_deref(),
        Some("firefox")
    );

    // 2. Pause tracking
    cmd_tx.send(EngineCommand::Pause).await.unwrap();
    tokio::time::sleep(StdDuration::from_millis(40)).await;
    assert!(snapshot.read().unwrap().paused);
    assert!(snapshot.read().unwrap().active_app.is_none());

    // 3. Event while paused must be ignored
    win_tx
        .send(WindowEvent {
            app_id: "code".into(),
            window_title: "ignored".into(),
            resource_class: "code".into(),
            pid: None,
            timestamp: Utc::now(),
            provider: ProviderType::KWinWayland,
        })
        .await
        .unwrap();
    tokio::time::sleep(StdDuration::from_millis(40)).await;
    assert!(snapshot.read().unwrap().active_app.is_none());

    // 4. Resume tracking & send konsole
    cmd_tx.send(EngineCommand::Resume).await.unwrap();
    tokio::time::sleep(StdDuration::from_millis(20)).await;
    win_tx
        .send(WindowEvent {
            app_id: "org.kde.konsole".into(),
            window_title: "bash".into(),
            resource_class: "konsole".into(),
            pid: None,
            timestamp: Utc::now(),
            provider: ProviderType::KWinWayland,
        })
        .await
        .unwrap();
    tokio::time::sleep(StdDuration::from_millis(40)).await;
    assert!(!snapshot.read().unwrap().paused);
    assert_eq!(
        snapshot.read().unwrap().active_app.as_deref(),
        Some("org.kde.konsole")
    );

    let _ = shutdown_tx.send(true);
    handle.await.unwrap().unwrap();

    let mut started = Vec::new();
    while let Ok(ev) = event_rx.try_recv() {
        if let EngineEvent::SessionStarted { app_identifier, .. } = ev {
            started.push(app_identifier);
        }
    }
    assert_eq!(started, vec!["firefox", "org.kde.konsole"]);
}

#[test]
fn test_uninstall_daylight_in_dirs() {
    let root = std::env::temp_dir().join(format!("daylight_uninst_{}", Uuid::new_v4()));
    let home = root.join("home");
    let data_home = home.join(".local/share");
    let rt = root.join("runtime");

    // Populate simulated installed files
    std::fs::create_dir_all(home.join(".mozilla/native-messaging-hosts")).unwrap();
    std::fs::write(
        home.join(".mozilla/native-messaging-hosts/org.daylight.browser.json"),
        "{}",
    )
    .unwrap();
    std::fs::create_dir_all(data_home.join("applications")).unwrap();
    std::fs::write(data_home.join("applications/daylight.desktop"), "").unwrap();
    std::fs::create_dir_all(home.join("Desktop")).unwrap();
    std::fs::write(home.join("Desktop/daylight.desktop"), "").unwrap();
    std::fs::create_dir_all(home.join(".local/bin")).unwrap();
    std::fs::write(home.join(".local/bin/daylight-desktop"), "").unwrap();
    std::fs::create_dir_all(data_home.join("daylight")).unwrap();
    std::fs::write(data_home.join("daylight/daylight.db"), "").unwrap();
    std::fs::create_dir_all(rt.join("daylight")).unwrap();

    let removed = uninstall_daylight_in_dirs(
        &home,
        &data_home,
        Some(&rt),
        &UninstallOptions {
            remove_data: true,
            remove_binaries: true,
        },
    );

    assert!(removed.len() >= 6);
    assert!(!home.join("Desktop/daylight.desktop").exists());
    assert!(!home.join(".local/bin/daylight-desktop").exists());
    assert!(!data_home.join("daylight").exists());
    assert!(!rt.join("daylight").exists());

    let _ = std::fs::remove_dir_all(&root);
}

use chrono::{Duration, Utc};
use uuid::Uuid;

use daylight_core::session::interval::{ActivityInterval, IdleInterval, InactivityReason};
use daylight_core::{
    ApplicationSession, Database, PrivacyPreferences, ProviderType, SessionStatus,
    StorageRepository, UserSettings,
};

#[test]
fn test_migrations_and_seeded_data() {
    let db = Database::open_in_memory().expect("Open in-memory DB");
    let conn = db.conn();

    let expected_tables = [
        "application_categories",
        "applications",
        "tracking_providers",
        "application_sessions",
        "activity_intervals",
        "idle_intervals",
        "websites",
        "browser_sessions",
        "website_visits",
        "user_settings",
        "schema_migrations",
    ];

    for table in expected_tables {
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                [table],
                |row| row.get(0),
            )
            .unwrap();
        assert!(exists, "Table '{}' should exist after migration", table);
    }

    let category_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM application_categories", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(category_count, 9);
}

#[test]
fn test_settings_roundtrip() {
    let db = Database::open_in_memory().unwrap();
    let repo = StorageRepository::new(db);

    let defaults = repo.get_settings().unwrap();
    assert_eq!(defaults.idle_threshold_seconds, 60);
    assert!(defaults.tracking_enabled);
    assert_eq!(defaults.theme, "dark");

    let updated = UserSettings {
        idle_threshold_seconds: 120,
        tracking_enabled: false,
        browser_tracking_enabled: true,
        start_on_login: true,
        excluded_applications: vec!["org.kde.kcalc".to_string()],
        privacy_preferences: PrivacyPreferences {
            record_full_url: false,
            exclude_private_browsing: true,
        },
        theme: "light".to_string(),
    };

    repo.update_settings(&updated).unwrap();
    let fetched = repo.get_settings().unwrap();
    assert_eq!(fetched, updated);
}

#[test]
fn test_session_intervals_and_auto_categorization() {
    let db = Database::open_in_memory().unwrap();
    let repo = StorageRepository::new(db.clone());

    let t0 = Utc::now() - Duration::minutes(10);
    let t1 = t0 + Duration::seconds(120);
    let t2 = t1 + Duration::seconds(60);
    let t3 = t2 + Duration::seconds(30);

    let session_id = Uuid::new_v4();
    let session = ApplicationSession {
        id: session_id,
        app_identifier: "org.kde.konsole".to_string(),
        display_name: "Konsole".to_string(),
        executable: Some("/usr/bin/konsole".to_string()),
        icon_name: Some("utilities-terminal".to_string()),
        window_title: "bash".to_string(),
        started_at: t0,
        ended_at: None,
        duration_seconds: 0,
        active_intervals: vec![],
        idle_intervals: vec![],
        provider: ProviderType::KWinWayland,
        status: SessionStatus::Active,
    };

    repo.save_session_start(&session).unwrap();

    let interval1 = ActivityInterval {
        id: Uuid::new_v4(),
        session_id,
        started_at: t0,
        ended_at: t1,
        duration_seconds: 120,
    };
    repo.record_activity_interval(&interval1).unwrap();

    let idle1 = IdleInterval {
        id: Uuid::new_v4(),
        reason: InactivityReason::Idle,
        started_at: t1,
        ended_at: t2,
        duration_seconds: 60,
    };
    repo.record_idle_interval(Some(session_id), &idle1).unwrap();

    let interval2 = ActivityInterval {
        id: Uuid::new_v4(),
        session_id,
        started_at: t2,
        ended_at: t3,
        duration_seconds: 30,
    };
    repo.record_activity_interval(&interval2).unwrap();

    let mut finalized = session;
    finalized.ended_at = Some(t3);
    finalized.duration_seconds = 150;
    finalized.status = SessionStatus::Completed;
    repo.finalize_session(&finalized).unwrap();

    // Verify total active seconds (120 + 30 = 150)
    let total = repo
        .query_total_active_seconds(t0 - Duration::seconds(1), t3 + Duration::seconds(1))
        .unwrap();
    assert_eq!(total, 150);

    // Verify Konsole was auto-categorized under Development
    let cat_name: String = db
        .conn()
        .query_row(
            "SELECT c.name FROM applications a
             JOIN application_categories c ON a.category_id = c.id
             WHERE a.app_identifier = 'org.kde.konsole'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cat_name, "Development");
}

#[test]
fn test_crash_recovery_reconstructs_interrupted_session() {
    let temp_db = std::env::temp_dir().join(format!("daylight_crash_{}.db", Uuid::new_v4()));

    let t0 = Utc::now() - Duration::minutes(5);
    let t1 = t0 + Duration::seconds(90);
    let session_id = Uuid::new_v4();

    // Run 1: Start session, record one interval, and "crash" without finalizing
    {
        let db = Database::open(&temp_db).unwrap();
        let repo = StorageRepository::new(db);

        let session = ApplicationSession {
            id: session_id,
            app_identifier: "firefox".to_string(),
            display_name: "Firefox".to_string(),
            executable: Some("/usr/bin/firefox".to_string()),
            icon_name: None,
            window_title: "Docs".to_string(),
            started_at: t0,
            ended_at: None,
            duration_seconds: 0,
            active_intervals: vec![],
            idle_intervals: vec![],
            provider: ProviderType::KWinWayland,
            status: SessionStatus::Active,
        };
        repo.save_session_start(&session).unwrap();

        repo.record_activity_interval(&ActivityInterval {
            id: Uuid::new_v4(),
            session_id,
            started_at: t0,
            ended_at: t1,
            duration_seconds: 90,
        })
        .unwrap();
    }

    // Run 2: Reopen DB and run crash recovery
    {
        let db = Database::open(&temp_db).unwrap();
        let repo = StorageRepository::new(db.clone());
        let recovered = repo.recover_interrupted_sessions().unwrap();
        assert_eq!(recovered, 1);

        let (status, duration, ended_at): (String, i64, Option<String>) = db
            .conn()
            .query_row(
                "SELECT status, duration_seconds, ended_at FROM application_sessions WHERE id = ?1",
                [session_id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();

        assert_eq!(status, "Interrupted");
        assert_eq!(duration, 90);
        assert_eq!(ended_at, Some(t1.to_rfc3339()));
    }

    let _ = std::fs::remove_file(&temp_db);
}

use chrono::{Duration, Local, Utc};
use uuid::Uuid;

use daylight_core::analytics::AnalyticsEngine;
use daylight_core::browser::CompletedWebsiteVisit;
use daylight_core::session::interval::ActivityInterval;
use daylight_core::{ApplicationSession, Database, ProviderType, SessionStatus, StorageRepository};

#[test]
fn test_categories_rename_and_exclusions() {
    let db = Database::open_in_memory().unwrap();
    let repo = StorageRepository::new(db);

    let categories = repo.list_categories().unwrap();
    assert_eq!(categories.len(), 9);

    let custom = repo.create_category("Research", "#a855f7").unwrap();
    assert_eq!(custom.name, "Research");
    assert!(custom.is_custom);

    let today = Local::now().date_naive();
    let t0 = Utc::now() - Duration::minutes(10);
    let t1 = t0 + Duration::seconds(120);
    let s1 = Uuid::new_v4();

    repo.save_session_start(&ApplicationSession {
        id: s1,
        app_identifier: "org.kde.okular".into(),
        display_name: "Okular".into(),
        executable: None,
        icon_name: None,
        window_title: "paper.pdf".into(),
        started_at: t0,
        ended_at: Some(t1),
        duration_seconds: 120,
        active_intervals: vec![],
        idle_intervals: vec![],
        provider: ProviderType::KWinWayland,
        status: SessionStatus::Completed,
    })
    .unwrap();
    repo.record_activity_interval(&ActivityInterval {
        id: Uuid::new_v4(),
        session_id: s1,
        started_at: t0,
        ended_at: t1,
        duration_seconds: 120,
    })
    .unwrap();
    repo.finalize_session(&ApplicationSession {
        id: s1,
        app_identifier: "org.kde.okular".into(),
        display_name: "Okular".into(),
        executable: None,
        icon_name: None,
        window_title: "paper.pdf".into(),
        started_at: t0,
        ended_at: Some(t1),
        duration_seconds: 120,
        active_intervals: vec![],
        idle_intervals: vec![],
        provider: ProviderType::KWinWayland,
        status: SessionStatus::Completed,
    })
    .unwrap();

    // Assign custom category and rename
    repo.set_application_category("org.kde.okular", custom.id)
        .unwrap();
    repo.rename_application("org.kde.okular", "Okular PDF Reader")
        .unwrap();

    let apps = AnalyticsEngine::new(&repo).list_applications().unwrap();
    assert_eq!(apps[0].display_name, "Okular PDF Reader");
    assert_eq!(apps[0].category_name, "Research");

    // Exclude application -> omitted from dashboard active total
    repo.set_application_excluded("org.kde.okular", true)
        .unwrap();
    let report = AnalyticsEngine::new(&repo)
        .query_dashboard_for_dates(today, today, today)
        .unwrap();
    assert_eq!(report.total_active_seconds, 0);
}

#[test]
fn test_backup_export_and_delete_all_data() {
    let temp_dir = std::env::temp_dir().join(format!("daylight_m7_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let db_path = temp_dir.join("main.db");
    let backup_path = temp_dir.join("backup.db");
    let export_path = temp_dir.join("export.json");

    let db = Database::open(&db_path).unwrap();
    let repo = StorageRepository::new(db);

    let t0 = Utc::now() - Duration::minutes(5);
    let t1 = t0 + Duration::seconds(60);
    let s1 = Uuid::new_v4();
    repo.save_session_start(&ApplicationSession {
        id: s1,
        app_identifier: "firefox".into(),
        display_name: "Firefox".into(),
        executable: None,
        icon_name: None,
        window_title: "Docs".into(),
        started_at: t0,
        ended_at: Some(t1),
        duration_seconds: 60,
        active_intervals: vec![],
        idle_intervals: vec![],
        provider: ProviderType::KWinWayland,
        status: SessionStatus::Completed,
    })
    .unwrap();
    repo.record_website_visit(&CompletedWebsiteVisit {
        id: Uuid::new_v4(),
        browser_session_id: None,
        browser: "firefox".into(),
        domain: "example.com".into(),
        url: Some("https://example.com".into()),
        page_title: "Example".into(),
        started_at: t0,
        ended_at: t1,
        duration_seconds: 60,
    })
    .unwrap();

    // 1. SQLite VACUUM INTO backup
    repo.backup_database(&backup_path).unwrap();
    assert!(backup_path.exists());
    let backup_db = Database::open(&backup_path).unwrap();
    let backup_apps: i64 = backup_db
        .conn()
        .query_row("SELECT COUNT(*) FROM applications", [], |r| r.get(0))
        .unwrap();
    assert_eq!(backup_apps, 1);

    // 2. JSON export
    repo.export_all_json(&export_path).unwrap();
    let json_text = std::fs::read_to_string(&export_path).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(parsed["applications"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["website_visits"].as_array().unwrap().len(), 1);

    // 3. Delete all collected data (preserves categories & settings)
    repo.delete_all_collected_data().unwrap();
    assert!(AnalyticsEngine::new(&repo)
        .list_applications()
        .unwrap()
        .is_empty());
    assert!(AnalyticsEngine::new(&repo)
        .list_websites()
        .unwrap()
        .is_empty());
    assert_eq!(repo.list_categories().unwrap().len(), 9);
    assert_eq!(repo.get_settings().unwrap().idle_threshold_seconds, 60);

    let _ = std::fs::remove_dir_all(&temp_dir);
}

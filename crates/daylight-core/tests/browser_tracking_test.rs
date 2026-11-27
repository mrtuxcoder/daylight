use chrono::{Duration, Utc};
use std::io::Cursor;
use std::time::{Duration as StdDuration, Instant};
use uuid::Uuid;

use daylight_core::browser::{
    read_native_message, sanitize_url, write_native_message, BrowserEvent, BrowserTracker,
};
use daylight_core::session::interval::ActivityInterval;
use daylight_core::{
    ApplicationSession, Database, PrivacyPreferences, ProviderType, SessionStatus,
    StorageRepository, TimePoint,
};

#[test]
fn test_tab_switching_and_background_tab_exclusion() {
    let mut tracker = BrowserTracker::new("firefox", PrivacyPreferences::default());
    let t0_mono = Instant::now();
    let t0_wall = Utc::now();

    // 1. Activate Tab 1 (github.com)
    let u1 = tracker.process_event(
        &BrowserEvent::TabActivated {
            browser: "firefox".into(),
            tab_id: 1,
            window_id: 10,
            url: "https://github.com/rust-lang/rust".into(),
            title: "rust-lang/rust".into(),
            is_incognito: false,
            timestamp: Some(t0_wall),
        },
        TimePoint {
            wall: t0_wall,
            mono: t0_mono,
        },
    );
    assert!(u1.finalized_visit.is_none());
    assert_eq!(tracker.current_domain(), Some("github.com"));

    // 2. Background tab finishes loading (is_active_in_window = false) -> MUST BE IGNORED
    let t_bg = TimePoint {
        wall: t0_wall + Duration::seconds(10),
        mono: t0_mono + StdDuration::from_secs(10),
    };
    let u_bg = tracker.process_event(
        &BrowserEvent::TabUpdated {
            browser: "firefox".into(),
            tab_id: 2,
            window_id: 10,
            url: "https://reddit.com".into(),
            title: "Reddit".into(),
            is_incognito: false,
            is_active_in_window: false,
            timestamp: Some(t_bg.wall),
        },
        t_bg,
    );
    assert!(u_bg.finalized_visit.is_none());
    assert_eq!(tracker.current_domain(), Some("github.com"));

    // 3. Switch to Tab 2 after 30s -> finalizes github.com with 30s
    let t1 = TimePoint {
        wall: t0_wall + Duration::seconds(30),
        mono: t0_mono + StdDuration::from_secs(30),
    };
    let u2 = tracker.process_event(
        &BrowserEvent::TabActivated {
            browser: "firefox".into(),
            tab_id: 2,
            window_id: 10,
            url: "https://youtube.com/watch?v=123".into(),
            title: "YouTube".into(),
            is_incognito: false,
            timestamp: Some(t1.wall),
        },
        t1,
    );
    let github_visit = u2.finalized_visit.expect("github.com visit finalized");
    assert_eq!(github_visit.domain, "github.com");
    assert_eq!(github_visit.duration_seconds, 30);
    assert_eq!(
        github_visit.url.as_deref(),
        Some("https://github.com/rust-lang/rust")
    );
}

#[test]
fn test_browser_focus_loss_and_incognito_exclusion() {
    let mut tracker = BrowserTracker::new("firefox", PrivacyPreferences::default());
    let t0_mono = Instant::now();
    let t0_wall = Utc::now();

    tracker.process_event(
        &BrowserEvent::TabActivated {
            browser: "firefox".into(),
            tab_id: 1,
            window_id: 1,
            url: "https://news.ycombinator.com".into(),
            title: "Hacker News".into(),
            is_incognito: false,
            timestamp: None,
        },
        TimePoint {
            wall: t0_wall,
            mono: t0_mono,
        },
    );

    // Lose focus after 20s
    let t1 = TimePoint {
        wall: t0_wall + Duration::seconds(20),
        mono: t0_mono + StdDuration::from_secs(20),
    };
    let u_blur = tracker.process_event(
        &BrowserEvent::FocusChanged {
            browser: "firefox".into(),
            is_focused: false,
            timestamp: None,
        },
        t1,
    );
    assert_eq!(u_blur.finalized_visit.unwrap().duration_seconds, 20);
    assert!(!tracker.is_focused());
    assert!(tracker.current_domain().is_none());

    // Regain focus in an incognito tab -> MUST NOT RECORD
    let t2 = TimePoint {
        wall: t0_wall + Duration::seconds(50),
        mono: t0_mono + StdDuration::from_secs(50),
    };
    tracker.process_event(
        &BrowserEvent::FocusChanged {
            browser: "firefox".into(),
            is_focused: true,
            timestamp: None,
        },
        t2,
    );
    tracker.process_event(
        &BrowserEvent::TabActivated {
            browser: "firefox".into(),
            tab_id: 99,
            window_id: 2,
            url: "https://private-bank.example.com".into(),
            title: "Private".into(),
            is_incognito: true,
            timestamp: None,
        },
        t2,
    );
    assert!(tracker.current_domain().is_none());
}

#[test]
fn test_url_privacy_and_credential_stripping() {
    assert_eq!(
        sanitize_url("https://user:secret@example.com/path?q=1", true),
        Some((
            "example.com".to_string(),
            Some("https://example.com/path?q=1".to_string())
        ))
    );
    assert_eq!(
        sanitize_url("https://example.com/path?q=1", false),
        Some(("example.com".to_string(), None))
    );
    assert_eq!(sanitize_url("about:config", true), None);
    assert_eq!(sanitize_url("moz-extension://uuid/popup.html", true), None);
}

#[test]
fn test_nested_browser_accounting_in_sqlite() {
    // Example from spec:
    // Firefox app usage: 120 minutes (7200s)
    // YouTube inside Firefox: 45 minutes (2700s)
    // GitHub inside Firefox: 30 minutes (1800s)
    // Total computer usage MUST remain 120 minutes (7200s), NOT 195 minutes!
    let db = Database::open_in_memory().unwrap();
    let repo = StorageRepository::new(db);

    let t0 = Utc::now() - Duration::minutes(120);
    let t_end = t0 + Duration::minutes(120);
    let app_session_id = Uuid::new_v4();

    repo.save_session_start(&ApplicationSession {
        id: app_session_id,
        app_identifier: "firefox".into(),
        display_name: "Firefox".into(),
        executable: Some("/usr/bin/firefox".into()),
        icon_name: None,
        window_title: "Firefox".into(),
        started_at: t0,
        ended_at: Some(t_end),
        duration_seconds: 7200,
        active_intervals: vec![],
        idle_intervals: vec![],
        provider: ProviderType::KWinWayland,
        status: SessionStatus::Completed,
    })
    .unwrap();

    repo.record_activity_interval(&ActivityInterval {
        id: Uuid::new_v4(),
        session_id: app_session_id,
        started_at: t0,
        ended_at: t_end,
        duration_seconds: 7200,
    })
    .unwrap();

    let mut tracker = BrowserTracker::new("firefox", PrivacyPreferences::default());
    let mono0 = Instant::now();
    tracker.process_event(
        &BrowserEvent::TabActivated {
            browser: "firefox".into(),
            tab_id: 1,
            window_id: 1,
            url: "https://youtube.com".into(),
            title: "YouTube".into(),
            is_incognito: false,
            timestamp: None,
        },
        TimePoint {
            wall: t0,
            mono: mono0,
        },
    );
    let yt = tracker
        .process_event(
            &BrowserEvent::TabActivated {
                browser: "firefox".into(),
                tab_id: 2,
                window_id: 1,
                url: "https://github.com".into(),
                title: "GitHub".into(),
                is_incognito: false,
                timestamp: None,
            },
            TimePoint {
                wall: t0 + Duration::minutes(45),
                mono: mono0 + StdDuration::from_secs(45 * 60),
            },
        )
        .finalized_visit
        .unwrap();
    let gh = tracker
        .finalize(TimePoint {
            wall: t0 + Duration::minutes(75),
            mono: mono0 + StdDuration::from_secs(75 * 60),
        })
        .unwrap();

    repo.record_website_visit(&yt).unwrap();
    repo.record_website_visit(&gh).unwrap();

    let total_screen_time = repo
        .query_total_active_seconds(t0 - Duration::seconds(1), t_end + Duration::seconds(1))
        .unwrap();
    let website_time = repo
        .query_website_seconds(t0 - Duration::seconds(1), t_end + Duration::seconds(1))
        .unwrap();

    assert_eq!(total_screen_time, 7200);
    assert_eq!(website_time, 2700 + 1800);
}

#[test]
fn test_native_messaging_framing_roundtrip() {
    let payload = br#"{"type":"heartbeat","browser":"firefox"}"#;
    let mut buf = Vec::new();
    write_native_message(&mut buf, payload).unwrap();

    let mut cursor = Cursor::new(buf);
    let read_back = read_native_message(&mut cursor).unwrap().unwrap();
    assert_eq!(read_back, payload);
}

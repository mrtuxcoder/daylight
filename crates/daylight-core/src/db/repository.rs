use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use tracing::{debug, info};
use uuid::Uuid;

use crate::browser::CompletedWebsiteVisit;
use crate::db::Database;
use crate::error::Result;
use crate::session::interval::{ActivityInterval, IdleInterval, InactivityReason};
use crate::session::{ApplicationSession, SessionStatus};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CategoryItem {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrivacyPreferences {
    pub record_full_url: bool,
    pub exclude_private_browsing: bool,
}

impl Default for PrivacyPreferences {
    fn default() -> Self {
        Self {
            record_full_url: true,
            exclude_private_browsing: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserSettings {
    pub idle_threshold_seconds: u64,
    pub tracking_enabled: bool,
    pub browser_tracking_enabled: bool,
    pub start_on_login: bool,
    pub excluded_applications: Vec<String>,
    pub privacy_preferences: PrivacyPreferences,
    pub theme: String,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            idle_threshold_seconds: 60,
            tracking_enabled: true,
            browser_tracking_enabled: true,
            start_on_login: false,
            excluded_applications: Vec::new(),
            privacy_preferences: PrivacyPreferences::default(),
            theme: "dark".to_string(),
        }
    }
}

#[derive(Clone)]
pub struct StorageRepository {
    db: Database,
}

impl StorageRepository {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn db(&self) -> &Database {
        &self.db
    }

    pub fn upsert_tracking_provider(
        &self,
        name: &str,
        display_name: &str,
        is_active: bool,
    ) -> Result<()> {
        let conn = self.db.conn();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO tracking_providers (name, display_name, is_active, last_seen_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(name) DO UPDATE SET
                display_name = excluded.display_name,
                is_active = excluded.is_active,
                last_seen_at = excluded.last_seen_at",
            params![name, display_name, is_active as i64, now],
        )?;
        Ok(())
    }

    pub fn upsert_application(
        &self,
        app_identifier: &str,
        display_name: &str,
        executable: Option<&str>,
        icon_path: Option<&str>,
    ) -> Result<i64> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let app_id =
            Self::upsert_application_tx(&tx, app_identifier, display_name, executable, icon_path)?;
        tx.commit()?;
        Ok(app_id)
    }

    fn upsert_application_tx(
        tx: &rusqlite::Transaction<'_>,
        app_identifier: &str,
        display_name: &str,
        executable: Option<&str>,
        icon_path: Option<&str>,
    ) -> Result<i64> {
        if let Some(id) = tx
            .query_row(
                "SELECT id FROM applications WHERE app_identifier = ?1",
                [app_identifier],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
        {
            tx.execute(
                "UPDATE applications
                 SET executable = COALESCE(executable, ?1),
                     icon_path = COALESCE(icon_path, ?2)
                 WHERE id = ?3",
                params![executable, icon_path, id],
            )?;
            return Ok(id);
        }

        let category_name = infer_category_name(app_identifier);
        let category_id: Option<i64> = tx
            .query_row(
                "SELECT id FROM application_categories WHERE name = ?1",
                [category_name],
                |row| row.get(0),
            )
            .optional()?;

        tx.execute(
            "INSERT INTO applications (app_identifier, display_name, executable, icon_path, category_id)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![app_identifier, display_name, executable, icon_path, category_id],
        )?;
        Ok(tx.last_insert_rowid())
    }

    pub fn save_session_start(&self, session: &ApplicationSession) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;

        let app_id = Self::upsert_application_tx(
            &tx,
            &session.app_identifier,
            &session.display_name,
            session.executable.as_deref(),
            session.icon_name.as_deref(),
        )?;

        tx.execute(
            "INSERT OR IGNORE INTO application_sessions
             (id, application_id, window_title, started_at, ended_at, duration_seconds, provider, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                session.id.to_string(),
                app_id,
                session.window_title,
                session.started_at.to_rfc3339(),
                session.ended_at.map(|dt| dt.to_rfc3339()),
                session.duration_seconds as i64,
                format!("{:?}", session.provider),
                status_to_str(session.status),
            ],
        )?;

        tx.commit()?;
        Ok(())
    }

    pub fn update_session_title(&self, session_id: Uuid, window_title: &str) -> Result<()> {
        let conn = self.db.conn();
        conn.execute(
            "UPDATE application_sessions SET window_title = ?1 WHERE id = ?2",
            params![window_title, session_id.to_string()],
        )?;
        Ok(())
    }

    pub fn update_session_status(&self, session_id: Uuid, status: SessionStatus) -> Result<()> {
        let conn = self.db.conn();
        conn.execute(
            "UPDATE application_sessions SET status = ?1 WHERE id = ?2",
            params![status_to_str(status), session_id.to_string()],
        )?;
        Ok(())
    }

    pub fn record_activity_interval(&self, interval: &ActivityInterval) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;

        tx.execute(
            "INSERT OR IGNORE INTO activity_intervals (id, session_id, started_at, ended_at, duration_seconds)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                interval.id.to_string(),
                interval.session_id.to_string(),
                interval.started_at.to_rfc3339(),
                interval.ended_at.to_rfc3339(),
                interval.duration_seconds as i64,
            ],
        )?;

        tx.execute(
            "UPDATE application_sessions
             SET duration_seconds = (
                 SELECT COALESCE(SUM(duration_seconds), 0)
                 FROM activity_intervals
                 WHERE session_id = ?1
             )
             WHERE id = ?1",
            params![interval.session_id.to_string()],
        )?;

        tx.commit()?;
        Ok(())
    }

    pub fn record_idle_interval(
        &self,
        session_id: Option<Uuid>,
        idle: &IdleInterval,
    ) -> Result<()> {
        let conn = self.db.conn();
        conn.execute(
            "INSERT OR IGNORE INTO idle_intervals (id, session_id, reason, started_at, ended_at, duration_seconds)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                idle.id.to_string(),
                session_id.map(|id| id.to_string()),
                reason_to_str(&idle.reason),
                idle.started_at.to_rfc3339(),
                idle.ended_at.to_rfc3339(),
                idle.duration_seconds as i64,
            ],
        )?;
        Ok(())
    }

    pub fn finalize_session(&self, session: &ApplicationSession) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;

        let app_id = Self::upsert_application_tx(
            &tx,
            &session.app_identifier,
            &session.display_name,
            session.executable.as_deref(),
            session.icon_name.as_deref(),
        )?;

        let ended_at = session.ended_at.unwrap_or_else(Utc::now).to_rfc3339();

        tx.execute(
            "INSERT INTO application_sessions
             (id, application_id, window_title, started_at, ended_at, duration_seconds, provider, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                window_title = excluded.window_title,
                ended_at = excluded.ended_at,
                duration_seconds = excluded.duration_seconds,
                status = excluded.status",
            params![
                session.id.to_string(),
                app_id,
                session.window_title,
                session.started_at.to_rfc3339(),
                ended_at,
                session.duration_seconds as i64,
                format!("{:?}", session.provider),
                status_to_str(session.status),
            ],
        )?;

        for interval in &session.active_intervals {
            tx.execute(
                "INSERT OR IGNORE INTO activity_intervals (id, session_id, started_at, ended_at, duration_seconds)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    interval.id.to_string(),
                    session.id.to_string(),
                    interval.started_at.to_rfc3339(),
                    interval.ended_at.to_rfc3339(),
                    interval.duration_seconds as i64,
                ],
            )?;
        }

        for idle in &session.idle_intervals {
            tx.execute(
                "INSERT OR IGNORE INTO idle_intervals (id, session_id, reason, started_at, ended_at, duration_seconds)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    idle.id.to_string(),
                    session.id.to_string(),
                    reason_to_str(&idle.reason),
                    idle.started_at.to_rfc3339(),
                    idle.ended_at.to_rfc3339(),
                    idle.duration_seconds as i64,
                ],
            )?;
        }

        tx.commit()?;
        debug!(
            "Persisted finalized session {} ({}, {}s)",
            session.id, session.app_identifier, session.duration_seconds
        );
        Ok(())
    }

    /// Crash recovery: finds any sessions left open (`ended_at IS NULL`) from an unexpected shutdown,
    /// closes them at their last recorded interval boundary, and marks them `Interrupted`.
    pub fn recover_interrupted_sessions(&self) -> Result<usize> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;

        let mut stmt =
            tx.prepare("SELECT id, started_at FROM application_sessions WHERE ended_at IS NULL")?;
        let orphaned: Vec<(String, String)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(stmt);

        let count = orphaned.len();
        for (session_id, started_at) in orphaned {
            let (max_end, total_dur): (Option<String>, i64) = tx.query_row(
                "SELECT MAX(ended_at), COALESCE(SUM(duration_seconds), 0)
                 FROM activity_intervals WHERE session_id = ?1",
                [&session_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;

            let recovered_end = max_end.unwrap_or(started_at);
            tx.execute(
                "UPDATE application_sessions
                 SET ended_at = ?1, duration_seconds = ?2, status = 'Interrupted'
                 WHERE id = ?3",
                params![recovered_end, total_dur, session_id],
            )?;
        }

        tx.commit()?;
        if count > 0 {
            info!(
                "Recovered {} interrupted session(s) from previous run",
                count
            );
        }
        Ok(count)
    }

    pub fn get_settings(&self) -> Result<UserSettings> {
        let conn = self.db.conn();
        let row = conn.query_row(
            "SELECT idle_threshold_seconds, tracking_enabled, browser_tracking_enabled,
                    start_on_login, excluded_applications, privacy_preferences, theme
             FROM user_settings WHERE id = 1",
            [],
            |r| {
                let idle: i64 = r.get(0)?;
                let tracking: i64 = r.get(1)?;
                let browser: i64 = r.get(2)?;
                let autostart: i64 = r.get(3)?;
                let excluded_json: String = r.get(4)?;
                let privacy_json: String = r.get(5)?;
                let theme: String = r.get(6)?;
                Ok((
                    idle,
                    tracking,
                    browser,
                    autostart,
                    excluded_json,
                    privacy_json,
                    theme,
                ))
            },
        )?;

        Ok(UserSettings {
            idle_threshold_seconds: row.0.max(5) as u64,
            tracking_enabled: row.1 != 0,
            browser_tracking_enabled: row.2 != 0,
            start_on_login: row.3 != 0,
            excluded_applications: serde_json::from_str(&row.4).unwrap_or_default(),
            privacy_preferences: serde_json::from_str(&row.5).unwrap_or_default(),
            theme: row.6,
        })
    }

    pub fn update_settings(&self, settings: &UserSettings) -> Result<()> {
        let conn = self.db.conn();
        let excluded_json = serde_json::to_string(&settings.excluded_applications)?;
        let privacy_json = serde_json::to_string(&settings.privacy_preferences)?;
        let now = Utc::now().to_rfc3339();

        conn.execute(
            "UPDATE user_settings SET
                idle_threshold_seconds = ?1,
                tracking_enabled = ?2,
                browser_tracking_enabled = ?3,
                start_on_login = ?4,
                excluded_applications = ?5,
                privacy_preferences = ?6,
                theme = ?7,
                updated_at = ?8
             WHERE id = 1",
            params![
                settings.idle_threshold_seconds as i64,
                settings.tracking_enabled as i64,
                settings.browser_tracking_enabled as i64,
                settings.start_on_login as i64,
                excluded_json,
                privacy_json,
                settings.theme,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn is_application_excluded(&self, app_identifier: &str) -> Result<bool> {
        let conn = self.db.conn();
        let excluded: Option<i64> = conn
            .query_row(
                "SELECT is_excluded FROM applications WHERE app_identifier = ?1",
                [app_identifier],
                |row| row.get(0),
            )
            .optional()?;
        Ok(excluded.unwrap_or(0) != 0)
    }

    /// Query total active seconds between [start, end) directly from raw `activity_intervals`.
    /// Note: Browser website visits are nested inside browser app intervals and are NEVER added here.
    pub fn query_total_active_seconds(
        &self,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> Result<u64> {
        let conn = self.db.conn();
        let total: i64 = conn.query_row(
            "SELECT COALESCE(SUM(ai.duration_seconds), 0)
             FROM activity_intervals ai
             JOIN application_sessions s ON ai.session_id = s.id
             JOIN applications a ON s.application_id = a.id
             WHERE a.is_excluded = 0
               AND ai.started_at >= ?1
               AND ai.started_at < ?2",
            params![start.to_rfc3339(), end.to_rfc3339()],
            |row| row.get(0),
        )?;
        Ok(total.max(0) as u64)
    }

    pub fn record_website_visit(&self, visit: &CompletedWebsiteVisit) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;

        tx.execute(
            "INSERT OR IGNORE INTO websites (domain) VALUES (?1)",
            params![visit.domain],
        )?;

        let (website_id, is_excluded): (i64, i64) = tx.query_row(
            "SELECT id, is_excluded FROM websites WHERE domain = ?1",
            [&visit.domain],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;

        if is_excluded != 0 {
            tx.commit()?;
            return Ok(());
        }

        if let Some(session_id) = visit.browser_session_id {
            tx.execute(
                "INSERT OR IGNORE INTO browser_sessions (id, browser, started_at, is_focused)
                 VALUES (?1, ?2, ?3, 1)",
                params![
                    session_id.to_string(),
                    visit.browser,
                    visit.started_at.to_rfc3339(),
                ],
            )?;
            tx.execute(
                "UPDATE browser_sessions SET ended_at = ?1 WHERE id = ?2",
                params![visit.ended_at.to_rfc3339(), session_id.to_string()],
            )?;
        }

        tx.execute(
            "INSERT OR IGNORE INTO website_visits
             (id, website_id, browser_session_id, browser, domain, url, page_title, started_at, ended_at, duration_seconds)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                visit.id.to_string(),
                website_id,
                visit.browser_session_id.map(|id| id.to_string()),
                visit.browser,
                visit.domain,
                visit.url,
                visit.page_title,
                visit.started_at.to_rfc3339(),
                visit.ended_at.to_rfc3339(),
                visit.duration_seconds as i64,
            ],
        )?;

        tx.commit()?;
        Ok(())
    }

    pub fn query_website_seconds(&self, start: DateTime<Utc>, end: DateTime<Utc>) -> Result<u64> {
        let conn = self.db.conn();
        let total: i64 = conn.query_row(
            "SELECT COALESCE(SUM(wv.duration_seconds), 0)
             FROM website_visits wv
             JOIN websites w ON wv.website_id = w.id
             WHERE w.is_excluded = 0
               AND wv.started_at >= ?1
               AND wv.started_at < ?2",
            params![start.to_rfc3339(), end.to_rfc3339()],
            |row| row.get(0),
        )?;
        Ok(total.max(0) as u64)
    }

    pub fn list_categories(&self) -> Result<Vec<CategoryItem>> {
        let conn = self.db.conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, color, is_custom FROM application_categories ORDER BY is_custom ASC, id ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(CategoryItem {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    color: r.get(2)?,
                    is_custom: r.get::<_, i64>(3)? != 0,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn create_category(&self, name: &str, color: &str) -> Result<CategoryItem> {
        let trimmed = name.trim();
        let conn = self.db.conn();
        conn.execute(
            "INSERT INTO application_categories (name, color, is_custom) VALUES (?1, ?2, 1)",
            params![trimmed, color],
        )?;
        let id = conn.last_insert_rowid();
        Ok(CategoryItem {
            id,
            name: trimmed.to_string(),
            color: color.to_string(),
            is_custom: true,
        })
    }

    pub fn set_application_category(&self, app_identifier: &str, category_id: i64) -> Result<()> {
        let conn = self.db.conn();
        conn.execute(
            "UPDATE applications SET category_id = ?1 WHERE app_identifier = ?2",
            params![category_id, app_identifier],
        )?;
        Ok(())
    }

    pub fn rename_application(&self, app_identifier: &str, display_name: &str) -> Result<()> {
        let conn = self.db.conn();
        conn.execute(
            "UPDATE applications SET display_name = ?1 WHERE app_identifier = ?2",
            params![display_name.trim(), app_identifier],
        )?;
        Ok(())
    }

    pub fn set_application_excluded(&self, app_identifier: &str, excluded: bool) -> Result<()> {
        let conn = self.db.conn();
        conn.execute(
            "UPDATE applications SET is_excluded = ?1 WHERE app_identifier = ?2",
            params![excluded as i64, app_identifier],
        )?;
        Ok(())
    }

    pub fn set_website_excluded(&self, domain: &str, excluded: bool) -> Result<()> {
        let conn = self.db.conn();
        conn.execute(
            "UPDATE websites SET is_excluded = ?1 WHERE domain = ?2",
            params![excluded as i64, domain],
        )?;
        Ok(())
    }

    /// Creates a consistent SQLite database backup using `VACUUM INTO`.
    pub fn backup_database(&self, dest_path: &std::path::Path) -> Result<String> {
        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if dest_path.exists() {
            std::fs::remove_file(dest_path)?;
        }
        let dest_str = dest_path.to_string_lossy().into_owned();
        let conn = self.db.conn();
        conn.execute("VACUUM INTO ?1", [&dest_str])?;
        Ok(dest_str)
    }

    /// Exports all collected activity data and settings to a JSON file.
    pub fn export_all_json(&self, dest_path: &std::path::Path) -> Result<String> {
        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let settings = self.get_settings()?;
        let categories = self.list_categories()?;

        let conn = self.db.conn();
        let mut apps_stmt = conn.prepare(
            "SELECT app_identifier, display_name, executable, category_id, is_excluded, created_at FROM applications",
        )?;
        let apps: Vec<serde_json::Value> = apps_stmt
            .query_map([], |r| {
                Ok(serde_json::json!({
                    "app_identifier": r.get::<_, String>(0)?,
                    "display_name": r.get::<_, String>(1)?,
                    "executable": r.get::<_, Option<String>>(2)?,
                    "category_id": r.get::<_, Option<i64>>(3)?,
                    "is_excluded": r.get::<_, i64>(4)? != 0,
                    "created_at": r.get::<_, String>(5)?,
                }))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut sess_stmt = conn.prepare(
            "SELECT s.id, a.app_identifier, s.window_title, s.started_at, s.ended_at, s.duration_seconds, s.provider, s.status
             FROM application_sessions s
             JOIN applications a ON s.application_id = a.id
             ORDER BY s.started_at ASC",
        )?;
        let sessions: Vec<serde_json::Value> = sess_stmt
            .query_map([], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "app_identifier": r.get::<_, String>(1)?,
                    "window_title": r.get::<_, String>(2)?,
                    "started_at": r.get::<_, String>(3)?,
                    "ended_at": r.get::<_, Option<String>>(4)?,
                    "duration_seconds": r.get::<_, i64>(5)?,
                    "provider": r.get::<_, String>(6)?,
                    "status": r.get::<_, String>(7)?,
                }))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut web_stmt = conn.prepare(
            "SELECT id, browser, domain, url, page_title, started_at, ended_at, duration_seconds
             FROM website_visits ORDER BY started_at ASC",
        )?;
        let visits: Vec<serde_json::Value> = web_stmt
            .query_map([], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "browser": r.get::<_, String>(1)?,
                    "domain": r.get::<_, String>(2)?,
                    "url": r.get::<_, Option<String>>(3)?,
                    "page_title": r.get::<_, String>(4)?,
                    "started_at": r.get::<_, String>(5)?,
                    "ended_at": r.get::<_, Option<String>>(6)?,
                    "duration_seconds": r.get::<_, i64>(7)?,
                }))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let export_doc = serde_json::json!({
            "exported_at": Utc::now().to_rfc3339(),
            "version": "0.1.0",
            "settings": settings,
            "categories": categories,
            "applications": apps,
            "application_sessions": sessions,
            "website_visits": visits,
        });

        std::fs::write(dest_path, serde_json::to_string_pretty(&export_doc)?)?;
        Ok(dest_path.to_string_lossy().into_owned())
    }

    /// Transactionally deletes all collected tracking data while preserving schema and user settings.
    pub fn delete_all_collected_data(&self) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        tx.execute_batch(
            "DELETE FROM activity_intervals;
             DELETE FROM idle_intervals;
             DELETE FROM application_sessions;
             DELETE FROM applications;
             DELETE FROM website_visits;
             DELETE FROM browser_sessions;
             DELETE FROM websites;",
        )?;
        tx.commit()?;
        info!("Deleted all collected activity data from SQLite database");
        Ok(())
    }
}

fn status_to_str(status: SessionStatus) -> &'static str {
    match status {
        SessionStatus::Active => "Active",
        SessionStatus::Paused => "Paused",
        SessionStatus::Completed => "Completed",
        SessionStatus::Interrupted => "Interrupted",
    }
}

fn reason_to_str(reason: &InactivityReason) -> &'static str {
    match reason {
        InactivityReason::Idle => "Idle",
        InactivityReason::Locked => "Locked",
        InactivityReason::Suspended => "Suspended",
    }
}

/// Basic heuristic auto-categorization for newly discovered applications.
/// Users can always override these categories in Settings / Applications.
pub fn infer_category_name(app_identifier: &str) -> &'static str {
    let lower = app_identifier.to_lowercase();
    if lower.contains("code")
        || lower.contains("antigravity")
        || lower.contains("konsole")
        || lower.contains("alacritty")
        || lower.contains("kitty")
        || lower.contains("wezterm")
        || lower.contains("terminal")
        || lower.contains("nvim")
        || lower.contains("jetbrains")
        || lower.contains("rustrover")
        || lower.contains("intellij")
        || lower.contains("git")
    {
        "Development"
    } else if lower.contains("slack")
        || lower.contains("discord")
        || lower.contains("whatsie")
        || lower.contains("telegram")
        || lower.contains("signal")
        || lower.contains("thunderbird")
        || lower.contains("zoom")
        || lower.contains("teams")
    {
        "Communication"
    } else if lower.contains("libreoffice")
        || lower.contains("obsidian")
        || lower.contains("notion")
        || lower.contains("kwrite")
        || lower.contains("kate")
        || lower.contains("okular")
        || lower.contains("firefox")
        || lower.contains("chromium")
        || lower.contains("chrome")
    {
        "Productivity"
    } else if lower.contains("gimp")
        || lower.contains("inkscape")
        || lower.contains("blender")
        || lower.contains("krita")
        || lower.contains("figma")
    {
        "Design"
    } else if lower.contains("vlc")
        || lower.contains("mpv")
        || lower.contains("spotify")
        || lower.contains("steam")
        || lower.contains("lutris")
    {
        "Entertainment"
    } else if lower.contains("systemsettings")
        || lower.contains("dolphin")
        || lower.contains("plasma")
        || lower.contains("discover")
        || lower.contains("monitor")
    {
        "System"
    } else if lower.contains("kcalc") || lower.contains("spectacle") || lower.contains("ark") {
        "Utilities"
    } else {
        "Other"
    }
}

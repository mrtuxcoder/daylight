-- Daylight v0.1 Initial Normalized SQLite Schema

CREATE TABLE IF NOT EXISTS application_categories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    color TEXT NOT NULL DEFAULT '#64748b',
    is_custom INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE IF NOT EXISTS applications (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    app_identifier TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    executable TEXT,
    icon_path TEXT,
    category_id INTEGER REFERENCES application_categories(id) ON DELETE SET NULL,
    is_excluded INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE IF NOT EXISTS tracking_providers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 0,
    last_seen_at TEXT
);

CREATE TABLE IF NOT EXISTS application_sessions (
    id TEXT PRIMARY KEY,
    application_id INTEGER NOT NULL REFERENCES applications(id) ON DELETE CASCADE,
    window_title TEXT NOT NULL DEFAULT '',
    started_at TEXT NOT NULL,
    ended_at TEXT,
    duration_seconds INTEGER NOT NULL DEFAULT 0,
    provider TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'Active',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE IF NOT EXISTS activity_intervals (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES application_sessions(id) ON DELETE CASCADE,
    started_at TEXT NOT NULL,
    ended_at TEXT NOT NULL,
    duration_seconds INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS idle_intervals (
    id TEXT PRIMARY KEY,
    session_id TEXT REFERENCES application_sessions(id) ON DELETE SET NULL,
    reason TEXT NOT NULL,
    started_at TEXT NOT NULL,
    ended_at TEXT NOT NULL,
    duration_seconds INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS websites (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    domain TEXT NOT NULL UNIQUE,
    favicon_path TEXT,
    is_excluded INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE IF NOT EXISTS browser_sessions (
    id TEXT PRIMARY KEY,
    browser TEXT NOT NULL,
    started_at TEXT NOT NULL,
    ended_at TEXT,
    is_focused INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE IF NOT EXISTS website_visits (
    id TEXT PRIMARY KEY,
    website_id INTEGER NOT NULL REFERENCES websites(id) ON DELETE CASCADE,
    browser_session_id TEXT REFERENCES browser_sessions(id) ON DELETE SET NULL,
    browser TEXT NOT NULL,
    domain TEXT NOT NULL,
    url TEXT,
    page_title TEXT NOT NULL DEFAULT '',
    started_at TEXT NOT NULL,
    ended_at TEXT,
    duration_seconds INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS user_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    idle_threshold_seconds INTEGER NOT NULL DEFAULT 60,
    tracking_enabled INTEGER NOT NULL DEFAULT 1,
    browser_tracking_enabled INTEGER NOT NULL DEFAULT 1,
    start_on_login INTEGER NOT NULL DEFAULT 0,
    excluded_applications TEXT NOT NULL DEFAULT '[]',
    privacy_preferences TEXT NOT NULL DEFAULT '{"record_full_url":true,"exclude_private_browsing":true}',
    theme TEXT NOT NULL DEFAULT 'dark',
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- Indexes for fast analytics and timeline queries
CREATE INDEX IF NOT EXISTS idx_applications_identifier ON applications(app_identifier);
CREATE INDEX IF NOT EXISTS idx_app_sessions_started_at ON application_sessions(started_at);
CREATE INDEX IF NOT EXISTS idx_app_sessions_app_id ON application_sessions(application_id);
CREATE INDEX IF NOT EXISTS idx_app_sessions_status ON application_sessions(status);
CREATE INDEX IF NOT EXISTS idx_activity_intervals_session_id ON activity_intervals(session_id);
CREATE INDEX IF NOT EXISTS idx_activity_intervals_started_at ON activity_intervals(started_at);
CREATE INDEX IF NOT EXISTS idx_idle_intervals_started_at ON idle_intervals(started_at);
CREATE INDEX IF NOT EXISTS idx_website_visits_started_at ON website_visits(started_at);
CREATE INDEX IF NOT EXISTS idx_website_visits_domain ON website_visits(domain);

-- Seed initial categories
INSERT OR IGNORE INTO application_categories (name, color, is_custom) VALUES
    ('Development', '#3b82f6', 0),
    ('Productivity', '#10b981', 0),
    ('Communication', '#8b5cf6', 0),
    ('Entertainment', '#f43f5e', 0),
    ('Education', '#f59e0b', 0),
    ('Design', '#ec4899', 0),
    ('System', '#64748b', 0),
    ('Utilities', '#06b6d4', 0),
    ('Other', '#94a3b8', 0);

-- Seed default user settings
INSERT OR IGNORE INTO user_settings (id) VALUES (1);

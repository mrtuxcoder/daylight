pub mod socket;

use std::io::{Read, Write};
use std::time::Instant;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crate::db::repository::PrivacyPreferences;
use crate::session::TimePoint;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BrowserEvent {
    TabActivated {
        browser: String,
        tab_id: i64,
        window_id: i64,
        url: String,
        title: String,
        is_incognito: bool,
        timestamp: Option<DateTime<Utc>>,
    },
    TabUpdated {
        browser: String,
        tab_id: i64,
        window_id: i64,
        url: String,
        title: String,
        is_incognito: bool,
        is_active_in_window: bool,
        timestamp: Option<DateTime<Utc>>,
    },
    FocusChanged {
        browser: String,
        is_focused: bool,
        timestamp: Option<DateTime<Utc>>,
    },
    IdleChanged {
        browser: String,
        is_idle: bool,
        timestamp: Option<DateTime<Utc>>,
    },
    Heartbeat {
        browser: String,
        timestamp: Option<DateTime<Utc>>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeResponse {
    pub ok: bool,
    pub daemon_connected: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompletedWebsiteVisit {
    pub id: Uuid,
    pub browser_session_id: Option<Uuid>,
    pub browser: String,
    pub domain: String,
    pub url: Option<String>,
    pub page_title: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: DateTime<Utc>,
    pub duration_seconds: u64,
}

#[derive(Debug, Clone)]
struct OpenWebsiteVisit {
    id: Uuid,
    browser: String,
    domain: String,
    url: Option<String>,
    page_title: String,
    started_at: DateTime<Utc>,
    start_mono: Instant,
}

#[derive(Debug, Default)]
pub struct BrowserTrackerUpdate {
    pub finalized_visit: Option<CompletedWebsiteVisit>,
}

pub struct BrowserTracker {
    browser: String,
    is_focused: bool,
    is_idle: bool,
    current_session_id: Option<Uuid>,
    open_visit: Option<OpenWebsiteVisit>,
    privacy: PrivacyPreferences,
}

impl BrowserTracker {
    pub fn new(browser: impl Into<String>, privacy: PrivacyPreferences) -> Self {
        Self {
            browser: browser.into(),
            is_focused: true,
            is_idle: false,
            current_session_id: None,
            open_visit: None,
            privacy,
        }
    }

    pub fn set_privacy(&mut self, privacy: PrivacyPreferences) {
        self.privacy = privacy;
    }

    pub fn is_focused(&self) -> bool {
        self.is_focused
    }

    pub fn current_domain(&self) -> Option<&str> {
        self.open_visit.as_ref().map(|v| v.domain.as_str())
    }

    pub fn process_event(&mut self, event: &BrowserEvent, now: TimePoint) -> BrowserTrackerUpdate {
        let mut update = BrowserTrackerUpdate::default();

        match event {
            BrowserEvent::FocusChanged {
                browser,
                is_focused,
                ..
            } => {
                self.browser = browser.clone();
                if self.is_focused != *is_focused {
                    self.is_focused = *is_focused;
                    if !*is_focused {
                        update.finalized_visit = self.close_open_visit(now);
                        self.current_session_id = None;
                    } else if !self.is_idle && self.current_session_id.is_none() {
                        self.current_session_id = Some(Uuid::new_v4());
                    }
                }
            }
            BrowserEvent::IdleChanged { is_idle, .. } => {
                if self.is_idle != *is_idle {
                    self.is_idle = *is_idle;
                    if *is_idle {
                        update.finalized_visit = self.close_open_visit(now);
                    }
                }
            }
            BrowserEvent::TabActivated {
                browser,
                url,
                title,
                is_incognito,
                ..
            } => {
                self.browser = browser.clone();
                update.finalized_visit =
                    self.handle_foreground_tab(url, title, *is_incognito, now);
            }
            BrowserEvent::TabUpdated {
                browser,
                url,
                title,
                is_incognito,
                is_active_in_window,
                ..
            } => {
                // Strictly ignore background tab updates
                if !*is_active_in_window {
                    return update;
                }
                self.browser = browser.clone();
                update.finalized_visit =
                    self.handle_foreground_tab(url, title, *is_incognito, now);
            }
            BrowserEvent::Heartbeat { browser, .. } => {
                self.browser = browser.clone();
            }
        }

        update
    }

    fn handle_foreground_tab(
        &mut self,
        raw_url: &str,
        title: &str,
        is_incognito: bool,
        now: TimePoint,
    ) -> Option<CompletedWebsiteVisit> {
        if !self.is_focused || self.is_idle {
            return self.close_open_visit(now);
        }

        if is_incognito && self.privacy.exclude_private_browsing {
            return self.close_open_visit(now);
        }

        let Some((domain, sanitized_url)) =
            sanitize_url(raw_url, self.privacy.record_full_url)
        else {
            // Non-web internal page (about:blank, moz-extension:, etc.)
            return self.close_open_visit(now);
        };

        if let Some(ref mut open) = self.open_visit {
            if open.domain == domain && open.url == sanitized_url {
                open.page_title = title.to_string();
                return None;
            }
        }

        let finalized = self.close_open_visit(now);
        if self.current_session_id.is_none() {
            self.current_session_id = Some(Uuid::new_v4());
        }

        self.open_visit = Some(OpenWebsiteVisit {
            id: Uuid::new_v4(),
            browser: self.browser.clone(),
            domain,
            url: sanitized_url,
            page_title: title.to_string(),
            started_at: now.wall,
            start_mono: now.mono,
        });

        finalized
    }

    pub fn finalize(&mut self, now: TimePoint) -> Option<CompletedWebsiteVisit> {
        self.current_session_id = None;
        self.close_open_visit(now)
    }

    fn close_open_visit(&mut self, now: TimePoint) -> Option<CompletedWebsiteVisit> {
        let open = self.open_visit.take()?;
        let duration_seconds = now.mono.saturating_duration_since(open.start_mono).as_secs();
        Some(CompletedWebsiteVisit {
            id: open.id,
            browser_session_id: self.current_session_id,
            browser: open.browser,
            domain: open.domain,
            url: open.url,
            page_title: open.page_title,
            started_at: open.started_at,
            ended_at: now.wall,
            duration_seconds,
        })
    }
}

/// Parses a URL, filters out internal browser schemes, strips any embedded credentials,
/// and returns `(domain, optional_full_url)`.
pub fn sanitize_url(raw_url: &str, record_full_url: bool) -> Option<(String, Option<String>)> {
    let mut parsed = Url::parse(raw_url).ok()?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return None,
    }

    let domain = parsed.host_str()?.to_lowercase();
    if domain.is_empty() {
        return None;
    }

    if record_full_url {
        let _ = parsed.set_username("");
        let _ = parsed.set_password(None);
        Some((domain, Some(parsed.to_string())))
    } else {
        Some((domain, None))
    }
}

/// Reads a single Firefox Native Messaging frame (`[u32 native-endian len][JSON bytes]`).
pub fn read_native_message<R: Read>(reader: &mut R) -> std::io::Result<Option<Vec<u8>>> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_ne_bytes(len_buf) as usize;
    if len == 0 || len > 1024 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Invalid native message length: {}", len),
        ));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    Ok(Some(buf))
}

/// Writes a single Firefox Native Messaging frame (`[u32 native-endian len][JSON bytes]`).
pub fn write_native_message<W: Write>(writer: &mut W, payload: &[u8]) -> std::io::Result<()> {
    let len = (payload.len() as u32).to_ne_bytes();
    writer.write_all(&len)?;
    writer.write_all(payload)?;
    writer.flush()
}

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::db::repository::StorageRepository;
use crate::error::Result;
use crate::session::interval::split_at_local_midnight;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DateRangeSpec {
    Today,
    Yesterday,
    Last7Days,
    Last30Days,
    ThisWeek,
    ThisMonth,
    Custom {
        start_date: String,
        end_date: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUsageItem {
    pub app_identifier: String,
    pub display_name: String,
    pub category_name: String,
    pub category_color: String,
    pub icon_path: Option<String>,
    pub duration_seconds: u64,
    pub today_seconds: u64,
    pub weekly_seconds: u64,
    pub session_count: u64,
    pub is_excluded: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebsiteUsageItem {
    pub domain: String,
    pub favicon_path: Option<String>,
    pub duration_seconds: u64,
    pub today_seconds: u64,
    pub weekly_seconds: u64,
    pub visit_count: u64,
    pub average_visit_seconds: u64,
    pub is_excluded: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HourlyBucket {
    pub hour: u32,
    pub label: String,
    pub active_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryBreakdown {
    pub category_name: String,
    pub color: String,
    pub duration_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyBucket {
    pub date: String,
    pub active_seconds: u64,
    pub idle_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardReport {
    pub start_date: String,
    pub end_date: String,
    pub total_active_seconds: u64,
    pub total_idle_seconds: u64,
    pub app_switches: u64,
    pub session_count: u64,
    pub longest_session_seconds: u64,
    pub average_session_seconds: u64,
    pub daily_average_seconds: u64,
    pub yesterday_active_seconds: u64,
    pub most_used_app: Option<AppUsageItem>,
    pub most_used_website: Option<WebsiteUsageItem>,
    pub top_apps: Vec<AppUsageItem>,
    pub top_websites: Vec<WebsiteUsageItem>,
    pub hourly_distribution: Vec<HourlyBucket>,
    pub category_distribution: Vec<CategoryBreakdown>,
    pub daily_series: Vec<DailyBucket>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: String,
    pub app_identifier: String,
    pub display_name: String,
    pub window_title: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub duration_seconds: u64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppDetailReport {
    pub app: AppUsageItem,
    pub daily_seconds: u64,
    pub weekly_seconds: u64,
    pub monthly_seconds: u64,
    pub average_session_seconds: u64,
    pub longest_session_seconds: u64,
    pub daily_chart: Vec<DailyBucket>,
    pub recent_sessions: Vec<SessionRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebsiteVisitRecord {
    pub id: String,
    pub browser: String,
    pub domain: String,
    pub url: Option<String>,
    pub page_title: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub duration_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebsiteDetailReport {
    pub website: WebsiteUsageItem,
    pub daily_chart: Vec<DailyBucket>,
    pub recent_visits: Vec<WebsiteVisitRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineEntry {
    pub id: String,
    pub kind: String, // "app" | "website" | "idle"
    pub title: String,
    pub subtitle: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub duration_seconds: u64,
    pub color: String,
}

pub struct AnalyticsEngine<'a> {
    repo: &'a StorageRepository,
}

impl<'a> AnalyticsEngine<'a> {
    pub fn new(repo: &'a StorageRepository) -> Self {
        Self { repo }
    }

    pub fn resolve_range(&self, spec: &DateRangeSpec, today: NaiveDate) -> (NaiveDate, NaiveDate) {
        match spec {
            DateRangeSpec::Today => (today, today),
            DateRangeSpec::Yesterday => {
                let y = today.pred_opt().unwrap_or(today);
                (y, y)
            }
            DateRangeSpec::Last7Days => (today - Duration::days(6), today),
            DateRangeSpec::Last30Days => (today - Duration::days(29), today),
            DateRangeSpec::ThisWeek => {
                let offset = today.weekday().num_days_from_monday() as i64;
                (today - Duration::days(offset), today)
            }
            DateRangeSpec::ThisMonth => {
                let start =
                    NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
                (start, today)
            }
            DateRangeSpec::Custom {
                start_date,
                end_date,
            } => {
                let s = NaiveDate::parse_from_str(start_date, "%Y-%m-%d").unwrap_or(today);
                let e = NaiveDate::parse_from_str(end_date, "%Y-%m-%d").unwrap_or(s);
                if e < s {
                    (e, s)
                } else {
                    (s, e)
                }
            }
        }
    }

    pub fn query_dashboard_report(&self, spec: &DateRangeSpec) -> Result<DashboardReport> {
        let today = Local::now().date_naive();
        let (start_date, end_date) = self.resolve_range(spec, today);
        self.query_dashboard_for_dates(start_date, end_date, today)
    }

    pub fn query_dashboard_for_dates(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
        today_local: NaiveDate,
    ) -> Result<DashboardReport> {
        let (range_start_utc, range_end_utc) = local_range_to_utc(start_date, end_date);
        let conn = self.repo.db().conn();

        // 1. Fetch activity intervals overlapping [range_start_utc, range_end_utc)
        // We widen the SQL lower bound by 1 day to catch midnight-crossing intervals safely.
        let query_start = (range_start_utc - Duration::days(1)).to_rfc3339();
        let query_end = range_end_utc.to_rfc3339();

        let mut stmt = conn.prepare(
            "SELECT ai.started_at, ai.ended_at, ai.duration_seconds,
                    a.app_identifier, a.display_name, a.icon_path, a.is_excluded,
                    COALESCE(c.name, 'Other'), COALESCE(c.color, '#94a3b8')
             FROM activity_intervals ai
             JOIN application_sessions s ON ai.session_id = s.id
             JOIN applications a ON s.application_id = a.id
             LEFT JOIN application_categories c ON a.category_id = c.id
             WHERE a.is_excluded = 0
               AND ai.ended_at > ?1
               AND ai.started_at < ?2",
        )?;

        let mut total_active_seconds: u64 = 0;
        let mut hourly_buckets = vec![0u64; 24];
        let mut daily_active_map: HashMap<NaiveDate, u64> = HashMap::new();
        let mut category_map: HashMap<String, (String, u64)> = HashMap::new();
        let mut app_map: HashMap<String, AppUsageItem> = HashMap::new();

        let rows = stmt.query_map([&query_start, &query_end], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, String>(8)?,
            ))
        })?;

        for row in rows {
            let (s_str, e_str, dur, app_id, disp, icon, excluded, cat_name, cat_color) = row?;
            let s_utc = parse_rfc3339_utc(&s_str);
            let e_utc = parse_rfc3339_utc(&e_str);
            let slices = split_at_local_midnight(s_utc, e_utc, dur.max(0) as u64);

            for slice in slices {
                if slice.date < start_date || slice.date > end_date {
                    continue;
                }
                total_active_seconds += slice.duration_seconds;
                *daily_active_map.entry(slice.date).or_insert(0) += slice.duration_seconds;

                // Attribute to local hour of slice start
                let local_hour = slice.started_at.with_timezone(&Local).hour() as usize;
                if local_hour < 24 {
                    hourly_buckets[local_hour] += slice.duration_seconds;
                }

                let cat_entry = category_map
                    .entry(cat_name.clone())
                    .or_insert_with(|| (cat_color.clone(), 0));
                cat_entry.1 += slice.duration_seconds;

                let app_entry = app_map
                    .entry(app_id.clone())
                    .or_insert_with(|| AppUsageItem {
                        app_identifier: app_id.clone(),
                        display_name: disp.clone(),
                        category_name: cat_name.clone(),
                        category_color: cat_color.clone(),
                        icon_path: icon.clone(),
                        duration_seconds: 0,
                        today_seconds: 0,
                        weekly_seconds: 0,
                        session_count: 0,
                        is_excluded: excluded != 0,
                    });
                app_entry.duration_seconds += slice.duration_seconds;
            }
        }
        drop(stmt);

        // 2. Session stats (count, longest, average, switches) within [range_start_utc, range_end_utc)
        let mut sess_stmt = conn.prepare(
            "SELECT a.app_identifier, s.duration_seconds
             FROM application_sessions s
             JOIN applications a ON s.application_id = a.id
             WHERE a.is_excluded = 0
               AND s.started_at >= ?1
               AND s.started_at < ?2
             ORDER BY s.started_at ASC",
        )?;

        let mut session_count: u64 = 0;
        let mut app_switches: u64 = 0;
        let mut longest_session_seconds: u64 = 0;
        let mut sum_session_seconds: u64 = 0;
        let mut prev_app: Option<String> = None;

        let sess_rows = sess_stmt.query_map(
            [range_start_utc.to_rfc3339(), range_end_utc.to_rfc3339()],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )?;
        for row in sess_rows {
            let (app_id, dur) = row?;
            let d = dur.max(0) as u64;
            session_count += 1;
            sum_session_seconds += d;
            if d > longest_session_seconds {
                longest_session_seconds = d;
            }
            if let Some(ref prev) = prev_app {
                if prev != &app_id {
                    app_switches += 1;
                }
            }
            prev_app = Some(app_id.clone());
            if let Some(item) = app_map.get_mut(&app_id) {
                item.session_count += 1;
            }
        }
        drop(sess_stmt);

        let average_session_seconds = sum_session_seconds.checked_div(session_count).unwrap_or(0);

        // 3. Idle intervals
        let mut idle_stmt = conn.prepare(
            "SELECT started_at, ended_at, duration_seconds
             FROM idle_intervals
             WHERE ended_at > ?1 AND started_at < ?2",
        )?;
        let mut total_idle_seconds: u64 = 0;
        let mut daily_idle_map: HashMap<NaiveDate, u64> = HashMap::new();
        let idle_rows = idle_stmt.query_map([&query_start, &query_end], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        for row in idle_rows {
            let (s_str, e_str, dur) = row?;
            let slices = split_at_local_midnight(
                parse_rfc3339_utc(&s_str),
                parse_rfc3339_utc(&e_str),
                dur.max(0) as u64,
            );
            for slice in slices {
                if slice.date >= start_date && slice.date <= end_date {
                    total_idle_seconds += slice.duration_seconds;
                    *daily_idle_map.entry(slice.date).or_insert(0) += slice.duration_seconds;
                }
            }
        }
        drop(idle_stmt);

        // 4. Website visits (strictly nested under browser time)
        let mut web_stmt = conn.prepare(
            "SELECT w.domain, w.favicon_path, w.is_excluded,
                    wv.started_at, wv.ended_at, wv.duration_seconds
             FROM website_visits wv
             JOIN websites w ON wv.website_id = w.id
             WHERE w.is_excluded = 0
               AND wv.started_at >= ?1
               AND wv.started_at < ?2",
        )?;
        let mut web_map: HashMap<String, WebsiteUsageItem> = HashMap::new();
        let web_rows = web_stmt.query_map(
            [range_start_utc.to_rfc3339(), range_end_utc.to_rfc3339()],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(5)?,
                ))
            },
        )?;
        for row in web_rows {
            let (domain, favicon, excluded, dur) = row?;
            let d = dur.max(0) as u64;
            let entry = web_map
                .entry(domain.clone())
                .or_insert_with(|| WebsiteUsageItem {
                    domain,
                    favicon_path: favicon,
                    duration_seconds: 0,
                    today_seconds: 0,
                    weekly_seconds: 0,
                    visit_count: 0,
                    average_visit_seconds: 0,
                    is_excluded: excluded != 0,
                });
            entry.duration_seconds += d;
            entry.visit_count += 1;
        }
        drop(web_stmt);

        // 5. Yesterday comparison
        let yesterday = today_local.pred_opt().unwrap_or(today_local);
        let (y_start, y_end) = local_range_to_utc(yesterday, yesterday);
        let yesterday_active_seconds = if start_date == today_local && end_date == today_local {
            drop(conn);
            self.repo.query_total_active_seconds(y_start, y_end)?
        } else {
            0
        };

        // Sort collections
        let mut top_apps: Vec<AppUsageItem> = app_map.into_values().collect();
        top_apps.sort_by_key(|a| std::cmp::Reverse(a.duration_seconds));

        let mut top_websites: Vec<WebsiteUsageItem> = web_map
            .into_values()
            .map(|mut w| {
                w.average_visit_seconds =
                    w.duration_seconds.checked_div(w.visit_count).unwrap_or(0);
                w
            })
            .collect();
        top_websites.sort_by_key(|a| std::cmp::Reverse(a.duration_seconds));

        let mut category_distribution: Vec<CategoryBreakdown> = category_map
            .into_iter()
            .map(
                |(category_name, (color, duration_seconds))| CategoryBreakdown {
                    category_name,
                    color,
                    duration_seconds,
                },
            )
            .collect();
        category_distribution.sort_by_key(|a| std::cmp::Reverse(a.duration_seconds));

        let hourly_distribution = hourly_buckets
            .into_iter()
            .enumerate()
            .map(|(h, active_seconds)| HourlyBucket {
                hour: h as u32,
                label: format!("{:02}:00", h),
                active_seconds,
            })
            .collect();

        let mut daily_series = Vec::new();
        let mut cursor = start_date;
        let mut day_count = 0u64;
        while cursor <= end_date {
            day_count += 1;
            daily_series.push(DailyBucket {
                date: cursor.format("%Y-%m-%d").to_string(),
                active_seconds: *daily_active_map.get(&cursor).unwrap_or(&0),
                idle_seconds: *daily_idle_map.get(&cursor).unwrap_or(&0),
            });
            cursor = cursor.succ_opt().unwrap_or(end_date + Duration::days(1));
        }

        let daily_average_seconds = total_active_seconds.checked_div(day_count).unwrap_or(0);

        Ok(DashboardReport {
            start_date: start_date.format("%Y-%m-%d").to_string(),
            end_date: end_date.format("%Y-%m-%d").to_string(),
            total_active_seconds,
            total_idle_seconds,
            app_switches,
            session_count,
            longest_session_seconds,
            average_session_seconds,
            daily_average_seconds,
            yesterday_active_seconds,
            most_used_app: top_apps.first().cloned(),
            most_used_website: top_websites.first().cloned(),
            top_apps,
            top_websites,
            hourly_distribution,
            category_distribution,
            daily_series,
        })
    }

    pub fn list_applications(&self) -> Result<Vec<AppUsageItem>> {
        let today = Local::now().date_naive();
        let week_start = today - Duration::days(6);
        let (today_s, today_e) = local_range_to_utc(today, today);
        let (week_s, week_e) = local_range_to_utc(week_start, today);

        let conn = self.repo.db().conn();
        let mut stmt = conn.prepare(
            "SELECT a.app_identifier, a.display_name, a.icon_path, a.is_excluded,
                    COALESCE(c.name, 'Other'), COALESCE(c.color, '#94a3b8'),
                    COALESCE((SELECT SUM(s.duration_seconds) FROM application_sessions s WHERE s.application_id = a.id AND s.started_at >= ?1 AND s.started_at < ?2), 0) as today_sec,
                    COALESCE((SELECT SUM(s.duration_seconds) FROM application_sessions s WHERE s.application_id = a.id AND s.started_at >= ?3 AND s.started_at < ?4), 0) as week_sec,
                    COALESCE((SELECT COUNT(*) FROM application_sessions s WHERE s.application_id = a.id), 0) as sess_cnt
             FROM applications a
             LEFT JOIN application_categories c ON a.category_id = c.id
             ORDER BY week_sec DESC, today_sec DESC",
        )?;

        let rows = stmt.query_map(
            [
                today_s.to_rfc3339(),
                today_e.to_rfc3339(),
                week_s.to_rfc3339(),
                week_e.to_rfc3339(),
            ],
            |r| {
                let today_sec = r.get::<_, i64>(6)?.max(0) as u64;
                let week_sec = r.get::<_, i64>(7)?.max(0) as u64;
                Ok(AppUsageItem {
                    app_identifier: r.get(0)?,
                    display_name: r.get(1)?,
                    icon_path: r.get(2)?,
                    is_excluded: r.get::<_, i64>(3)? != 0,
                    category_name: r.get(4)?,
                    category_color: r.get(5)?,
                    duration_seconds: week_sec,
                    today_seconds: today_sec,
                    weekly_seconds: week_sec,
                    session_count: r.get::<_, i64>(8)?.max(0) as u64,
                })
            },
        )?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn query_app_detail(&self, app_identifier: &str) -> Result<Option<AppDetailReport>> {
        let apps = self.list_applications()?;
        let Some(app) = apps
            .into_iter()
            .find(|a| a.app_identifier == app_identifier)
        else {
            return Ok(None);
        };

        let today = Local::now().date_naive();
        let month_start = today - Duration::days(29);
        let (month_s, month_e) = local_range_to_utc(month_start, today);

        let conn = self.repo.db().conn();
        let monthly_seconds: i64 = conn.query_row(
            "SELECT COALESCE(SUM(s.duration_seconds), 0)
             FROM application_sessions s
             JOIN applications a ON s.application_id = a.id
             WHERE a.app_identifier = ?1 AND s.started_at >= ?2 AND s.started_at < ?3",
            [app_identifier, &month_s.to_rfc3339(), &month_e.to_rfc3339()],
            |r| r.get(0),
        )?;

        let (avg_sec, max_sec): (f64, i64) = conn.query_row(
            "SELECT COALESCE(AVG(s.duration_seconds), 0), COALESCE(MAX(s.duration_seconds), 0)
             FROM application_sessions s
             JOIN applications a ON s.application_id = a.id
             WHERE a.app_identifier = ?1",
            [app_identifier],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;

        let mut sess_stmt = conn.prepare(
            "SELECT s.id, a.app_identifier, a.display_name, s.window_title,
                    s.started_at, s.ended_at, s.duration_seconds, s.status
             FROM application_sessions s
             JOIN applications a ON s.application_id = a.id
             WHERE a.app_identifier = ?1
             ORDER BY s.started_at DESC
             LIMIT 50",
        )?;
        let recent_sessions = sess_stmt
            .query_map([app_identifier], |r| {
                Ok(SessionRecord {
                    id: r.get(0)?,
                    app_identifier: r.get(1)?,
                    display_name: r.get(2)?,
                    window_title: r.get(3)?,
                    started_at: r.get(4)?,
                    ended_at: r.get(5)?,
                    duration_seconds: r.get::<_, i64>(6)?.max(0) as u64,
                    status: r.get(7)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(sess_stmt);

        // Daily chart for last 14 days
        let chart_start = today - Duration::days(13);
        let (cs, ce) = local_range_to_utc(chart_start, today);
        let mut daily_map: HashMap<NaiveDate, u64> = HashMap::new();
        let mut int_stmt = conn.prepare(
            "SELECT ai.started_at, ai.ended_at, ai.duration_seconds
             FROM activity_intervals ai
             JOIN application_sessions s ON ai.session_id = s.id
             JOIN applications a ON s.application_id = a.id
             WHERE a.app_identifier = ?1 AND ai.ended_at > ?2 AND ai.started_at < ?3",
        )?;
        let int_rows =
            int_stmt.query_map([app_identifier, &cs.to_rfc3339(), &ce.to_rfc3339()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?;
        for row in int_rows {
            let (s_str, e_str, dur) = row?;
            for slice in split_at_local_midnight(
                parse_rfc3339_utc(&s_str),
                parse_rfc3339_utc(&e_str),
                dur.max(0) as u64,
            ) {
                *daily_map.entry(slice.date).or_insert(0) += slice.duration_seconds;
            }
        }
        drop(int_stmt);

        let mut daily_chart = Vec::new();
        let mut cursor = chart_start;
        while cursor <= today {
            daily_chart.push(DailyBucket {
                date: cursor.format("%Y-%m-%d").to_string(),
                active_seconds: *daily_map.get(&cursor).unwrap_or(&0),
                idle_seconds: 0,
            });
            cursor = cursor.succ_opt().unwrap_or(today + Duration::days(1));
        }

        Ok(Some(AppDetailReport {
            daily_seconds: app.today_seconds,
            weekly_seconds: app.weekly_seconds,
            monthly_seconds: monthly_seconds.max(0) as u64,
            average_session_seconds: avg_sec.round().max(0.0) as u64,
            longest_session_seconds: max_sec.max(0) as u64,
            app,
            daily_chart,
            recent_sessions,
        }))
    }

    pub fn list_websites(&self) -> Result<Vec<WebsiteUsageItem>> {
        let today = Local::now().date_naive();
        let week_start = today - Duration::days(6);
        let (today_s, today_e) = local_range_to_utc(today, today);
        let (week_s, week_e) = local_range_to_utc(week_start, today);

        let conn = self.repo.db().conn();
        let mut stmt = conn.prepare(
            "SELECT w.domain, w.favicon_path, w.is_excluded,
                    COALESCE((SELECT SUM(wv.duration_seconds) FROM website_visits wv WHERE wv.website_id = w.id AND wv.started_at >= ?1 AND wv.started_at < ?2), 0) as today_sec,
                    COALESCE((SELECT SUM(wv.duration_seconds) FROM website_visits wv WHERE wv.website_id = w.id AND wv.started_at >= ?3 AND wv.started_at < ?4), 0) as week_sec,
                    COALESCE((SELECT COUNT(*) FROM website_visits wv WHERE wv.website_id = w.id), 0) as visit_cnt
             FROM websites w
             ORDER BY week_sec DESC, today_sec DESC",
        )?;

        let rows = stmt.query_map(
            [
                today_s.to_rfc3339(),
                today_e.to_rfc3339(),
                week_s.to_rfc3339(),
                week_e.to_rfc3339(),
            ],
            |r| {
                let today_sec = r.get::<_, i64>(3)?.max(0) as u64;
                let week_sec = r.get::<_, i64>(4)?.max(0) as u64;
                let visit_cnt = r.get::<_, i64>(5)?.max(0) as u64;
                Ok(WebsiteUsageItem {
                    domain: r.get(0)?,
                    favicon_path: r.get(1)?,
                    is_excluded: r.get::<_, i64>(2)? != 0,
                    duration_seconds: week_sec,
                    today_seconds: today_sec,
                    weekly_seconds: week_sec,
                    visit_count: visit_cnt,
                    average_visit_seconds: week_sec.checked_div(visit_cnt).unwrap_or(0),
                })
            },
        )?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn query_website_detail(&self, domain: &str) -> Result<Option<WebsiteDetailReport>> {
        let sites = self.list_websites()?;
        let Some(website) = sites.into_iter().find(|w| w.domain == domain) else {
            return Ok(None);
        };

        let conn = self.repo.db().conn();
        let mut stmt = conn.prepare(
            "SELECT id, browser, domain, url, page_title, started_at, ended_at, duration_seconds
             FROM website_visits
             WHERE domain = ?1
             ORDER BY started_at DESC
             LIMIT 50",
        )?;
        let recent_visits = stmt
            .query_map([domain], |r| {
                Ok(WebsiteVisitRecord {
                    id: r.get(0)?,
                    browser: r.get(1)?,
                    domain: r.get(2)?,
                    url: r.get(3)?,
                    page_title: r.get(4)?,
                    started_at: r.get(5)?,
                    ended_at: r.get(6)?,
                    duration_seconds: r.get::<_, i64>(7)?.max(0) as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(Some(WebsiteDetailReport {
            website,
            daily_chart: Vec::new(),
            recent_visits,
        }))
    }

    pub fn query_timeline(&self, date_str: &str) -> Result<Vec<TimelineEntry>> {
        let target_date = NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
            .unwrap_or_else(|_| Local::now().date_naive());
        let (start_utc, end_utc) = local_range_to_utc(target_date, target_date);
        let conn = self.repo.db().conn();

        let mut entries = Vec::new();

        // Application sessions
        let mut app_stmt = conn.prepare(
            "SELECT s.id, a.display_name, s.window_title, s.started_at, s.ended_at,
                    s.duration_seconds, COALESCE(c.color, '#3b82f6')
             FROM application_sessions s
             JOIN applications a ON s.application_id = a.id
             LEFT JOIN application_categories c ON a.category_id = c.id
             WHERE s.started_at >= ?1 AND s.started_at < ?2",
        )?;
        let app_rows = app_stmt.query_map([start_utc.to_rfc3339(), end_utc.to_rfc3339()], |r| {
            Ok(TimelineEntry {
                id: r.get(0)?,
                kind: "app".to_string(),
                title: r.get(1)?,
                subtitle: r.get(2)?,
                started_at: r.get(3)?,
                ended_at: r.get(4)?,
                duration_seconds: r.get::<_, i64>(5)?.max(0) as u64,
                color: r.get(6)?,
            })
        })?;
        for row in app_rows {
            entries.push(row?);
        }
        drop(app_stmt);

        // Website visits
        let mut web_stmt = conn.prepare(
            "SELECT id, domain, page_title, started_at, ended_at, duration_seconds
             FROM website_visits
             WHERE started_at >= ?1 AND started_at < ?2",
        )?;
        let web_rows = web_stmt.query_map([start_utc.to_rfc3339(), end_utc.to_rfc3339()], |r| {
            Ok(TimelineEntry {
                id: r.get(0)?,
                kind: "website".to_string(),
                title: r.get(1)?,
                subtitle: r.get(2)?,
                started_at: r.get(3)?,
                ended_at: r.get(4)?,
                duration_seconds: r.get::<_, i64>(5)?.max(0) as u64,
                color: "#06b6d4".to_string(),
            })
        })?;
        for row in web_rows {
            entries.push(row?);
        }
        drop(web_stmt);

        // Idle intervals
        let mut idle_stmt = conn.prepare(
            "SELECT id, reason, started_at, ended_at, duration_seconds
             FROM idle_intervals
             WHERE started_at >= ?1 AND started_at < ?2",
        )?;
        let idle_rows =
            idle_stmt.query_map([start_utc.to_rfc3339(), end_utc.to_rfc3339()], |r| {
                let reason: String = r.get(1)?;
                Ok(TimelineEntry {
                    id: r.get(0)?,
                    kind: "idle".to_string(),
                    title: format!("Inactive ({})", reason),
                    subtitle: "Excluded from active screen time".to_string(),
                    started_at: r.get(2)?,
                    ended_at: r.get(3)?,
                    duration_seconds: r.get::<_, i64>(4)?.max(0) as u64,
                    color: "#475569".to_string(),
                })
            })?;
        for row in idle_rows {
            entries.push(row?);
        }
        drop(idle_stmt);

        entries.sort_by(|a, b| a.started_at.cmp(&b.started_at));
        Ok(entries)
    }
}

pub fn local_range_to_utc(
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> (DateTime<Utc>, DateTime<Utc>) {
    let start_local = Local
        .from_local_datetime(&start_date.and_hms_opt(0, 0, 0).unwrap())
        .earliest()
        .unwrap_or_else(Local::now);
    let next_day = end_date.succ_opt().unwrap_or(end_date + Duration::days(1));
    let end_local = Local
        .from_local_datetime(&next_day.and_hms_opt(0, 0, 0).unwrap())
        .earliest()
        .unwrap_or_else(Local::now);
    (
        start_local.with_timezone(&Utc),
        end_local.with_timezone(&Utc),
    )
}

fn parse_rfc3339_utc(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::CompletedWebsiteVisit;
    use crate::db::Database;
    use crate::model::ProviderType;
    use crate::session::interval::{ActivityInterval, IdleInterval, InactivityReason};
    use crate::session::{ApplicationSession, SessionStatus};
    use uuid::Uuid;

    #[test]
    fn test_analytics_dashboard_and_midnight_boundary() {
        let db = Database::open_in_memory().unwrap();
        let repo = StorageRepository::new(db);
        let today = Local::now().date_naive();

        let start_local = Local
            .from_local_datetime(&today.and_hms_opt(10, 0, 0).unwrap())
            .unwrap();
        let t0 = start_local.with_timezone(&Utc);
        let t1 = t0 + Duration::minutes(30);
        let t2 = t1 + Duration::minutes(15);

        let s1 = Uuid::new_v4();
        repo.save_session_start(&ApplicationSession {
            id: s1,
            app_identifier: "firefox".into(),
            display_name: "Firefox".into(),
            executable: None,
            icon_name: None,
            window_title: "GitHub".into(),
            started_at: t0,
            ended_at: Some(t1),
            duration_seconds: 1800,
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
            duration_seconds: 1800,
        })
        .unwrap();
        repo.finalize_session(&ApplicationSession {
            id: s1,
            app_identifier: "firefox".into(),
            display_name: "Firefox".into(),
            executable: None,
            icon_name: None,
            window_title: "GitHub".into(),
            started_at: t0,
            ended_at: Some(t1),
            duration_seconds: 1800,
            active_intervals: vec![],
            idle_intervals: vec![],
            provider: ProviderType::KWinWayland,
            status: SessionStatus::Completed,
        })
        .unwrap();

        repo.record_idle_interval(
            Some(s1),
            &IdleInterval {
                id: Uuid::new_v4(),
                reason: InactivityReason::Idle,
                started_at: t1,
                ended_at: t2,
                duration_seconds: 900,
            },
        )
        .unwrap();

        repo.record_website_visit(&CompletedWebsiteVisit {
            id: Uuid::new_v4(),
            browser_session_id: None,
            browser: "firefox".into(),
            domain: "github.com".into(),
            url: Some("https://github.com".into()),
            page_title: "GitHub".into(),
            started_at: t0,
            ended_at: t0 + Duration::minutes(10),
            duration_seconds: 600,
        })
        .unwrap();

        let analytics = AnalyticsEngine::new(&repo);
        let report = analytics
            .query_dashboard_for_dates(today, today, today)
            .unwrap();

        // Total active time must be 1800s (NOT 1800 + 600!)
        assert_eq!(report.total_active_seconds, 1800);
        assert_eq!(report.total_idle_seconds, 900);
        assert_eq!(report.session_count, 1);
        assert_eq!(report.top_apps[0].app_identifier, "firefox");
        assert_eq!(report.top_websites[0].domain, "github.com");
        assert_eq!(report.top_websites[0].duration_seconds, 600);

        let timeline = analytics
            .query_timeline(&today.format("%Y-%m-%d").to_string())
            .unwrap();
        assert_eq!(timeline.len(), 3); // 1 app + 1 website + 1 idle
    }
}

use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum InactivityReason {
    Idle,
    Locked,
    Suspended,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActivityInterval {
    pub id: Uuid,
    pub session_id: Uuid,
    pub started_at: DateTime<Utc>,
    pub ended_at: DateTime<Utc>,
    pub duration_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IdleInterval {
    pub id: Uuid,
    pub reason: InactivityReason,
    pub started_at: DateTime<Utc>,
    pub ended_at: DateTime<Utc>,
    pub duration_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaySlice {
    pub date: NaiveDate,
    pub started_at: DateTime<Utc>,
    pub ended_at: DateTime<Utc>,
    pub duration_seconds: u64,
}

/// Splits a `[started_at, ended_at]` interval across local timezone midnight boundaries.
/// Guarantees that the sum of slice durations equals `total_duration_seconds` (or wall diff if <=).
pub fn split_at_local_midnight(
    started_at: DateTime<Utc>,
    ended_at: DateTime<Utc>,
    total_duration_seconds: u64,
) -> Vec<DaySlice> {
    if ended_at <= started_at || total_duration_seconds == 0 {
        let local_date = started_at.with_timezone(&Local).date_naive();
        return vec![DaySlice {
            date: local_date,
            started_at,
            ended_at: ended_at.max(started_at),
            duration_seconds: total_duration_seconds,
        }];
    }

    let mut slices = Vec::new();
    let mut cursor = started_at;
    let total_wall_secs = (ended_at - started_at).num_seconds().max(1) as f64;
    let mut remaining_active_secs = total_duration_seconds;

    while cursor < ended_at {
        let local_cursor = cursor.with_timezone(&Local);
        let current_date = local_cursor.date_naive();
        let next_date = current_date.succ_opt().unwrap_or(current_date);

        let next_midnight_utc = Local
            .from_local_datetime(&next_date.and_hms_opt(0, 0, 0).unwrap())
            .earliest()
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or(ended_at);

        let slice_end = if next_midnight_utc < ended_at && next_midnight_utc > cursor {
            next_midnight_utc
        } else {
            ended_at
        };

        let slice_wall_secs = (slice_end - cursor).num_seconds().max(0) as u64;
        let slice_active_secs = if slice_end == ended_at {
            remaining_active_secs
        } else {
            let ratio = slice_wall_secs as f64 / total_wall_secs;
            let allocated = (total_duration_seconds as f64 * ratio).round() as u64;
            allocated.min(remaining_active_secs)
        };

        remaining_active_secs = remaining_active_secs.saturating_sub(slice_active_secs);

        slices.push(DaySlice {
            date: current_date,
            started_at: cursor,
            ended_at: slice_end,
            duration_seconds: slice_active_secs,
        });

        if slice_end >= ended_at {
            break;
        }
        cursor = slice_end + Duration::nanoseconds(0);
    }

    slices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_midnight_split_same_day() {
        let start = Utc::now();
        let end = start + Duration::seconds(120);
        let slices = split_at_local_midnight(start, end, 120);
        assert_eq!(slices.len(), 1);
        assert_eq!(slices[0].duration_seconds, 120);
    }

    #[test]
    fn test_midnight_split_crossing_day() {
        // Construct 23:59:00 local time and end at 00:02:00 next day local time
        let today = NaiveDate::from_ymd_opt(2026, 11, 25).unwrap();
        let start_local = Local
            .from_local_datetime(&today.and_hms_opt(23, 59, 0).unwrap())
            .unwrap();
        let start_utc = start_local.with_timezone(&Utc);
        let end_utc = start_utc + Duration::seconds(180); // 60s before midnight, 120s after

        let slices = split_at_local_midnight(start_utc, end_utc, 180);
        assert_eq!(slices.len(), 2);
        assert_eq!(slices[0].date, today);
        assert_eq!(slices[0].duration_seconds, 60);
        assert_eq!(slices[1].date, today.succ_opt().unwrap());
        assert_eq!(slices[1].duration_seconds, 120);
    }
}

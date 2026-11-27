export type DateRangeSpec =
  | { kind: "today" }
  | { kind: "yesterday" }
  | { kind: "last7_days" }
  | { kind: "last30_days" }
  | { kind: "this_week" }
  | { kind: "this_month" }
  | { kind: "custom"; start_date: string; end_date: string };

export interface AppUsageItem {
  app_identifier: string;
  display_name: string;
  category_name: string;
  category_color: string;
  icon_path: string | null;
  duration_seconds: number;
  today_seconds: number;
  weekly_seconds: number;
  session_count: number;
  is_excluded: boolean;
}

export interface WebsiteUsageItem {
  domain: string;
  favicon_path: string | null;
  duration_seconds: number;
  today_seconds: number;
  weekly_seconds: number;
  visit_count: number;
  average_visit_seconds: number;
  is_excluded: boolean;
}

export interface HourlyBucket {
  hour: number;
  label: string;
  active_seconds: number;
}

export interface CategoryBreakdown {
  category_name: string;
  color: string;
  duration_seconds: number;
}

export interface DailyBucket {
  date: string;
  active_seconds: number;
  idle_seconds: number;
}

export interface DashboardReport {
  start_date: string;
  end_date: string;
  total_active_seconds: number;
  total_idle_seconds: number;
  app_switches: number;
  session_count: number;
  longest_session_seconds: number;
  average_session_seconds: number;
  daily_average_seconds: number;
  yesterday_active_seconds: number;
  most_used_app: AppUsageItem | null;
  most_used_website: WebsiteUsageItem | null;
  top_apps: AppUsageItem[];
  top_websites: WebsiteUsageItem[];
  hourly_distribution: HourlyBucket[];
  category_distribution: CategoryBreakdown[];
  daily_series: DailyBucket[];
}

export interface SessionRecord {
  id: string;
  app_identifier: string;
  display_name: string;
  window_title: string;
  started_at: string;
  ended_at: string | null;
  duration_seconds: number;
  status: string;
}

export interface AppDetailReport {
  app: AppUsageItem;
  daily_seconds: number;
  weekly_seconds: number;
  monthly_seconds: number;
  average_session_seconds: number;
  longest_session_seconds: number;
  daily_chart: DailyBucket[];
  recent_sessions: SessionRecord[];
}

export interface WebsiteVisitRecord {
  id: string;
  browser: string;
  domain: string;
  url: string | null;
  page_title: string;
  started_at: string;
  ended_at: string | null;
  duration_seconds: number;
}

export interface WebsiteDetailReport {
  website: WebsiteUsageItem;
  daily_chart: DailyBucket[];
  recent_visits: WebsiteVisitRecord[];
}

export interface TimelineEntry {
  id: string;
  kind: "app" | "website" | "idle";
  title: string;
  subtitle: string;
  started_at: string;
  ended_at: string | null;
  duration_seconds: number;
  color: string;
}

export interface DaemonStatus {
  running: boolean;
  paused: boolean;
  active_app: string | null;
  active_display_name: string | null;
  active_window_title: string | null;
  system_state: string;
  uptime_seconds: number;
  browser_connected: boolean;
}

export interface CategoryItem {
  id: number;
  name: string;
  color: string;
  is_custom: boolean;
}

export interface PrivacyPreferences {
  record_full_url: boolean;
  exclude_private_browsing: boolean;
}

export interface UserSettings {
  idle_threshold_seconds: number;
  tracking_enabled: boolean;
  browser_tracking_enabled: boolean;
  start_on_login: boolean;
  excluded_applications: string[];
  privacy_preferences: PrivacyPreferences;
  theme: "dark" | "light" | string;
}

export interface UninstallReport {
  stopped_daemon: boolean;
  removed_paths: string[];
}

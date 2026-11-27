import { invoke } from "@tauri-apps/api/core";
import type {
  AppDetailReport,
  AppUsageItem,
  CategoryItem,
  DaemonStatus,
  DashboardReport,
  DateRangeSpec,
  TimelineEntry,
  UninstallReport,
  UserSettings,
  WebsiteDetailReport,
  WebsiteUsageItem,
} from "../types/daylight";

export const api = {
  getDashboardReport: (range: DateRangeSpec) =>
    invoke<DashboardReport>("get_dashboard_report", { range }),

  listApplications: () => invoke<AppUsageItem[]>("list_applications"),

  getAppDetail: (appIdentifier: string) =>
    invoke<AppDetailReport | null>("get_app_detail", { appIdentifier }),

  listWebsites: () => invoke<WebsiteUsageItem[]>("list_websites"),

  getWebsiteDetail: (domain: string) =>
    invoke<WebsiteDetailReport | null>("get_website_detail", { domain }),

  getTimeline: (date: string) =>
    invoke<TimelineEntry[]>("get_timeline", { date }),

  getDaemonStatus: () => invoke<DaemonStatus>("get_daemon_status"),

  pauseTracking: () => invoke<boolean>("pause_tracking"),

  resumeTracking: () => invoke<boolean>("resume_tracking"),

  getSettings: () => invoke<UserSettings>("get_settings"),

  updateSettings: (settings: UserSettings) =>
    invoke<void>("update_settings", { settings }),

  listCategories: () => invoke<CategoryItem[]>("list_categories"),

  createCategory: (name: string, color: string) =>
    invoke<CategoryItem>("create_category", { name, color }),

  setApplicationCategory: (appIdentifier: string, categoryId: number) =>
    invoke<void>("set_application_category", { appIdentifier, categoryId }),

  renameApplication: (appIdentifier: string, displayName: string) =>
    invoke<void>("rename_application", { appIdentifier, displayName }),

  setApplicationExcluded: (appIdentifier: string, excluded: boolean) =>
    invoke<void>("set_application_excluded", { appIdentifier, excluded }),

  setWebsiteExcluded: (domain: string, excluded: boolean) =>
    invoke<void>("set_website_excluded", { domain, excluded }),

  backupDatabase: () => invoke<string>("backup_database"),

  exportAllJson: () => invoke<string>("export_all_json"),

  deleteAllData: () => invoke<void>("delete_all_data"),

  installBrowserHost: () => invoke<string>("install_browser_host"),

  uninstallDaylight: (removeData: boolean) =>
    invoke<UninstallReport>("uninstall_daylight", { removeData }),
};

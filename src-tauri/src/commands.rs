use chrono::Local;
use std::path::PathBuf;
use tauri::State;

use daylight_core::analytics::{
    AnalyticsEngine, AppDetailReport, AppUsageItem, DashboardReport, DateRangeSpec,
    TimelineEntry, WebsiteDetailReport, WebsiteUsageItem,
};
use daylight_core::{
    install_user_service, uninstall_daylight as core_uninstall_daylight, uninstall_user_service,
    CategoryItem, DaemonControlProxy, Database, EngineStatusSnapshot, StorageRepository,
    UninstallOptions, UninstallReport, UserSettings,
};

pub struct AppState {
    pub repo: StorageRepository,
}

#[tauri::command]
pub fn get_dashboard_report(
    state: State<'_, AppState>,
    range: DateRangeSpec,
) -> Result<DashboardReport, String> {
    let engine = AnalyticsEngine::new(&state.repo);
    engine
        .query_dashboard_report(&range)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_applications(state: State<'_, AppState>) -> Result<Vec<AppUsageItem>, String> {
    let engine = AnalyticsEngine::new(&state.repo);
    engine.list_applications().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_app_detail(
    state: State<'_, AppState>,
    app_identifier: String,
) -> Result<Option<AppDetailReport>, String> {
    let engine = AnalyticsEngine::new(&state.repo);
    engine
        .query_app_detail(&app_identifier)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_websites(state: State<'_, AppState>) -> Result<Vec<WebsiteUsageItem>, String> {
    let engine = AnalyticsEngine::new(&state.repo);
    engine.list_websites().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_website_detail(
    state: State<'_, AppState>,
    domain: String,
) -> Result<Option<WebsiteDetailReport>, String> {
    let engine = AnalyticsEngine::new(&state.repo);
    engine
        .query_website_detail(&domain)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_timeline(
    state: State<'_, AppState>,
    date: String,
) -> Result<Vec<TimelineEntry>, String> {
    let engine = AnalyticsEngine::new(&state.repo);
    engine.query_timeline(&date).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_daemon_status() -> Result<EngineStatusSnapshot, String> {
    let Ok(conn) = zbus::Connection::session().await else {
        return Ok(EngineStatusSnapshot::default());
    };
    let Ok(proxy) = DaemonControlProxy::new(&conn).await else {
        return Ok(EngineStatusSnapshot::default());
    };
    match proxy.get_status().await {
        Ok(json) => Ok(serde_json::from_str(&json).unwrap_or_default()),
        Err(_) => Ok(EngineStatusSnapshot::default()),
    }
}

#[tauri::command]
pub async fn pause_tracking() -> Result<bool, String> {
    let conn = zbus::Connection::session()
        .await
        .map_err(|e| e.to_string())?;
    let proxy = DaemonControlProxy::new(&conn)
        .await
        .map_err(|e| e.to_string())?;
    proxy.pause().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn resume_tracking() -> Result<bool, String> {
    let conn = zbus::Connection::session()
        .await
        .map_err(|e| e.to_string())?;
    let proxy = DaemonControlProxy::new(&conn)
        .await
        .map_err(|e| e.to_string())?;
    proxy.resume().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<UserSettings, String> {
    state.repo.get_settings().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: UserSettings,
) -> Result<(), String> {
    let prev = state.repo.get_settings().map_err(|e| e.to_string())?;
    state
        .repo
        .update_settings(&settings)
        .map_err(|e| e.to_string())?;

    if prev.start_on_login != settings.start_on_login {
        if settings.start_on_login {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let daemon_bin = dir.join("daylightd");
                    if daemon_bin.exists() {
                        let _ = install_user_service(&daemon_bin, true);
                    }
                }
            }
        } else {
            let _ = uninstall_user_service();
        }
    }

    if prev.tracking_enabled != settings.tracking_enabled {
        if let Ok(conn) = zbus::Connection::session().await {
            if let Ok(proxy) = DaemonControlProxy::new(&conn).await {
                if settings.tracking_enabled {
                    let _ = proxy.resume().await;
                } else {
                    let _ = proxy.pause().await;
                }
            }
        }
    }

    Ok(())
}

#[tauri::command]
pub fn list_categories(state: State<'_, AppState>) -> Result<Vec<CategoryItem>, String> {
    state.repo.list_categories().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_category(
    state: State<'_, AppState>,
    name: String,
    color: String,
) -> Result<CategoryItem, String> {
    state
        .repo
        .create_category(&name, &color)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_application_category(
    state: State<'_, AppState>,
    app_identifier: String,
    category_id: i64,
) -> Result<(), String> {
    state
        .repo
        .set_application_category(&app_identifier, category_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn rename_application(
    state: State<'_, AppState>,
    app_identifier: String,
    display_name: String,
) -> Result<(), String> {
    state
        .repo
        .rename_application(&app_identifier, &display_name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_application_excluded(
    state: State<'_, AppState>,
    app_identifier: String,
    excluded: bool,
) -> Result<(), String> {
    state
        .repo
        .set_application_excluded(&app_identifier, excluded)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_website_excluded(
    state: State<'_, AppState>,
    domain: String,
    excluded: bool,
) -> Result<(), String> {
    state
        .repo
        .set_website_excluded(&domain, excluded)
        .map_err(|e| e.to_string())
}

fn daylight_data_dir() -> PathBuf {
    Database::default_path()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

#[tauri::command]
pub fn backup_database(state: State<'_, AppState>) -> Result<String, String> {
    let ts = Local::now().format("%Y%m%d-%H%M%S");
    let dest = daylight_data_dir()
        .join("backups")
        .join(format!("daylight-backup-{}.db", ts));
    state
        .repo
        .backup_database(&dest)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_all_json(state: State<'_, AppState>) -> Result<String, String> {
    let ts = Local::now().format("%Y%m%d-%H%M%S");
    let dest = daylight_data_dir()
        .join("exports")
        .join(format!("daylight-export-{}.json", ts));
    state
        .repo
        .export_all_json(&dest)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_all_data(state: State<'_, AppState>) -> Result<(), String> {
    state
        .repo
        .delete_all_collected_data()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn install_browser_host() -> Result<String, String> {
    let host_exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("daylight-native-host")))
        .filter(|p| p.exists())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".local/bin/daylight-native-host"))
                .filter(|p| p.exists())
        })
        .ok_or_else(|| "daylight-native-host binary not found".to_string())?;

    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME environment variable not set".to_string())?;

    let host_dir = home.join(".mozilla/native-messaging-hosts");
    std::fs::create_dir_all(&host_dir).map_err(|e| e.to_string())?;
    let manifest_path = host_dir.join("org.daylight.browser.json");
    let manifest = serde_json::json!({
        "name": "org.daylight.browser",
        "description": "Daylight Privacy-First Screen Time Native Messaging Host",
        "path": host_exe.to_string_lossy(),
        "type": "stdio",
        "allowed_extensions": ["daylight@daylight.local"]
    });
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    std::fs::write(&manifest_path, json).map_err(|e| e.to_string())?;
    Ok(manifest_path.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn uninstall_daylight(
    app: tauri::AppHandle,
    remove_data: bool,
) -> Result<UninstallReport, String> {
    let report = core_uninstall_daylight(UninstallOptions {
        remove_data,
        remove_binaries: true,
    })
    .await;

    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        app.exit(0);
    });

    Ok(report)
}

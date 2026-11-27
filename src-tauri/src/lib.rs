mod commands;

use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Manager, WindowEvent,
};

use commands::AppState;
use daylight_core::{DaemonControlProxy, Database, StorageRepository};

/// Locate a companion binary (`daylightd`, `daylight-native-host`, etc.)
/// checking next to the executable, inside Tauri's `resource_dir/bin`, and `~/.local/bin`.
pub(crate) fn find_binary(name: &str, resource_dir: Option<&Path>) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(name);
            if sibling.exists() {
                return Some(sibling);
            }
        }
    }
    if let Some(res_dir) = resource_dir {
        let bundled = res_dir.join("bin").join(name);
        if bundled.exists() {
            return Some(bundled);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let local_bin = PathBuf::from(home).join(".local/bin").join(name);
        if local_bin.exists() {
            return Some(local_bin);
        }
    }
    None
}

/// Return a persistent path for a companion binary. When running inside an
/// AppImage (ephemeral `/tmp/.mount_*`), copy it into `~/.local/bin` so
/// systemd units and native-messaging manifests survive AppImage exit.
pub(crate) fn ensure_persistent_binary(name: &str, resource_dir: Option<&Path>) -> Option<PathBuf> {
    let source = find_binary(name, resource_dir)?;
    if std::env::var_os("APPIMAGE").is_some() {
        if let Some(home) = std::env::var_os("HOME") {
            let bin_dir = PathBuf::from(home).join(".local/bin");
            if std::fs::create_dir_all(&bin_dir).is_ok() {
                let dest = bin_dir.join(name);
                if source != dest && std::fs::copy(&source, &dest).is_ok() {
                    let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
                    return Some(dest);
                }
            }
        }
    }
    Some(source)
}

fn ensure_daemon_running(resource_dir: Option<PathBuf>) {
    tauri::async_runtime::spawn(async move {
        let already_running = if let Ok(conn) = zbus::Connection::session().await {
            if let Ok(proxy) = DaemonControlProxy::new(&conn).await {
                proxy.get_status().await.is_ok()
            } else {
                false
            }
        } else {
            false
        };

        if !already_running {
            if let Some(bin) = find_binary("daylightd", resource_dir.as_deref()) {
                let _ = Command::new(bin)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .process_group(0)
                    .spawn();
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db = Database::open_default().expect("Failed to open Daylight SQLite database");
    let repo = StorageRepository::new(db);

    tauri::Builder::default()
        .manage(AppState { repo })
        .setup(|app| {
            ensure_daemon_running(app.path().resource_dir().ok());

            let show_item = MenuItem::with_id(app, "show", "Open Daylight", true, None::<&str>)?;
            let pause_item = MenuItem::with_id(app, "pause", "Pause Tracking", true, None::<&str>)?;
            let resume_item =
                MenuItem::with_id(app, "resume", "Resume Tracking", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu =
                Menu::with_items(app, &[&show_item, &pause_item, &resume_item, &quit_item])?;

            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                    "pause" => {
                        tauri::async_runtime::spawn(async {
                            let _ = commands::pause_tracking().await;
                        });
                    }
                    "resume" => {
                        tauri::async_runtime::spawn(async {
                            let _ = commands::resume_tracking().await;
                        });
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard_report,
            commands::list_applications,
            commands::get_app_detail,
            commands::list_websites,
            commands::get_website_detail,
            commands::get_timeline,
            commands::get_daemon_status,
            commands::pause_tracking,
            commands::resume_tracking,
            commands::get_settings,
            commands::update_settings,
            commands::list_categories,
            commands::create_category,
            commands::set_application_category,
            commands::rename_application,
            commands::set_application_excluded,
            commands::set_website_excluded,
            commands::backup_database,
            commands::export_all_json,
            commands::delete_all_data,
            commands::install_browser_host,
            commands::uninstall_daylight,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Daylight desktop application");
}

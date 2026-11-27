use daylight_core::{
    install_user_service, is_user_service_active, is_user_service_enabled, uninstall_daylight,
    uninstall_user_service, DaemonControlProxy, EngineStatusSnapshot, UninstallOptions,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("status");

    match cmd {
        "status" => {
            let conn = zbus::Connection::session().await?;
            let proxy = DaemonControlProxy::new(&conn).await?;
            match proxy.get_status().await {
                Ok(json) => {
                    let snap: EngineStatusSnapshot = serde_json::from_str(&json)?;
                    println!("Daylight Daemon Status:");
                    println!("  Running     : {}", snap.running);
                    println!("  Paused      : {}", snap.paused);
                    println!("  SystemState : {}", snap.system_state);
                    println!("  Uptime      : {}s", snap.uptime_seconds);
                    println!(
                        "  Active App  : {}",
                        snap.active_display_name
                            .as_deref()
                            .or(snap.active_app.as_deref())
                            .unwrap_or("<none>")
                    );
                    println!(
                        "  Window Title: {}",
                        snap.active_window_title.as_deref().unwrap_or("<none>")
                    );
                    println!("  Browser Conn: {}", snap.browser_connected);
                    println!(
                        "  Systemd Unit: enabled={}, active={}",
                        is_user_service_enabled(),
                        is_user_service_active()
                    );
                }
                Err(e) => {
                    eprintln!("daylightd is not running or unreachable over DBus: {}", e);
                    println!(
                        "Systemd Unit: enabled={}, active={}",
                        is_user_service_enabled(),
                        is_user_service_active()
                    );
                    std::process::exit(1);
                }
            }
        }
        "pause" => {
            let conn = zbus::Connection::session().await?;
            let proxy = DaemonControlProxy::new(&conn).await?;
            if proxy.pause().await? {
                println!("Tracking paused.");
            }
        }
        "resume" => {
            let conn = zbus::Connection::session().await?;
            let proxy = DaemonControlProxy::new(&conn).await?;
            if proxy.resume().await? {
                println!("Tracking resumed.");
            }
        }
        "stop" => {
            let conn = zbus::Connection::session().await?;
            let proxy = DaemonControlProxy::new(&conn).await?;
            if proxy.stop().await? {
                println!("Stop signal sent to daylightd.");
            }
        }
        "install-service" => {
            let exe = std::env::current_exe()?
                .parent()
                .expect("exe parent")
                .join("daylightd");
            if !exe.exists() {
                eprintln!("Could not find daylightd binary at {:?}", exe);
                std::process::exit(1);
            }
            let start_now = args.iter().any(|a| a == "--start");
            let path = install_user_service(&exe, start_now)?;
            println!("Installed systemd user unit at {:?}", path);
        }
        "uninstall-service" => {
            uninstall_user_service()?;
            println!("Uninstalled systemd user unit.");
        }
        "uninstall" => {
            let keep_data = args.iter().any(|a| a == "--keep-data");
            let report = uninstall_daylight(UninstallOptions {
                remove_data: !keep_data,
                remove_binaries: true,
            })
            .await;
            println!(
                "Daylight uninstalled (daemon stopped: {}).",
                report.stopped_daemon
            );
            for path in &report.removed_paths {
                println!("  Removed: {}", path);
            }
        }
        "install-browser-host" => {
            let host_exe = std::env::current_exe()?
                .parent()
                .expect("exe parent")
                .join("daylight-native-host");
            if !host_exe.exists() {
                eprintln!(
                    "Could not find daylight-native-host binary at {:?}",
                    host_exe
                );
                std::process::exit(1);
            }
            let home = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .ok_or("HOME not set")?;
            let host_dir = home.join(".mozilla/native-messaging-hosts");
            std::fs::create_dir_all(&host_dir)?;
            let manifest_path = host_dir.join("org.daylight.browser.json");
            let manifest = serde_json::json!({
                "name": "org.daylight.browser",
                "description": "Daylight Privacy-First Screen Time Native Messaging Host",
                "path": host_exe.to_string_lossy(),
                "type": "stdio",
                "allowed_extensions": ["daylight@daylight.local"]
            });
            std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;
            println!(
                "Installed Firefox native messaging manifest at {:?}",
                manifest_path
            );
        }
        _ => {
            eprintln!("Usage: daylight-ctl <status|pause|resume|stop|install-service [--start]|uninstall-service|install-browser-host>");
            std::process::exit(2);
        }
    }

    Ok(())
}

use std::path::{Path, PathBuf};
use std::process::Command;
use serde::{Deserialize, Serialize};

use crate::daemon::DaemonControlProxy;
use crate::error::{DaylightError, Result};

pub const SERVICE_NAME: &str = "daylightd.service";

pub fn user_systemd_dir() -> PathBuf {
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    config_dir.join("systemd").join("user")
}

pub fn user_service_path() -> PathBuf {
    user_systemd_dir().join(SERVICE_NAME)
}

pub fn generate_systemd_unit(exec_path: &Path) -> String {
    format!(
        "[Unit]\n\
         Description=Daylight Privacy-First Screen Time Tracking Daemon\n\
         PartOf=graphical-session.target\n\
         After=graphical-session.target\n\
         \n\
         [Service]\n\
         Type=simple\n\
         ExecStart={}\n\
         Restart=on-failure\n\
         RestartSec=3\n\
         Environment=RUST_LOG=daylight_core=info\n\
         \n\
         [Install]\n\
         WantedBy=graphical-session.target\n",
        exec_path.display()
    )
}

pub fn install_user_service(exec_path: &Path, enable_and_start: bool) -> Result<PathBuf> {
    let dir = user_systemd_dir();
    std::fs::create_dir_all(&dir)?;

    let path = user_service_path();
    let unit_content = generate_systemd_unit(exec_path);
    std::fs::write(&path, unit_content)?;

    run_systemctl(&["--user", "daemon-reload"])?;
    if enable_and_start {
        run_systemctl(&["--user", "enable", "--now", SERVICE_NAME])?;
    } else {
        run_systemctl(&["--user", "enable", SERVICE_NAME])?;
    }

    Ok(path)
}

pub fn uninstall_user_service() -> Result<()> {
    let _ = run_systemctl(&["--user", "disable", "--now", SERVICE_NAME]);
    let path = user_service_path();
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    let _ = run_systemctl(&["--user", "daemon-reload"]);
    Ok(())
}

pub fn is_user_service_enabled() -> bool {
    Command::new("systemctl")
        .args(["--user", "is-enabled", SERVICE_NAME])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn is_user_service_active() -> bool {
    Command::new("systemctl")
        .args(["--user", "is-active", SERVICE_NAME])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn run_systemctl(args: &[&str]) -> Result<()> {
    let output = Command::new("systemctl").args(args).output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(DaylightError::Provider(format!(
            "systemctl {} failed: {}",
            args.join(" "),
            stderr.trim()
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallOptions {
    pub remove_data: bool,
    pub remove_binaries: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallReport {
    pub stopped_daemon: bool,
    pub removed_paths: Vec<String>,
}

/// Cleanly uninstalls Daylight user-space components (daemon, systemd unit, Firefox host,
/// desktop launchers, icon, and optionally SQLite data and `~/.local/bin` binaries).
pub async fn uninstall_daylight(options: UninstallOptions) -> UninstallReport {
    let mut stopped_daemon = false;

    if let Ok(conn) = zbus::Connection::session().await {
        if let Ok(proxy) = DaemonControlProxy::new(&conn).await {
            if proxy.stop().await.unwrap_or(false) {
                stopped_daemon = true;
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            }
        }
    }

    let _ = uninstall_user_service();

    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);

    let removed_paths = uninstall_daylight_in_dirs(
        &home,
        &data_home,
        runtime_dir.as_deref(),
        &options,
    );

    UninstallReport {
        stopped_daemon,
        removed_paths,
    }
}

pub fn uninstall_daylight_in_dirs(
    home: &Path,
    data_home: &Path,
    runtime_dir: Option<&Path>,
    options: &UninstallOptions,
) -> Vec<String> {
    let mut removed = Vec::new();

    let mut files_to_remove = vec![
        home.join(".mozilla/native-messaging-hosts/org.daylight.browser.json"),
        data_home.join("applications/daylight.desktop"),
        home.join("Desktop/daylight.desktop"),
        data_home.join("icons/hicolor/scalable/apps/daylight.svg"),
    ];

    if options.remove_binaries {
        let local_bin = home.join(".local/bin");
        for bin in [
            "daylight-desktop",
            "daylightd",
            "daylight-ctl",
            "daylight-native-host",
            "daylight-diag",
        ] {
            files_to_remove.push(local_bin.join(bin));
        }
    }

    for path in files_to_remove {
        if path.exists() && std::fs::remove_file(&path).is_ok() {
            removed.push(path.to_string_lossy().into_owned());
        }
    }

    if options.remove_data {
        let data_dir = data_home.join("daylight");
        if data_dir.exists() && std::fs::remove_dir_all(&data_dir).is_ok() {
            removed.push(data_dir.to_string_lossy().into_owned());
        }
    }

    if let Some(rt) = runtime_dir {
        let rt_dir = rt.join("daylight");
        if rt_dir.exists() && std::fs::remove_dir_all(&rt_dir).is_ok() {
            removed.push(rt_dir.to_string_lossy().into_owned());
        }
    }

    let gnome_ext_dir = data_home.join("gnome-shell/extensions/daylight@daylight.local");
    if gnome_ext_dir.exists() {
        let _ = Command::new("gnome-extensions")
            .args(["disable", "daylight@daylight.local"])
            .output();
        if std::fs::remove_dir_all(&gnome_ext_dir).is_ok() {
            removed.push(gnome_ext_dir.to_string_lossy().into_owned());
        }
    }

    removed
}

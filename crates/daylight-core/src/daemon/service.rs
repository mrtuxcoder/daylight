use std::path::{Path, PathBuf};
use std::process::Command;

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

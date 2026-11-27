use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tracing::debug;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplicationIdentity {
    /// Canonical application identifier (e.g. "org.kde.konsole", "firefox")
    pub app_identifier: String,
    /// Human-friendly display name (e.g. "Konsole", "Mozilla Firefox")
    pub display_name: String,
    /// Executable path or command name if available
    pub executable: Option<String>,
    /// Icon name or path from .desktop file
    pub icon_name: Option<String>,
    /// Path to the matched .desktop file, if found
    pub desktop_file_path: Option<PathBuf>,
}

#[derive(Debug, Default)]
struct DesktopEntry {
    name: Option<String>,
    icon: Option<String>,
    exec: Option<String>,
    startup_wm_class: Option<String>,
}

pub struct IdentityResolver {
    cache: HashMap<String, ApplicationIdentity>,
    search_dirs: Vec<PathBuf>,
}

impl Default for IdentityResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl IdentityResolver {
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
            search_dirs: Self::default_xdg_app_dirs(),
        }
    }

    /// Create a resolver with custom search directories (useful for testing)
    pub fn with_search_dirs(search_dirs: Vec<PathBuf>) -> Self {
        Self {
            cache: HashMap::new(),
            search_dirs,
        }
    }

    fn default_xdg_app_dirs() -> Vec<PathBuf> {
        let mut dirs = Vec::new();

        if let Some(home) = std::env::var_os("HOME") {
            let home_path = PathBuf::from(home);
            dirs.push(home_path.join(".local/share/applications"));
            dirs.push(home_path.join(".local/share/flatpak/exports/share/applications"));
        }

        if let Some(xdg_data_home) = std::env::var_os("XDG_DATA_HOME") {
            let p = PathBuf::from(xdg_data_home).join("applications");
            if !dirs.contains(&p) {
                dirs.push(p);
            }
        }

        let xdg_data_dirs = std::env::var("XDG_DATA_DIRS")
            .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
        for dir in xdg_data_dirs.split(':').filter(|s| !s.is_empty()) {
            let p = PathBuf::from(dir).join("applications");
            if !dirs.contains(&p) {
                dirs.push(p);
            }
        }

        let flatpak_sys = PathBuf::from("/var/lib/flatpak/exports/share/applications");
        if !dirs.contains(&flatpak_sys) {
            dirs.push(flatpak_sys);
        }

        dirs
    }

    /// Resolve application identity from raw window event fields
    pub fn resolve(
        &mut self,
        app_id: &str,
        resource_class: &str,
        pid: Option<u32>,
    ) -> ApplicationIdentity {
        let canonical_id = normalize_app_id(app_id, resource_class);
        let exe_from_pid = pid.and_then(read_proc_exe);

        if let Some(cached) = self.cache.get(&canonical_id) {
            let mut identity = cached.clone();
            if identity.executable.is_none() && exe_from_pid.is_some() {
                identity.executable = exe_from_pid;
            }
            return identity;
        }

        let mut identity =
            if let Some((path, entry)) = self.find_desktop_entry(&canonical_id, resource_class) {
                ApplicationIdentity {
                    app_identifier: canonical_id.clone(),
                    display_name: entry.name.unwrap_or_else(|| prettify_app_id(&canonical_id)),
                    executable: exe_from_pid
                        .or_else(|| entry.exec.as_deref().and_then(extract_exec_binary)),
                    icon_name: entry.icon,
                    desktop_file_path: Some(path),
                }
            } else {
                ApplicationIdentity {
                    app_identifier: canonical_id.clone(),
                    display_name: prettify_app_id(&canonical_id),
                    executable: exe_from_pid,
                    icon_name: None,
                    desktop_file_path: None,
                }
            };

        if identity.display_name.is_empty() {
            identity.display_name = "Unknown Application".to_string();
        }

        debug!("Resolved identity for '{}': {:?}", canonical_id, identity);
        self.cache.insert(canonical_id, identity.clone());
        identity
    }

    fn find_desktop_entry(
        &self,
        app_id: &str,
        resource_class: &str,
    ) -> Option<(PathBuf, DesktopEntry)> {
        let candidates = [
            format!("{}.desktop", app_id),
            format!("{}.desktop", app_id.to_lowercase()),
            format!("{}.desktop", resource_class),
            format!("{}.desktop", resource_class.to_lowercase()),
        ];

        for dir in &self.search_dirs {
            if !dir.exists() {
                continue;
            }
            for candidate in &candidates {
                if candidate == ".desktop" {
                    continue;
                }
                let path = dir.join(candidate);
                if path.is_file() {
                    if let Some(entry) = parse_desktop_file(&path) {
                        return Some((path, entry));
                    }
                }
            }
        }

        // Secondary pass: check StartupWMClass in case filename differs
        if !resource_class.is_empty() {
            let target_wm = resource_class.to_lowercase();
            for dir in &self.search_dirs {
                let Ok(entries) = std::fs::read_dir(dir) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("desktop") {
                        if let Some(parsed) = parse_desktop_file(&path) {
                            if let Some(ref wm) = parsed.startup_wm_class {
                                if wm.to_lowercase() == target_wm {
                                    return Some((path, parsed));
                                }
                            }
                        }
                    }
                }
            }
        }

        None
    }
}

fn normalize_app_id(app_id: &str, resource_class: &str) -> String {
    let raw = if !app_id.trim().is_empty() && app_id != "unknown" {
        app_id.trim()
    } else if !resource_class.trim().is_empty() {
        resource_class.trim()
    } else {
        "unknown"
    };

    raw.strip_suffix(".desktop").unwrap_or(raw).to_string()
}

fn prettify_app_id(app_id: &str) -> String {
    if app_id == "unknown" || app_id.is_empty() {
        return "Unknown Application".to_string();
    }
    // For reverse-DNS names like "org.kde.konsole", take the last segment
    let base = app_id.rsplit('.').next().unwrap_or(app_id);
    let mut chars = base.chars();
    match chars.next() {
        None => app_id.to_string(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn read_proc_exe(pid: u32) -> Option<String> {
    let proc_exe = format!("/proc/{}/exe", pid);
    std::fs::read_link(proc_exe)
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

fn extract_exec_binary(exec_line: &str) -> Option<String> {
    // Strip field codes (%u, %F, etc.) and env prefixes, return binary token
    let trimmed = exec_line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let first = trimmed.split_whitespace().next()?;
    Some(first.trim_matches('"').to_string())
}

fn parse_desktop_file(path: &Path) -> Option<DesktopEntry> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut in_desktop_entry = false;
    let mut entry = DesktopEntry::default();

    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        if let Some((key, val)) = line.split_once('=') {
            let key = key.trim();
            let val = val.trim();
            match key {
                "Name" if entry.name.is_none() => entry.name = Some(val.to_string()),
                "Icon" if entry.icon.is_none() => entry.icon = Some(val.to_string()),
                "Exec" if entry.exec.is_none() => entry.exec = Some(val.to_string()),
                "StartupWMClass" if entry.startup_wm_class.is_none() => {
                    entry.startup_wm_class = Some(val.to_string())
                }
                _ => {}
            }
        }
    }

    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_and_prettify() {
        assert_eq!(
            normalize_app_id("org.kde.kcalc.desktop", "kcalc"),
            "org.kde.kcalc"
        );
        assert_eq!(normalize_app_id("", "firefox"), "firefox");
        assert_eq!(prettify_app_id("org.kde.kcalc"), "Kcalc");
        assert_eq!(prettify_app_id("firefox"), "Firefox");
    }

    #[test]
    fn test_desktop_file_resolution() {
        let temp_dir =
            std::env::temp_dir().join(format!("daylight_id_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let desktop_path = temp_dir.join("org.example.TestApp.desktop");
        std::fs::write(
            &desktop_path,
            "[Desktop Entry]\nName=Test App\nExec=/usr/bin/test-app %u\nIcon=test-icon\nStartupWMClass=TestAppClass\n",
        )
        .unwrap();

        let mut resolver = IdentityResolver::with_search_dirs(vec![temp_dir.clone()]);
        let id = resolver.resolve("org.example.TestApp", "", None);

        assert_eq!(id.app_identifier, "org.example.TestApp");
        assert_eq!(id.display_name, "Test App");
        assert_eq!(id.executable.as_deref(), Some("/usr/bin/test-app"));
        assert_eq!(id.icon_name.as_deref(), Some("test-icon"));

        // Test StartupWMClass fallback
        let id2 = resolver.resolve("unknown", "TestAppClass", None);
        assert_eq!(id2.display_name, "Test App");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}

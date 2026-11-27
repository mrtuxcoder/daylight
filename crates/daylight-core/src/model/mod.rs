use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ProviderType {
    KWinWayland,
    GnomeWayland,
    Hyprland,
    Sway,
    X11,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowEvent {
    /// Desktop entry ID or app identifier (e.g. "firefox", "org.kde.konsole")
    pub app_id: String,
    /// Window title / caption
    pub window_title: String,
    /// Resource class / WM_CLASS
    pub resource_class: String,
    /// Process ID if known
    pub pid: Option<u32>,
    /// UTC timestamp of the event
    pub timestamp: DateTime<Utc>,
    /// Originating provider
    pub provider: ProviderType,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_window_event_serialization() {
        let event = WindowEvent {
            app_id: "org.kde.konsole".to_string(),
            window_title: "mrtuxcoder@fedora:~".to_string(),
            resource_class: "konsole".to_string(),
            pid: Some(1234),
            timestamp: Utc::now(),
            provider: ProviderType::KWinWayland,
        };

        let json = serde_json::to_string(&event).expect("Serialize to JSON");
        assert!(json.contains("org.kde.konsole"));
        assert!(json.contains("1234"));

        let deserialized: WindowEvent = serde_json::from_str(&json).expect("Deserialize from JSON");
        assert_eq!(deserialized.app_id, "org.kde.konsole");
        assert_eq!(deserialized.pid, Some(1234));
        assert_eq!(deserialized.provider, ProviderType::KWinWayland);
    }
}


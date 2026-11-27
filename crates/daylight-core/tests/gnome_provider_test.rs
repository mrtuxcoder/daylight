use uuid::Uuid;

use daylight_core::provider::gnome::install_extension_to_dir;
use daylight_core::{
    detect_desktop_environment, uninstall_daylight_in_dirs, GnomeWaylandProvider, ProviderType,
    TrackingProvider, UninstallOptions,
};

#[test]
fn test_desktop_environment_detection() {
    assert_eq!(
        detect_desktop_environment(Some("KDE")),
        ProviderType::KWinWayland
    );
    assert_eq!(
        detect_desktop_environment(Some("fedora:KDE")),
        ProviderType::KWinWayland
    );
    assert_eq!(
        detect_desktop_environment(Some("GNOME")),
        ProviderType::GnomeWayland
    );
    assert_eq!(
        detect_desktop_environment(Some("ubuntu:GNOME")),
        ProviderType::GnomeWayland
    );
    assert_eq!(detect_desktop_environment(None), ProviderType::KWinWayland);
}

#[test]
fn test_gnome_extension_install_and_uninstall_cleanup() {
    let root = std::env::temp_dir().join(format!("daylight_gnome_ext_{}", Uuid::new_v4()));
    let home = root.join("home");
    let data_home = home.join(".local/share");
    let ext_dir = data_home.join("gnome-shell/extensions/daylight@daylight.local");

    let installed = install_extension_to_dir(&ext_dir).expect("Install extension");
    assert!(installed);
    assert!(ext_dir.join("metadata.json").exists());
    assert!(ext_dir.join("extension.js").exists());

    let meta: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(ext_dir.join("metadata.json")).unwrap())
            .unwrap();
    assert_eq!(meta["uuid"], "daylight@daylight.local");

    // Idempotent second call
    let installed_again = install_extension_to_dir(&ext_dir).expect("Idempotent install");
    assert!(!installed_again);

    // Uninstall removes extension directory
    let removed = uninstall_daylight_in_dirs(
        &home,
        &data_home,
        None,
        &UninstallOptions {
            remove_data: false,
            remove_binaries: false,
        },
    );
    assert!(removed
        .iter()
        .any(|p| p.contains("daylight@daylight.local")));
    assert!(!ext_dir.exists());

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn test_gnome_provider_dbus_window_changed() {
    // Only run if session DBus is available in the test environment
    let Ok(client_conn) = zbus::Connection::session().await else {
        return;
    };

    // If daylightd is already running on this machine, skip grabbing org.daylight.Tracker
    let name_taken = client_conn
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &("org.daylight.Tracker",),
        )
        .await
        .ok()
        .and_then(|m| m.body().deserialize::<bool>().ok())
        .unwrap_or(false);
    if name_taken {
        return;
    }

    let tmp_ext = std::env::temp_dir().join(format!("daylight_gnome_dbus_{}", Uuid::new_v4()));
    let mut provider = GnomeWaylandProvider::with_extension_dir(tmp_ext.clone());
    let mut rx = provider.start().await.expect("Start GNOME provider");

    let reply = client_conn
        .call_method(
            Some("org.daylight.Tracker"),
            "/org/daylight/Tracker",
            Some("org.daylight.Tracker"),
            "WindowChanged",
            &(
                "org.gnome.Terminal",
                "gnome-terminal-server",
                "bash",
                4321i32,
            ),
        )
        .await
        .expect("Call WindowChanged");
    let ack: String = reply.body().deserialize().unwrap();
    assert_eq!(ack, "ok");

    let ev = rx.recv().await.expect("Receive WindowEvent");
    assert_eq!(ev.app_id, "org.gnome.Terminal");
    assert_eq!(ev.window_title, "bash");
    assert_eq!(ev.pid, Some(4321));
    assert_eq!(ev.provider, ProviderType::GnomeWayland);

    provider.stop().await.expect("Stop GNOME provider");
    let _ = std::fs::remove_dir_all(&tmp_ext);
}

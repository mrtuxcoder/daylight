pub mod gnome;
pub mod kwin;

use async_trait::async_trait;
use tokio::sync::mpsc;

use crate::error::Result;
use crate::model::{ProviderType, WindowEvent};
use gnome::GnomeWaylandProvider;
use kwin::KWinWaylandProvider;

#[async_trait]
pub trait TrackingProvider: Send + Sync {
    /// Return the provider type identifier
    fn provider_type(&self) -> ProviderType;

    /// Return a human-readable provider name
    fn name(&self) -> &'static str;

    /// Start the provider and return a stream/channel receiver of window events
    async fn start(&mut self) -> Result<mpsc::Receiver<WindowEvent>>;

    /// Cleanly stop the provider and free any desktop resources/scripts
    async fn stop(&mut self) -> Result<()>;
}

pub enum AnyTrackingProvider {
    KWin(KWinWaylandProvider),
    Gnome(GnomeWaylandProvider),
}

#[async_trait]
impl TrackingProvider for AnyTrackingProvider {
    fn provider_type(&self) -> ProviderType {
        match self {
            Self::KWin(p) => p.provider_type(),
            Self::Gnome(p) => p.provider_type(),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::KWin(p) => p.name(),
            Self::Gnome(p) => p.name(),
        }
    }

    async fn start(&mut self) -> Result<mpsc::Receiver<WindowEvent>> {
        match self {
            Self::KWin(p) => p.start().await,
            Self::Gnome(p) => p.start().await,
        }
    }

    async fn stop(&mut self) -> Result<()> {
        match self {
            Self::KWin(p) => p.stop().await,
            Self::Gnome(p) => p.stop().await,
        }
    }
}

/// Detects whether the current desktop is KDE or GNOME from `XDG_CURRENT_DESKTOP`.
pub fn detect_desktop_environment(xdg_current_desktop: Option<&str>) -> ProviderType {
    let val = xdg_current_desktop.unwrap_or("").to_lowercase();
    if val.contains("gnome") {
        ProviderType::GnomeWayland
    } else {
        ProviderType::KWinWayland
    }
}

/// Instantiates the appropriate Wayland tracking provider for the current desktop.
pub fn detect_provider() -> AnyTrackingProvider {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
    match detect_desktop_environment(desktop.as_deref()) {
        ProviderType::GnomeWayland => AnyTrackingProvider::Gnome(GnomeWaylandProvider::new()),
        _ => AnyTrackingProvider::KWin(KWinWaylandProvider::new()),
    }
}

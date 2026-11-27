pub mod kwin;

use async_trait::async_trait;
use tokio::sync::mpsc;

use crate::error::Result;
use crate::model::{ProviderType, WindowEvent};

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

pub mod analytics;
pub mod browser;
pub mod daemon;
pub mod db;
pub mod engine;
pub mod error;
pub mod identity;
pub mod idle;
pub mod model;
pub mod provider;
pub mod session;

pub use daemon::{
    run_daemon,
    service::{
        generate_systemd_unit, install_user_service, is_user_service_active,
        is_user_service_enabled, uninstall_daylight, uninstall_daylight_in_dirs,
        uninstall_user_service, UninstallOptions, UninstallReport,
    },
    DaemonControlProxy, InstanceLock,
};
pub use db::{
    repository::{CategoryItem, PrivacyPreferences, StorageRepository, UserSettings},
    Database,
};
pub use engine::{EngineCommand, EngineConfig, EngineEvent, EngineStatusSnapshot, TrackingEngine};
pub use error::{DaylightError, Result};
pub use identity::{ApplicationIdentity, IdentityResolver};
pub use idle::{IdleSupervisor, InactivityStateMachine, RawInactivityInput, SystemState};
pub use model::{ProviderType, WindowEvent};
pub use provider::{
    detect_desktop_environment, detect_provider, gnome::GnomeWaylandProvider,
    kwin::KWinWaylandProvider, AnyTrackingProvider, TrackingProvider,
};
pub use session::{
    interval::{
        split_at_local_midnight, ActivityInterval, DaySlice, IdleInterval, InactivityReason,
    },
    ApplicationSession, SessionManager, SessionStatus, SessionUpdate, TimePoint,
};

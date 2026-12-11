//! Core application state, link policies, settings/profiles, support rules, diagnostics, and updates.

pub mod app_state;
pub mod connection_state;
pub mod diagnostics;
pub mod display_math;
pub mod head_unit_ui;
pub mod link_policy;
pub mod settings;
pub mod update;

pub use app_state::{
    car_to_retry, home_state, is_repeated_attach, should_auto_connect, should_auto_open_aa_server,
    HomeState, SetupProgress,
};
pub use connection_state::{
    CarLink, ConnectionPhase, ConnectionSnapshot, ConnectionStateHolder, WirelessPhase,
};
pub use diagnostics::{hex_preview, DiagnosticLogger, FrameRateCounter, PerfStats};
pub use display_math::{
    compute_aa_display_layout, map_aa_touch, AaDisplayLayout, MappedTouchPoint,
};
pub use head_unit_ui::{inspect_head_unit_ui, HeadUnitUiDecision, AA_PACKAGE};
pub use link_policy::{
    after_failed_attempt, carbit_reconnect_delay_ms, is_transport_io_failure,
    qd_reconnect_delay_ms, should_stop_on_error, MAX_CARBIT_RECONNECT_ATTEMPTS,
};
pub use settings::{
    video_dpi_auto, AaAudioRoute, AaFillMode, CarOrientation, CarProfiles, ResolutionMode,
    UsbRoleOverride, PROFILE_KEYS,
};
pub use update::{is_update_available, parse_latest_release_json, ReleaseInfo, DEFAULT_REPO};

#![allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    dead_code
)]

mod raw {
    include!(concat!(env!("OUT_DIR"), "/everyone_overlay_bindings.rs"));
}

pub use raw::{
    everyone_overlay_callbacks as OverlayCallbacks, everyone_overlay_config as OverlayConfig,
    everyone_overlay_config_values as OverlayConfigValues,
    everyone_overlay_global_settings as OverlayGlobalSettings, everyone_overlay_set_config_values,
    everyone_overlay_set_configs, everyone_overlay_set_connected, everyone_overlay_set_debug,
    everyone_overlay_set_features, everyone_overlay_set_global_settings,
    everyone_overlay_set_mic_devices, everyone_overlay_set_upload_pending, everyone_overlay_start,
};

pub const NAME_CAPACITY: usize = raw::NAME_CAPACITY as usize;
pub const CONFIG_ID_CAPACITY: usize = raw::CONFIG_ID_CAPACITY as usize;
pub const CONFIG_LABEL_CAPACITY: usize = raw::CONFIG_LABEL_CAPACITY as usize;
pub const SETTINGS_TEXT_CAPACITY: usize = raw::SETTINGS_TEXT_CAPACITY as usize;
pub const NOTE_TEXT_CAPACITY: usize = raw::NOTE_TEXT_CAPACITY as usize;
pub const CHAT_TEXT_CAPACITY: usize = raw::CHAT_TEXT_CAPACITY as usize;

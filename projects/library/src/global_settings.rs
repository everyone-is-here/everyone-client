use std::sync::{
    Mutex, OnceLock,
    mpsc::{self, Sender},
};
use std::thread;

use serde::{Deserialize, Serialize};

use everyone_protocol::message_types::PlayerColors;

use crate::config::Config;
use crate::local::{LISTENER_CAMERA, LISTENER_PLAYER};
use crate::rai_pal;

pub const MOD_ID: &str = "everyone";
pub const FILE_NAME: &str = "global-settings.json";
pub const DEFAULT_SERVER: &str = "everyone.raicuparta.com:1337";
pub const DEFAULT_UI_SCALE: f32 = 1.0;
pub const DEFAULT_BACKGROUND_OPACITY: f32 = 0.5;
pub const MIN_BACKGROUND_OPACITY: f32 = 0.0;
pub const MAX_BACKGROUND_OPACITY: f32 = 1.0;
pub const DEFAULT_EVERYONE_MENU_OPACITY: f32 = 1.0;
pub const MIN_EVERYONE_MENU_OPACITY: f32 = 0.3;
pub const MAX_EVERYONE_MENU_OPACITY: f32 = 1.0;
pub const DEFAULT_IN_GAME_UI_OPACITY: f32 = 0.5;
pub const MIN_IN_GAME_UI_OPACITY: f32 = 0.2;
pub const MAX_IN_GAME_UI_OPACITY: f32 = 1.0;

pub fn sanitize_background_opacity(value: f32) -> f32 {
    sanitize_opacity(
        value,
        MIN_BACKGROUND_OPACITY,
        MAX_BACKGROUND_OPACITY,
        DEFAULT_BACKGROUND_OPACITY,
    )
}

pub fn sanitize_everyone_menu_opacity(value: f32) -> f32 {
    sanitize_opacity(
        value,
        MIN_EVERYONE_MENU_OPACITY,
        MAX_EVERYONE_MENU_OPACITY,
        DEFAULT_EVERYONE_MENU_OPACITY,
    )
}

pub fn sanitize_in_game_ui_opacity(value: f32) -> f32 {
    sanitize_opacity(
        value,
        MIN_IN_GAME_UI_OPACITY,
        MAX_IN_GAME_UI_OPACITY,
        DEFAULT_IN_GAME_UI_OPACITY,
    )
}

fn sanitize_opacity(value: f32, minimum: f32, maximum: f32, default: f32) -> f32 {
    if value.is_finite() {
        value.clamp(minimum, maximum)
    } else {
        default
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ListenerSource {
    #[default]
    Player,
    Camera,
}

impl ListenerSource {
    pub fn overlay_value(self) -> i32 {
        match self {
            Self::Player => LISTENER_PLAYER,
            Self::Camera => LISTENER_CAMERA,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct VoiceSettings {
    pub enabled: bool,
    pub mute_mic: bool,
    pub noise_suppression: bool,
    pub mic_index: usize,
    pub listener: ListenerSource,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            mute_mic: false,
            noise_suppression: true,
            mic_index: 0,
            listener: ListenerSource::Player,
        }
    }
}

fn default_primary_color() -> [f32; 3] {
    PlayerColors::DEFAULT.primary.to_array()
}

fn default_secondary_color() -> [f32; 3] {
    PlayerColors::DEFAULT.secondary.to_array()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct GlobalSettings {
    pub server: String,
    pub voice: VoiceSettings,
    pub ui_scale: f32,
    pub background_opacity: f32,
    pub everyone_menu_opacity: f32,
    pub in_game_ui_opacity: f32,
    #[serde(default = "default_primary_color")]
    pub primary_color: [f32; 3],
    #[serde(default = "default_secondary_color")]
    pub secondary_color: [f32; 3],
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            server: DEFAULT_SERVER.to_string(),
            voice: VoiceSettings::default(),
            ui_scale: DEFAULT_UI_SCALE,
            background_opacity: DEFAULT_BACKGROUND_OPACITY,
            everyone_menu_opacity: DEFAULT_EVERYONE_MENU_OPACITY,
            in_game_ui_opacity: DEFAULT_IN_GAME_UI_OPACITY,
            primary_color: default_primary_color(),
            secondary_color: default_secondary_color(),
        }
    }
}

impl GlobalSettings {
    pub fn colors(&self) -> PlayerColors {
        PlayerColors::from_arrays(self.primary_color, self.secondary_color).sanitize()
    }

    pub fn set_colors(&mut self, colors: PlayerColors) {
        let colors = colors.sanitize();
        self.primary_color = colors.primary.to_array();
        self.secondary_color = colors.secondary.to_array();
    }
}

type SaveItem = (Config, GlobalSettings);

static SETTINGS: Mutex<Option<GlobalSettings>> = Mutex::new(None);
static SAVE_SENDER: OnceLock<Mutex<Option<Sender<SaveItem>>>> = OnceLock::new();

fn lock_settings() -> std::sync::MutexGuard<'static, Option<GlobalSettings>> {
    SETTINGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn get() -> GlobalSettings {
    lock_settings().clone().unwrap_or_default()
}

pub fn load(config: &Config) -> GlobalSettings {
    let settings = match rai_pal::read_shared_file(config, MOD_ID, FILE_NAME) {
        Ok(Some(text)) => match serde_json::from_str::<GlobalSettings>(&text) {
            Ok(settings) => {
                save_async(config.clone(), settings.clone());
                settings
            }
            Err(error) => {
                log::warn!("Invalid global settings: {error}. Resetting to defaults.");
                let settings = GlobalSettings::default();
                save_async(config.clone(), settings.clone());
                settings
            }
        },
        Ok(None) => {
            let settings = GlobalSettings::default();
            save_async(config.clone(), settings.clone());
            settings
        }
        Err(error) => {
            log::warn!("Failed to load global settings: {error:#}");
            GlobalSettings::default()
        }
    };

    crate::user_colors::set(settings.colors());
    *lock_settings() = Some(settings.clone());
    settings
}

pub fn update(config: &Config, update: impl FnOnce(&mut GlobalSettings)) {
    let settings = {
        let mut guard = lock_settings();
        let settings = guard.get_or_insert_with(GlobalSettings::default);
        update(settings);
        settings.clone()
    };

    crate::user_colors::set(settings.colors());
    save_async(config.clone(), settings);
}

pub fn server() -> String {
    get().server
}

fn save_async(config: Config, settings: GlobalSettings) {
    let sender_lock = SAVE_SENDER.get_or_init(|| Mutex::new(None));
    let mut sender = sender_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    if sender.is_none() {
        let (tx, rx) = mpsc::channel::<SaveItem>();
        thread::spawn(move || {
            while let Ok((config, settings)) = rx.recv() {
                let text = match serde_json::to_string_pretty(&settings) {
                    Ok(text) => text,
                    Err(error) => {
                        log::warn!("Failed to serialize global settings: {error}");
                        continue;
                    }
                };

                if let Err(error) = rai_pal::write_shared_file(&config, MOD_ID, FILE_NAME, &text) {
                    log::warn!("Failed to save global settings: {error:#}");
                }
            }
        });
        *sender = Some(tx);
    }

    if let Some(sender) = sender.as_ref() {
        let _ = sender.send((config, settings));
    }
}

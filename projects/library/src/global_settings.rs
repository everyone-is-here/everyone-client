use std::sync::{
    Mutex, OnceLock,
    mpsc::{self, Sender},
};
use std::thread;

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::local::{LISTENER_CAMERA, LISTENER_PLAYER};
use crate::rai_pal;

pub const MOD_ID: &str = "everyone";
pub const FILE_NAME: &str = "global-settings.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ServerSettings {
    pub address: String,
    pub port: u16,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            address: "everyone.raicuparta.com".to_string(),
            port: 1337,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub enum ListenerSource {
    #[default]
    Player,
    Camera,
}

impl ListenerSource {
    pub fn from_overlay(value: i32) -> Self {
        if value == LISTENER_CAMERA {
            Self::Camera
        } else {
            Self::Player
        }
    }

    pub fn overlay_value(self) -> i32 {
        match self {
            Self::Player => LISTENER_PLAYER,
            Self::Camera => LISTENER_CAMERA,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct McpSettings {
    pub enabled: bool,
    pub port: u16,
}

impl Default for McpSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 43961,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct GlobalSettings {
    pub server: ServerSettings,
    pub voice: VoiceSettings,
    pub mcp: McpSettings,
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

    save_async(config.clone(), settings);
}

pub fn server() -> String {
    let settings = get();
    format!("{}:{}", settings.server.address, settings.server.port)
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

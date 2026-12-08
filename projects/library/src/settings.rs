use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

const AUTH_BASE_URL: &str = "https://auth.raicuparta.com";
const HTTP_TIMEOUT: Duration = Duration::from_secs(3);
const SCHEMA_URL: &str = "https://raw.githubusercontent.com/everyone-is-here/everyone-client/refs/heads/main/projects/library/schema/everyone-config-schema.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct SearchQuery {
    pub component: String,
    pub tag: String,
    pub object_name: String,
    pub child_path: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ObjectSearch {
    pub include: Vec<SearchQuery>,
    pub exclude: Vec<SearchQuery>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum WorldTextScale {
    #[default]
    Auto,
    Distance,
    Static,
}

impl WorldTextScale {
    fn resolve(self, local_player_defined: bool) -> Self {
        match self {
            Self::Auto if local_player_defined => Self::Static,
            Self::Auto => Self::Distance,
            scale => scale,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RenderingSettings {
    pub shader_name: String,
    pub render_queue: i32,
    pub world_text_scale: WorldTextScale,
}

impl Default for RenderingSettings {
    fn default() -> Self {
        Self {
            shader_name: String::new(),
            render_queue: 4000,
            world_text_scale: WorldTextScale::default(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct OffsetSettings {
    #[serde(
        deserialize_with = "deserialize_vec3",
        serialize_with = "serialize_vec3"
    )]
    pub position_offset: [f32; 3],
    #[serde(
        deserialize_with = "deserialize_vec3",
        serialize_with = "serialize_vec3"
    )]
    pub euler_angles_offset: [f32; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    #[serde(rename = "$schema")]
    pub schema: String,
    pub base_scale: f32,
    pub local_player: ObjectSearch,
    pub main_camera: ObjectSearch,
    pub origin: ObjectSearch,
    pub remote_player: OffsetSettings,
    pub note: OffsetSettings,
    pub rendering: RenderingSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema: SCHEMA_URL.to_string(),
            base_scale: 1.0,
            local_player: ObjectSearch::default(),
            main_camera: ObjectSearch::default(),
            origin: ObjectSearch::default(),
            remote_player: OffsetSettings::default(),
            note: OffsetSettings::default(),
            rendering: RenderingSettings::default(),
        }
    }
}

impl Settings {
    pub fn resolved_world_text_scale(&self) -> WorldTextScale {
        let local_player_defined =
            !self.local_player.include.is_empty() || !self.local_player.exclude.is_empty();
        self.rendering
            .world_text_scale
            .resolve(local_player_defined)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigInfo {
    pub id: String,
    #[serde(default)]
    pub download_count: u32,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Deserialize)]
struct ConfigList {
    configs: Vec<ConfigInfo>,
}

static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);
static CONFIGS: Mutex<Vec<ConfigInfo>> = Mutex::new(Vec::new());
static SELECTED_CONFIG_ID: Mutex<Option<String>> = Mutex::new(None);

pub fn set(settings: Settings) {
    let mut current = SETTINGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *current = Some(settings);
}

pub fn get() -> Settings {
    SETTINGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        .unwrap_or_default()
}

pub fn resolved_world_text_scale() -> WorldTextScale {
    SETTINGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .map_or_else(WorldTextScale::default, Settings::resolved_world_text_scale)
}

pub fn configs() -> Vec<ConfigInfo> {
    CONFIGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

pub fn selected_config_id() -> Option<String> {
    SELECTED_CONFIG_ID
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

pub fn load_remote(game: &str) -> Result<Settings> {
    let configs = fetch_config_list(game)?;
    let selected = configs.first().cloned();

    *CONFIGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = configs;

    let settings = match &selected {
        Some(config) => download_config(&config.id)?,
        None => Settings::default(),
    };

    *SELECTED_CONFIG_ID
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = selected.map(|config| config.id);

    Ok(settings)
}

pub fn reload_remote(game: &str) -> Result<Settings> {
    if let Some(id) = selected_config_id() {
        match download_config(&id) {
            Ok(settings) => return Ok(settings),
            Err(error) => {
                log::warn!("Failed to reload config {id}: {error:#}. Refetching config list.");
            }
        }
    }

    load_remote(game)
}

pub fn use_config(id: &str) -> Result<Settings> {
    let known = CONFIGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .any(|config| config.id == id);
    if !known {
        bail!("unknown config id");
    }

    let settings = download_config(id)?;
    *SELECTED_CONFIG_ID
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(id.to_string());
    Ok(settings)
}

fn fetch_config_list(game: &str) -> Result<Vec<ConfigInfo>> {
    let url = format!("{AUTH_BASE_URL}/everyone-configs?game={game}");
    let text = fetch_text(&url)?;
    let list: ConfigList =
        serde_json::from_str(&text).with_context(|| format!("invalid config list from {url}"))?;
    Ok(list.configs)
}

fn download_config(id: &str) -> Result<Settings> {
    let url = format!("{AUTH_BASE_URL}/everyone-configs/{id}");
    let text = fetch_text(&url)?;
    serde_json::from_str(&text).with_context(|| format!("invalid config from {url}"))
}

fn fetch_text(url: &str) -> Result<String> {
    let agent = ureq::AgentBuilder::new().timeout(HTTP_TIMEOUT).build();
    let response = agent
        .get(url)
        .call()
        .map_err(|error| anyhow!("request failed: {error}"))?;
    response
        .into_string()
        .with_context(|| format!("failed to read response from {url}"))
}

fn deserialize_vec3<'de, D>(deserializer: D) -> Result<[f32; 3], D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    parse_vec3(&value).map_err(D::Error::custom)
}

fn serialize_vec3<S>(value: &[f32; 3], serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(&format!("{},{},{}", value[0], value[1], value[2]))
}

fn parse_vec3(value: &str) -> Result<[f32; 3], String> {
    let mut result = [0.0; 3];
    for (index, part) in value.split(',').take(3).enumerate() {
        result[index] = part
            .trim()
            .parse::<f32>()
            .map_err(|_| format!("invalid vec3: {value}"))?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_partial_settings_with_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"BaseScale": 2.5}"#).unwrap();
        assert_eq!(settings.base_scale, 2.5);
        assert_eq!(settings.rendering.render_queue, 4000);
    }

    #[test]
    fn parses_offsets_from_strings() {
        let settings: Settings =
            serde_json::from_str(r#"{"RemotePlayer": {"PositionOffset": "1,2,3"}}"#).unwrap();
        assert_eq!(settings.remote_player.position_offset, [1.0, 2.0, 3.0]);
        assert_eq!(settings.remote_player.euler_angles_offset, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn auto_world_text_scale_uses_local_player_config() {
        let settings: Settings = serde_json::from_str(r#"{}"#).unwrap();
        assert_eq!(
            settings.resolved_world_text_scale(),
            WorldTextScale::Distance
        );

        let settings: Settings =
            serde_json::from_str(r#"{"LocalPlayer": {"Include": [{"ObjectName": "Player"}]}}"#)
                .unwrap();
        assert_eq!(settings.resolved_world_text_scale(), WorldTextScale::Static);

        let settings: Settings =
            serde_json::from_str(r#"{"Rendering": {"WorldTextScale": "Distance"}}"#).unwrap();
        assert_eq!(
            settings.resolved_world_text_scale(),
            WorldTextScale::Distance
        );
    }
}

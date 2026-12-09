use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

const AUTH_BASE_URL: &str = "https://auth.raicuparta.com";
const HTTP_TIMEOUT: Duration = Duration::from_secs(3);
const MY_CONFIG_FILE_NAME: &str = "my-config.json";
pub const MY_CONFIG_ID: &str = "my";
const NO_CONFIG_ID: &str = "none";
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
struct RemoteConfig {
    id: String,
    #[serde(default)]
    download_count: u32,
    #[serde(default)]
    created_at: i64,
    #[serde(default)]
    can_edit: bool,
    #[serde(default)]
    uploader: Option<Uploader>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Uploader {
    name: String,
}

#[derive(Deserialize)]
struct ConfigList {
    configs: Vec<RemoteConfig>,
}

#[derive(Clone, Debug)]
pub struct ConfigEntry {
    pub id: String,
    pub label: String,
    pub tooltip: String,
    pub can_upload: bool,
    pub can_copy: bool,
    pub can_edit: bool,
}

static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);
static CONFIGS: Mutex<Vec<ConfigEntry>> = Mutex::new(Vec::new());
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

pub fn configs() -> Vec<ConfigEntry> {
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

pub fn load_remote(config: &crate::config::Config) -> Result<Settings> {
    ensure_local_config()?;

    let remote = match fetch_config_list(config) {
        Ok(configs) => configs,
        Err(error) => {
            log::warn!("Failed to fetch config list: {error:#}");
            Vec::new()
        }
    };
    let selected = remote
        .first()
        .map_or_else(|| NO_CONFIG_ID.to_string(), |config| config.id.clone());

    let settings = match load_selected(&selected) {
        Ok(settings) => settings,
        Err(error) => {
            log::warn!("Failed to load config {selected}: {error:#}. Using defaults.");
            Settings::default()
        }
    };

    set_config_list(remote);
    *SELECTED_CONFIG_ID
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(selected);

    Ok(settings)
}

pub fn reload_remote(config: &crate::config::Config) -> Result<Settings> {
    let selected = selected_config_id().unwrap_or_else(|| NO_CONFIG_ID.to_string());
    match load_selected(&selected) {
        Ok(settings) => Ok(settings),
        Err(error) => {
            log::warn!("Failed to reload config {selected}: {error:#}. Refetching configs.");
            load_remote(config)
        }
    }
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

    let settings = load_selected(id)?;
    *SELECTED_CONFIG_ID
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(id.to_string());
    Ok(settings)
}

pub fn copy_to_my_config(id: &str) -> Result<Settings> {
    let settings = load_selected(id)?;
    write_my_config(&settings)?;
    Ok(settings)
}

pub fn refresh(config: &crate::config::Config) -> Result<Option<Settings>> {
    ensure_local_config()?;
    let remote = fetch_config_list(config)?;
    let selected = selected_config_id();
    let selected_exists = selected.as_deref().is_some_and(|id| {
        id == MY_CONFIG_ID || id == NO_CONFIG_ID || remote.iter().any(|config| config.id == id)
    });
    let fallback = remote
        .first()
        .map_or_else(|| NO_CONFIG_ID.to_string(), |config| config.id.clone());
    set_config_list(remote);

    if selected.as_deref() == Some(MY_CONFIG_ID) {
        return Ok(Some(read_my_config()?));
    }
    if selected_exists {
        return Ok(None);
    }

    let settings = load_selected(&fallback)?;
    *SELECTED_CONFIG_ID
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(fallback);
    Ok(Some(settings))
}

pub fn delete_config(config: &crate::config::Config, id: &str) -> Result<()> {
    let token = crate::rai_pal::fetch_token(config)?;
    let url = format!("{AUTH_BASE_URL}/everyone-configs/{id}");
    agent()
        .delete(&url)
        .set("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|error| anyhow!("delete failed: {error}"))?;
    Ok(())
}

pub fn upload_my_config(config: &crate::config::Config) -> Result<()> {
    ensure_local_config()?;
    let text = std::fs::read_to_string(local_config_path()?)?;
    let token = crate::rai_pal::fetch_token(config)?;
    let url = format!("{AUTH_BASE_URL}/everyone-configs");
    let body = serde_json::json!({
        "game": config.game_name,
        "config": text,
    })
    .to_string();

    let response = agent()
        .post(&url)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json")
        .send_string(&body)
        .map_err(|error| anyhow!("upload failed: {error}"))?;
    response
        .into_string()
        .with_context(|| format!("failed to read upload response from {url}"))?;

    let remote = fetch_config_list(config)?;
    set_config_list(remote);
    Ok(())
}

fn load_selected(id: &str) -> Result<Settings> {
    match id {
        NO_CONFIG_ID => Ok(Settings::default()),
        MY_CONFIG_ID => read_my_config(),
        _ => download_config(id),
    }
}

fn set_config_list(mut remote: Vec<RemoteConfig>) {
    remote.sort_by(|a, b| {
        b.download_count
            .cmp(&a.download_count)
            .then_with(|| b.created_at.cmp(&a.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut entries = Vec::with_capacity(remote.len() + 2);
    entries.push(ConfigEntry {
        id: MY_CONFIG_ID.to_string(),
        label: "my config".to_string(),
        tooltip: format!("Edit {MY_CONFIG_FILE_NAME} by clicking this mod on Rai Pal"),
        can_upload: true,
        can_copy: false,
        can_edit: false,
    });
    for config in remote {
        let label = config.uploader.as_ref().map_or_else(
            || "unknown user's config".to_string(),
            |uploader| format!("{}'s config", uploader.name),
        );
        entries.push(ConfigEntry {
            id: config.id.clone(),
            label,
            tooltip: format!("{} downloads", config.download_count),
            can_upload: false,
            can_copy: true,
            can_edit: config.can_edit,
        });
    }
    entries.push(ConfigEntry {
        id: NO_CONFIG_ID.to_string(),
        label: "no config".to_string(),
        tooltip: "Use defaults without a custom config.".to_string(),
        can_upload: false,
        can_copy: true,
        can_edit: false,
    });

    *CONFIGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = entries;
}

fn fetch_config_list(config: &crate::config::Config) -> Result<Vec<RemoteConfig>> {
    let url = format!("{AUTH_BASE_URL}/everyone-configs?game={}", config.game_name);
    let token = crate::rai_pal::fetch_token(config)?;
    let text = fetch_text(&url, Some(&token))?;
    let list: ConfigList =
        serde_json::from_str(&text).with_context(|| format!("invalid config list from {url}"))?;
    Ok(list.configs)
}

fn download_config(id: &str) -> Result<Settings> {
    let url = format!("{AUTH_BASE_URL}/everyone-configs/{id}");
    let text = fetch_text(&url, None)?;
    serde_json::from_str(&text).with_context(|| format!("invalid config from {url}"))
}

fn fetch_text(url: &str, token: Option<&str>) -> Result<String> {
    let mut request = agent().get(url);
    if let Some(token) = token {
        request = request.set("Authorization", &format!("Bearer {token}"));
    }
    let response = request
        .call()
        .map_err(|error| anyhow!("request failed: {error}"))?;
    response
        .into_string()
        .with_context(|| format!("failed to read response from {url}"))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(HTTP_TIMEOUT).build()
}

fn ensure_local_config() -> Result<()> {
    if !local_config_path()?.is_file() {
        write_my_config(&Settings::default())?;
    }
    Ok(())
}

fn read_my_config() -> Result<Settings> {
    ensure_local_config()?;
    let path = local_config_path()?;
    let text = std::fs::read_to_string(&path)?;
    match serde_json::from_str::<Settings>(&text) {
        Ok(settings) => Ok(settings),
        Err(error) => {
            log::warn!(
                "Invalid config at {}: {error}. Resetting to defaults.",
                path.display()
            );
            let settings = Settings::default();
            write_my_config(&settings)?;
            Ok(settings)
        }
    }
}

pub(crate) fn write_my_config_json(text: &str) -> Result<Settings> {
    let settings: Settings = serde_json::from_str(text).context("invalid config JSON")?;
    write_my_config(&settings)?;
    Ok(settings)
}

fn write_my_config(settings: &Settings) -> Result<()> {
    let path = local_config_path()?;
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(settings)?)?;
    Ok(())
}

fn local_config_path() -> Result<PathBuf> {
    config_path_for_module(&module_path()?)
        .ok_or_else(|| anyhow!("failed to locate the native config directory"))
}

fn config_path_for_module(module_path: &Path) -> Option<PathBuf> {
    let native_dir = module_path.parent()?.parent()?;
    Some(native_dir.join(MY_CONFIG_FILE_NAME))
}

#[cfg(target_os = "windows")]
fn module_path() -> Result<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    unsafe extern "system" {
        fn GetModuleHandleExW(
            flags: u32,
            module_name: *const u16,
            module: *mut *mut std::ffi::c_void,
        ) -> i32;
        fn GetModuleFileNameW(module: *mut std::ffi::c_void, filename: *mut u16, size: u32) -> u32;
    }

    const FROM_ADDRESS: u32 = 0x4;
    const UNCHANGED_REFCOUNT: u32 = 0x2;

    let mut module = std::ptr::null_mut();
    let found = unsafe {
        GetModuleHandleExW(
            FROM_ADDRESS | UNCHANGED_REFCOUNT,
            module_path as *const () as *const u16,
            &mut module,
        )
    };
    if found == 0 {
        bail!("failed to locate the native library");
    }

    let mut buffer = vec![0u16; 32768];
    let length = unsafe { GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) };
    if length == 0 {
        bail!("failed to read the native library path");
    }

    Ok(PathBuf::from(OsString::from_wide(
        &buffer[..length as usize],
    )))
}

#[cfg(unix)]
fn module_path() -> Result<PathBuf> {
    use std::ffi::{CStr, OsStr};
    use std::os::raw::{c_char, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;

    #[repr(C)]
    struct DlInfo {
        dli_fname: *const c_char,
        dli_fbase: *mut c_void,
        dli_sname: *const c_char,
        dli_saddr: *mut c_void,
    }

    unsafe extern "C" {
        fn dladdr(address: *const c_void, info: *mut DlInfo) -> c_int;
    }

    let mut info = DlInfo {
        dli_fname: std::ptr::null(),
        dli_fbase: std::ptr::null_mut(),
        dli_sname: std::ptr::null(),
        dli_saddr: std::ptr::null_mut(),
    };
    let found = unsafe { dladdr(module_path as *const () as *const c_void, &mut info) };
    if found == 0 || info.dli_fname.is_null() {
        bail!("failed to locate the native library");
    }

    let file_path = unsafe { CStr::from_ptr(info.dli_fname) };
    Ok(PathBuf::from(OsStr::from_bytes(file_path.to_bytes())))
}

#[cfg(not(any(unix, windows)))]
fn module_path() -> Result<PathBuf> {
    std::env::current_exe().map_err(Into::into)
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
    fn locates_local_config_in_the_native_directory() {
        let path =
            config_path_for_module(Path::new("/mod/native/win-x64/everyone_library.dll")).unwrap();
        assert_eq!(path, Path::new("/mod/native").join(MY_CONFIG_FILE_NAME));
    }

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

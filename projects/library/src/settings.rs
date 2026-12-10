use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI8, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

const AUTH_BASE_URL: &str = "https://auth.raicuparta.com";
const HTTP_TIMEOUT: Duration = Duration::from_secs(3);
const MY_CONFIG_FILE_NAME: &str = "my-config.json";
pub const MY_CONFIG_ID: &str = "my";
const PRESET_AUTO_ID: &str = "preset:auto";
const PRESET_PLAYER_ID: &str = "preset:player";
const PRESET_CAMERA_ID: &str = "preset:camera";

const AUTO_PRESET_LABEL: &str = "[PRESET]: Auto";
const AUTO_PRESET_FIRST_PERSON_LABEL: &str = "[PRESET]: Auto (First Person)";
const AUTO_PRESET_THIRD_PERSON_LABEL: &str = "[PRESET]: Auto (Third Person)";

/// Camera mode reported by the engine for the current game:
/// -1 unknown, 0 third person, 1 first person.
static CAMERA_MODE: AtomicI8 = AtomicI8::new(-1);

fn camera_mode() -> Option<bool> {
    match CAMERA_MODE.load(Ordering::Relaxed) {
        1 => Some(true),
        0 => Some(false),
        _ => None,
    }
}

fn auto_preset_label(first_person: Option<bool>) -> &'static str {
    match first_person {
        Some(true) => AUTO_PRESET_FIRST_PERSON_LABEL,
        Some(false) => AUTO_PRESET_THIRD_PERSON_LABEL,
        None => AUTO_PRESET_LABEL,
    }
}

/// Engines report whether the game is first person so the auto preset can say
/// what it resolves to. Returns true when the mode changed.
pub fn set_camera_mode(first_person: Option<bool>) -> bool {
    let value = match first_person {
        Some(true) => 1,
        Some(false) => 0,
        None => -1,
    };
    if CAMERA_MODE.swap(value, Ordering::Relaxed) == value {
        return false;
    }

    let mut configs = CONFIGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(auto) = configs.iter_mut().find(|entry| entry.id == PRESET_AUTO_ID) {
        auto.label = auto_preset_label(first_person).to_string();
    }
    true
}

/// Reserved component value that each engine resolves to the object it already
/// uses as the main camera for rendering. It honours that engine's normal main
/// camera resolution, including the `MainCamera` config, so the player and the
/// rendered camera can never disagree.
pub const MAIN_CAMERA_QUERY: &str = "<MainCamera>";

/// Reserved component value that each engine resolves to its default local
/// player object: the object tagged `Player` on Unity and Godot, the player pawn
/// on Unreal.
pub const PLAYER_QUERY: &str = "<Player>";

/// Settings for each built-in preset. Presets are configs that ship with the
/// client instead of coming from the server or the local my-config file.
fn preset_settings(id: &str) -> Option<Settings> {
    let local_player = match id {
        // Auto has no queries on purpose: each engine resolves it to its own
        // default. Unreal anchors third person games on the player pawn and
        // first person games on the main camera.
        PRESET_AUTO_ID => return Some(Settings::default()),
        PRESET_PLAYER_ID => vec![SearchQuery {
            component: PLAYER_QUERY.to_string(),
            ..SearchQuery::default()
        }],
        PRESET_CAMERA_ID => vec![SearchQuery {
            component: MAIN_CAMERA_QUERY.to_string(),
            ..SearchQuery::default()
        }],
        _ => return None,
    };
    let mut settings = Settings::default();
    settings.local_player.include = local_player;
    Some(settings)
}

fn is_preset(id: &str) -> bool {
    matches!(id, PRESET_AUTO_ID | PRESET_PLAYER_ID | PRESET_CAMERA_ID)
}

/// Presets are configs that ship with the client instead of coming from the
/// server or the local my-config file. They can be selected and copied, and
/// the non-default ones can be shared like any other config.
fn preset_entries() -> Vec<ConfigEntry> {
    [
        (PRESET_AUTO_ID, auto_preset_label(camera_mode())),
        (
            PRESET_PLAYER_ID,
            "[PRESET]: Third Person (object tagged as Player)",
        ),
        (
            PRESET_CAMERA_ID,
            "[PRESET]: First Person (camera is player)",
        ),
    ]
    .into_iter()
    .map(|(id, label)| ConfigEntry {
        id: id.to_string(),
        label: label.to_string(),
        tooltip: String::new(),
        // Auto is the default, so there is nothing to share for it.
        can_upload: id != PRESET_AUTO_ID,
        can_copy: true,
        can_edit: false,
    })
    .collect()
}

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
    pub layer: i32,
    pub sort_order: i32,
    pub world_text_scale: WorldTextScale,
}

impl Default for RenderingSettings {
    fn default() -> Self {
        Self {
            shader_name: String::new(),
            render_queue: 4000,
            layer: 0,
            sort_order: 0,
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
static MY_CONFIG_TEXT: Mutex<Option<String>> = Mutex::new(None);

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
    let selected = default_selection(&remote);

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
    let selected = selected_config_id().unwrap_or_else(|| PRESET_AUTO_ID.to_string());
    match load_selected(&selected) {
        Ok(settings) => Ok(settings),
        Err(error) => {
            log::warn!("Failed to reload config {selected}: {error:#}. Refetching configs.");
            load_remote(config)
        }
    }
}

fn default_selection(remote: &[RemoteConfig]) -> String {
    remote
        .first()
        .map_or_else(|| PRESET_AUTO_ID.to_string(), |config| config.id.clone())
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
        id == MY_CONFIG_ID || is_preset(id) || remote.iter().any(|config| config.id == id)
    });
    let fallback = default_selection(&remote);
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
pub fn upload_config(config: &crate::config::Config, id: &str) -> Result<Settings> {
    let remote_ids: Vec<String> = configs()
        .into_iter()
        .filter(|entry| entry.id != MY_CONFIG_ID && !is_preset(&entry.id))
        .map(|entry| entry.id)
        .collect();
    let settings = load_selected(id)?;
    let text = serde_json::to_string_pretty(&settings)?;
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
    let response_text = response
        .into_string()
        .with_context(|| format!("failed to read upload response from {url}"))?;

    let remote = fetch_config_list(config)?;
    let uploaded_id = uploaded_config_id(&remote, &remote_ids, &response_text);
    set_config_list(remote);
    if let Some(uploaded_id) = uploaded_id {
        *SELECTED_CONFIG_ID
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(uploaded_id);
    }
    Ok(settings)
}

/// Finds the config the server created for the upload that just finished, so the
/// caller can select it. Prefers an id echoed in the upload response, then the
/// newest config that was not in the list before uploading.
fn uploaded_config_id(
    remote: &[RemoteConfig],
    known_ids: &[String],
    response_text: &str,
) -> Option<String> {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(response_text) {
        if let Some(id) = find_json_id(&value) {
            if remote.iter().any(|config| config.id == id) {
                return Some(id.to_string());
            }
        }
    }

    // Only configs that were not in the list before the upload count as ours;
    // otherwise leave the selection alone instead of guessing.
    remote
        .iter()
        .filter(|config| !known_ids.contains(&config.id))
        .max_by_key(|config| config.created_at)
        .map(|config| config.id.clone())
}

fn find_json_id(value: &serde_json::Value) -> Option<&str> {
    match value {
        serde_json::Value::Object(object) => {
            if let Some(id) = object.get("id").and_then(serde_json::Value::as_str) {
                return Some(id);
            }
            object.values().find_map(find_json_id)
        }
        serde_json::Value::Array(items) => items.iter().find_map(find_json_id),
        _ => None,
    }
}

pub(crate) fn load_selected(id: &str) -> Result<Settings> {
    if let Some(settings) = preset_settings(id) {
        return Ok(settings);
    }
    match id {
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

    let mut entries = Vec::with_capacity(remote.len() + 4);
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
    entries.extend(preset_entries());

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

pub(crate) fn my_config() -> Result<Settings> {
    read_my_config()
}

fn read_my_config() -> Result<Settings> {
    ensure_local_config()?;
    let path = local_config_path()?;
    let text = std::fs::read_to_string(&path)?;
    *MY_CONFIG_TEXT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(text.clone());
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

pub(crate) fn reload_my_config_if_changed() -> Result<Option<Settings>> {
    ensure_local_config()?;
    let path = local_config_path()?;
    let text = std::fs::read_to_string(&path)?;
    {
        let mut cached = MY_CONFIG_TEXT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if cached.as_deref() == Some(text.as_str()) {
            return Ok(None);
        }
        *cached = Some(text.clone());
    }
    match serde_json::from_str::<Settings>(&text) {
        Ok(settings) => Ok(Some(settings)),
        Err(error) => {
            log::warn!(
                "Invalid config at {}: {error}. Resetting to defaults.",
                path.display()
            );
            let settings = Settings::default();
            write_my_config(&settings)?;
            Ok(Some(settings))
        }
    }
}

pub(crate) fn write_my_config_json(text: &str) -> Result<Settings> {
    let settings: Settings = serde_json::from_str(text).context("invalid config JSON")?;
    write_my_config(&settings)?;
    Ok(settings)
}

pub(crate) fn write_my_config(settings: &Settings) -> Result<()> {
    let path = local_config_path()?;
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(settings)?;
    std::fs::write(&path, &text)?;
    *MY_CONFIG_TEXT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(text);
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
        assert_eq!(settings.rendering.layer, 0);
        assert_eq!(settings.rendering.sort_order, 0);
    }

    #[test]
    fn parses_offsets_from_strings() {
        let settings: Settings =
            serde_json::from_str(r#"{"RemotePlayer": {"PositionOffset": "1,2,3"}}"#).unwrap();
        assert_eq!(settings.remote_player.position_offset, [1.0, 2.0, 3.0]);
        assert_eq!(settings.remote_player.euler_angles_offset, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn presets_are_listed_as_configs_that_can_be_copied_and_shared() {
        let presets = preset_entries();
        let labels: Vec<&str> = presets.iter().map(|preset| preset.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "[PRESET]: Auto",
                "[PRESET]: Third Person (object tagged as Player)",
                "[PRESET]: First Person (camera is player)",
            ]
        );
        for preset in &presets {
            assert!(preset.tooltip.is_empty());
            assert_eq!(preset.can_upload, preset.id != PRESET_AUTO_ID);
            assert!(preset.can_copy);
            assert!(!preset.can_edit);
            assert!(preset_settings(&preset.id).is_some());
            assert!(is_preset(&preset.id));
        }
    }

    #[test]
    fn falls_back_to_the_auto_preset() {
        let remote = |id: &str| RemoteConfig {
            id: id.to_string(),
            download_count: 0,
            created_at: 0,
            can_edit: false,
            uploader: None,
        };
        let fallback = |remote: Vec<RemoteConfig>| default_selection(&remote);
        assert_eq!(fallback(Vec::new()), PRESET_AUTO_ID);
        assert_eq!(fallback(vec![remote("top")]), "top");
    }

    #[test]
    fn finds_the_uploaded_config_from_the_new_list() {
        let remote = |id: &str, created_at: i64| RemoteConfig {
            id: id.to_string(),
            download_count: 0,
            created_at,
            can_edit: false,
            uploader: None,
        };
        let known = vec!["old".to_string()];
        let list = vec![remote("old", 10), remote("new", 20)];

        assert_eq!(
            uploaded_config_id(&list, &known, r#"{"id":"new"}"#).as_deref(),
            Some("new")
        );
        assert_eq!(
            uploaded_config_id(&list, &known, "created").as_deref(),
            Some("new")
        );
        // Leaves the selection alone when the server list has no new config.
        assert_eq!(
            uploaded_config_id(&list, &["old".to_string(), "new".to_string()], ""),
            None
        );
        assert_eq!(uploaded_config_id(&[], &known, "").as_deref(), None);
    }

    #[test]
    fn auto_preset_label_spells_out_the_camera_mode() {
        assert_eq!(auto_preset_label(Some(true)), "[PRESET]: Auto (First Person)");
        assert_eq!(
            auto_preset_label(Some(false)),
            "[PRESET]: Auto (Third Person)"
        );
        assert_eq!(auto_preset_label(None), "[PRESET]: Auto");
    }

    #[test]
    fn preset_settings_define_a_local_player_query() {
        let auto = preset_settings(PRESET_AUTO_ID).unwrap();
        assert!(auto.local_player.include.is_empty());

        let player = preset_settings(PRESET_PLAYER_ID).unwrap();
        assert_eq!(player.local_player.include[0].component, PLAYER_QUERY);
        assert_eq!(player.local_player.include[0].tag, "");

        let camera = preset_settings(PRESET_CAMERA_ID).unwrap();
        let camera_query = &camera.local_player.include[0];
        assert_eq!(camera_query.component, MAIN_CAMERA_QUERY);
        assert_eq!(camera_query.tag, "");
        assert!(camera.main_camera.include.is_empty());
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

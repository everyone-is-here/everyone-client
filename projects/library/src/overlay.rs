use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::sync::{Arc, OnceLock};

use everyone_protocol::message_types::{EveryoneCommand, PlayerFeature};

use crate::client::{Client, OriginTransform, SystemMessageKind};

const OVERLAY_LOG_FILE: &str = "everyone-overlay.log";

fn to_local(
    client: &Client,
    local_origin: i32,
    local_transform: OriginTransform,
    origin: i32,
    position: [f32; 3],
    rotation: [f32; 4],
) -> ([f32; 3], [f32; 4]) {
    if origin == local_origin {
        return (position, rotation);
    }
    let transform = client
        .origin_transform(origin)
        .unwrap_or(OriginTransform::IDENTITY);
    transform.relative_to(local_transform, position, rotation)
}

// The mod's launcher cannot easily pass env vars, so the overlay log path is
// derived from the client's own log path and handed to the bridge at start.
static LOG_PATH: OnceLock<CString> = OnceLock::new();

// Kept for the voice-settings callback, which needs an owned `Arc` to spawn
// threads. The `user` pointer passed to C is the same allocation, never freed.
static CLIENT: OnceLock<Arc<Client>> = OnceLock::new();

// Must match `everyone_overlay_callbacks` in
// overlay/bridge/everyone_overlay.cpp.
type FrameFn = unsafe extern "C" fn(
    dt: f32,
    camera_position: *mut f32,
    camera_forward: *mut f32,
    camera_right: *mut f32,
    camera_up: *mut f32,
    camera_scale_x: *mut f32,
    camera_scale_y: *mut f32,
    camera_fov: *mut f32,
    camera_viewport: *mut f32,
    engine_right: *mut f32,
    engine_up: *mut f32,
    engine_forward: *mut f32,
    players: *mut f32,
    player_rotations: *mut f32,
    player_scale_signs: *mut i32,
    names: *mut c_char,
    pet_positions: *mut f32,
    pet_rotations: *mut f32,
    pet_counts: *mut i32,
    local_pet_positions: *mut f32,
    local_pet_rotations: *mut f32,
    local_pet_count: *mut i32,
    max_players: c_int,
    note_positions: *mut f32,
    note_rotations: *mut f32,
    note_texts: *mut c_char,
    note_revealed: *mut i32,
    max_notes: c_int,
    note_count: *mut c_int,
    collectible_positions: *mut f32,
    max_collectibles: c_int,
    collectible_count: *mut c_int,
    chat_texts: *mut c_char,
    max_chat_lines: c_int,
    chat_count: *mut c_int,
    chat_kinds: *mut c_int,
    own_chat_texts: *mut c_char,
    max_own_chat_lines: c_int,
    own_chat_count: *mut c_int,
    draw_shapes: *mut c_int,
    user: *mut c_void,
) -> c_int;

const NAME_CAPACITY: usize = 128;
const CONFIG_ID_CAPACITY: usize = 65;
const CONFIG_LABEL_CAPACITY: usize = 64;
const CONFIG_TOOLTIP_CAPACITY: usize = 128;
const SETTINGS_TEXT_CAPACITY: usize = 128;
const NOTE_TEXT_CAPACITY: usize = 256;
const CHAT_TEXT_CAPACITY: usize = 256;
const CHAT_KIND_PLAYER: i32 = 0;
const CHAT_KIND_INFO: i32 = 1;
const CHAT_KIND_ERROR: i32 = 2;
const CHAT_KIND_SUCCESS: i32 = 3;
const MCP_TEXT_CAPACITY: usize = 128;

#[repr(C)]
struct OverlayMcp {
    enabled: c_int,
    running: c_int,
    port: c_int,
    url: [u8; MCP_TEXT_CAPACITY],
    error: [u8; MCP_TEXT_CAPACITY],
}

#[repr(C)]
struct OverlayGlobalSettings {
    server_address: [u8; SETTINGS_TEXT_CAPACITY],
    server_port: c_int,
    voice_enabled: c_int,
    mute_mic: c_int,
    noise_suppression: c_int,
    mic_index: c_int,
    listener_source: c_int,
}

#[repr(C)]
struct OverlayConfig {
    id: [u8; CONFIG_ID_CAPACITY],
    label: [u8; CONFIG_LABEL_CAPACITY],
    tooltip: [u8; CONFIG_TOOLTIP_CAPACITY],
    selected: c_int,
    can_upload: c_int,
    can_copy: c_int,
    can_edit: c_int,
}

#[repr(C)]
struct OverlayConfigValues {
    base_scale: f32,
    position_offset: [f32; 3],
    euler_angles_offset: [f32; 3],
}

type GlobalSettingsFn =
    unsafe extern "C" fn(settings: *const OverlayGlobalSettings, user: *mut c_void);

type UseConfigFn = unsafe extern "C" fn(id: *const c_char, user: *mut c_void);
type CopyConfigFn = unsafe extern "C" fn(id: *const c_char, user: *mut c_void);
type SimpleConfigFn = unsafe extern "C" fn(user: *mut c_void);
type BoolToggleFn = unsafe extern "C" fn(enabled: c_int, user: *mut c_void);
type ConfigEditFn = unsafe extern "C" fn(values: *const OverlayConfigValues, user: *mut c_void);

#[repr(C)]
struct OverlayCallbacks {
    on_submit: Option<unsafe extern "C" fn(text: *const c_char, user: *mut c_void)>,
    on_use_config: Option<UseConfigFn>,
    on_copy_config: Option<CopyConfigFn>,
    on_delete_config: Option<CopyConfigFn>,
    on_upload_config: Option<CopyConfigFn>,
    on_refresh_configs: Option<SimpleConfigFn>,
    on_global_settings: Option<GlobalSettingsFn>,
    get_frame: Option<FrameFn>,
    on_keyboard_capture_failed: Option<unsafe extern "C" fn(user: *mut c_void)>,
    log_path: *const c_char,
    user: *mut c_void,
    on_mcp_enabled: Option<BoolToggleFn>,
    on_spawn_player: Option<SimpleConfigFn>,
    on_start_recording: Option<SimpleConfigFn>,
    on_stop_recording: Option<SimpleConfigFn>,
    on_render_local_player: Option<BoolToggleFn>,
    on_config_edit: Option<ConfigEditFn>,
}

unsafe extern "C" {
    fn everyone_overlay_start(callbacks: *const OverlayCallbacks) -> c_int;
    fn everyone_overlay_set_connected(connected: c_int);
    fn everyone_overlay_set_mic_devices(names: *const *const c_char, count: c_int, selected: c_int);
    fn everyone_overlay_set_global_settings(settings: *const OverlayGlobalSettings);
    fn everyone_overlay_set_features(features: c_int);
    fn everyone_overlay_set_configs(configs: *const OverlayConfig, count: c_int);
    fn everyone_overlay_set_upload_pending(pending: c_int);
    fn everyone_overlay_set_mcp(mcp: *const OverlayMcp);
    fn everyone_overlay_set_debug(recording: c_int, render_local_player: c_int);
    fn everyone_overlay_set_config_values(values: *const OverlayConfigValues);
}

fn copy_text(destination: &mut [u8], value: &str) {
    let bytes = value.as_bytes();
    let length = bytes.len().min(destination.len().saturating_sub(1));
    destination[..length].copy_from_slice(&bytes[..length]);
    destination[length] = 0;
}

fn read_text(value: &[u8]) -> String {
    let length = value
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(value.len());
    String::from_utf8_lossy(&value[..length]).into_owned()
}

pub(crate) fn set_log_path(log_path: Option<&str>) {
    let Some(log_path) = log_path else {
        return;
    };

    let path = std::path::Path::new(log_path).with_file_name(OVERLAY_LOG_FILE);
    if let Ok(path) = CString::new(path.to_string_lossy().into_owned()) {
        let _ = LOG_PATH.set(path);
    }
}

pub(crate) fn start(client: Arc<Client>) -> bool {
    // The overlay lives for the process lifetime and this reference is never
    // released, so handing the client pointer to the C++ callback stays valid.
    let connected = client.is_connected();
    let _ = CLIENT.set(Arc::clone(&client));

    let global = crate::global_settings::get();
    let mut global_settings = OverlayGlobalSettings {
        server_address: [0; SETTINGS_TEXT_CAPACITY],
        server_port: c_int::from(global.server.port),
        voice_enabled: c_int::from(global.voice.enabled),
        mute_mic: c_int::from(global.voice.mute_mic),
        noise_suppression: c_int::from(global.voice.noise_suppression),
        mic_index: global.voice.mic_index as c_int,
        listener_source: global.voice.listener.overlay_value(),
    };
    copy_text(&mut global_settings.server_address, &global.server.address);

    unsafe {
        everyone_overlay_set_global_settings(&global_settings);
        everyone_overlay_set_features(client.features().bits() as c_int);
    }

    let user = Arc::into_raw(Arc::clone(&client)) as *mut c_void;
    let log_path = LOG_PATH
        .get()
        .map_or(std::ptr::null(), |path| path.as_ptr());
    let callbacks = OverlayCallbacks {
        on_submit: Some(on_submit),
        on_use_config: Some(on_use_config),
        on_copy_config: Some(on_copy_config),
        on_delete_config: Some(on_delete_config),
        on_upload_config: Some(on_upload_config),
        on_refresh_configs: Some(on_refresh_configs),
        on_global_settings: Some(on_global_settings),
        get_frame: Some(get_frame),
        on_keyboard_capture_failed: Some(on_keyboard_capture_failed),
        log_path,
        user,
        on_mcp_enabled: Some(on_mcp_enabled),
        on_spawn_player: Some(on_spawn_player),
        on_start_recording: Some(on_start_recording),
        on_stop_recording: Some(on_stop_recording),
        on_render_local_player: Some(on_render_local_player),
        on_config_edit: Some(on_config_edit),
    };

    let started = unsafe { everyone_overlay_start(&callbacks) == 0 };
    set_connected(connected);
    if started {
        refresh_configs();
        refresh_mcp();
        refresh_debug(&client);
        refresh_config_values();
    }
    started
}

pub(crate) fn set_connected(connected: bool) {
    unsafe { everyone_overlay_set_connected(c_int::from(connected)) };
}

pub(crate) fn set_features(features: i32) {
    unsafe { everyone_overlay_set_features(features) };
}

pub(crate) fn set_upload_pending(pending: bool) {
    unsafe { everyone_overlay_set_upload_pending(c_int::from(pending)) };
}

pub(crate) fn refresh_mcp() {
    let status = crate::mcp::status();
    let mut mcp = OverlayMcp {
        enabled: c_int::from(status.enabled),
        running: c_int::from(status.running),
        port: c_int::from(status.port),
        url: [0; MCP_TEXT_CAPACITY],
        error: [0; MCP_TEXT_CAPACITY],
    };
    copy_text(&mut mcp.url, &status.url());
    copy_text(&mut mcp.error, &status.error);
    unsafe { everyone_overlay_set_mcp(&mcp) };
}

pub(crate) fn refresh_debug(client: &Client) {
    let (recording, render_local) = {
        let debug = client
            .debug
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (debug.recording(), debug.render_local())
    };
    unsafe {
        everyone_overlay_set_debug(c_int::from(recording), c_int::from(render_local));
    };
}

pub(crate) fn refresh_config_values() {
    let Ok(settings) = crate::settings::my_config() else {
        return;
    };
    let values = OverlayConfigValues {
        base_scale: settings.base_scale,
        position_offset: settings.remote_player.position_offset,
        euler_angles_offset: settings.remote_player.euler_angles_offset,
    };
    unsafe { everyone_overlay_set_config_values(&values) };
}

pub(crate) fn refresh_configs() {
    let configs = crate::settings::configs();
    let selected_id = crate::settings::selected_config_id();

    let overlay_configs: Vec<OverlayConfig> = configs
        .iter()
        .map(|config| {
            let mut id = [0u8; CONFIG_ID_CAPACITY];
            copy_text(&mut id, &config.id);
            let mut label = [0u8; CONFIG_LABEL_CAPACITY];
            copy_text(&mut label, &config.label);
            let mut tooltip = [0u8; CONFIG_TOOLTIP_CAPACITY];
            copy_text(&mut tooltip, &config.tooltip);
            OverlayConfig {
                id,
                label,
                tooltip,
                selected: c_int::from(selected_id.as_deref() == Some(config.id.as_str())),
                can_upload: c_int::from(config.can_upload),
                can_copy: c_int::from(config.can_copy),
                can_edit: c_int::from(config.can_edit),
            }
        })
        .collect();

    unsafe {
        everyone_overlay_set_configs(overlay_configs.as_ptr(), overlay_configs.len() as c_int);
    };
}

fn short_config_id(id: &str) -> &str {
    id.get(..id.len().min(8)).unwrap_or(id)
}

fn config_id_from_ptr(id: *const c_char) -> Option<String> {
    if id.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(id) }
        .to_str()
        .ok()
        .map(ToString::to_string)
}

/// Hands the microphone list to the overlay. The strings are copied immediately
/// by the C side, so they only need to outlive this call.
pub(crate) fn set_mic_devices(names: &[String], selected: usize) {
    let names: Vec<CString> = names
        .iter()
        .filter_map(|name| CString::new(name.as_str()).ok())
        .collect();
    let pointers: Vec<*const c_char> = names.iter().map(|name| name.as_ptr()).collect();

    unsafe {
        everyone_overlay_set_mic_devices(
            pointers.as_ptr(),
            pointers.len() as c_int,
            selected as c_int,
        )
    };
}

unsafe extern "C" fn on_use_config(id: *const c_char, _user: *mut c_void) {
    let Some(id) = config_id_from_ptr(id) else {
        return;
    };
    let Some(client) = CLIENT.get().cloned() else {
        return;
    };

    std::thread::spawn(move || match client.use_config(&id) {
        Ok(()) => client.add_system_chat(
            &format!("Using config {}.", short_config_id(&id)),
            SystemMessageKind::Success,
        ),
        Err(error) => client.add_system_chat(
            &format!("Failed to use config: {error}"),
            SystemMessageKind::Error,
        ),
    });
}

unsafe extern "C" fn on_copy_config(id: *const c_char, _user: *mut c_void) {
    let Some(id) = config_id_from_ptr(id) else {
        return;
    };
    let Some(client) = CLIENT.get().cloned() else {
        return;
    };

    std::thread::spawn(move || match client.copy_to_my_config(&id) {
        Ok(()) => client.add_system_chat("Copied config to my config.", SystemMessageKind::Success),
        Err(error) => client.add_system_chat(
            &format!("Failed to copy config: {error}"),
            SystemMessageKind::Error,
        ),
    });
}

unsafe extern "C" fn on_delete_config(id: *const c_char, _user: *mut c_void) {
    let Some(id) = config_id_from_ptr(id) else {
        return;
    };
    let Some(client) = CLIENT.get().cloned() else {
        return;
    };

    std::thread::spawn(move || match client.delete_config(&id) {
        Ok(()) => client.add_system_chat("Deleted config.", SystemMessageKind::Success),
        Err(error) => client.add_system_chat(
            &format!("Failed to delete config: {error}"),
            SystemMessageKind::Error,
        ),
    });
}

unsafe extern "C" fn on_upload_config(id: *const c_char, _user: *mut c_void) {
    let Some(id) = config_id_from_ptr(id) else {
        set_upload_pending(false);
        return;
    };
    let Some(client) = CLIENT.get().cloned() else {
        set_upload_pending(false);
        return;
    };

    std::thread::spawn(move || {
        match client.upload_config(&id) {
            Ok(()) => client.add_system_chat("Shared config.", SystemMessageKind::Success),
            Err(error) => client.add_system_chat(
                &format!("Failed to share config: {error}"),
                SystemMessageKind::Error,
            ),
        }
        set_upload_pending(false);
    });
}

unsafe extern "C" fn on_refresh_configs(_user: *mut c_void) {
    let Some(client) = CLIENT.get().cloned() else {
        return;
    };

    std::thread::spawn(move || match client.refresh_configs() {
        Ok(()) => client.add_system_chat("Config list refreshed.", SystemMessageKind::Success),
        Err(error) => client.add_system_chat(
            &format!("Failed to refresh configs: {error}"),
            SystemMessageKind::Error,
        ),
    });
}

unsafe extern "C" fn on_keyboard_capture_failed(user: *mut c_void) {
    log::error!("Epic overlay detected. Everyone mod might malfunction somewhat.");

    if user.is_null() {
        return;
    }

    // SAFETY: `user` is the leaked `Arc<Client>` from `start`.
    let client = unsafe { &*user.cast::<Client>() };
    client.add_system_chat(
        "Epic overlay detected. Everyone mod might malfunction somewhat.",
        SystemMessageKind::Error,
    );
}

unsafe extern "C" fn on_mcp_enabled(enabled: c_int, _user: *mut c_void) {
    let Some(client) = CLIENT.get().cloned() else {
        return;
    };
    crate::mcp::set_enabled(&client, enabled != 0);
}

unsafe extern "C" fn on_spawn_player(_user: *mut c_void) {
    let Some(client) = CLIENT.get().cloned() else {
        return;
    };
    client.debug_spawn_player();
}

unsafe extern "C" fn on_start_recording(_user: *mut c_void) {
    let Some(client) = CLIENT.get().cloned() else {
        return;
    };
    client.debug_start_record();
}

unsafe extern "C" fn on_stop_recording(_user: *mut c_void) {
    let Some(client) = CLIENT.get().cloned() else {
        return;
    };
    client.debug_stop_record();
}

unsafe extern "C" fn on_render_local_player(enabled: c_int, _user: *mut c_void) {
    let Some(client) = CLIENT.get().cloned() else {
        return;
    };
    client.set_render_local_player(enabled != 0);
}

unsafe extern "C" fn on_config_edit(values: *const OverlayConfigValues, _user: *mut c_void) {
    if values.is_null() {
        return;
    }
    let Some(client) = CLIENT.get().cloned() else {
        return;
    };
    let values = unsafe { &*values };
    if let Err(error) = client.edit_my_config(
        values.base_scale,
        values.position_offset,
        values.euler_angles_offset,
    ) {
        client.add_system_chat(
            &format!("Failed to edit my config: {error}"),
            SystemMessageKind::Error,
        );
    }
}

unsafe extern "C" fn on_submit(text: *const c_char, user: *mut c_void) {
    if text.is_null() || user.is_null() {
        return;
    }

    let Ok(text) = unsafe { CStr::from_ptr(text) }.to_str() else {
        return;
    };

    // SAFETY: `user` is the leaked `Arc<Client>` from `start`, kept alive for
    // the whole process.
    let client = unsafe { &*user.cast::<Client>() };
    submit(client, text);
}

unsafe extern "C" fn on_global_settings(settings: *const OverlayGlobalSettings, user: *mut c_void) {
    if settings.is_null() || user.is_null() {
        return;
    }

    // SAFETY: `user` is the leaked `Arc<Client>` from `start`.
    let client = unsafe { &*user.cast::<Client>() };
    let settings = unsafe { &*settings };
    let address = read_text(&settings.server_address);
    let port = settings.server_port.clamp(1, i32::from(u16::MAX)) as u16;
    let listener = crate::global_settings::ListenerSource::from_overlay(settings.listener_source);

    client.local.set_listener_source(listener.overlay_value());

    #[cfg(feature = "audio")]
    {
        client.set_mic_muted(settings.mute_mic != 0);
        client.set_noise_suppression(settings.noise_suppression != 0);
        if let Some(audio_client) = CLIENT.get() {
            audio_client.set_voice_enabled(settings.voice_enabled != 0);
        }
        client.set_mic_index(settings.mic_index.max(0) as usize);
    }

    crate::global_settings::update(&client.config, |global| {
        global.server.address = address;
        global.server.port = port;
        global.voice.enabled = settings.voice_enabled != 0;
        global.voice.mute_mic = settings.mute_mic != 0;
        global.voice.noise_suppression = settings.noise_suppression != 0;
        global.voice.mic_index = settings.mic_index.max(0) as usize;
        global.voice.listener = listener;
    });
}

unsafe extern "C" fn get_frame(
    _dt: f32,
    camera_position: *mut f32,
    camera_forward: *mut f32,
    camera_right: *mut f32,
    camera_up: *mut f32,
    camera_scale_x: *mut f32,
    camera_scale_y: *mut f32,
    camera_fov: *mut f32,
    camera_viewport: *mut f32,
    engine_right: *mut f32,
    engine_up: *mut f32,
    engine_forward: *mut f32,
    players: *mut f32,
    player_rotations: *mut f32,
    player_scale_signs: *mut i32,
    names: *mut c_char,
    pet_positions: *mut f32,
    pet_rotations: *mut f32,
    pet_counts: *mut i32,
    local_pet_positions: *mut f32,
    local_pet_rotations: *mut f32,
    local_pet_count: *mut i32,
    max_players: c_int,
    note_positions: *mut f32,
    note_rotations: *mut f32,
    note_texts: *mut c_char,
    note_revealed: *mut i32,
    max_notes: c_int,
    note_count: *mut c_int,
    collectible_positions: *mut f32,
    max_collectibles: c_int,
    collectible_count: *mut c_int,
    chat_texts: *mut c_char,
    max_chat_lines: c_int,
    chat_count: *mut c_int,
    chat_kinds: *mut c_int,
    own_chat_texts: *mut c_char,
    max_own_chat_lines: c_int,
    own_chat_count: *mut c_int,
    draw_shapes: *mut c_int,
    user: *mut c_void,
) -> c_int {
    if user.is_null()
        || camera_position.is_null()
        || camera_forward.is_null()
        || camera_right.is_null()
        || camera_up.is_null()
        || camera_scale_x.is_null()
        || camera_scale_y.is_null()
        || camera_fov.is_null()
        || camera_viewport.is_null()
        || engine_right.is_null()
        || engine_up.is_null()
        || engine_forward.is_null()
        || local_pet_positions.is_null()
        || local_pet_rotations.is_null()
        || local_pet_count.is_null()
        || draw_shapes.is_null()
    {
        return 0;
    }

    // SAFETY: `user` is the leaked `Arc<Client>` from `start`.
    let client = unsafe { &*user.cast::<Client>() };
    client.advance_render();
    let frame = crate::render::frame(client);
    let overlay_rendering = client.local.overlay_rendering();
    unsafe { *draw_shapes = i32::from(overlay_rendering) };

    let write3 = |out: *mut f32, value: [f32; 3]| unsafe {
        std::ptr::copy_nonoverlapping(value.as_ptr(), out, 3);
    };
    let write4 = |out: *mut f32, value: [f32; 4]| unsafe {
        std::ptr::copy_nonoverlapping(value.as_ptr(), out, 4);
    };
    let write6 = |out: *mut f32, value: [f32; 6]| unsafe {
        std::ptr::copy_nonoverlapping(value.as_ptr(), out, 6);
    };

    if let Some((camera, projection)) = &frame.camera {
        let (forward, right, up) = crate::spatial::camera_basis(*camera);
        write3(camera_position, camera.position);
        write3(camera_forward, forward);
        write3(camera_right, right);
        write3(camera_up, up);
        unsafe { *camera_scale_x = projection[0] };
        unsafe { *camera_scale_y = projection[1] };
        unsafe { *camera_fov = projection[2] };
        write6(camera_viewport, frame.viewport.unwrap_or([0.0; 6]));
    } else {
        write3(camera_position, [0.0; 3]);
        write3(camera_forward, [0.0, 0.0, 1.0]);
        write3(camera_right, [1.0, 0.0, 0.0]);
        write3(camera_up, [0.0, 1.0, 0.0]);
        unsafe { *camera_scale_x = 0.0 };
        unsafe { *camera_scale_y = 0.0 };
        unsafe { *camera_fov = 0.0 };
        write6(camera_viewport, [0.0; 6]);
    }

    let (engine_right_axis, engine_up_axis, engine_forward_axis) = client.local.engine_axes();
    write3(engine_right, engine_right_axis);
    write3(engine_up, engine_up_axis);
    write3(engine_forward, engine_forward_axis);

    if !note_count.is_null() {
        unsafe { *note_count = 0 };
    }

    if !collectible_count.is_null() {
        unsafe { *collectible_count = 0 };
    }

    if !collectible_positions.is_null() && !collectible_count.is_null() && max_collectibles > 0 {
        let local_origin = client.local.origin();
        let local_transform = client
            .origin_transform(local_origin)
            .unwrap_or(OriginTransform::IDENTITY);
        let mut collectible_total = 0usize;
        for collectible in &frame.collectibles {
            if collectible_total >= max_collectibles as usize {
                break;
            }

            let (position, _) = to_local(
                client,
                local_origin,
                local_transform,
                collectible.origin,
                collectible.position,
                [0.0, 0.0, 0.0, 1.0],
            );
            write3(
                unsafe { collectible_positions.add(collectible_total * 3) },
                position,
            );
            collectible_total += 1;
        }
        unsafe { *collectible_count = collectible_total as c_int };
    }

    if !note_positions.is_null()
        && !note_rotations.is_null()
        && !note_texts.is_null()
        && !note_revealed.is_null()
        && max_notes > 0
    {
        let mut note_total = 0usize;
        for note in &frame.notes {
            if note_total >= max_notes as usize {
                break;
            }
            if !overlay_rendering && !note.revealed {
                continue;
            }

            write3(unsafe { note_positions.add(note_total * 3) }, note.position);
            write4(unsafe { note_rotations.add(note_total * 4) }, note.rotation);

            let text_out = unsafe { note_texts.add(note_total * NOTE_TEXT_CAPACITY) };
            let text_slice = unsafe {
                std::slice::from_raw_parts_mut(text_out.cast::<u8>(), NOTE_TEXT_CAPACITY)
            };
            let length = crate::copy_string(&note.text, text_slice) as usize;
            unsafe { *text_out.add(length) = 0 };
            unsafe { *note_revealed.add(note_total) = i32::from(note.revealed) };

            note_total += 1;
        }

        if !note_count.is_null() {
            unsafe { *note_count = note_total as c_int };
        }
    }

    if !chat_count.is_null() {
        unsafe { *chat_count = 0 };
    }

    if !chat_texts.is_null() && !chat_kinds.is_null() && max_chat_lines > 0 {
        let mut chat_total = 0usize;
        for message in &frame.chat {
            if chat_total >= max_chat_lines as usize {
                break;
            }

            let line = format!("{}: {}", message.player_name, message.text);
            let chat_kind = match message.system {
                None => CHAT_KIND_PLAYER,
                Some(SystemMessageKind::Info) => CHAT_KIND_INFO,
                Some(SystemMessageKind::Error) => CHAT_KIND_ERROR,
                Some(SystemMessageKind::Success) => CHAT_KIND_SUCCESS,
            };
            let text_out = unsafe { chat_texts.add(chat_total * CHAT_TEXT_CAPACITY) };
            let text_slice = unsafe {
                std::slice::from_raw_parts_mut(text_out.cast::<u8>(), CHAT_TEXT_CAPACITY)
            };
            let length = crate::copy_string(&line, text_slice) as usize;
            unsafe { *text_out.add(length) = 0 };
            unsafe { *chat_kinds.add(chat_total) = chat_kind };

            chat_total += 1;
        }

        if !chat_count.is_null() {
            unsafe { *chat_count = chat_total as c_int };
        }
    }

    if !own_chat_count.is_null() {
        unsafe { *own_chat_count = 0 };
    }

    if !own_chat_texts.is_null() && max_own_chat_lines > 0 {
        let mut own_chat_total = 0usize;
        for line in &frame.own_chat {
            if own_chat_total >= max_own_chat_lines as usize {
                break;
            }

            let text_out = unsafe { own_chat_texts.add(own_chat_total * CHAT_TEXT_CAPACITY) };
            let text_slice = unsafe {
                std::slice::from_raw_parts_mut(text_out.cast::<u8>(), CHAT_TEXT_CAPACITY)
            };
            let length = crate::copy_string(line, text_slice) as usize;
            unsafe { *text_out.add(length) = 0 };

            own_chat_total += 1;
        }

        if !own_chat_count.is_null() {
            unsafe { *own_chat_count = own_chat_total as c_int };
        }
    }

    if players.is_null()
        || player_rotations.is_null()
        || player_scale_signs.is_null()
        || names.is_null()
        || pet_positions.is_null()
        || pet_rotations.is_null()
        || pet_counts.is_null()
    {
        return 0;
    }
    if max_players <= 0 {
        return 0;
    }

    let mut count = 0usize;
    if frame.camera.is_some() {
        let local_origin = client.local.origin();
        let local_transform = client
            .origin_transform(local_origin)
            .unwrap_or(OriginTransform::IDENTITY);
        for player in &frame.players {
            if count >= max_players as usize {
                break;
            }

            let (position, rotation) = to_local(
                client,
                local_origin,
                local_transform,
                player.origin,
                player.position,
                player.rotation,
            );

            write3(unsafe { players.add(count * 3) }, position);
            write4(unsafe { player_rotations.add(count * 4) }, rotation);
            for (axis, sign) in player.scale_signs.iter().enumerate() {
                unsafe { *player_scale_signs.add(count * 3 + axis) = *sign };
            }

            let name_out = unsafe { names.add(count * NAME_CAPACITY) };
            let name_slice =
                unsafe { std::slice::from_raw_parts_mut(name_out.cast::<u8>(), NAME_CAPACITY) };
            let length = crate::copy_string(&player.name, name_slice) as usize;
            unsafe { *name_out.add(length) = 0 };

            for (pet_index, pet) in player
                .pets
                .iter()
                .take(everyone_protocol::MAX_PETS)
                .enumerate()
            {
                let (pet_position, pet_rotation) = to_local(
                    client,
                    local_origin,
                    local_transform,
                    player.origin,
                    pet.position,
                    pet.rotation,
                );
                let index = count * everyone_protocol::MAX_PETS + pet_index;
                write3(unsafe { pet_positions.add(index * 3) }, pet_position);
                write4(unsafe { pet_rotations.add(index * 4) }, pet_rotation);
            }
            unsafe { *pet_counts.add(count) = player.pets.len() as i32 };

            count += 1;
        }
    }

    for (index, pet) in frame
        .local_pets
        .iter()
        .take(everyone_protocol::MAX_PETS)
        .enumerate()
    {
        write3(unsafe { local_pet_positions.add(index * 3) }, pet.position);
        write4(unsafe { local_pet_rotations.add(index * 4) }, pet.rotation);
    }
    unsafe {
        *local_pet_count = if overlay_rendering {
            frame.local_pets.len() as i32
        } else {
            0
        }
    };

    count as c_int
}

fn submit(client: &Client, text: &str) {
    let command = text.trim().to_ascii_lowercase();
    if matches!(
        command.as_str(),
        "/scene" | "/dumpobjects" | "/debugobjects" | "/objects"
    ) {
        client.request_scene_dump();
        return;
    }
    if command == "/reloadsettings" {
        match client.reload_settings() {
            Ok(()) => client.add_system_chat("Game config reloaded.", SystemMessageKind::Success),
            Err(error) => client.add_system_chat(
                &format!("Failed to reload game config: {error}"),
                SystemMessageKind::Error,
            ),
        }
        return;
    }

    if let Some((command, argument)) = parse_command(text) {
        let _ = client.send_command(command, argument);
    } else if !text.is_empty()
        && !text.starts_with('/')
        && client.features().allows(PlayerFeature::Chat)
    {
        let _ = client.send_chat(text);
    }
}

fn parse_command(text: &str) -> Option<(EveryoneCommand, &str)> {
    let rest = text.strip_prefix('/')?;
    let name_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let name = &rest[..name_end];
    let argument = rest[name_end..].trim();

    let command = match name.to_ascii_lowercase().as_str() {
        "collectiblecreate" => EveryoneCommand::CollectibleCreate,
        "twin" => EveryoneCommand::Twin,
        "note" => EveryoneCommand::Note,
        _ => return None,
    };

    Some((command, argument))
}

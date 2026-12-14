mod bridge_ffi;
mod imgui;
mod imgui_ffi;
mod theme;
mod ui;
mod world;

use std::ffi::CString;
use std::os::raw::c_int;
use std::sync::{Arc, Mutex, OnceLock};

use everyone_protocol::message_types::{EveryoneCommand, PlayerFeature};

use crate::client::{Client, SystemMessageKind};

const OVERLAY_LOG_FILE: &str = "everyone-overlay.log";
const STARTUP_MESSAGE_SECONDS: f64 = 5.0;
const TOGGLE_KEY: char = '\\';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatFilter {
    All,
    Chat,
    System,
}

#[derive(Clone, Copy)]
pub struct ConfigValues {
    pub base_scale: f32,
    pub position_offset: [f32; 3],
    pub euler_angles_offset: [f32; 3],
}

pub struct OverlayState {
    pub open: bool,
    pub focus: bool,
    pub open_chat_tab: bool,
    pub tab_bar_id: u32,
    pub input: [u8; 256],
    pub active_tab: ui::Tab,
    pub upload_pending: bool,
    pub delete_confirm_id: String,
    pub delete_confirm_label: String,
    pub delete_confirm_requested: bool,
    pub startup_deadline: f64,
    pub keyboard_capture: bool,
    pub toggle_character: char,
    pub chat_marker: String,
    pub chat_filter: ChatFilter,
    pub server_input: [u8; 256],
    pub ui_scale_input: f32,
    pub primary_color: [f32; 3],
    pub secondary_color: [f32; 3],
}

impl OverlayState {
    const fn new() -> Self {
        Self {
            open: false,
            focus: false,
            open_chat_tab: false,
            tab_bar_id: 0,
            input: [0; 256],
            active_tab: ui::Tab::Chat,
            upload_pending: false,
            delete_confirm_id: String::new(),
            delete_confirm_label: String::new(),
            delete_confirm_requested: false,
            startup_deadline: 0.0,
            keyboard_capture: true,
            toggle_character: TOGGLE_KEY,
            chat_marker: String::new(),
            chat_filter: ChatFilter::All,
            server_input: [0; 256],
            ui_scale_input: 1.0,
            primary_color: [1.0, 1.0, 1.0],
            secondary_color: [0.0, 0.0, 0.0],
        }
    }
}

impl Default for OverlayState {
    fn default() -> Self {
        Self::new()
    }
}

static CLIENT: OnceLock<Arc<Client>> = OnceLock::new();
static LOG_PATH: OnceLock<CString> = OnceLock::new();
static STATE: Mutex<OverlayState> = Mutex::new(OverlayState::new());
fn state() -> std::sync::MutexGuard<'static, OverlayState> {
    STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn is_connected() -> bool {
    CLIENT.get().is_some_and(|client| client.is_connected())
}

pub fn set_log_path(log_path: Option<&str>) {
    let Some(log_path) = log_path else {
        return;
    };

    let path = std::path::Path::new(log_path).with_file_name(OVERLAY_LOG_FILE);
    if let Ok(path) = CString::new(path.to_string_lossy().into_owned()) {
        let _ = LOG_PATH.set(path);
    }
}

pub fn start(client: Arc<Client>) -> bool {
    let _ = CLIENT.set(Arc::clone(&client));
    let log_path = LOG_PATH
        .get()
        .map_or(std::ptr::null(), |path| path.as_ptr());
    let font_data = theme::FONT_DATA;
    unsafe {
        bridge_ffi::everyone_overlay_native_start(
            log_path,
            font_data.as_ptr(),
            font_data.len() as c_int,
        ) == 0
    }
}

fn stop_recording_if_any() {
    if let Some(client) = CLIENT.get() {
        client.debug_stop_record();
    }
}

fn set_open(open: bool) {
    let mut state = state();
    state.open = open;
    if open {
        state.focus = true;
        state.open_chat_tab = true;
    } else {
        ui::reset_to_chat_tab(&mut state);
    }
    unsafe { bridge_ffi::everyone_overlay_native_set_input_capture(c_int::from(open)) };
    drop(state);
    if open {
        stop_recording_if_any();
    }
}

fn toggle() {
    let open = {
        let state = state();
        !state.open
    };
    set_open(open);
    log::info!("Overlay toggled: open={open}");
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_overlay_toggle() {
    toggle();
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_overlay_hook_ready() {
    let open = state().open;
    unsafe { bridge_ffi::everyone_overlay_native_set_input_capture(c_int::from(open)) };
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_overlay_keyboard_capture_changed(available: c_int) {
    let available = available != 0;
    state().keyboard_capture = available;
    if available {
        return;
    }

    log::error!("Epic overlay detected. Everyone mod might malfunction somewhat.");
    if let Some(client) = CLIENT.get() {
        client.add_system_chat(
            "Epic overlay detected. Everyone mod might malfunction somewhat.",
            SystemMessageKind::Error,
        );
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_overlay_draw() {
    let Some(client) = CLIENT.get().cloned() else {
        return;
    };

    client.advance_render();
    let global = crate::global_settings::get();
    theme::apply(global.ui_scale, global.background_opacity);
    let frame = crate::render::frame(&client);

    let mut actions = ui::Actions::default();
    let mut state = state();
    let time = imgui::time();
    if state.startup_deadline == 0.0 {
        state.startup_deadline = time + STARTUP_MESSAGE_SECONDS;
    }
    let startup_message = (time < state.startup_deadline).then(|| ui::startup_message(&state));

    imgui::set_alpha(crate::global_settings::sanitize_in_game_ui_opacity(
        global.in_game_ui_opacity,
    ));
    world::draw(&client, &frame, startup_message.as_deref());
    imgui::set_alpha(crate::global_settings::sanitize_everyone_menu_opacity(
        global.everyone_menu_opacity,
    ));
    let main_bottom = ui::draw(&client, &mut state, &mut actions);

    let mut overlay_opened = false;
    if actions.toggle {
        state.open = !state.open;
        if state.open {
            state.focus = true;
            state.open_chat_tab = true;
            overlay_opened = true;
        } else {
            ui::reset_to_chat_tab(&mut state);
        }
    }
    if actions.close {
        state.open = false;
        ui::reset_to_chat_tab(&mut state);
    }

    if state.open {
        world::draw_chat(&frame, &mut state, main_bottom);
    } else {
        state.chat_marker.clear();
    }
    imgui::set_alpha(1.0);
    let open = state.open;
    drop(state);

    if overlay_opened {
        stop_recording_if_any();
    }
    if actions.toggle || actions.close {
        unsafe { bridge_ffi::everyone_overlay_native_set_input_capture(c_int::from(open)) };
    }
    if let Some(url) = actions.open_url.as_deref() {
        imgui::open_in_shell(url);
    }

    apply_actions(&client, actions);
}

fn apply_actions(client: &Arc<Client>, actions: ui::Actions) {
    if actions.reset_global_settings {
        apply_global_settings(client, crate::global_settings::GlobalSettings::default());
    } else if let Some(global) = actions.global {
        apply_global_settings(client, global);
    }

    if let Some(colors) = actions.user_colors {
        let colors = colors.sanitize();
        crate::user_colors::set(colors);
        crate::global_settings::update(&client.config, |global| global.set_colors(colors));
        client.events.push(crate::events::Event::settings_reloaded());
        client.request_reconnect();
    }

    if let Some(text) = actions.submit {
        submit(client, &text);
    }

    if let Some(id) = actions.use_config {
        let client = Arc::clone(client);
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

    if let Some(id) = actions.copy_config {
        let client = Arc::clone(client);
        std::thread::spawn(move || match client.copy_to_my_config(&id) {
            Ok(()) => {
                client.add_system_chat("Copied config to my config.", SystemMessageKind::Success)
            }
            Err(error) => client.add_system_chat(
                &format!("Failed to copy config: {error}"),
                SystemMessageKind::Error,
            ),
        });
    }

    if let Some(id) = actions.delete_config {
        let client = Arc::clone(client);
        std::thread::spawn(move || match client.delete_config(&id) {
            Ok(()) => client.add_system_chat("Deleted config.", SystemMessageKind::Success),
            Err(error) => client.add_system_chat(
                &format!("Failed to delete config: {error}"),
                SystemMessageKind::Error,
            ),
        });
    }

    if let Some(id) = actions.upload_config {
        let client = Arc::clone(client);
        std::thread::spawn(move || {
            match client.upload_config(&id) {
                Ok(()) => client.add_system_chat("Shared config.", SystemMessageKind::Success),
                Err(error) => client.add_system_chat(
                    &format!("Failed to share config: {error}"),
                    SystemMessageKind::Error,
                ),
            }
            state().upload_pending = false;
        });
    }

    if actions.refresh_configs {
        let client = Arc::clone(client);
        std::thread::spawn(move || match client.refresh_configs() {
            Ok(()) => client.add_system_chat("Config list refreshed.", SystemMessageKind::Success),
            Err(error) => client.add_system_chat(
                &format!("Failed to refresh configs: {error}"),
                SystemMessageKind::Error,
            ),
        });
    }

    if let Some(values) = actions.config_edit
        && let Err(error) = client.edit_my_config(
            values.base_scale,
            values.position_offset,
            values.euler_angles_offset,
        )
    {
        client.add_system_chat(
            &format!("Failed to edit my config: {error}"),
            SystemMessageKind::Error,
        );
    }

    if actions.dump_scene {
        client.request_scene_dump();
    }
    if actions.reconnect {
        client.request_reconnect();
    }
    if actions.spawn_player {
        client.debug_spawn_player();
    }
    if actions.start_recording {
        if client.debug_start_record() {
            set_open(false);
        }
    }
    if let Some(enabled) = actions.render_local {
        client.set_render_local_player(enabled);
    }
}

fn apply_global_settings(client: &Arc<Client>, settings: crate::global_settings::GlobalSettings) {
    let server_changed = client.config.server() != settings.server;

    client
        .local
        .set_listener_source(settings.voice.listener.overlay_value());

    #[cfg(feature = "audio")]
    {
        client.set_mic_muted(settings.voice.mute_mic);
        client.set_noise_suppression(settings.voice.noise_suppression);
        client.set_voice_enabled(settings.voice.enabled);
        client.set_mic_index(settings.voice.mic_index);
    }

    crate::global_settings::update(&client.config, |global| *global = settings);

    if server_changed {
        client.request_reconnect();
    }
}

fn short_config_id(id: &str) -> &str {
    id.get(..id.len().min(8)).unwrap_or(id)
}

fn submit(client: &Client, text: &str) {
    let command = text.trim().to_ascii_lowercase();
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

use everyone_protocol::message_types::{PlayerColors, PlayerFeature, PlayerFeatures};

use super::imgui;
use super::imgui_ffi as raw;
use super::theme;
use super::{ConfigValues, OverlayState};
use crate::client::Client;

use crate::global_settings::{self, GlobalSettings, ListenerSource};
use crate::settings::{self, ConfigEntry};

const TEXT_SCALE: f32 = 1.5;
const BADGE_FONT_SCALE: f32 = 0.75;
const MY_CONFIG_ID: &str = "my";
const DISCORD_URL: &str = "https://discord.com/invite/ShY9HN3TH2";
const PATREON_URL: &str = "https://patreon.raicuparta.com";

fn text_scale() -> f32 {
    TEXT_SCALE * imgui::ui_scale()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Chat,
    Voice,
    Configs,
    Debug,
    Features,
    GlobalSettings,
    User,
}

impl Tab {
    const ALL: [Self; 7] = [
        Self::Chat,
        Self::Voice,
        Self::Configs,
        Self::Debug,
        Self::Features,
        Self::GlobalSettings,
        Self::User,
    ];

    fn label(self, features: PlayerFeatures) -> String {
        match self {
            Self::Chat => "Chat".to_string(),
            Self::Voice => "Voice".to_string(),
            Self::GlobalSettings => "Global Settings".to_string(),
            Self::Configs => "Game Config".to_string(),
            Self::Features => {
                let unlocked = PATREON_FEATURES
                    .iter()
                    .chain(DISCORD_FEATURES.iter())
                    .filter(|feature| features.allows(feature.feature))
                    .count();
                let total = PATREON_FEATURES.len() + DISCORD_FEATURES.len();
                format!("Unlock Features ({unlocked}/{total})")
            }
            Self::Debug => "Debug".to_string(),
            Self::User => "User".to_string(),
        }
    }
}

struct FeatureInfo {
    feature: PlayerFeature,
    label: &'static str,
    description: Option<&'static str>,
}

const PATREON_FEATURES: [FeatureInfo; 3] = [
    FeatureInfo {
        feature: PlayerFeature::RewardLow,
        label: "1 Mod Enjoyer Pet",
        description: Some("Requires Mod Enjoyer Patreon Tier"),
    },
    FeatureInfo {
        feature: PlayerFeature::RewardHigh,
        label: "3 Mod Connoisseur Pets",
        description: Some("Requires Mod Connoisseur Patreon Tier"),
    },
    FeatureInfo {
        feature: PlayerFeature::CustomColors,
        label: "Custom Colors",
        description: Some("Requires Mod Enjoyer Patreon Tier"),
    },
];

const DISCORD_FEATURES: [FeatureInfo; 3] = [
    FeatureInfo {
        feature: PlayerFeature::CollectibleCollector,
        label: "1 Collector Pet",
        description: Some("Complete the scavenger hunt on Discord"),
    },
    FeatureInfo {
        feature: PlayerFeature::Voice,
        label: "Proximity Voice Chat",
        description: None,
    },
    FeatureInfo {
        feature: PlayerFeature::Notes,
        label: "Drop Notes",
        description: None,
    },
];

#[derive(Default)]
pub struct Actions {
    pub toggle: bool,
    pub close: bool,
    pub submit: Option<String>,
    pub use_config: Option<String>,
    pub copy_config: Option<String>,
    pub delete_config: Option<String>,
    pub upload_config: Option<String>,
    pub refresh_configs: bool,
    pub dump_scene: bool,
    pub spawn_player: bool,
    pub start_recording: bool,
    pub reconnect: bool,
    pub render_local: Option<bool>,
    pub config_edit: Option<ConfigValues>,
    pub global: Option<GlobalSettings>,
    pub user_colors: Option<PlayerColors>,
    pub reset_global_settings: bool,
    pub open_url: Option<String>,
}

struct Shortcuts {
    voice_enabled: char,
    mute_mic: char,
    noise_suppression: char,
    mic_device: char,
    listener: char,
    reset_settings: char,
    refresh_configs: char,
    next_config: char,
    upload_config: char,
    copy_config: char,
    delete_config: char,
    patreon: char,
    discord: char,
    spawn_player: char,
    start_recording: char,
    render_local_player: char,
    dump_scene: char,
    recheck_features: char,
}

const SHORTCUTS: Shortcuts = Shortcuts {
    voice_enabled: 'V',
    mute_mic: 'M',
    noise_suppression: 'S',
    mic_device: 'D',
    listener: 'L',
    reset_settings: 'R',
    refresh_configs: 'R',
    next_config: 'N',
    upload_config: 'S',
    copy_config: 'C',
    delete_config: 'D',
    patreon: 'P',
    discord: 'D',
    spawn_player: 'P',
    start_recording: 'R',
    render_local_player: 'L',
    dump_scene: 'D',
    recheck_features: 'R',
};

struct CommandSuggestion {
    label: &'static str,
    insert: &'static str,
    feature: PlayerFeature,
}

const COMMAND_SUGGESTIONS: [CommandSuggestion; 3] = [
    CommandSuggestion {
        label: "/collectiblecreate",
        insert: "/collectiblecreate ",
        feature: PlayerFeature::CollectibleDropper,
    },
    CommandSuggestion {
        label: "/twin",
        insert: "/twin ",
        feature: PlayerFeature::Twin,
    },
    CommandSuggestion {
        label: "/note <text>",
        insert: "/note ",
        feature: PlayerFeature::Notes,
    },
];

pub(super) fn startup_keys(state: &OverlayState) -> Vec<String> {
    let mut keys = Vec::new();
    if state.keyboard_capture {
        keys.push("F3".to_string());
    }
    if state.toggle_character != '\0' {
        keys.push(state.toggle_character.to_string());
    }
    keys
}

fn toggle_shortcut_keys(state: &OverlayState) -> Vec<String> {
    let mut keys = startup_keys(state);
    keys.push("Esc".to_string());
    keys
}

fn badge_spacing() -> f32 {
    imgui::style().ItemInnerSpacing.x
}

fn shortcut_badge_size(label: &str) -> raw::ImVec2_c {
    let label = label.to_ascii_uppercase();
    imgui::push_font_scaled(BADGE_FONT_SCALE);
    let text_size = imgui::text_size(&label);
    imgui::pop_font();
    let style = imgui::style();
    let padding = imgui::vec2(style.FramePadding.x * 0.5, style.FramePadding.y * 0.5);
    let height = text_size.y + padding.y * 2.0;
    let width = if label.chars().count() == 1 {
        height
    } else {
        text_size.x + padding.x * 2.0
    };
    imgui::vec2(width, height)
}

fn shortcut_slot_width() -> f32 {
    shortcut_badge_size("A").x + badge_spacing()
}

fn shortcut_badge_with_height(label: &str, row_height: f32) {
    let label = label.to_ascii_uppercase();
    let size = shortcut_badge_size(&label);
    let row_height = row_height.max(size.y);
    let start = imgui::cursor_screen_pos();
    let top = start.y + (row_height - size.y) * 0.5;
    let max = imgui::vec2(start.x + size.x, top + size.y);
    let draw = imgui::window_draw_list();
    let color = theme::text_disabled();
    imgui::add_rect(
        draw,
        imgui::vec2(start.x, top),
        max,
        color,
        0.0,
        imgui::style().FrameBorderSize.max(1.0),
    );
    imgui::push_font_scaled(BADGE_FONT_SCALE);
    let text_size = imgui::text_size(&label);
    let font = imgui::font();
    let font_size = imgui::font_size();
    imgui::pop_font();
    imgui::add_text(
        draw,
        font,
        font_size,
        imgui::vec2(
            start.x + (size.x - text_size.x) * 0.5,
            top + (size.y - text_size.y) * 0.5,
        ),
        color,
        &label,
    );
    imgui::dummy(imgui::vec2(size.x, row_height));
}

fn shortcut_prompt_text_with_height(label: &str, row_height: f32) {
    shortcut_badge_with_height(label, row_height);
    imgui::same_line_with_spacing(badge_spacing());
}

fn shortcut_prompt_text(label: &str) {
    shortcut_prompt_text_with_height(label, imgui::frame_height());
}

fn shortcut_prompt_with_height(character: char, row_height: f32) {
    shortcut_prompt_text_with_height(&character.to_string(), row_height);
}

fn shortcut_prompt(character: char) {
    shortcut_prompt_with_height(character, imgui::frame_height());
}

fn shortcut_slot(character: Option<char>, row_height: f32) {
    if let Some(character) = character {
        shortcut_prompt_with_height(character, row_height);
    } else {
        let size = shortcut_badge_size("A");
        imgui::dummy(imgui::vec2(size.x, row_height.max(size.y)));
        imgui::same_line_with_spacing(badge_spacing());
    }
}

fn shortcut_hint(key: &str, label: &str) {
    shortcut_badge_with_height(key, imgui::text_line_height());
    imgui::same_line_with_spacing(badge_spacing());
    imgui::text_disabled(label);
}

pub(super) fn draw_startup_message(keys: &[String]) {
    if keys.is_empty() {
        imgui::text("Open Everyone Menu");
        return;
    }
    for (index, key) in keys.iter().enumerate() {
        if index > 0 {
            imgui::same_line();
        }
        shortcut_badge_with_height(key, imgui::text_line_height());
        if index + 1 < keys.len() {
            imgui::same_line();
            imgui::text("or");
        }
    }
    imgui::same_line_with_spacing(badge_spacing());
    imgui::text(": Open Everyone Menu");
}

fn checkbox_shortcut(character: char, label: &str, value: &mut bool) -> bool {
    let mut changed = false;
    if imgui::is_key_pressed(imgui::key(character)) {
        *value = !*value;
        changed = true;
    }
    shortcut_prompt(character);
    if imgui::checkbox(label, value) {
        changed = true;
    }
    changed
}

fn edit_config_value(
    label: &str,
    value: &mut f32,
    step_small: f32,
    step_large: f32,
    minimum: f32,
    maximum: f32,
    format: &str,
) -> bool {
    let mut changed = false;
    imgui::push_id(label);
    if imgui::button("--") {
        *value -= step_large;
        changed = true;
    }
    imgui::same_line();
    if imgui::button("-") {
        *value -= step_small;
        changed = true;
    }
    imgui::same_line();
    imgui::input_width(140.0 * text_scale());
    let format = format!("{label}: {format}");
    if imgui::input_float("##value", value, &format) {
        changed = true;
    }
    imgui::same_line();
    if imgui::button("+") {
        *value += step_small;
        changed = true;
    }
    imgui::same_line();
    if imgui::button("++") {
        *value += step_large;
        changed = true;
    }
    imgui::pop_id();
    if changed {
        *value = value.clamp(minimum, maximum);
    }
    changed
}

fn draw_feature_status(unlocked: bool) {
    let draw = unsafe { raw::igGetWindowDrawList() };
    let size = imgui::text_line_height();
    let start = imgui::cursor_screen_pos();
    let center = imgui::vec2(start.x + size * 0.5, start.y + size * 0.5);
    let radius = size * 0.28;
    let thickness = (size * 0.1).max(1.0);
    let tint = if unlocked {
        theme::SUCCESS
    } else {
        theme::text_disabled()
    };

    if unlocked {
        imgui::add_line(
            draw,
            imgui::vec2(center.x - radius, center.y),
            imgui::vec2(center.x - radius * 0.2, center.y + radius * 0.8),
            tint,
            thickness,
        );
        imgui::add_line(
            draw,
            imgui::vec2(center.x - radius * 0.2, center.y + radius * 0.8),
            imgui::vec2(center.x + radius, center.y - radius * 0.8),
            tint,
            thickness,
        );
    } else {
        imgui::add_line(
            draw,
            imgui::vec2(center.x - radius, center.y - radius),
            imgui::vec2(center.x + radius, center.y + radius),
            tint,
            thickness,
        );
        imgui::add_line(
            draw,
            imgui::vec2(center.x - radius, center.y + radius),
            imgui::vec2(center.x + radius, center.y - radius),
            tint,
            thickness,
        );
    }

    imgui::dummy(imgui::vec2(size, size));
    imgui::same_line();
}

fn draw_feature_row(unlocked: bool, label: &str, description: Option<&str>) {
    imgui::push_id(label);
    draw_feature_status(unlocked);
    imgui::text(label);
    if !unlocked && let Some(description) = description {
        let indent = imgui::text_line_height() + imgui::style().ItemSpacing.x;
        imgui::indent(indent);
        imgui::text_disabled(description);
        imgui::unindent(indent);
    }
    imgui::pop_id();
}

fn draw_feature_rows(features: PlayerFeatures, rows: &[FeatureInfo]) {
    for row in rows {
        draw_feature_row(features.allows(row.feature), row.label, row.description);
    }
}

fn buffer_string(buffer: &[u8]) -> String {
    let length = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    String::from_utf8_lossy(&buffer[..length]).into_owned()
}

fn write_string(buffer: &mut [u8], value: &str) {
    buffer.fill(0);
    let bytes = value.as_bytes();
    let length = bytes.len().min(buffer.len() - 1);
    buffer[..length].copy_from_slice(&bytes[..length]);
}

fn input_string(state: &OverlayState) -> String {
    buffer_string(&state.input)
}

fn set_input(state: &mut OverlayState, value: &str) {
    write_string(&mut state.input, value);
}

fn draw_global_settings_tab(
    state: &mut OverlayState,
    global: &mut GlobalSettings,
    previous_tab: Tab,
    actions: &mut Actions,
) -> bool {
    if previous_tab != Tab::GlobalSettings {
        write_string(&mut state.server_input, &global.server);
        state.ui_scale_input = global.ui_scale;
    }

    let before = global.clone();
    imgui::spacing();

    imgui::input_width(200.0 * text_scale());
    imgui::slider_float(
        "##ui_scale",
        &mut state.ui_scale_input,
        theme::MIN_UI_SCALE,
        theme::MAX_UI_SCALE,
        "UI Scale: %.2f",
    );
    if imgui::is_item_deactivated_after_edit() {
        global.ui_scale = theme::sanitize_ui_scale(state.ui_scale_input);
    }
    imgui::same_line();
    if imgui::button("Reset##ui_scale") {
        state.ui_scale_input = global_settings::DEFAULT_UI_SCALE;
        global.ui_scale = global_settings::DEFAULT_UI_SCALE;
    }

    imgui::spacing();
    imgui::input_width(200.0 * text_scale());
    imgui::slider_float(
        "##background_opacity",
        &mut global.background_opacity,
        global_settings::MIN_BACKGROUND_OPACITY,
        global_settings::MAX_BACKGROUND_OPACITY,
        "Background Opacity: %.2f",
    );

    imgui::spacing();
    imgui::input_width(200.0 * text_scale());
    imgui::slider_float(
        "##everyone_menu_opacity",
        &mut global.everyone_menu_opacity,
        global_settings::MIN_EVERYONE_MENU_OPACITY,
        global_settings::MAX_EVERYONE_MENU_OPACITY,
        "Everyone Menu Opacity: %.2f",
    );

    imgui::spacing();
    imgui::input_width(200.0 * text_scale());
    imgui::slider_float(
        "##in_game_ui_opacity",
        &mut global.in_game_ui_opacity,
        global_settings::MIN_IN_GAME_UI_OPACITY,
        global_settings::MAX_IN_GAME_UI_OPACITY,
        "In-game UI Opacity: %.2f",
    );

    imgui::spacing();
    imgui::input_width(300.0 * text_scale());
    imgui::input_text(
        "##server",
        "host:port",
        &mut state.server_input,
        0,
    );
    imgui::same_line();
    imgui::text("Server");
    imgui::same_line();
    let server_changed = buffer_string(&state.server_input) != global.server;
    imgui::begin_disabled(!server_changed);
    if imgui::button("Save##server") {
        global.server = buffer_string(&state.server_input);
    }
    imgui::end_disabled();
    imgui::same_line();
    if imgui::button("Reset##server") {
        write_string(&mut state.server_input, global_settings::DEFAULT_SERVER);
        global.server = global_settings::DEFAULT_SERVER.to_string();
    }

    imgui::spacing();
    if imgui::button("Reset All") {
        let defaults = GlobalSettings::default();
        write_string(&mut state.server_input, &defaults.server);
        state.ui_scale_input = defaults.ui_scale;
        *global = defaults;
        actions.reset_global_settings = true;
    }

    global.ui_scale = theme::sanitize_ui_scale(global.ui_scale);
    global.background_opacity =
        global_settings::sanitize_background_opacity(global.background_opacity);
    global.everyone_menu_opacity =
        global_settings::sanitize_everyone_menu_opacity(global.everyone_menu_opacity);
    global.in_game_ui_opacity =
        global_settings::sanitize_in_game_ui_opacity(global.in_game_ui_opacity);
    *global != before
}

fn draw_user_tab(
    client: &Client,
    state: &mut OverlayState,
    previous_tab: Tab,
    actions: &mut Actions,
) {
    if !client.features().allows(PlayerFeature::CustomColors) {
        imgui::spacing();
        imgui::text("You don't have access to this feature");
        return;
    }

    let applied = crate::user_colors::get();
    if previous_tab != Tab::User {
        state.primary_color = applied.primary.to_array();
        state.secondary_color = applied.secondary.to_array();
    }

    imgui::spacing();
    let preview_start = imgui::cursor_screen_pos();
    let preview_size = super::world::preview_size();
    let right_x = preview_start.x + preview_size.x + imgui::style().ItemSpacing.x;
    imgui::dummy(preview_size);
    imgui::set_cursor_screen_pos(imgui::vec2(right_x, preview_start.y));

    imgui::color_edit3("##primary_color", &mut state.primary_color);
    imgui::same_line();
    imgui::text("Primary Color");

    let next_y = imgui::cursor_screen_pos().y;
    imgui::set_cursor_screen_pos(imgui::vec2(right_x, next_y));
    imgui::color_edit3("##secondary_color", &mut state.secondary_color);
    imgui::same_line();
    imgui::text("Secondary Color");

    let next_y = imgui::cursor_screen_pos().y;
    imgui::set_cursor_screen_pos(imgui::vec2(right_x, next_y));
    let preview_colors = PlayerColors::from_arrays(state.primary_color, state.secondary_color);
    let changed = state.primary_color != applied.primary.to_array()
        || state.secondary_color != applied.secondary.to_array();
    imgui::begin_disabled(!changed);
    if imgui::button("Save") {
        actions.user_colors = Some(preview_colors);
    }
    imgui::end_disabled();

    super::world::draw_preview(preview_colors, preview_start);
}

fn draw_command_suggestions(state: &mut OverlayState, features: u32) {
    let typed = input_string(state);
    let Some(rest) = typed.strip_prefix('/') else {
        return;
    };
    let typed = rest.split_whitespace().next().unwrap_or("");
    if rest.contains(char::is_whitespace) {
        return;
    }

    let matches: Vec<&CommandSuggestion> = COMMAND_SUGGESTIONS
        .iter()
        .filter(|suggestion| {
            features & (1 << suggestion.feature as u32) != 0
                && suggestion
                    .label
                    .trim_start_matches('/')
                    .to_ascii_lowercase()
                    .starts_with(&typed.to_ascii_lowercase())
        })
        .collect();
    if matches.is_empty() {
        return;
    }

    let width = 420.0 * text_scale();
    let height = imgui::text_line_height_with_spacing() * matches.len() as f32
        + imgui::style().WindowPadding.y * 2.0;
    if imgui::begin_child(
        "##command_suggestions",
        imgui::vec2(width, height),
        imgui::CHILD_BORDERS,
    ) {
        for (index, suggestion) in matches.iter().enumerate() {
            imgui::push_id_int(index as i32);
            if imgui::selectable(suggestion.label, false) {
                set_input(state, suggestion.insert);
                state.focus = true;
            }
            imgui::pop_id();
        }
    }
    imgui::end_child();
}

fn draw_chat_tab(
    state: &mut OverlayState,
    actions: &mut Actions,
    features: u32,
    previous_tab: Tab,
) {
    let connected = super::is_connected();
    let chat_available = features & (1 << PlayerFeature::Chat as u32) != 0;

    if previous_tab != Tab::Chat {
        state.focus = true;
    }

    if connected {
        if state.focus {
            imgui::set_keyboard_focus_here();
            state.focus = false;
        }

        imgui::input_width(420.0 * text_scale());
        let hint = if chat_available {
            "Start typing..."
        } else {
            "Chat unavailable. Commands still work."
        };
        let input_submitted = imgui::input_text(
            "##message",
            hint,
            &mut state.input,
            imgui::INPUT_ENTER_RETURNS_TRUE,
        );
        let input_active = imgui::is_item_active();
        imgui::same_line();
        shortcut_prompt_text("Enter");
        let submitted = input_submitted || imgui::button("Send");

        if !chat_available {
            imgui::text_disabled("Chat is unavailable");
        }
        shortcut_hint("/", "to see available commands");

        if submitted {
            let text = input_string(state);
            if !text.is_empty() {
                actions.submit = Some(text);
                state.input.fill(0);
            }
            state.focus = true;
        }
        draw_command_suggestions(state, features);

        if !submitted
            && !imgui::is_key_pressed(imgui::KEY_ESCAPE)
            && !input_active
            && !imgui::is_mouse_down(imgui::MOUSE_LEFT)
        {
            state.focus = true;
        }
    } else {
        imgui::begin_disabled(true);
        imgui::input_width(420.0 * text_scale());
        imgui::input_text("##message", "Start typing...", &mut state.input, 0);
        imgui::same_line();
        shortcut_prompt_text("Enter");
        imgui::button("Send");
        imgui::end_disabled();

        if !chat_available {
            imgui::text_disabled("Chat is unavailable");
        }
        shortcut_hint("/", "to see available commands");
    }
}

fn draw_voice_tab(client: &Client, global: &mut GlobalSettings) -> bool {
    let before = global.clone();
    let voice_available = client.features().allows(PlayerFeature::Voice);
    imgui::spacing();

    if !voice_available {
        imgui::text("You don't have access to this feature");
        return *global != before;
    }

    checkbox_shortcut(
        SHORTCUTS.voice_enabled,
        "Enable voice chat",
        &mut global.voice.enabled,
    );
    if !global.voice.enabled {
        return *global != before;
    }

    checkbox_shortcut(SHORTCUTS.mute_mic, "Mute mic", &mut global.voice.mute_mic);
    checkbox_shortcut(
        SHORTCUTS.noise_suppression,
        "Noise suppression",
        &mut global.voice.noise_suppression,
    );

    shortcut_prompt(SHORTCUTS.mic_device);

    #[cfg(feature = "audio")]
    let mic_devices = client.mic.names();
    #[cfg(not(feature = "audio"))]
    let mic_devices: Vec<String> = Vec::new();

    if mic_devices.is_empty() {
        imgui::text_disabled("No microphones found");
    } else {
        if imgui::is_key_pressed(imgui::key(SHORTCUTS.mic_device)) {
            global.voice.mic_index = (global.voice.mic_index + 1) % mic_devices.len();
        }
        let selected = global.voice.mic_index.min(mic_devices.len() - 1);
        imgui::input_width(340.0 * text_scale());
        if imgui::begin_combo("##Mic", &mic_devices[selected]) {
            for (index, device) in mic_devices.iter().enumerate() {
                imgui::push_id_int(index as i32);
                let is_selected = index == selected;
                if imgui::selectable(device, is_selected) && !is_selected {
                    global.voice.mic_index = index;
                }
                if is_selected {
                    imgui::set_item_default_focus();
                }
                imgui::pop_id();
            }
            imgui::end_combo();
        }
        imgui::same_line();
        imgui::text("Mic device");
    }

    shortcut_prompt(SHORTCUTS.listener);

    if imgui::is_key_pressed(imgui::key(SHORTCUTS.listener)) {
        global.voice.listener = match global.voice.listener {
            ListenerSource::Player => ListenerSource::Camera,
            ListenerSource::Camera => ListenerSource::Player,
        };
    }

    let listener_label = match global.voice.listener {
        ListenerSource::Player => "Player",
        ListenerSource::Camera => "Camera",
    };
    imgui::input_width(150.0 * text_scale());
    if imgui::begin_combo("##Listener", listener_label) {
        if imgui::selectable("Player", global.voice.listener == ListenerSource::Player) {
            global.voice.listener = ListenerSource::Player;
        }
        if imgui::selectable("Camera", global.voice.listener == ListenerSource::Camera) {
            global.voice.listener = ListenerSource::Camera;
        }
        imgui::end_combo();
    }
    imgui::same_line();
    imgui::text("Chat listener");

    imgui::spacing();
    shortcut_prompt(SHORTCUTS.reset_settings);
    if imgui::button("Reset settings")
        || imgui::is_key_pressed(imgui::key(SHORTCUTS.reset_settings))
    {
        global.voice.enabled = false;
        global.voice.mute_mic = false;
        global.voice.noise_suppression = true;
        global.voice.mic_index = 0;
        global.voice.listener = ListenerSource::Player;
    }

    *global != before
}

fn action_button_width(label: &str) -> f32 {
    imgui::text_size(label).x + imgui::style().FramePadding.x * 2.0
}

fn action_row_width(config: &ConfigEntry) -> f32 {
    let slot_width = shortcut_slot_width();
    let mut width = 0.0;
    let mut count = 0;
    if config.can_upload {
        width += slot_width + action_button_width("Share");
        count += 1;
    }
    if config.can_edit {
        width += slot_width + action_button_width("Delete");
        count += 1;
    }
    if config.can_copy {
        width += slot_width + action_button_width("Copy");
        count += 1;
    }
    if count > 1 {
        width += imgui::style().ItemSpacing.x * (count - 1) as f32;
    }
    width
}

fn draw_action_buttons(
    state: &mut OverlayState,
    config: &ConfigEntry,
    selected: bool,
    actions: &mut Actions,
) {
    let row_width = action_row_width(config);
    imgui::set_cursor_pos_x(
        imgui::cursor_pos_x() + imgui::content_region_avail().x - row_width,
    );
    let mut first = true;

    if config.can_upload {
        if !first {
            imgui::same_line();
        }
        shortcut_slot(selected.then_some(SHORTCUTS.upload_config), imgui::text_line_height());
        imgui::begin_disabled(state.upload_pending);
        if imgui::small_button("Share") {
            state.upload_pending = true;
            actions.upload_config = Some(config.id.clone());
        }
        imgui::end_disabled();
        imgui::set_tooltip("Share this config so others can use it");
        first = false;
    }

    if config.can_edit {
        if !first {
            imgui::same_line();
        }
        shortcut_slot(selected.then_some(SHORTCUTS.delete_config), imgui::text_line_height());
        if imgui::small_button("Delete") {
            actions.delete_config = Some(config.id.clone());
        }
        first = false;
    }

    if config.can_copy {
        if !first {
            imgui::same_line();
        }
        shortcut_slot(selected.then_some(SHORTCUTS.copy_config), imgui::text_line_height());
        if imgui::small_button("Copy") {
            actions.copy_config = Some(config.id.clone());
        }
        imgui::set_tooltip("Overwrite my config with a copy of this config");
    }
}

fn draw_config_table(
    state: &mut OverlayState,
    actions: &mut Actions,
    id: &str,
    rows: &[&ConfigEntry],
    selected_id: Option<&str>,
) {
    if !imgui::begin_table(id, 3) {
        return;
    }

    let style = imgui::style();
    let action_width = rows
        .iter()
        .map(|config| action_row_width(config))
        .fold(0.0_f32, f32::max)
        + style.CellPadding.x * 2.0;

    imgui::table_setup_column("##actions", imgui::TABLE_WIDTH_FIXED, action_width);
    imgui::table_setup_column(
        "##selected",
        imgui::TABLE_WIDTH_FIXED,
        imgui::frame_height(),
    );
    imgui::table_setup_column("##name", imgui::TABLE_WIDTH_STRETCH, 0.0);

    for config in rows {
        let selected = selected_id == Some(config.id.as_str());
        imgui::push_id(&config.id);
        imgui::table_next_row();

        imgui::table_set_column(0);
        draw_action_buttons(state, config, selected, actions);

        imgui::table_set_column(1);
        let radio_clicked = imgui::radio("##select", selected);

        imgui::table_set_column(2);
        let name_clicked = imgui::selectable_with_size(
            &config.label,
            selected,
            imgui::vec2(imgui::content_region_avail().x, 0.0),
        );

        if !selected && (radio_clicked || name_clicked) {
            actions.use_config = Some(config.id.clone());
        }

        imgui::pop_id();
    }
    imgui::end_table();
}

fn draw_edit_config(actions: &mut Actions, values: &mut ConfigValues) {
    imgui::text_disabled_wrapped(
        "More advanced changes can be made by editing my-config.json by clicking the Everyone mod in Rai Pal.",
    );
    imgui::spacing();

    imgui::text("Player position offset");
    imgui::push_id("position_offset");
    for (index, label) in ["X", "Y", "Z"].iter().enumerate() {
        if edit_config_value(
            label,
            &mut values.position_offset[index],
            0.1,
            1.0,
            f32::NEG_INFINITY,
            f32::INFINITY,
            "%.2f",
        ) {
            actions.config_edit = Some(*values);
        }
    }
    imgui::pop_id();

    imgui::spacing();
    imgui::text("Player euler angle offset");
    imgui::push_id("angle_offset");
    for (index, label) in ["X", "Y", "Z"].iter().enumerate() {
        if edit_config_value(
            label,
            &mut values.euler_angles_offset[index],
            1.0,
            10.0,
            -360.0,
            360.0,
            "%.1f",
        ) {
            actions.config_edit = Some(*values);
        }
    }
    imgui::pop_id();

    imgui::spacing();
    imgui::text("BaseScale");
    if edit_config_value(
        "S",
        &mut values.base_scale,
        0.1,
        1.0,
        0.1,
        f32::INFINITY,
        "%.2f",
    ) {
        actions.config_edit = Some(*values);
    }
}

fn draw_configs_tab(
    state: &mut OverlayState,
    actions: &mut Actions,
    settings: &settings::Settings,
    configs: &[ConfigEntry],
    selected_id: Option<&str>,
) {
    imgui::spacing();
    imgui::text_disabled_wrapped(
        "Configs help Everyone detect details about the game. If you find a config or preset that works, click \"Share\" so other users can also use it.",
    );
    imgui::spacing();
    imgui::separator();

    let selected_index = configs
        .iter()
        .position(|config| selected_id == Some(config.id.as_str()));

    shortcut_prompt(SHORTCUTS.refresh_configs);
    if imgui::button("Refresh")
        || imgui::is_key_pressed(imgui::key(SHORTCUTS.refresh_configs))
    {
        actions.refresh_configs = true;
    }
    imgui::same_line();
    shortcut_prompt(SHORTCUTS.next_config);
    if imgui::button("Next config")
        || (imgui::is_key_pressed(imgui::key(SHORTCUTS.next_config)) && !configs.is_empty())
    {
        if !configs.is_empty() {
            let next = selected_index.map_or(0, |index| (index + 1) % configs.len());
            actions.use_config = Some(configs[next].id.clone());
        }
    }

    if let Some(index) = selected_index {
        let selected = &configs[index];
        if selected.can_upload
            && !state.upload_pending
            && imgui::is_key_pressed(imgui::key(SHORTCUTS.upload_config))
        {
            state.upload_pending = true;
            actions.upload_config = Some(selected.id.clone());
        }
        if selected.can_copy && imgui::is_key_pressed(imgui::key(SHORTCUTS.copy_config)) {
            actions.copy_config = Some(selected.id.clone());
        }
        if selected.can_edit && imgui::is_key_pressed(imgui::key(SHORTCUTS.delete_config)) {
            state.delete_confirm_id = selected.id.clone();
            state.delete_confirm_label = selected.label.clone();
            state.delete_confirm_requested = true;
        }
    }

    imgui::separator();

    let my_rows: Vec<&ConfigEntry> = configs
        .iter()
        .filter(|config| config.id == MY_CONFIG_ID)
        .collect();
    let other_rows: Vec<&ConfigEntry> = configs
        .iter()
        .filter(|config| config.id != MY_CONFIG_ID)
        .collect();
    let all_rows: Vec<&ConfigEntry> = configs.iter().collect();

    let edit_visible = selected_id == Some(MY_CONFIG_ID) && !my_rows.is_empty();

    if edit_visible {
        draw_config_table(state, actions, "##configs_my", &my_rows, selected_id);
        imgui::separator();
        let mut values = ConfigValues {
            base_scale: settings.base_scale,
            position_offset: settings.remote_player.position_offset,
            euler_angles_offset: settings.remote_player.euler_angles_offset,
        };
        draw_edit_config(actions, &mut values);
        imgui::separator();
        draw_config_table(state, actions, "##configs_other", &other_rows, selected_id);
    } else {
        draw_config_table(state, actions, "##configs", &all_rows, selected_id);
    }
}

fn draw_debug_tab(actions: &mut Actions, recording: bool, render_local: bool) {
    imgui::spacing();

    shortcut_prompt(SHORTCUTS.spawn_player);
    if imgui::button("Spawn Debug Player")
        || imgui::is_key_pressed(imgui::key(SHORTCUTS.spawn_player))
    {
        actions.spawn_player = true;
    }

    imgui::spacing();
    imgui::text_disabled_wrapped("Recording will stop next time you open the mod UI");
    shortcut_prompt(SHORTCUTS.start_recording);
    imgui::begin_disabled(recording);
    if imgui::button("Start Debug Player Recording")
        || (!recording && imgui::is_key_pressed(imgui::key(SHORTCUTS.start_recording)))
    {
        actions.start_recording = true;
    }
    imgui::end_disabled();

    imgui::spacing();
    imgui::text_disabled_wrapped(
        "While on, you'll see your own player being rendered like others see it. Should not be used in first person games.",
    );
    let mut render_local = render_local;
    if checkbox_shortcut(
        SHORTCUTS.render_local_player,
        "Render Local Player",
        &mut render_local,
    ) {
        actions.render_local = Some(render_local);
    }

    imgui::spacing();
    imgui::text_disabled_wrapped(
        "Find this folder by clicking the mod in Rai Pal. You can also tell your AI agent to inspect this dump and edit my-config.json",
    );
    shortcut_prompt(SHORTCUTS.dump_scene);
    if imgui::button("Dump scene to 'scene-dumps' folder")
        || imgui::is_key_pressed(imgui::key(SHORTCUTS.dump_scene))
    {
        actions.dump_scene = true;
    }
}

fn draw_features_tab(client: &Client, actions: &mut Actions) {
    imgui::spacing();
    imgui::text_bold("Patreon Member Features");
    shortcut_prompt_with_height(SHORTCUTS.patreon, imgui::text_line_height());
    if imgui::text_link("Become a patron to unlock")
        || imgui::is_key_pressed(imgui::key(SHORTCUTS.patreon))
    {
        actions.open_url = Some(PATREON_URL.to_string());
    }
    imgui::spacing();
    draw_feature_rows(client.features(), &PATREON_FEATURES);

    imgui::dummy(imgui::vec2(0.0, imgui::text_line_height()));
    imgui::text_bold("Discord Member Features");
    shortcut_prompt_with_height(SHORTCUTS.discord, imgui::text_line_height());
    if imgui::text_link("Join us on Discord to unlock")
        || imgui::is_key_pressed(imgui::key(SHORTCUTS.discord))
    {
        actions.open_url = Some(DISCORD_URL.to_string());
    }
    imgui::spacing();
    draw_feature_rows(client.features(), &DISCORD_FEATURES);

    imgui::dummy(imgui::vec2(0.0, imgui::text_line_height()));
    shortcut_prompt(SHORTCUTS.recheck_features);
    if imgui::button("Re-check feature access (will disconnect you momentarily)")
        || imgui::is_key_pressed(imgui::key(SHORTCUTS.recheck_features))
    {
        actions.reconnect = true;
    }
}

pub fn reset_to_chat_tab(state: &mut OverlayState) {
    state.active_tab = Tab::Chat;
    imgui::queue_first_tab_focus(state.tab_bar_id);
}

pub fn draw(client: &Client, state: &mut OverlayState, actions: &mut Actions) -> f32 {
    if imgui::take_toggle_character(state.toggle_character) {
        actions.toggle = true;
    }

    imgui::set_mouse_draw_cursor(state.open);

    if !state.open {
        return 0.0;
    }

    let features = client.features();
    let features_bits = features.bits();
    let settings = settings::get();
    let configs = settings::configs();
    let selected_id = settings::selected_config_id();
    let mut global = global_settings::get();

    let margin = theme::window_margin();
    let display_size = imgui::display_size();
    imgui::set_next_window_pos(imgui::vec2(margin, margin));
    imgui::set_next_window_size(imgui::vec2((display_size.x - margin * 2.0).max(1.0), 0.0));
    imgui::begin_window(
        "Everyone",
        imgui::WINDOW_NO_TITLE_BAR
            | imgui::WINDOW_NO_RESIZE
            | imgui::WINDOW_NO_MOVE
            | imgui::WINDOW_NO_COLLAPSE
            | imgui::WINDOW_NO_BRING_TO_FRONT,
    );

    imgui::push_font();
    state.tab_bar_id = imgui::current_id("##tabs");

    let mut requested_tab = None;
    if imgui::is_key_pressed(imgui::KEY_TAB) {
        requested_tab = Some(Tab::ALL[(state.active_tab as usize + 1) % Tab::ALL.len()]);
    }
    if state.open_chat_tab {
        requested_tab = Some(Tab::Chat);
        state.open_chat_tab = false;
    }

    let escape_pressed = imgui::is_key_pressed(imgui::KEY_ESCAPE);
    let tab_bar_pos = imgui::cursor_screen_pos();

    if imgui::begin_tab_bar("##tabs") {
        imgui::tab_item_spacing(
            "##tab_shortcut_spacing",
            imgui::TAB_ITEM_LEADING,
            shortcut_badge_size("Tab").x,
        );
        for tab in Tab::ALL {
            let flags = if requested_tab == Some(tab) {
                imgui::TAB_SET_SELECTED
            } else {
                0
            };
            if !imgui::begin_tab_item(&tab.label(features), flags) {
                continue;
            }

            let previous_tab = state.active_tab;
            state.active_tab = tab;

            match tab {
                Tab::Chat => draw_chat_tab(state, actions, features_bits, previous_tab),
                Tab::Voice => {
                    if draw_voice_tab(client, &mut global) {
                        actions.global = Some(global.clone());
                    }
                }
                Tab::GlobalSettings => {
                    let changed = draw_global_settings_tab(state, &mut global, previous_tab, actions);
                    if changed && !actions.reset_global_settings {
                        actions.global = Some(global.clone());
                    }
                }
                Tab::Configs => {
                    draw_configs_tab(state, actions, &settings, &configs, selected_id.as_deref())
                }
                Tab::Debug => {
                    let (recording, render_local) = {
                        let debug = client
                            .debug
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        (debug.recording(), debug.render_local())
                    };
                    draw_debug_tab(actions, recording, render_local);
                }
                Tab::Features => draw_features_tab(client, actions),
                Tab::User => draw_user_tab(client, state, previous_tab, actions),
            }

            imgui::end_tab_item();
        }
        imgui::end_tab_bar();
    }

    if state.delete_confirm_requested {
        imgui::open_popup("Delete config?");
        state.delete_confirm_requested = false;
    }
    if imgui::begin_popup_modal("Delete config?") {
        imgui::text(&format!(
            "Delete \"{}\" from the server?",
            state.delete_confirm_label
        ));
        if imgui::button("Delete") {
            actions.delete_config = Some(state.delete_confirm_id.clone());
            state.delete_confirm_id.clear();
            state.delete_confirm_label.clear();
            imgui::close_current_popup();
        }
        imgui::same_line();
        if imgui::button("Cancel") {
            state.delete_confirm_id.clear();
            state.delete_confirm_label.clear();
            imgui::close_current_popup();
        }
        imgui::end_popup();
    }

    imgui::set_cursor_screen_pos(imgui::vec2(tab_bar_pos.x, tab_bar_pos.y));
    shortcut_badge_with_height("Tab", imgui::frame_height());

    let toggle_keys = toggle_shortcut_keys(state);
    let style = imgui::style();
    let exit_width = imgui::text_size("Close").x + style.FramePadding.x * 2.0;
    let shortcuts_width: f32 = toggle_keys
        .iter()
        .map(|key| shortcut_badge_size(key).x)
        .sum::<f32>()
        + style.ItemSpacing.x * toggle_keys.len().saturating_sub(1) as f32
        + badge_spacing();
    let controls_width = shortcuts_width + exit_width;
    imgui::set_cursor_screen_pos(imgui::vec2(
        imgui::window_pos().x + imgui::window_size().x
            - style.WindowPadding.x
            - controls_width,
        tab_bar_pos.y,
    ));
    for (index, key) in toggle_keys.iter().enumerate() {
        shortcut_badge_with_height(key, imgui::text_line_height());
        if index + 1 < toggle_keys.len() {
            imgui::same_line();
        } else {
            imgui::same_line_with_spacing(badge_spacing());
        }
    }
    if imgui::small_button("Close") {
        actions.close = true;
    }

    if escape_pressed && !imgui::is_popup_open() {
        if state.active_tab == Tab::Chat && state.input[0] != 0 {
            state.input.fill(0);
            state.focus = true;
        } else {
            actions.close = true;
        }
    }

    let window_bottom = imgui::window_pos().y + imgui::window_size().y;
    imgui::pop_font();
    imgui::end_window();
    window_bottom
}

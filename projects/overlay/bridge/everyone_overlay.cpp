#include <algorithm>
#include <atomic>
#include <cctype>
#include <cfloat>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

#include <InGameOverlay/RendererDetector.h>
#include <imgui.h>

#include "debug_log.h"

// C ABI shared with the Rust client (src/overlay.rs). Keep the layout in sync.
typedef void (*everyone_overlay_submit_fn)(const char *text, void *user);
typedef void (*everyone_overlay_use_config_fn)(const char *id, void *user);
typedef void (*everyone_overlay_copy_config_fn)(const char *id, void *user);
typedef void (*everyone_overlay_delete_config_fn)(const char *id, void *user);
typedef void (*everyone_overlay_simple_config_fn)(void *user);
typedef void (*everyone_overlay_global_settings_fn)(
    const struct everyone_overlay_global_settings *settings, void *user);
typedef void (*everyone_overlay_keyboard_capture_failed_fn)(void *user);
typedef void (*everyone_overlay_bool_fn)(int enabled, void *user);

constexpr int kSettingsTextCapacity = 128;

struct everyone_overlay_global_settings {
  char server_address[kSettingsTextCapacity];
  int server_port;
  int voice_enabled;
  int mute_mic;
  int noise_suppression;
  int mic_index;
  int listener_source;
};

constexpr int kConfigIdCapacity = 65;
constexpr int kConfigLabelCapacity = 64;
constexpr int kConfigTooltipCapacity = 128;

struct everyone_overlay_config {
  char id[kConfigIdCapacity];
  char label[kConfigLabelCapacity];
  char tooltip[kConfigTooltipCapacity];
  int selected;
  int can_upload;
  int can_copy;
  int can_edit;
};

struct everyone_overlay_config_values {
  float base_scale;
  float position_offset[3];
  float euler_angles_offset[3];
};

typedef void (*everyone_overlay_config_edit_fn)(
    const struct everyone_overlay_config_values *values, void *user);

// Fills the camera basis, remote players, pets, notes, chat and own chat for
// the current frame. Returns the number of players written; the note, chat and
// own chat counts are written to the matching output pointers.
typedef int (*everyone_overlay_frame_fn)(
    float dt, float *camera_position, float *camera_forward,
    float *camera_right, float *camera_up, float *camera_scale_x,
    float *camera_scale_y, float *camera_fov, float *camera_viewport,
    float *engine_right, float *engine_up, float *engine_forward,
    float *player_positions, float *player_rotations, int *player_scale_signs,
    char *player_names, float *pet_positions, float *pet_rotations,
    int *pet_counts, float *local_pet_positions, float *local_pet_rotations,
    int *local_pet_count, int max_players, float *note_positions,
    float *note_rotations, char *note_texts, int *note_revealed, int max_notes,
    int *out_note_count, float *collectible_positions, int max_collectibles,
    int *out_collectible_count, char *chat_texts, int max_chat_lines,
    int *out_chat_count, int *chat_kinds, char *own_chat_texts,
    int max_own_chat_lines, int *out_own_chat_count, int *draw_shapes,
    void *user);

struct everyone_overlay_mcp {
  int enabled;
  int running;
  int port;
  char url[kSettingsTextCapacity];
  char error[kSettingsTextCapacity];
};

struct everyone_overlay_callbacks {
  everyone_overlay_submit_fn on_submit;
  everyone_overlay_use_config_fn on_use_config;
  everyone_overlay_copy_config_fn on_copy_config;
  everyone_overlay_delete_config_fn on_delete_config;
  everyone_overlay_copy_config_fn on_upload_config;
  everyone_overlay_simple_config_fn on_refresh_configs;
  everyone_overlay_global_settings_fn on_global_settings;
  everyone_overlay_frame_fn get_frame;
  everyone_overlay_keyboard_capture_failed_fn on_keyboard_capture_failed;
  const char *log_path;
  void *user;
  everyone_overlay_bool_fn on_mcp_enabled;
  everyone_overlay_simple_config_fn on_spawn_player;
  everyone_overlay_simple_config_fn on_start_recording;
  everyone_overlay_simple_config_fn on_stop_recording;
  everyone_overlay_bool_fn on_render_local_player;
  everyone_overlay_config_edit_fn on_config_edit;
};

namespace {
std::mutex g_mutex;

// Heap-allocated so a normal process exit (which never tears the overlay
// down) can't run a joinable std::thread destructor and std::terminate the
// host. The pointer intentionally leaks on exit.
std::thread *g_worker = nullptr;

std::atomic<bool> g_started{false};

InGameOverlay::RendererHook_t *g_renderer = nullptr;

// Overlay state, guarded by g_mutex. Open means the overlay is drawn and
// owns keyboard/mouse input; there is exactly one flag so the two can never
// disagree.
bool g_open = false;
// One-shot: focus the message field on the frame after opening.
bool g_focus = false;
// One-shot: select the chat tab on the frame after opening.
bool g_open_chat_tab = false;
// When false the message field is disabled; nothing can be sent.
bool g_connected = false;
char g_input[256] = {0};

struct ChatLine {
  std::string text;
  int kind;
};

std::vector<ChatLine> g_chat_lines;

constexpr int kTabChat = 0;
constexpr int kTabVoiceChat = 1;
constexpr int kTabConfigs = 2;
constexpr int kTabTools = 3;
constexpr int kTabAvailableFeatures = 4;
constexpr int kTabCount = 5;
constexpr const char *kTabs[kTabCount] = {"Chat", "Voice chat", "Configs",
                                          "Tools", "Available Features"};
constexpr const char *kDiscordUrl = "https://discord.com/invite/ShY9HN3TH2";
constexpr const char *kPatreonUrl = "https://patreon.raicuparta.com";
int g_active_tab = kTabChat;
float g_startup_message_deadline = 0.0f;

void OpenInShell(const char *url) {
  ImGuiPlatformIO &platform = ImGui::GetPlatformIO();
  if (platform.Platform_OpenInShellFn != nullptr)
    platform.Platform_OpenInShellFn(ImGui::GetCurrentContext(), url);
}

void DrawFeatureStatus(bool unlocked) {
  ImDrawList *draw = ImGui::GetWindowDrawList();
  const float size = ImGui::GetTextLineHeight();
  const ImVec2 start = ImGui::GetCursorScreenPos();
  const ImVec2 center(start.x + size * 0.5f, start.y + size * 0.5f);
  const float radius = size * 0.28f;
  const float thickness = std::max(1.0f, size * 0.1f);
  const ImU32 color =
      unlocked ? IM_COL32(86, 200, 120, 255) : IM_COL32(150, 150, 150, 255);

  if (unlocked) {
    draw->AddLine(ImVec2(center.x - radius, center.y),
                  ImVec2(center.x - radius * 0.2f, center.y + radius * 0.8f),
                  color, thickness);
    draw->AddLine(ImVec2(center.x - radius * 0.2f, center.y + radius * 0.8f),
                  ImVec2(center.x + radius, center.y - radius * 0.8f), color,
                  thickness);
  } else {
    draw->AddLine(ImVec2(center.x - radius, center.y - radius),
                  ImVec2(center.x + radius, center.y + radius), color,
                  thickness);
    draw->AddLine(ImVec2(center.x - radius, center.y + radius),
                  ImVec2(center.x + radius, center.y - radius), color,
                  thickness);
  }

  ImGui::Dummy(ImVec2(size, size));
  ImGui::SameLine();
}

void DrawFeatureGroupTitle(const char *text) {
  ImGui::TextUnformatted(text);
  const ImVec2 position = ImGui::GetItemRectMin();
  const float offset = std::max(0.5f, ImGui::GetFontSize() * 0.04f);
  ImGui::GetWindowDrawList()->AddText(
      ImVec2(position.x + offset, position.y),
      ImGui::GetColorU32(ImGuiCol_Text), text);
}

void DrawFeatureRow(bool unlocked, const char *label, const char *description) {
  ImGui::PushID(label);
  DrawFeatureStatus(unlocked);
  ImGui::TextUnformatted(label);
  if (!unlocked && description != nullptr) {
    const float indent =
        ImGui::GetTextLineHeight() + ImGui::GetStyle().ItemSpacing.x;
    ImGui::Indent(indent);
    ImGui::TextDisabled("%s", description);
    ImGui::Unindent(indent);
  }
  ImGui::PopID();
}

struct OverlayShortcuts {
  ImGuiKey voice_enabled = ImGuiKey_V;
  ImGuiKey mute_mic = ImGuiKey_M;
  ImGuiKey noise_suppression = ImGuiKey_S;
  ImGuiKey mic_device = ImGuiKey_D;
  ImGuiKey listener = ImGuiKey_L;
  ImGuiKey reset_settings = ImGuiKey_R;
  ImGuiKey refresh_configs = ImGuiKey_R;
  ImGuiKey next_config = ImGuiKey_N;
  ImGuiKey edit_config = ImGuiKey_E;
  ImGuiKey upload_config = ImGuiKey_S;
  ImGuiKey copy_config = ImGuiKey_C;
  ImGuiKey delete_config = ImGuiKey_D;
  ImGuiKey discord = ImGuiKey_D;
  ImGuiKey spawn_player = ImGuiKey_P;
  ImGuiKey start_recording = ImGuiKey_R;
  ImGuiKey stop_recording = ImGuiKey_T;
  ImGuiKey render_local_player = ImGuiKey_L;
};

constexpr OverlayShortcuts kShortcuts{};

struct OverlayToggleKeys {
  bool key_enabled = true;
  InGameOverlay::ToggleKey key = InGameOverlay::ToggleKey::F3;
  char character = '\\';
};

OverlayToggleKeys g_toggle_keys{};

everyone_overlay_submit_fn g_submit = nullptr;
void *g_submit_user = nullptr;
everyone_overlay_use_config_fn g_use_config = nullptr;
everyone_overlay_copy_config_fn g_copy_config = nullptr;
everyone_overlay_delete_config_fn g_delete_config = nullptr;
everyone_overlay_copy_config_fn g_upload_config = nullptr;
everyone_overlay_simple_config_fn g_refresh_configs = nullptr;
void *g_config_user = nullptr;
everyone_overlay_keyboard_capture_failed_fn g_keyboard_capture_failed = nullptr;
everyone_overlay_bool_fn g_mcp_enabled_callback = nullptr;
everyone_overlay_simple_config_fn g_spawn_player_callback = nullptr;
everyone_overlay_simple_config_fn g_start_recording_callback = nullptr;
everyone_overlay_simple_config_fn g_stop_recording_callback = nullptr;
everyone_overlay_bool_fn g_render_local_player_callback = nullptr;
everyone_overlay_config_edit_fn g_config_edit_callback = nullptr;
bool g_recording = false;
bool g_render_local_player = false;

everyone_overlay_config_values g_config_values{
    1.0f, {0.0f, 0.0f, 0.0f}, {0.0f, 0.0f, 0.0f}};
struct OverlayMcp {
  bool enabled = false;
  bool running = false;
  int port = 43961;
  std::string url = "http://127.0.0.1:43961/mcp";
  std::string error;
};

OverlayMcp g_mcp;

everyone_overlay_global_settings_fn g_global_settings_callback = nullptr;

constexpr uint32_t kFeatureRewardLow = 1u << 0;
constexpr uint32_t kFeatureRewardHigh = 1u << 1;
constexpr uint32_t kFeatureCollectibleCollector = 1u << 2;
constexpr uint32_t kFeatureNotes = 1u << 3;
constexpr uint32_t kFeatureChat = 1u << 4;
constexpr uint32_t kFeatureVoice = 1u << 5;
constexpr uint32_t kFeatureCollectibleDropper = 1u << 6;
constexpr uint32_t kFeatureTwin = 1u << 7;

uint32_t g_features = 0;

char g_server_address[kSettingsTextCapacity] = "everyone.raicuparta.com";
int g_server_port = 1337;
bool g_voice_enabled = false;
bool g_mute_mic = false;
bool g_noise_suppression = true;

std::vector<std::string> g_mic_devices;
int g_mic_index = 0;

struct OverlayConfigEntry {
  std::string id;
  std::string label;
  std::string tooltip;
  bool selected;
  bool can_upload;
  bool can_copy;
  bool can_edit;
};

constexpr const char *kMyConfigId = "my";

std::vector<OverlayConfigEntry> g_configs;
bool g_edit_config_open = false;
std::string g_last_selected_config_id;
bool g_upload_pending = false;
std::string g_delete_confirm_id;
std::string g_delete_confirm_label;
bool g_delete_confirm_requested = false;

void RequestDeleteConfig(const OverlayConfigEntry &config) {
  g_delete_confirm_id = config.id;
  g_delete_confirm_label = config.label;
  g_delete_confirm_requested = true;
}

everyone_overlay_frame_fn g_get_frame = nullptr;
int g_listener_source = 0;

constexpr int kMaxPlayers = 64;
constexpr int kMaxPets = 4;
constexpr int kNameCapacity = 128;
constexpr int kMaxNotes = 64;
constexpr int kMaxCollectibles = 64;
constexpr int kNoteTextCapacity = 256;
constexpr int kMaxChatLines = 10;
constexpr int kMaxOwnChatLines = 10;
constexpr int kChatTextCapacity = 256;

constexpr float kTextScale = 1.5f;
constexpr float kWorldTextScale = 2.0f;
constexpr float kPlayerNameTextScale = kWorldTextScale * 2.0f / 3.0f;
constexpr float kStartupMessageSeconds = 5.0f;
constexpr float kShapeMinDistance = 0.3f;
constexpr float kShapeMaxDistance = 30.0f;
constexpr float kPlayerLabelOffset = 0.3f;
constexpr float kPlayerNameFullSizeDistance = 5.0f;
constexpr ImU32 kWorldTextBackdrop = IM_COL32(0, 0, 0, 160);

constexpr int kChatKindPlayer = 0;
constexpr int kChatKindInfo = 1;
constexpr int kChatKindError = 2;
constexpr int kChatKindSuccess = 3;
constexpr ImU32 kChatErrorColor = IM_COL32(255, 120, 120, 255);
constexpr ImU32 kChatSuccessColor = IM_COL32(120, 220, 120, 255);

constexpr int kShapePlayer = 0;
constexpr int kShapePet = 1;
constexpr int kShapeCollectible = 2;
constexpr int kShapeNoteDot = 3;
constexpr int kMaterialPrimary = 0;

constexpr float kShadeAmbient = 0.45f;
constexpr float kShadeDiffuse = 0.55f;
constexpr float kDegToRad = 0.017453292519943295f;

// Mirrors `ShapeBox` in library/src/shapes.rs. Queried from the library so
// every renderer shares the same shape definitions.
struct ShapeBox {
  float position[3];
  float rotation[4];
  float scale[3];
  int mesh;
  int material;
};

extern "C" int everyone_library_shape_box_count(int shape);
extern "C" int everyone_library_shape_box(int shape, int index, ShapeBox *out);
extern "C" int everyone_library_world_text_scale();

std::vector<ShapeBox> g_player_shape;
std::vector<ShapeBox> g_pet_shape;
std::vector<ShapeBox> g_collectible_shape;
std::vector<ShapeBox> g_note_shape;

void LoadShape(int shape, std::vector<ShapeBox> &out) {
  const int count = everyone_library_shape_box_count(shape);
  if (count <= 0)
    return;

  out.resize(static_cast<size_t>(count));
  for (int i = 0; i < count; ++i) {
    if (everyone_library_shape_box(shape, i, &out[static_cast<size_t>(i)]) ==
        0) {
      out.resize(static_cast<size_t>(i));
      return;
    }
  }
}

bool ShapeVisible(float distance) {
  return distance >= kShapeMinDistance && distance <= kShapeMaxDistance;
}

float ShapeAlpha(float distance) {
  const float span = kShapeMaxDistance - kShapeMinDistance;
  if (span <= 0.0f)
    return distance <= kShapeMinDistance ? 1.0f : 0.0f;
  const float alpha = (kShapeMaxDistance - distance) / span;
  return alpha < 0.0f ? 0.0f : (alpha > 1.0f ? 1.0f : alpha);
}

void DrawBackdropText(ImDrawList *draw, ImFont *font, float size,
                      const ImVec2 &pos, ImU32 color, const char *text) {
  const ImVec2 text_size = font->CalcTextSizeA(size, FLT_MAX, 0.0f, text);
  const float pad_x = size * 0.25f;
  const float pad_y = size * 0.15f;
  draw->AddRectFilled(
      ImVec2(pos.x - pad_x, pos.y - pad_y),
      ImVec2(pos.x + text_size.x + pad_x, pos.y + text_size.y + pad_y),
      kWorldTextBackdrop);
  draw->AddText(font, size, pos, color, text);
}

const char *ToggleKeyLabel(InGameOverlay::ToggleKey key) {
  switch (key) {
  case InGameOverlay::ToggleKey::SHIFT:
    return "Shift";
  case InGameOverlay::ToggleKey::CTRL:
    return "Ctrl";
  case InGameOverlay::ToggleKey::ALT:
    return "Alt";
  case InGameOverlay::ToggleKey::TAB:
    return "Tab";
  case InGameOverlay::ToggleKey::F1:
    return "F1";
  case InGameOverlay::ToggleKey::F2:
    return "F2";
  case InGameOverlay::ToggleKey::F3:
    return "F3";
  case InGameOverlay::ToggleKey::F4:
    return "F4";
  case InGameOverlay::ToggleKey::F5:
    return "F5";
  case InGameOverlay::ToggleKey::F6:
    return "F6";
  case InGameOverlay::ToggleKey::F7:
    return "F7";
  case InGameOverlay::ToggleKey::F8:
    return "F8";
  case InGameOverlay::ToggleKey::F9:
    return "F9";
  case InGameOverlay::ToggleKey::F10:
    return "F10";
  case InGameOverlay::ToggleKey::F11:
    return "F11";
  case InGameOverlay::ToggleKey::F12:
    return "F12";
  }
  return "?";
}

std::string ToggleKeysLabel() {
  std::string label;
  if (g_toggle_keys.key_enabled)
    label = ToggleKeyLabel(g_toggle_keys.key);
  if (g_toggle_keys.character != 0) {
    if (!label.empty())
      label += " or ";
    label += g_toggle_keys.character;
  }
  return label;
}

std::string ToggleShortcutLabels() {
  std::string label;
  if (g_toggle_keys.key_enabled)
    label = std::string("[") + ToggleKeyLabel(g_toggle_keys.key) + "]";
  if (g_toggle_keys.character != 0) {
    if (!label.empty())
      label += " ";
    label += std::string("[") + g_toggle_keys.character + "]";
  }
  return label;
}

std::string StartupMessage() {
  return "Press " + ToggleKeysLabel() + " to toggle the Everyone UI";
}

void ShortcutPromptText(const char *label) {
  ImGui::TextDisabled("%s", label);
  ImGui::SameLine();
}

void CopyText(char *destination, size_t size, const char *source) {
  std::snprintf(destination, size, "%s", source != nullptr ? source : "");
}

everyone_overlay_global_settings CurrentGlobalSettings() {
  everyone_overlay_global_settings settings{};
  CopyText(settings.server_address, sizeof(settings.server_address),
           g_server_address);
  settings.server_port = g_server_port;
  settings.voice_enabled = g_voice_enabled ? 1 : 0;
  settings.mute_mic = g_mute_mic ? 1 : 0;
  settings.noise_suppression = g_noise_suppression ? 1 : 0;
  settings.mic_index = g_mic_index;
  settings.listener_source = g_listener_source;
  return settings;
}

std::string ShortcutLabel(ImGuiKey key) {
  if (key >= ImGuiKey_0 && key <= ImGuiKey_9)
    return std::string("[") + static_cast<char>('0' + (key - ImGuiKey_0)) + "]";
  if (key >= ImGuiKey_A && key <= ImGuiKey_Z)
    return std::string("[") + static_cast<char>('A' + (key - ImGuiKey_A)) + "]";
  return "[]";
}

void ShortcutPrompt(ImGuiKey key) {
  const std::string label = ShortcutLabel(key);
  ShortcutPromptText(label.c_str());
}

bool CheckboxShortcut(ImGuiKey key, const char *label, bool &value,
                      bool shortcut_enabled) {
  bool changed = false;
  if (shortcut_enabled && ImGui::IsKeyPressed(key, false)) {
    value = !value;
    changed = true;
  }
  ShortcutPrompt(key);
  if (ImGui::Checkbox(label, &value))
    changed = true;
  return changed;
}

// Caller must hold g_mutex. ImGui always sees input so we can watch for the
// configured toggle character; only the game is suppressed, and only while
// open.
void ApplyInputCaptureLocked() {
  if (g_renderer == nullptr)
    return;

  g_renderer->HideAppInputs(g_open);
  g_renderer->HideOverlayInputs(false);
}

// Caller must hold g_mutex.
void SetOpenLocked(bool open) {
  g_open = open;
  if (open) {
    g_focus = true;
    g_open_chat_tab = true;
  }
  ApplyInputCaptureLocked();
}

struct CommandSuggestion {
  const char *label;
  const char *insert;
  uint32_t feature_mask;
};

constexpr CommandSuggestion kCommandSuggestions[] = {
    {"/scene", "/scene ", 0},
    {"/collectiblecreate", "/collectiblecreate ", kFeatureCollectibleDropper},
    {"/twin", "/twin ", kFeatureTwin},
    {"/note <text>", "/note ", kFeatureNotes},
};

bool SuggestionAvailable(const CommandSuggestion &suggestion) {
  return (g_features & suggestion.feature_mask) == suggestion.feature_mask;
}

bool MatchesSuggestion(const char *typed, size_t typed_length,
                       const char *label) {
  const char *name = label + 1;
  const size_t name_length = std::strcspn(name, " ");
  if (typed_length > name_length)
    return false;

  for (size_t i = 0; i < typed_length; ++i) {
    const auto typed_char = static_cast<unsigned char>(typed[i]);
    const auto name_char = static_cast<unsigned char>(name[i]);
    if (std::tolower(typed_char) != std::tolower(name_char))
      return false;
  }
  return true;
}

// Caller must hold g_mutex.
void DrawCommandSuggestions() {
  if (g_input[0] != '/')
    return;

  const char *typed = g_input + 1;
  const size_t typed_length = std::strcspn(typed, " \t");
  if (typed[typed_length] != '\0')
    return;

  int matches = 0;
  for (const CommandSuggestion &suggestion : kCommandSuggestions) {
    if (SuggestionAvailable(suggestion) &&
        MatchesSuggestion(typed, typed_length, suggestion.label))
      ++matches;
  }
  if (matches == 0)
    return;

  const float width = 420.0f * kTextScale;
  const float height =
      ImGui::GetTextLineHeightWithSpacing() * static_cast<float>(matches) +
      ImGui::GetStyle().WindowPadding.y * 2.0f;
  if (ImGui::BeginChild("##command_suggestions", ImVec2(width, height),
                        ImGuiChildFlags_Borders)) {
    int id = 0;
    for (const CommandSuggestion &suggestion : kCommandSuggestions) {
      if (!SuggestionAvailable(suggestion) ||
          !MatchesSuggestion(typed, typed_length, suggestion.label))
        continue;

      ImGui::PushID(id++);
      if (ImGui::Selectable(suggestion.label)) {
        std::strncpy(g_input, suggestion.insert, sizeof(g_input) - 1);
        g_input[sizeof(g_input) - 1] = '\0';
        g_focus = true;
      }
      ImGui::PopID();
    }
  }
  ImGui::EndChild();
}

struct Projection {
  ImVec2 origin;
  ImVec2 size;
  bool use_scale;
  bool orthographic;
  float scale_x;
  float scale_y;
  float tan_half_x;
  float tan_half_y;
};

// Projects camera-space coordinates to screen pixels. Prefers the scale the
// engine reports (via world-to-screen sampling), falling back to FOV + aspect.
auto project_point(const Projection &projection, float cam_x, float cam_y,
                   float cam_z, float &out_x, float &out_y,
                   float &pixels_per_unit) -> bool {
  if (projection.use_scale && projection.orthographic) {
    out_x = projection.origin.x + projection.size.x * 0.5f +
            cam_x * projection.scale_x;
    out_y = projection.origin.y + projection.size.y * 0.5f -
            cam_y * projection.scale_y;
    pixels_per_unit = projection.scale_x;
    return true;
  }

  if (cam_z <= 0.01f)
    return false;

  if (projection.use_scale) {
    out_x = projection.origin.x + projection.size.x * 0.5f +
            (cam_x / cam_z) * projection.scale_x;
    out_y = projection.origin.y + projection.size.y * 0.5f -
            (cam_y / cam_z) * projection.scale_y;
    pixels_per_unit = projection.scale_x / cam_z;
  } else {
    const float ndc_x = cam_x / (cam_z * projection.tan_half_x);
    const float ndc_y = cam_y / (cam_z * projection.tan_half_y);
    out_x = projection.origin.x + (ndc_x * 0.5f + 0.5f) * projection.size.x;
    out_y = projection.origin.y + (0.5f - ndc_y * 0.5f) * projection.size.y;
    pixels_per_unit =
        0.5f * projection.size.x / (cam_z * projection.tan_half_x);
  }

  return true;
}

void AxisAngle(const float axis[3], float angle, float out[4]) {
  const float length =
      std::sqrt(axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]);
  if (length <= 0.0f) {
    out[0] = 0.0f;
    out[1] = 0.0f;
    out[2] = 0.0f;
    out[3] = 1.0f;
    return;
  }
  const float scale = std::sin(angle * 0.5f) / length;
  out[0] = axis[0] * scale;
  out[1] = axis[1] * scale;
  out[2] = axis[2] * scale;
  out[3] = std::cos(angle * 0.5f);
}

void MultiplyQuat(const float a[4], const float b[4], float out[4]) {
  out[0] = a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1];
  out[1] = a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0];
  out[2] = a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3];
  out[3] = a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2];
}

void RotateQuat(const float q[4], const float v[3], float out[3]) {
  const float x = q[0], y = q[1], z = q[2], w = q[3];
  const float uvx = y * v[2] - z * v[1];
  const float uvy = z * v[0] - x * v[2];
  const float uvz = x * v[1] - y * v[0];
  const float uuvx = y * uvz - z * uvy;
  const float uuvy = z * uvx - x * uvz;
  const float uuvz = x * uvy - y * uvx;
  out[0] = v[0] + 2.0f * (w * uvx + uuvx);
  out[1] = v[1] + 2.0f * (w * uvy + uuvy);
  out[2] = v[2] + 2.0f * (w * uvz + uuvz);
}

ImU32 Shade(ImU32 color, float factor) {
  const int r = static_cast<int>((color & 0xFF) * factor);
  const int g = static_cast<int>(((color >> 8) & 0xFF) * factor);
  const int b = static_cast<int>(((color >> 16) & 0xFF) * factor);
  return IM_COL32(r, g, b, (color >> 24) & 0xFF);
}

// Boxes are backface-culled, shaded by the camera-space normal, and drawn
// far-to-near.
void DrawShape(const Projection &projection, const float camera_position[3],
               const float camera_forward[3], const float camera_right[3],
               const float camera_up[3], const float engine_right[3],
               const float engine_up[3], const float engine_forward[3],
               const std::vector<ShapeBox> &shape, const float origin[3],
               const float rotation[4], const float signs[3], float alpha) {
  static const float kCorners[8][3] = {
      {-0.5f, -0.5f, -0.5f}, {0.5f, -0.5f, -0.5f}, {0.5f, 0.5f, -0.5f},
      {-0.5f, 0.5f, -0.5f},  {-0.5f, -0.5f, 0.5f}, {0.5f, -0.5f, 0.5f},
      {0.5f, 0.5f, 0.5f},    {-0.5f, 0.5f, 0.5f}};
  static const int kFaces[6][4] = {{1, 2, 6, 5}, {0, 4, 7, 3}, {3, 7, 6, 2},
                                   {0, 1, 5, 4}, {4, 5, 6, 7}, {0, 3, 2, 1}};
  static const float kLight[3] = {-0.4f, 0.6f, -0.7f};

  ImDrawList *draw = ImGui::GetBackgroundDrawList();

  std::vector<size_t> order(shape.size());
  for (size_t i = 0; i < shape.size(); ++i)
    order[i] = i;

  auto depth = [&](size_t index) {
    const ShapeBox &box = shape[index];
    const float shaped[3] = {box.position[0] * signs[0],
                             box.position[1] * signs[1],
                             box.position[2] * signs[2]};
    const float engine_local[3] = {
        shaped[0] * engine_right[0] + shaped[1] * engine_up[0] +
            shaped[2] * engine_forward[0],
        shaped[0] * engine_right[1] + shaped[1] * engine_up[1] +
            shaped[2] * engine_forward[1],
        shaped[0] * engine_right[2] + shaped[1] * engine_up[2] +
            shaped[2] * engine_forward[2]};
    float instance[3];
    RotateQuat(rotation, engine_local, instance);
    const float dx = instance[0] + origin[0] - camera_position[0];
    const float dy = instance[1] + origin[1] - camera_position[1];
    const float dz = instance[2] + origin[2] - camera_position[2];
    return dx * dx + dy * dy + dz * dz;
  };

  std::sort(order.begin(), order.end(),
            [&](size_t a, size_t b) { return depth(a) > depth(b); });

  for (size_t index : order) {
    const ShapeBox &box = shape[index];
    float world[8][3];
    ImVec2 screen[8];
    bool visible = true;

    for (int i = 0; i < 8; ++i) {
      const float local[3] = {kCorners[i][0] * box.scale[0],
                              kCorners[i][1] * box.scale[1],
                              kCorners[i][2] * box.scale[2]};
      float boxed[3];
      RotateQuat(box.rotation, local, boxed);
      const float shape_local[3] = {(boxed[0] + box.position[0]) * signs[0],
                                    (boxed[1] + box.position[1]) * signs[1],
                                    (boxed[2] + box.position[2]) * signs[2]};
      const float engine_local[3] = {
          shape_local[0] * engine_right[0] + shape_local[1] * engine_up[0] +
              shape_local[2] * engine_forward[0],
          shape_local[0] * engine_right[1] + shape_local[1] * engine_up[1] +
              shape_local[2] * engine_forward[1],
          shape_local[0] * engine_right[2] + shape_local[1] * engine_up[2] +
              shape_local[2] * engine_forward[2]};
      float instance[3];
      RotateQuat(rotation, engine_local, instance);
      world[i][0] = instance[0] + origin[0];
      world[i][1] = instance[1] + origin[1];
      world[i][2] = instance[2] + origin[2];

      const float dx = world[i][0] - camera_position[0];
      const float dy = world[i][1] - camera_position[1];
      const float dz = world[i][2] - camera_position[2];
      const float cam_x =
          dx * camera_right[0] + dy * camera_right[1] + dz * camera_right[2];
      const float cam_y =
          dx * camera_up[0] + dy * camera_up[1] + dz * camera_up[2];
      const float cam_z = dx * camera_forward[0] + dy * camera_forward[1] +
                          dz * camera_forward[2];

      float pixels_per_unit = 0.0f;
      if (!project_point(projection, cam_x, cam_y, cam_z, screen[i].x,
                         screen[i].y, pixels_per_unit)) {
        visible = false;
        break;
      }
    }

    if (!visible)
      continue;

    float center[3] = {0.0f, 0.0f, 0.0f};
    for (int i = 0; i < 8; ++i) {
      center[0] += world[i][0];
      center[1] += world[i][1];
      center[2] += world[i][2];
    }
    center[0] *= 0.125f;
    center[1] *= 0.125f;
    center[2] *= 0.125f;

    const ImU32 base =
        box.material == kMaterialPrimary
            ? IM_COL32(255, 255, 255, static_cast<int>(alpha * 255.0f + 0.5f))
            : IM_COL32(0, 0, 0, static_cast<int>(alpha * 255.0f + 0.5f));

    for (const auto &face : kFaces) {
      const float *a = world[face[0]];
      const float *b = world[face[1]];
      const float *c = world[face[2]];
      const float *d = world[face[3]];

      const float e1[3] = {b[0] - a[0], b[1] - a[1], b[2] - a[2]};
      const float e2[3] = {c[0] - a[0], c[1] - a[1], c[2] - a[2]};
      float n[3] = {e1[1] * e2[2] - e1[2] * e2[1],
                    e1[2] * e2[0] - e1[0] * e2[2],
                    e1[0] * e2[1] - e1[1] * e2[0]};
      const float centroid[3] = {(a[0] + b[0] + c[0] + d[0]) * 0.25f,
                                 (a[1] + b[1] + c[1] + d[1]) * 0.25f,
                                 (a[2] + b[2] + c[2] + d[2]) * 0.25f};
      const float outward[3] = {centroid[0] - center[0],
                                centroid[1] - center[1],
                                centroid[2] - center[2]};
      if (n[0] * outward[0] + n[1] * outward[1] + n[2] * outward[2] < 0.0f) {
        n[0] = -n[0];
        n[1] = -n[1];
        n[2] = -n[2];
      }
      const float to_camera[3] = {camera_position[0] - centroid[0],
                                  camera_position[1] - centroid[1],
                                  camera_position[2] - centroid[2]};
      if (n[0] * to_camera[0] + n[1] * to_camera[1] + n[2] * to_camera[2] <=
          0.0f)
        continue;

      const float nx = n[0] * camera_right[0] + n[1] * camera_right[1] +
                       n[2] * camera_right[2];
      const float ny =
          n[0] * camera_up[0] + n[1] * camera_up[1] + n[2] * camera_up[2];
      const float nz = n[0] * camera_forward[0] + n[1] * camera_forward[1] +
                       n[2] * camera_forward[2];
      const float length = std::sqrt(nx * nx + ny * ny + nz * nz);
      float diffuse = 0.0f;
      if (length > 0.0f) {
        diffuse = (nx * kLight[0] + ny * kLight[1] + nz * kLight[2]) / length;
        if (diffuse < 0.0f)
          diffuse = 0.0f;
      }

      const ImVec2 quad[4] = {screen[face[0]], screen[face[1]], screen[face[2]],
                              screen[face[3]]};
      draw->AddConvexPolyFilled(
          quad, 4, Shade(base, kShadeAmbient + kShadeDiffuse * diffuse));
    }
  }
}

struct ShapeInstance {
  const std::vector<ShapeBox> *shape;
  float position[3];
  float rotation[4];
  float signs[3];
  float distance;
};

void DrawScreenTexts(const char *texts, const int *revealed, int count,
                     const char *own_chat_texts, int own_chat_count,
                     const char *startup_message) {
  if (count <= 0 && own_chat_count <= 0 && startup_message == nullptr)
    return;

  ImDrawList *draw = ImGui::GetBackgroundDrawList();
  ImFont *font = ImGui::GetFont();
  const float font_size = ImGui::GetFontSize();

  std::vector<const char *> nearby;
  for (int i = 0; i < count; ++i) {
    if (revealed[i] != 0)
      nearby.push_back(texts + i * kNoteTextCapacity);
  }
  for (int i = 0; i < own_chat_count; ++i)
    nearby.push_back(own_chat_texts + i * kChatTextCapacity);
  if (startup_message != nullptr)
    nearby.push_back(startup_message);

  if (nearby.empty())
    return;

  const float note_font_size = font_size * kWorldTextScale;
  const float line_height = note_font_size * 1.2f;
  const ImVec2 size = ImGui::GetIO().DisplaySize;
  float y =
      size.y * 0.75f - line_height * static_cast<float>(nearby.size()) * 0.5f;
  for (const char *text : nearby) {
    const ImVec2 text_size =
        font->CalcTextSizeA(note_font_size, FLT_MAX, 0.0f, text);
    DrawBackdropText(draw, font, note_font_size,
                     ImVec2((size.x - text_size.x) * 0.5f, y),
                     IM_COL32(255, 255, 255, 255), text);
    y += line_height;
  }
}

// Projects every shape (players, pets, note dots) and draws it as its boxes.
// The camera basis and FOV come from the client; the caller owns the units.
void DrawWorldMarkers() {
  everyone_overlay_frame_fn get_frame = nullptr;
  void *user = nullptr;
  bool show_startup_message = false;
  {
    std::lock_guard<std::mutex> lock(g_mutex);
    get_frame = g_get_frame;
    user = g_submit_user;
    show_startup_message = g_startup_message_deadline > 0.0f &&
                           ImGui::GetTime() < g_startup_message_deadline;
  }
  if (get_frame == nullptr)
    return;

  const std::string startup_message =
      show_startup_message ? StartupMessage() : std::string();

  float camera_position[3] = {0.0f, 0.0f, 0.0f};
  float camera_forward[3] = {0.0f, 0.0f, 1.0f};
  float camera_right[3] = {1.0f, 0.0f, 0.0f};
  float camera_up[3] = {0.0f, 1.0f, 0.0f};
  float camera_scale_x = 0.0f;
  float camera_scale_y = 0.0f;
  float camera_fov = 1.5707963f;
  float camera_viewport[6] = {0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f};
  float engine_right[3] = {1.0f, 0.0f, 0.0f};
  float engine_up[3] = {0.0f, 1.0f, 0.0f};
  float engine_forward[3] = {0.0f, 0.0f, 1.0f};
  float players[3 * kMaxPlayers] = {0};
  float player_rotations[4 * kMaxPlayers] = {0};
  int player_scale_signs[3 * kMaxPlayers] = {0};
  char names[kNameCapacity * kMaxPlayers] = {0};
  float pet_positions[3 * kMaxPlayers * kMaxPets] = {0};
  float pet_rotations[4 * kMaxPlayers * kMaxPets] = {0};
  int pet_counts[kMaxPlayers] = {0};
  float local_pet_positions[3 * kMaxPets] = {0};
  float local_pet_rotations[4 * kMaxPets] = {0};
  int local_pet_count = 0;
  float note_positions[3 * kMaxNotes] = {0};
  float note_rotations[4 * kMaxNotes] = {0};
  char note_texts[kNoteTextCapacity * kMaxNotes] = {0};
  int note_revealed[kMaxNotes] = {0};
  int note_count = 0;
  float collectible_positions[3 * kMaxCollectibles] = {0};
  int collectible_count = 0;
  char chat_texts[kChatTextCapacity * kMaxChatLines] = {0};
  int chat_count = 0;
  int chat_kinds[kMaxChatLines] = {0};
  char own_chat_texts[kChatTextCapacity * kMaxOwnChatLines] = {0};
  int own_chat_count = 0;
  int draw_shapes = 0;

  const int count = get_frame(
      ImGui::GetIO().DeltaTime, camera_position, camera_forward, camera_right,
      camera_up, &camera_scale_x, &camera_scale_y, &camera_fov, camera_viewport,
      engine_right, engine_up, engine_forward, players, player_rotations,
      player_scale_signs, names, pet_positions, pet_rotations, pet_counts,
      local_pet_positions, local_pet_rotations, &local_pet_count, kMaxPlayers,
      note_positions, note_rotations, note_texts, note_revealed, kMaxNotes,
      &note_count, collectible_positions, kMaxCollectibles, &collectible_count,
      chat_texts, kMaxChatLines, &chat_count, chat_kinds, own_chat_texts,
      kMaxOwnChatLines, &own_chat_count, &draw_shapes, user);

  {
    std::lock_guard<std::mutex> lock(g_mutex);
    g_chat_lines.clear();
    for (int i = 0; i < chat_count; ++i)
      g_chat_lines.push_back(
          {chat_texts + i * kChatTextCapacity, chat_kinds[i]});
  }

  const ImVec2 display_size = ImGui::GetIO().DisplaySize;
  if (display_size.x <= 0.0f || display_size.y <= 0.0f)
    return;

  ImVec2 viewport_origin(0.0f, 0.0f);
  ImVec2 viewport_size = display_size;
  if (camera_viewport[2] > 0.0f && camera_viewport[3] > 0.0f) {
    viewport_origin = ImVec2(camera_viewport[0], camera_viewport[1]);
    viewport_size = ImVec2(camera_viewport[2], camera_viewport[3]);

    const float screen_width = camera_viewport[4];
    const float screen_height = camera_viewport[5];
    if (screen_width > 0.0f && screen_height > 0.0f &&
        (screen_width != display_size.x || screen_height != display_size.y)) {
      const float scale = std::min(display_size.x / screen_width,
                                   display_size.y / screen_height);
      const float offset_x = (display_size.x - screen_width * scale) * 0.5f;
      const float offset_y = (display_size.y - screen_height * scale) * 0.5f;
      viewport_origin = ImVec2(offset_x + viewport_origin.x * scale,
                               offset_y + viewport_origin.y * scale);
      viewport_size = ImVec2(viewport_size.x * scale, viewport_size.y * scale);
    }
  }

  static ImVec2 logged_display(-1.0f, -1.0f);
  static ImVec2 logged_viewport(-1.0f, -1.0f);
  static ImVec2 logged_viewport_size(-1.0f, -1.0f);
  if (display_size.x != logged_display.x ||
      display_size.y != logged_display.y ||
      viewport_origin.x != logged_viewport.x ||
      viewport_origin.y != logged_viewport.y ||
      viewport_size.x != logged_viewport_size.x ||
      viewport_size.y != logged_viewport_size.y) {
    DebugLog("[everyone-overlay] display %.0fx%.0f screen %.0fx%.0f viewport "
             "%.0f,%.0f %.0fx%.0f",
             display_size.x, display_size.y, camera_viewport[4],
             camera_viewport[5], viewport_origin.x, viewport_origin.y,
             viewport_size.x, viewport_size.y);
    logged_display = display_size;
    logged_viewport = viewport_origin;
    logged_viewport_size = viewport_size;
  }

  const float tan_half_x = std::tan(camera_fov * 0.5f);
  const float tan_half_y = tan_half_x / (viewport_size.x / viewport_size.y);
  const bool use_scale = camera_scale_x > 0.0f && camera_scale_y > 0.0f;
  // A non-positive FOV marks an orthographic camera: scale is then pixels per
  // world unit rather than pixels per unit of depth.
  const bool orthographic = use_scale && camera_fov <= 0.0f;
  const Projection projection{viewport_origin, viewport_size,  use_scale,
                              orthographic,    camera_scale_x, camera_scale_y,
                              tan_half_x,      tan_half_y};

  ImDrawList *draw = ImGui::GetBackgroundDrawList();
  ImFont *font = ImGui::GetFont();
  const float font_size = ImGui::GetFontSize();
  const bool world_text_static = everyone_library_world_text_scale() != 0;

  const float no_signs[3] = {1.0f, 1.0f, 1.0f};
  std::vector<ShapeInstance> instances;
  if (draw_shapes != 0) {
    for (int i = 0; i < count; ++i) {
      const float dx = players[i * 3 + 0] - camera_position[0];
      const float dy = players[i * 3 + 1] - camera_position[1];
      const float dz = players[i * 3 + 2] - camera_position[2];
      const float distance = std::sqrt(dx * dx + dy * dy + dz * dz);
      if (ShapeVisible(distance)) {
        instances.push_back(ShapeInstance{
            &g_player_shape,
            {players[i * 3 + 0], players[i * 3 + 1], players[i * 3 + 2]},
            {player_rotations[i * 4 + 0], player_rotations[i * 4 + 1],
             player_rotations[i * 4 + 2], player_rotations[i * 4 + 3]},
            {static_cast<float>(player_scale_signs[i * 3 + 0]),
             static_cast<float>(player_scale_signs[i * 3 + 1]),
             static_cast<float>(player_scale_signs[i * 3 + 2])},
            distance});
      }

      for (int pet = 0; pet < pet_counts[i] && pet < kMaxPets; ++pet) {
        const int pet_index = i * kMaxPets + pet;
        const float pet_dx =
            pet_positions[pet_index * 3 + 0] - camera_position[0];
        const float pet_dy =
            pet_positions[pet_index * 3 + 1] - camera_position[1];
        const float pet_dz =
            pet_positions[pet_index * 3 + 2] - camera_position[2];
        const float pet_distance =
            std::sqrt(pet_dx * pet_dx + pet_dy * pet_dy + pet_dz * pet_dz);
        if (!ShapeVisible(pet_distance))
          continue;

        instances.push_back(ShapeInstance{
            &g_pet_shape,
            {pet_positions[pet_index * 3 + 0], pet_positions[pet_index * 3 + 1],
             pet_positions[pet_index * 3 + 2]},
            {pet_rotations[pet_index * 4 + 0], pet_rotations[pet_index * 4 + 1],
             pet_rotations[pet_index * 4 + 2],
             pet_rotations[pet_index * 4 + 3]},
            {no_signs[0], no_signs[1], no_signs[2]},
            pet_distance});
      }
    }

    for (int i = 0; i < note_count; ++i) {
      if (note_revealed[i] != 0)
        continue;

      const float dx = note_positions[i * 3 + 0] - camera_position[0];
      const float dy = note_positions[i * 3 + 1] - camera_position[1];
      const float dz = note_positions[i * 3 + 2] - camera_position[2];
      const float distance = std::sqrt(dx * dx + dy * dy + dz * dz);
      if (!ShapeVisible(distance))
        continue;

      instances.push_back(
          ShapeInstance{&g_note_shape,
                        {note_positions[i * 3 + 0], note_positions[i * 3 + 1],
                         note_positions[i * 3 + 2]},
                        {note_rotations[i * 4 + 0], note_rotations[i * 4 + 1],
                         note_rotations[i * 4 + 2], note_rotations[i * 4 + 3]},
                        {no_signs[0], no_signs[1], no_signs[2]},
                        distance});
    }

    if (collectible_count > 0) {
      const float spin = static_cast<float>(ImGui::GetTime());
      float spin_right[4];
      float spin_up[4];
      float rotation[4];
      AxisAngle(engine_right, spin * 30.0f * kDegToRad, spin_right);
      AxisAngle(engine_up, spin * 50.0f * kDegToRad, spin_up);
      MultiplyQuat(spin_right, spin_up, rotation);

      for (int i = 0; i < collectible_count; ++i) {
        const float dx = collectible_positions[i * 3 + 0] - camera_position[0];
        const float dy = collectible_positions[i * 3 + 1] - camera_position[1];
        const float dz = collectible_positions[i * 3 + 2] - camera_position[2];
        const float distance = std::sqrt(dx * dx + dy * dy + dz * dz);
        if (!ShapeVisible(distance))
          continue;

        instances.push_back(ShapeInstance{
            &g_collectible_shape,
            {collectible_positions[i * 3 + 0], collectible_positions[i * 3 + 1],
             collectible_positions[i * 3 + 2]},
            {rotation[0], rotation[1], rotation[2], rotation[3]},
            {no_signs[0], no_signs[1], no_signs[2]},
            distance});
      }
    }

    for (int pet = 0; pet < local_pet_count && pet < kMaxPets; ++pet) {
      const float dx = local_pet_positions[pet * 3 + 0] - camera_position[0];
      const float dy = local_pet_positions[pet * 3 + 1] - camera_position[1];
      const float dz = local_pet_positions[pet * 3 + 2] - camera_position[2];
      const float distance = std::sqrt(dx * dx + dy * dy + dz * dz);
      if (ShapeVisible(distance)) {
        instances.push_back(ShapeInstance{
            &g_pet_shape,
            {local_pet_positions[pet * 3 + 0], local_pet_positions[pet * 3 + 1],
             local_pet_positions[pet * 3 + 2]},
            {local_pet_rotations[pet * 4 + 0], local_pet_rotations[pet * 4 + 1],
             local_pet_rotations[pet * 4 + 2],
             local_pet_rotations[pet * 4 + 3]},
            {no_signs[0], no_signs[1], no_signs[2]},
            distance});
      }
    }
  }

  std::sort(instances.begin(), instances.end(),
            [](const ShapeInstance &a, const ShapeInstance &b) {
              return a.distance > b.distance;
            });

  for (const ShapeInstance &instance : instances) {
    DrawShape(projection, camera_position, camera_forward, camera_right,
              camera_up, engine_right, engine_up, engine_forward,
              *instance.shape, instance.position, instance.rotation,
              instance.signs, ShapeAlpha(instance.distance));
  }

  for (int i = 0; i < count; ++i) {
    const char *name = names + i * kNameCapacity;
    if (name[0] == '\0')
      continue;

    const float dx = players[i * 3 + 0] - camera_position[0];
    const float dy = players[i * 3 + 1] - camera_position[1];
    const float dz = players[i * 3 + 2] - camera_position[2];
    const float distance = std::sqrt(dx * dx + dy * dy + dz * dz);
    if (distance < kShapeMinDistance)
      continue;
    if (!orthographic && distance > kShapeMaxDistance)
      continue;

    const float cam_x =
        dx * camera_right[0] + dy * camera_right[1] + dz * camera_right[2];
    const float cam_y =
        dx * camera_up[0] + dy * camera_up[1] + dz * camera_up[2];
    const float cam_z = dx * camera_forward[0] + dy * camera_forward[1] +
                        dz * camera_forward[2];

    float screen_x = 0.0f, screen_y = 0.0f, pixels_per_unit = 0.0f;
    if (!project_point(projection, cam_x, cam_y, cam_z, screen_x, screen_y,
                       pixels_per_unit))
      continue;

    const bool full_size = world_text_static || orthographic ||
                           distance <= kPlayerNameFullSizeDistance;
    const float name_scale =
        full_size ? 1.0f : kPlayerNameFullSizeDistance / distance;
    const float name_font_size = font_size * kPlayerNameTextScale * name_scale;
    const ImVec2 text_size =
        font->CalcTextSizeA(name_font_size, FLT_MAX, 0.0f, name);
    DrawBackdropText(
        draw, font, name_font_size,
        ImVec2(screen_x - text_size.x * 0.5f,
               screen_y - kPlayerLabelOffset * pixels_per_unit - text_size.y),
        IM_COL32(255, 255, 255, 255), name);
  }

  DrawScreenTexts(note_texts, note_revealed, note_count, own_chat_texts,
                  own_chat_count,
                  startup_message.empty() ? nullptr : startup_message.c_str());
}

ImU32 ChatLineColor(int kind) {
  switch (kind) {
  case kChatKindInfo:
    return ImGui::GetColorU32(ImGuiCol_TextDisabled);
  case kChatKindError:
    return kChatErrorColor;
  case kChatKindSuccess:
    return kChatSuccessColor;
  case kChatKindPlayer:
  default:
    return IM_COL32(255, 255, 255, 255);
  }
}

void DrawChatMessages() {
  if (g_chat_lines.empty())
    return;

  ImDrawList *draw = ImGui::GetBackgroundDrawList();
  ImFont *font = ImGui::GetFont();
  const float font_size = ImGui::GetFontSize() * kTextScale;
  const float line_height = font_size * 1.2f;
  const float margin = 16.0f * kTextScale;
  const ImVec2 size = ImGui::GetIO().DisplaySize;
  float y =
      size.y - margin - line_height * static_cast<float>(g_chat_lines.size());

  for (const ChatLine &line : g_chat_lines) {
    const ImU32 color = ChatLineColor(line.kind);
    DrawBackdropText(draw, font, font_size, ImVec2(margin, y), color,
                     line.text.c_str());
    y += line_height;
  }
}

bool EditConfigValue(const char *label, float &value, float step_small,
                     float step_large, float minimum, float maximum,
                     const char *format) {
  bool changed = false;
  ImGui::PushID(label);
  ImGui::TextUnformatted(label);
  ImGui::SameLine();
  if (ImGui::Button("--")) {
    value -= step_large;
    changed = true;
  }
  ImGui::SameLine();
  if (ImGui::Button("-")) {
    value -= step_small;
    changed = true;
  }
  ImGui::SameLine();
  ImGui::SetNextItemWidth(140.0f * kTextScale);
  if (ImGui::InputFloat("##value", &value, 0.0f, 0.0f, format))
    changed = true;
  ImGui::SameLine();
  if (ImGui::Button("+")) {
    value += step_small;
    changed = true;
  }
  ImGui::SameLine();
  if (ImGui::Button("++")) {
    value += step_large;
    changed = true;
  }
  ImGui::PopID();
  if (changed)
    value = std::clamp(value, minimum, maximum);
  return changed;
}

void OverlayDraw() {
  {
    std::lock_guard<std::mutex> lock(g_mutex);
    // A renderer reset (e.g. window resize) can re-hide overlay inputs, which
    // stops the win32 backend from refreshing io.DisplaySize. Keep it visible.
    if (g_renderer != nullptr)
      g_renderer->HideOverlayInputs(false);
    if (g_startup_message_deadline == 0.0f)
      g_startup_message_deadline = ImGui::GetTime() + kStartupMessageSeconds;
  }

  DrawWorldMarkers();

  everyone_overlay_submit_fn submit = nullptr;
  void *submit_user = nullptr;
  everyone_overlay_use_config_fn use_config = nullptr;
  everyone_overlay_copy_config_fn copy_config = nullptr;
  everyone_overlay_delete_config_fn delete_config = nullptr;
  everyone_overlay_copy_config_fn upload_config = nullptr;
  everyone_overlay_simple_config_fn refresh_configs = nullptr;
  void *config_user = nullptr;
  std::string use_config_id;
  std::string copy_config_id;
  std::string upload_config_id;
  std::string delete_config_id;
  everyone_overlay_global_settings_fn global_fn = nullptr;
  everyone_overlay_global_settings global_value{};
  bool mcp_changed = false;
  bool mcp_enabled = false;
  bool config_edited = false;
  everyone_overlay_config_values edited_config{};
  bool spawn_requested = false;
  bool start_recording_requested = false;
  bool stop_recording_requested = false;
  bool render_local_changed = false;
  char submitted[sizeof(g_input)] = {0};

  {
    std::lock_guard<std::mutex> lock(g_mutex);

    // The toggle character is watched instead of using InGameOverlay's
    // toggle-key API because it is a character, not a key. This is
    // layout/device agnostic, which is what lets it work from the Steam Deck
    // virtual keyboard. The toggle key is handled by StartHook.
    ImGuiIO &io = ImGui::GetIO();
    for (int i = 0; i < io.InputQueueCharacters.Size; ++i) {
      if (io.InputQueueCharacters[i] == g_toggle_keys.character) {
        io.InputQueueCharacters.resize(0);
        SetOpenLocked(!g_open);
        break;
      }
    }

    // Games in relative-mouse mode hide the OS cursor, so draw ImGui's own
    // cursor whenever the overlay is open. Cleared when closed so the game's
    // cursor handling resumes.
    io.MouseDrawCursor = g_open;

    if (!g_open)
      return;

    const float margin = 16.0f * kTextScale;
    const ImVec2 display_size = ImGui::GetIO().DisplaySize;
    ImGui::SetNextWindowPos(ImVec2{margin, margin});
    ImGui::SetNextWindowSize(
        ImVec2{std::max(1.0f, display_size.x - margin * 2.0f), 0.0f},
        ImGuiCond_Always);
    ImGui::SetNextWindowBgAlpha(0.8f);
    ImGui::Begin("Everyone", nullptr,
                 ImGuiWindowFlags_NoTitleBar | ImGuiWindowFlags_NoResize |
                     ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoCollapse |
                     ImGuiWindowFlags_NoBringToFrontOnFocus);

    ImGui::PushFont(nullptr, ImGui::GetStyle().FontSizeBase * kTextScale);

    int requested_tab = -1;
    if (ImGui::IsKeyPressed(ImGuiKey_Tab, false))
      requested_tab = (g_active_tab + 1) % kTabCount;
    if (g_open_chat_tab) {
      requested_tab = kTabChat;
      g_open_chat_tab = false;
    }

    auto notify_global_changed = [&]() {
      global_fn = g_global_settings_callback;
      global_value = CurrentGlobalSettings();
    };

    const bool voice_available = (g_features & kFeatureVoice) != 0;
    const bool chat_available = (g_features & kFeatureChat) != 0;
    const bool escape_pressed = ImGui::IsKeyPressed(ImGuiKey_Escape, false);

    ShortcutPromptText("[Tab]");

    const ImVec2 tab_bar_pos = ImGui::GetCursorScreenPos();
    if (ImGui::BeginTabBar("##tabs")) {
      for (int i = 0; i < kTabCount; ++i) {
        const ImGuiTabItemFlags flags =
            i == requested_tab ? ImGuiTabItemFlags_SetSelected : 0;
        if (!ImGui::BeginTabItem(kTabs[i], nullptr, flags))
          continue;

        const int previous_tab = g_active_tab;
        g_active_tab = i;

        if (i == kTabChat) {
          if (previous_tab != kTabChat)
            g_focus = true;

          if (g_connected) {
            // Escape and Enter are handled here rather than left to InputText:
            // the draft persists across opens, and ImGui's EscapeClearsAll
            // decides from the activation-time buffer, not the current one.
            if (g_focus) {
              ImGui::SetKeyboardFocusHere();
              g_focus = false;
            }

            ImGui::SetNextItemWidth(420.0f * kTextScale);
            const bool submitted_enter = ImGui::InputTextWithHint(
                "##message",
                chat_available ? "Start typing..."
                               : "Chat unavailable. Commands still work.",
                g_input, sizeof(g_input), ImGuiInputTextFlags_EnterReturnsTrue);
            const bool input_active = ImGui::IsItemActive();

            ImGui::TextDisabled("%s", chat_available ? "[Enter] to send"
                                                     : "Chat is unavailable");
            ImGui::TextDisabled("[/] to see available commands");

            if (submitted_enter) {
              if (g_input[0] != '\0') {
                std::strncpy(submitted, g_input, sizeof(submitted) - 1);
                g_input[0] = '\0';

                submit = g_submit;
                submit_user = g_submit_user;
              }

              SetOpenLocked(false);
            } else {
              DrawCommandSuggestions();

              if (!escape_pressed && !input_active &&
                  !ImGui::IsMouseDown(ImGuiMouseButton_Left)) {
                g_focus = true;
              }
            }
          } else {
            // Not connected yet: no note can be sent, so the field is disabled.
            ImGui::BeginDisabled();
            ImGui::SetNextItemWidth(420.0f * kTextScale);
            ImGui::InputTextWithHint("##message", "Start typing...", g_input,
                                     sizeof(g_input));
            ImGui::EndDisabled();

            ImGui::TextDisabled("%s", chat_available ? "[Enter] to send"
                                                     : "Chat is unavailable");
            ImGui::TextDisabled("[/] to see available commands");
          }
        } else if (i == kTabVoiceChat) {
          ImGui::Spacing();

          if (!voice_available) {
            ImGui::TextUnformatted("You don't have access to this feature");
          } else {
            if (CheckboxShortcut(kShortcuts.voice_enabled, "Enable voice chat",
                                 g_voice_enabled, true))
              notify_global_changed();

            if (g_voice_enabled) {
              if (CheckboxShortcut(kShortcuts.mute_mic, "Mute mic", g_mute_mic,
                                   true))
                notify_global_changed();

              if (CheckboxShortcut(kShortcuts.noise_suppression,
                                   "Noise suppression", g_noise_suppression,
                                   true))
                notify_global_changed();

              ShortcutPrompt(kShortcuts.mic_device);
              ImGui::TextUnformatted("Mic device");
              ImGui::SameLine();

              if (!g_mic_devices.empty()) {
                if (ImGui::IsKeyPressed(kShortcuts.mic_device, false)) {
                  g_mic_index = (g_mic_index + 1) %
                                static_cast<int>(g_mic_devices.size());
                  notify_global_changed();
                }

                ImGui::SetNextItemWidth(340.0f * kTextScale);
                if (ImGui::BeginCombo("##Mic",
                                      g_mic_devices[g_mic_index].c_str())) {
                  for (int device = 0;
                       device < static_cast<int>(g_mic_devices.size());
                       ++device) {
                    ImGui::PushID(device);
                    const bool selected = (device == g_mic_index);
                    if (ImGui::Selectable(g_mic_devices[device].c_str(),
                                          selected) &&
                        device != g_mic_index) {
                      g_mic_index = device;
                      notify_global_changed();
                    }
                    if (selected)
                      ImGui::SetItemDefaultFocus();
                    ImGui::PopID();
                  }
                  ImGui::EndCombo();
                }
              } else {
                ImGui::TextUnformatted("No microphones found");
              }

              ShortcutPrompt(kShortcuts.listener);
              ImGui::TextUnformatted("Chat listener");
              ImGui::SameLine();

              if (ImGui::IsKeyPressed(kShortcuts.listener, false)) {
                g_listener_source = (g_listener_source + 1) % 2;
                notify_global_changed();
              }

              ImGui::SetNextItemWidth(150.0f * kTextScale);
              if (ImGui::BeginCombo("##Listener", g_listener_source == 0
                                                      ? "Player"
                                                      : "Camera")) {
                if (ImGui::Selectable("Player", g_listener_source == 0) &&
                    g_listener_source != 0) {
                  g_listener_source = 0;
                  notify_global_changed();
                }
                if (ImGui::Selectable("Camera", g_listener_source == 1) &&
                    g_listener_source != 1) {
                  g_listener_source = 1;
                  notify_global_changed();
                }
                ImGui::EndCombo();
              }

              ImGui::Spacing();
              const bool reset_shortcut =
                  ImGui::IsKeyPressed(kShortcuts.reset_settings, false);
              ShortcutPrompt(kShortcuts.reset_settings);
              if (ImGui::Button("Reset settings") || reset_shortcut) {
                g_voice_enabled = false;
                g_mute_mic = false;
                g_noise_suppression = true;
                g_mic_index = 0;
                g_listener_source = 0;
                notify_global_changed();
              }
            }
          }
        } else if (i == kTabConfigs) {
          ImGui::Spacing();
          ImGui::PushStyleColor(
              ImGuiCol_Text, ImGui::GetStyle().Colors[ImGuiCol_TextDisabled]);
          ImGui::TextWrapped(
              "Configs help Everyone detect details about the game. If you "
              "find a config or preset that works, click \"Share\" so other "
              "users can also use it.");
          ImGui::PopStyleColor();
          ImGui::Spacing();
          ImGui::Separator();
          const bool refresh_shortcut =
              ImGui::IsKeyPressed(kShortcuts.refresh_configs, false);
          ShortcutPrompt(kShortcuts.refresh_configs);
          if (ImGui::SmallButton("Refresh") || refresh_shortcut) {
            refresh_configs = g_refresh_configs;
            config_user = g_config_user;
          }
          ImGui::SameLine();
          ShortcutPrompt(kShortcuts.next_config);
          ImGui::TextDisabled("Next config");

          const OverlayConfigEntry *selected_config = nullptr;
          int selected_index = -1;
          for (int index = 0; index < static_cast<int>(g_configs.size());
               ++index) {
            if (g_configs[index].selected) {
              selected_config = &g_configs[index];
              selected_index = index;
              break;
            }
          }

          const std::string selected_id =
              selected_config != nullptr ? selected_config->id : std::string();
          if (selected_id != g_last_selected_config_id) {
            if (selected_id != kMyConfigId)
              g_edit_config_open = false;
            g_last_selected_config_id = selected_id;
          }

          if (ImGui::IsKeyPressed(kShortcuts.next_config, false) &&
              !g_configs.empty()) {
            const int next_index =
                selected_index < 0
                    ? 0
                    : (selected_index + 1) % static_cast<int>(g_configs.size());
            use_config_id = g_configs[next_index].id;
            use_config = g_use_config;
            config_user = g_config_user;
            if (g_configs[next_index].id != kMyConfigId)
              g_edit_config_open = false;
          }

          if (selected_config != nullptr) {
            if (selected_config->id == kMyConfigId &&
                ImGui::IsKeyPressed(kShortcuts.edit_config, false))
              g_edit_config_open = !g_edit_config_open;
            if (selected_config->can_upload && !g_upload_pending &&
                ImGui::IsKeyPressed(kShortcuts.upload_config, false)) {
              upload_config_id = selected_config->id;
              upload_config = g_upload_config;
              g_upload_pending = true;
              config_user = g_config_user;
            }
            if (selected_config->can_copy &&
                ImGui::IsKeyPressed(kShortcuts.copy_config, false)) {
              copy_config_id = selected_config->id;
              copy_config = g_copy_config;
              config_user = g_config_user;
            }
            if (selected_config->can_edit &&
                ImGui::IsKeyPressed(kShortcuts.delete_config, false)) {
              RequestDeleteConfig(*selected_config);
            }
          }

          const bool edit_visible = g_edit_config_open &&
                                    selected_config != nullptr &&
                                    selected_config->id == kMyConfigId;

          ImGui::Separator();

          const float shortcut_width =
              ImGui::CalcTextSize("[C]").x + ImGui::GetStyle().ItemSpacing.x;
          const float upload_width = ImGui::CalcTextSize("Share").x +
                                     ImGui::GetStyle().FramePadding.x * 2.0f;
          const float copy_width = ImGui::CalcTextSize("Copy").x +
                                   ImGui::GetStyle().FramePadding.x * 2.0f;
          const float delete_width = ImGui::CalcTextSize("Delete").x +
                                     ImGui::GetStyle().FramePadding.x * 2.0f;
          const float edit_width = ImGui::CalcTextSize("Edit").x +
                                   ImGui::GetStyle().FramePadding.x * 2.0f;
          const float delete_copy_width = shortcut_width + delete_width +
                                          ImGui::GetStyle().ItemSpacing.x +
                                          shortcut_width + copy_width;
          const float upload_prompt_width = shortcut_width + upload_width;
          const float copy_prompt_width = shortcut_width + copy_width;
          const float share_copy_width = upload_prompt_width +
                                         ImGui::GetStyle().ItemSpacing.x +
                                         copy_prompt_width;
          const float upload_edit_width = upload_prompt_width +
                                          ImGui::GetStyle().ItemSpacing.x +
                                          shortcut_width + edit_width;
          const float action_width =
              std::max({upload_prompt_width, delete_copy_width,
                        copy_prompt_width, share_copy_width,
                        upload_edit_width}) +
              ImGui::GetStyle().CellPadding.x * 2.0f;

          auto draw_config_table =
              [&](const char *table_id,
                  const std::vector<const OverlayConfigEntry *> &rows) {
                if (!ImGui::BeginTable(table_id, 3,
                                       ImGuiTableFlags_NoSavedSettings))
                  return;
                ImGui::TableSetupColumn("##selected",
                                        ImGuiTableColumnFlags_WidthFixed,
                                        ImGui::GetFrameHeight());
                ImGui::TableSetupColumn("##name",
                                        ImGuiTableColumnFlags_WidthStretch);
                ImGui::TableSetupColumn("##actions",
                                        ImGuiTableColumnFlags_WidthFixed,
                                        action_width);

                for (const OverlayConfigEntry *entry : rows) {
                  const OverlayConfigEntry &config = *entry;
                  const bool is_my = config.id == kMyConfigId;
                  ImGui::PushID(config.id.c_str());
                  ImGui::TableNextRow();

                  ImGui::TableSetColumnIndex(0);
                  const bool radio_clicked =
                      ImGui::RadioButton("##select", config.selected);

                  ImGui::TableSetColumnIndex(1);
                  const bool name_clicked = ImGui::Selectable(
                      config.label.c_str(), config.selected, 0,
                      ImVec2(ImGui::GetContentRegionAvail().x, 0));
                  if (!is_my && !config.tooltip.empty())
                    ImGui::SetItemTooltip("%s", config.tooltip.c_str());

                  if (!config.selected && (radio_clicked || name_clicked)) {
                    use_config_id = config.id;
                    use_config = g_use_config;
                    config_user = g_config_user;
                    if (config.id != kMyConfigId)
                      g_edit_config_open = false;
                  }

                  ImGui::TableSetColumnIndex(2);
                  float buttons_width = 0.0f;
                  if (config.can_upload) {
                    buttons_width = (config.selected ? shortcut_width : 0.0f) +
                                    upload_width;
                  }
                  if (config.can_edit) {
                    if (buttons_width > 0.0f)
                      buttons_width += ImGui::GetStyle().ItemSpacing.x;
                    buttons_width += (config.selected ? shortcut_width : 0.0f) +
                                     delete_width;
                  }
                  if (config.can_copy) {
                    if (buttons_width > 0.0f)
                      buttons_width += ImGui::GetStyle().ItemSpacing.x;
                    buttons_width +=
                        (config.selected ? shortcut_width : 0.0f) + copy_width;
                  }
                  if (is_my) {
                    if (buttons_width > 0.0f)
                      buttons_width += ImGui::GetStyle().ItemSpacing.x;
                    buttons_width +=
                        (config.selected ? shortcut_width : 0.0f) + edit_width;
                  }

                  ImGui::SetCursorPosX(ImGui::GetCursorPosX() +
                                       ImGui::GetContentRegionAvail().x -
                                       buttons_width);

                  if (config.can_upload) {
                    if (config.selected)
                      ShortcutPrompt(kShortcuts.upload_config);
                    ImGui::BeginDisabled(g_upload_pending);
                    if (ImGui::SmallButton("Share")) {
                      g_upload_pending = true;
                      upload_config_id = config.id;
                      upload_config = g_upload_config;
                      config_user = g_config_user;
                    }
                    ImGui::EndDisabled();
                    ImGui::SetItemTooltip(
                        "Share this config so others can use it");
                  }

                  if (config.can_edit) {
                    if (config.can_upload)
                      ImGui::SameLine();
                    if (config.selected)
                      ShortcutPrompt(kShortcuts.delete_config);
                    if (ImGui::SmallButton("Delete")) {
                      RequestDeleteConfig(config);
                    }
                  }

                  if (config.can_copy) {
                    if (config.can_upload || config.can_edit)
                      ImGui::SameLine();
                    if (config.selected)
                      ShortcutPrompt(kShortcuts.copy_config);
                    if (ImGui::SmallButton("Copy")) {
                      copy_config_id = config.id;
                      copy_config = g_copy_config;
                      config_user = g_config_user;
                    }
                    ImGui::SetItemTooltip(
                        "Overwrite my config with a copy of this config");
                  }

                  if (is_my) {
                    if (config.can_upload || config.can_edit || config.can_copy)
                      ImGui::SameLine();
                    if (config.selected)
                      ShortcutPrompt(kShortcuts.edit_config);
                    if (ImGui::SmallButton("Edit")) {
                      if (config.selected) {
                        g_edit_config_open = !g_edit_config_open;
                      } else {
                        use_config_id = config.id;
                        use_config = g_use_config;
                        config_user = g_config_user;
                        g_edit_config_open = true;
                      }
                    }
                    ImGui::SetItemTooltip("Edit my config");
                  }

                  ImGui::PopID();
                }
                ImGui::EndTable();
              };

          auto draw_edit_config = [&]() {
            auto config_changed = [&]() {
              config_edited = true;
              edited_config = g_config_values;
            };

            ImGui::PushStyleColor(
                ImGuiCol_Text, ImGui::GetStyle().Colors[ImGuiCol_TextDisabled]);
            ImGui::TextWrapped(
                "More advance changes can be made by editing my-config.json by "
                "clicking the Everyone mod in Rai Pal.");
            ImGui::PopStyleColor();
            ImGui::Spacing();

            ImGui::TextUnformatted("Player position offset");
            struct AxisLabel {
              const char *label;
              int index;
            };
            ImGui::PushID("position_offset");
            for (const AxisLabel &axis :
                 {AxisLabel{"X", 0}, AxisLabel{"Y", 1}, AxisLabel{"Z", 2}}) {
              if (EditConfigValue(axis.label,
                                  g_config_values.position_offset[axis.index],
                                  0.1f, 1.0f, -FLT_MAX, FLT_MAX, "%.2f"))
                config_changed();
            }
            ImGui::PopID();

            ImGui::Spacing();
            ImGui::TextUnformatted("Player euler angle offset");
            ImGui::PushID("angle_offset");
            for (const AxisLabel &axis :
                 {AxisLabel{"X", 0}, AxisLabel{"Y", 1}, AxisLabel{"Z", 2}}) {
              if (EditConfigValue(
                      axis.label,
                      g_config_values.euler_angles_offset[axis.index], 1.0f,
                      10.0f, -360.0f, 360.0f, "%.1f"))
                config_changed();
            }
            ImGui::PopID();

            ImGui::Spacing();
            ImGui::TextUnformatted("BaseScale");
            if (EditConfigValue("S", g_config_values.base_scale, 0.1f, 1.0f,
                                0.1f, FLT_MAX, "%.2f"))
              config_changed();
          };

          std::vector<const OverlayConfigEntry *> all_rows;
          std::vector<const OverlayConfigEntry *> my_rows;
          std::vector<const OverlayConfigEntry *> other_rows;
          for (const OverlayConfigEntry &config : g_configs) {
            all_rows.push_back(&config);
            if (config.id == kMyConfigId)
              my_rows.push_back(&config);
            else
              other_rows.push_back(&config);
          }

          if (edit_visible && !my_rows.empty()) {
            draw_config_table("##configs_my", my_rows);
            ImGui::Separator();
            draw_edit_config();
            ImGui::Separator();
            draw_config_table("##configs_other", other_rows);
          } else {
            draw_config_table("##configs", all_rows);
          }
        } else if (i == kTabTools) {

          ImGui::Spacing();
          const bool discord_shortcut =
              ImGui::IsKeyPressed(kShortcuts.discord, false);
          ShortcutPrompt(kShortcuts.discord);
          if (ImGui::TextLink("Join us on Discord") || discord_shortcut) {
            ImGuiPlatformIO &platform = ImGui::GetPlatformIO();
            if (platform.Platform_OpenInShellFn != nullptr)
              platform.Platform_OpenInShellFn(ImGui::GetCurrentContext(),
                                              kDiscordUrl);
          }
          ImGui::SameLine();
          ImGui::TextDisabled("(Opens in your browser)");

          ImGui::Separator();
          ImGui::Spacing();
          bool mcp_enabled_value = g_mcp.enabled;
          if (ImGui::Checkbox("Enable AI assistance (MCP)",
                              &mcp_enabled_value)) {
            g_mcp.enabled = mcp_enabled_value;
            mcp_changed = true;
            mcp_enabled = mcp_enabled_value;
          }

          ImGui::TextDisabled("MCP URL");
          ImGui::SameLine();
          ImGui::TextUnformatted(g_mcp.url.c_str());

          if (ImGui::Button("Copy MCP URL"))
            ImGui::SetClipboardText(g_mcp.url.c_str());
          ImGui::SetItemTooltip("Copy the local MCP endpoint URL");

          ImGui::SameLine();
          if (ImGui::Button("Copy MCP commands"))
            ImGui::OpenPopup("##mcp_commands");
          ImGui::SetItemTooltip("Show commands for supported AI clients");

          if (ImGui::BeginPopup("##mcp_commands")) {
            ImGui::TextUnformatted("Add the MCP server to your client");
            ImGui::Separator();
            struct McpCommand {
              const char *label;
              const char *prefix;
              const char *suffix;
            };
            const McpCommand commands[] = {
                {"Claude Code", "claude mcp add --transport http everyone ",
                 ""},
                {"Codex", "codex mcp add everyone --url ", ""},
                {"OpenCode", "opencode mcp add everyone --url ", " --global"},
                {"Pi", "pi mcp add everyone --url ", " --exposure direct"},
            };
            for (const McpCommand &command : commands) {
              const std::string line =
                  std::string(command.prefix) + g_mcp.url + command.suffix;
              ImGui::TextUnformatted(command.label);
              ImGui::SameLine();
              ImGui::PushID(command.label);
              if (ImGui::SmallButton("Copy"))
                ImGui::SetClipboardText(line.c_str());
              ImGui::PopID();
              ImGui::TextDisabled("%s", line.c_str());
            }
            ImGui::EndPopup();
          }

          if (g_mcp.enabled && !g_mcp.running) {
            if (!g_mcp.error.empty())
              ImGui::TextWrapped("%s", g_mcp.error.c_str());
            else
              ImGui::TextDisabled("Starting MCP server...");
          } else if (g_mcp.running) {
            ImGui::TextDisabled("Listening on localhost only");
          }

          ImGui::Separator();
          ImGui::Spacing();
          ImGui::TextDisabled(
              "These might be useful for testing custom game configs");

          const bool spawn_shortcut =
              ImGui::IsKeyPressed(kShortcuts.spawn_player, false);
          ShortcutPrompt(kShortcuts.spawn_player);
          if (ImGui::Button("Spawn Player") || spawn_shortcut)
            spawn_requested = true;

          const bool start_shortcut =
              ImGui::IsKeyPressed(kShortcuts.start_recording, false);
          const bool stop_shortcut =
              ImGui::IsKeyPressed(kShortcuts.stop_recording, false);

          ShortcutPrompt(kShortcuts.start_recording);
          ImGui::BeginDisabled(g_recording);
          if (ImGui::Button("Start Recording") ||
              (start_shortcut && !g_recording))
            start_recording_requested = true;
          ImGui::EndDisabled();

          ImGui::SameLine();
          ShortcutPrompt(kShortcuts.stop_recording);
          ImGui::BeginDisabled(!g_recording);
          if (ImGui::Button("Stop Recording") || (stop_shortcut && g_recording))
            stop_recording_requested = true;
          ImGui::EndDisabled();

          bool render_local_value = g_render_local_player;
          if (CheckboxShortcut(kShortcuts.render_local_player,
                               "Render Local Player", render_local_value,
                               true)) {
            g_render_local_player = render_local_value;
            render_local_changed = true;
          }
          ImGui::SetItemTooltip(
              "While on, you'll see your own player being rendered like "
              "others see it. Should not be used in first person games.");
        } else if (i == kTabAvailableFeatures) {
          ImGui::Spacing();
          DrawFeatureGroupTitle("Patreon Member Features");
          if (ImGui::TextLink("Become a patron to unlock these features"))
            OpenInShell(kPatreonUrl);
          ImGui::Spacing();
          DrawFeatureRow((g_features & kFeatureRewardLow) != 0,
                         "1 Mod Enjoyer Pet",
                         "Requires Mod Enjoyer Patreon Tier");
          DrawFeatureRow((g_features & kFeatureRewardHigh) != 0,
                         "3 Mod Connoisseur Pets",
                         "Requires Mod Connoisseur Patreon Tier");

          ImGui::Dummy(ImVec2(0.0f, ImGui::GetTextLineHeight()));
          DrawFeatureGroupTitle("Discord Member Features");
          if (ImGui::TextLink("Join us on Discord to unlock these features"))
            OpenInShell(kDiscordUrl);
          ImGui::Spacing();
          DrawFeatureRow((g_features & kFeatureCollectibleCollector) != 0,
                         "1 Collector Pet", nullptr);
          DrawFeatureRow((g_features & kFeatureVoice) != 0,
                         "Proximity Voice Chat", nullptr);
          DrawFeatureRow((g_features & kFeatureNotes) != 0, "Drop Notes",
                         nullptr);
        }

        ImGui::EndTabItem();
      }
      ImGui::EndTabBar();
    }

    if (g_delete_confirm_requested) {
      ImGui::OpenPopup("Delete config?");
      g_delete_confirm_requested = false;
    }
    if (ImGui::BeginPopupModal("Delete config?", nullptr,
                               ImGuiWindowFlags_AlwaysAutoResize)) {
      ImGui::Text("Delete \"%s\" from the server?",
                  g_delete_confirm_label.c_str());
      if (ImGui::Button("Delete")) {
        delete_config_id = g_delete_confirm_id;
        delete_config = g_delete_config;
        config_user = g_config_user;
        g_delete_confirm_id.clear();
        g_delete_confirm_label.clear();
        ImGui::CloseCurrentPopup();
      }
      ImGui::SameLine();
      if (ImGui::Button("Cancel")) {
        g_delete_confirm_id.clear();
        g_delete_confirm_label.clear();
        ImGui::CloseCurrentPopup();
      }
      ImGui::EndPopup();
    }

    // Right-align the shortcut prompt and exit button on the same row as the
    // tabs. No item is drawn after these, so the cursor is not restored.
    const std::string toggle_shortcuts = ToggleShortcutLabels() + " [Esc]";
    const float exit_width = ImGui::CalcTextSize("Close").x +
                             ImGui::GetStyle().FramePadding.x * 2.0f;
    const float controls_width =
        ImGui::CalcTextSize(toggle_shortcuts.c_str()).x +
        ImGui::GetStyle().ItemSpacing.x + exit_width;
    ImGui::SetCursorScreenPos(
        ImVec2(ImGui::GetWindowPos().x + ImGui::GetWindowSize().x -
                   ImGui::GetStyle().WindowPadding.x - controls_width,
               tab_bar_pos.y));
    ShortcutPromptText(toggle_shortcuts.c_str());
    if (ImGui::SmallButton("Close"))
      SetOpenLocked(false);

    if (escape_pressed &&
        !ImGui::IsPopupOpen(nullptr, ImGuiPopupFlags_AnyPopup)) {
      if (g_active_tab == kTabChat && g_input[0] != '\0') {
        g_input[0] = '\0';
        g_focus = true;
      } else {
        SetOpenLocked(false);
      }
    }

    ImGui::PopFont();
    ImGui::End();

    if (g_open)
      DrawChatMessages();
  }

  // Invoked outside the lock; the Rust side may call back into the bridge.
  if (submit != nullptr)
    submit(submitted, submit_user);

  if (use_config != nullptr && !use_config_id.empty())
    use_config(use_config_id.c_str(), config_user);

  if (copy_config != nullptr && !copy_config_id.empty())
    copy_config(copy_config_id.c_str(), config_user);

  if (delete_config != nullptr && !delete_config_id.empty())
    delete_config(delete_config_id.c_str(), config_user);

  if (upload_config != nullptr && !upload_config_id.empty())
    upload_config(upload_config_id.c_str(), config_user);

  if (refresh_configs != nullptr)
    refresh_configs(config_user);

  if (global_fn != nullptr)
    global_fn(&global_value, g_submit_user);

  if (mcp_changed && g_mcp_enabled_callback != nullptr)
    g_mcp_enabled_callback(mcp_enabled ? 1 : 0, g_submit_user);

  if (spawn_requested && g_spawn_player_callback != nullptr)
    g_spawn_player_callback(g_submit_user);

  if (start_recording_requested && g_start_recording_callback != nullptr)
    g_start_recording_callback(g_submit_user);

  if (stop_recording_requested && g_stop_recording_callback != nullptr)
    g_stop_recording_callback(g_submit_user);

  if (render_local_changed && g_render_local_player_callback != nullptr)
    g_render_local_player_callback(g_render_local_player ? 1 : 0,
                                   g_submit_user);

  if (config_edited && g_config_edit_callback != nullptr)
    g_config_edit_callback(&edited_config, g_submit_user);
}

void OverlayHookReady(InGameOverlay::OverlayHookState state) {
  DebugLog("[everyone-overlay] hook state: %d", static_cast<int>(state));

  std::lock_guard<std::mutex> lock(g_mutex);
  if (state == InGameOverlay::OverlayHookState::Ready)
    ApplyInputCaptureLocked();
}

void ToggleOverlay() {
  std::lock_guard<std::mutex> lock(g_mutex);

  SetOpenLocked(!g_open);
  DebugLog("[everyone-overlay] toggled: open=%d", g_open ? 1 : 0);
}

InGameOverlay::RendererHook_t *WaitForRenderer() {
  InGameOverlay::DetectRenderer();
  InGameOverlay::StopRendererDetection();

  int polls = 0;
  while (InGameOverlay::DetectRenderer(true)) {
    ++polls;
    if (polls <= 3 || polls % 25 == 0)
      DebugLog("[everyone-overlay] detect: poll %d", polls);

    std::this_thread::sleep_for(std::chrono::milliseconds(20));
  }

  DebugLog("[everyone-overlay] detect: finished after %d polls", polls);
  return InGameOverlay::GetDetectedRenderer();
}

void WorkerMain() {
  DebugLog("[everyone-overlay] waiting for a renderer...");
  InGameOverlay::RendererHook_t *renderer = WaitForRenderer();

  if (renderer == nullptr) {
    DebugLog("[everyone-overlay] no renderer detected");
    InGameOverlay::FreeDetector();
    return;
  }

  DebugLog("[everyone-overlay] renderer detected: %s (type %d)",
           renderer->GetLibraryName() != nullptr ? renderer->GetLibraryName()
                                                 : "?",
           static_cast<int>(renderer->GetRendererHookType()));

  g_toggle_keys.key_enabled = InGameOverlay::KeyboardCaptureAvailable();
  if (!g_toggle_keys.key_enabled) {
    DebugLog("[everyone-overlay] Epic overlay detected, disabling "
             "toggle key %s",
             ToggleKeyLabel(g_toggle_keys.key));
    if (g_keyboard_capture_failed != nullptr)
      g_keyboard_capture_failed(g_submit_user);
  }

  {
    std::lock_guard<std::mutex> lock(g_mutex);
    g_renderer = renderer;
  }

  renderer->OverlayProc = []() { OverlayDraw(); };
  renderer->OverlayHookReady = [](InGameOverlay::OverlayHookState state) {
    OverlayHookReady(state);
  };

  InGameOverlay::ToggleKey toggleKeys[] = {g_toggle_keys.key};
  const int toggleKeysCount = g_toggle_keys.key_enabled ? 1 : 0;
  const bool hookStarted = renderer->StartHook(
      []() { ToggleOverlay(); }, toggleKeysCount > 0 ? toggleKeys : nullptr,
      toggleKeysCount);
  DebugLog("[everyone-overlay] StartHook returned %d", hookStarted ? 1 : 0);

  // The detector owns the running hook; freeing it here would delete the hook
  // while the game's render thread is still calling into it.
}
} // namespace

extern "C" int
everyone_overlay_start(const everyone_overlay_callbacks *callbacks) {
  if (g_started.exchange(true))
    return 0;

  LoadShape(kShapePlayer, g_player_shape);
  LoadShape(kShapePet, g_pet_shape);
  LoadShape(kShapeCollectible, g_collectible_shape);
  LoadShape(kShapeNoteDot, g_note_shape);

  if (callbacks != nullptr) {
    DebugLogSetPath(callbacks->log_path);

    std::lock_guard<std::mutex> lock(g_mutex);
    g_submit = callbacks->on_submit;
    g_use_config = callbacks->on_use_config;
    g_copy_config = callbacks->on_copy_config;
    g_delete_config = callbacks->on_delete_config;
    g_upload_config = callbacks->on_upload_config;
    g_refresh_configs = callbacks->on_refresh_configs;
    g_config_user = callbacks->user;
    g_global_settings_callback = callbacks->on_global_settings;
    g_get_frame = callbacks->get_frame;
    g_keyboard_capture_failed = callbacks->on_keyboard_capture_failed;
    g_mcp_enabled_callback = callbacks->on_mcp_enabled;
    g_spawn_player_callback = callbacks->on_spawn_player;
    g_start_recording_callback = callbacks->on_start_recording;
    g_stop_recording_callback = callbacks->on_stop_recording;
    g_render_local_player_callback = callbacks->on_render_local_player;
    g_config_edit_callback = callbacks->on_config_edit;
    g_submit_user = callbacks->user;
  }

  g_worker = new std::thread(WorkerMain);
  return 0;
}

extern "C" void everyone_overlay_set_global_settings(
    const everyone_overlay_global_settings *settings) {
  if (settings == nullptr)
    return;

  std::lock_guard<std::mutex> lock(g_mutex);
  CopyText(g_server_address, sizeof(g_server_address),
           settings->server_address);
  g_server_port = settings->server_port;
  g_voice_enabled = settings->voice_enabled != 0;
  g_mute_mic = settings->mute_mic != 0;
  g_noise_suppression = settings->noise_suppression != 0;
  g_mic_index = settings->mic_index;
  g_listener_source = settings->listener_source;
}

extern "C" void everyone_overlay_set_features(int features) {
  std::lock_guard<std::mutex> lock(g_mutex);
  g_features = static_cast<uint32_t>(features);
}

extern "C" void everyone_overlay_set_upload_pending(int pending) {
  std::lock_guard<std::mutex> lock(g_mutex);
  g_upload_pending = pending != 0;
}

extern "C" void everyone_overlay_set_debug(int recording,
                                           int render_local_player) {
  std::lock_guard<std::mutex> lock(g_mutex);
  g_recording = recording != 0;
  g_render_local_player = render_local_player != 0;
}

extern "C" void everyone_overlay_set_config_values(
    const everyone_overlay_config_values *values) {
  if (values == nullptr)
    return;

  std::lock_guard<std::mutex> lock(g_mutex);
  g_config_values = *values;
}

extern "C" void
everyone_overlay_set_configs(const everyone_overlay_config *configs,
                             int count) {
  std::lock_guard<std::mutex> lock(g_mutex);

  g_configs.clear();
  for (int i = 0; i < count; ++i) {
    if (configs == nullptr)
      break;
    const everyone_overlay_config &config = configs[i];
    size_t id_length = 0;
    while (id_length < kConfigIdCapacity && config.id[id_length] != '\0')
      ++id_length;
    size_t label_length = 0;
    while (label_length < kConfigLabelCapacity &&
           config.label[label_length] != '\0')
      ++label_length;
    size_t tooltip_length = 0;
    while (tooltip_length < kConfigTooltipCapacity &&
           config.tooltip[tooltip_length] != '\0')
      ++tooltip_length;
    g_configs.push_back(OverlayConfigEntry{
        std::string(config.id, id_length),
        std::string(config.label, label_length),
        std::string(config.tooltip, tooltip_length),
        config.selected != 0,
        config.can_upload != 0,
        config.can_copy != 0,
        config.can_edit != 0,
    });
  }
}

extern "C" void everyone_overlay_set_mcp(const everyone_overlay_mcp *mcp) {
  if (mcp == nullptr)
    return;

  std::lock_guard<std::mutex> lock(g_mutex);
  g_mcp.enabled = mcp->enabled != 0;
  g_mcp.running = mcp->running != 0;
  g_mcp.port = mcp->port;
  g_mcp.url = mcp->url;
  g_mcp.error = mcp->error;
}

extern "C" void everyone_overlay_set_connected(int connected) {
  std::lock_guard<std::mutex> lock(g_mutex);
  g_connected = connected != 0;
}

extern "C" void everyone_overlay_set_mic_devices(const char *const *names,
                                                 int count, int selected) {
  std::lock_guard<std::mutex> lock(g_mutex);

  g_mic_devices.clear();
  for (int i = 0; i < count; ++i) {
    if (names != nullptr && names[i] != nullptr)
      g_mic_devices.emplace_back(names[i]);
  }

  g_mic_index =
      (selected >= 0 && selected < static_cast<int>(g_mic_devices.size()))
          ? selected
          : 0;
}

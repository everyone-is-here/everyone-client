#ifndef EVERYONE_OVERLAY_H
#define EVERYONE_OVERLAY_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define NAME_CAPACITY 128
#define CONFIG_ID_CAPACITY 65
#define CONFIG_LABEL_CAPACITY 64
#define SETTINGS_TEXT_CAPACITY 128
#define NOTE_TEXT_CAPACITY 256
#define CHAT_TEXT_CAPACITY 256

typedef struct everyone_overlay_global_settings {
  char server_address[SETTINGS_TEXT_CAPACITY];
  int server_port;
  int voice_enabled;
  int mute_mic;
  int noise_suppression;
  int mic_index;
  int listener_source;
} everyone_overlay_global_settings;

typedef struct everyone_overlay_config {
  char id[CONFIG_ID_CAPACITY];
  char label[CONFIG_LABEL_CAPACITY];
  int selected;
  int can_upload;
  int can_copy;
  int can_edit;
} everyone_overlay_config;

typedef struct everyone_overlay_config_values {
  float base_scale;
  float position_offset[3];
  float euler_angles_offset[3];
} everyone_overlay_config_values;

typedef void (*everyone_overlay_submit_fn)(const char *text, void *user);
typedef void (*everyone_overlay_use_config_fn)(const char *id, void *user);
typedef void (*everyone_overlay_copy_config_fn)(const char *id, void *user);
typedef void (*everyone_overlay_delete_config_fn)(const char *id, void *user);
typedef void (*everyone_overlay_simple_config_fn)(void *user);
typedef void (*everyone_overlay_global_settings_fn)(
    const struct everyone_overlay_global_settings *settings, void *user);
typedef void (*everyone_overlay_keyboard_capture_failed_fn)(void *user);
typedef void (*everyone_overlay_bool_fn)(int enabled, void *user);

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

typedef void (*everyone_overlay_config_edit_fn)(
    const struct everyone_overlay_config_values *values, void *user);

typedef struct everyone_overlay_callbacks {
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
  everyone_overlay_simple_config_fn on_dump_scene;
  everyone_overlay_simple_config_fn on_spawn_player;
  everyone_overlay_simple_config_fn on_start_recording;
  everyone_overlay_simple_config_fn on_stop_recording;
  everyone_overlay_bool_fn on_render_local_player;
  everyone_overlay_config_edit_fn on_config_edit;
} everyone_overlay_callbacks;

int everyone_overlay_start(const struct everyone_overlay_callbacks *callbacks);
void everyone_overlay_set_connected(int connected);
void everyone_overlay_set_mic_devices(const char *const *names, int count,
                                      int selected);
void everyone_overlay_set_global_settings(
    const struct everyone_overlay_global_settings *settings);
void everyone_overlay_set_features(int features);
void everyone_overlay_set_configs(const struct everyone_overlay_config *configs,
                                  int count);
void everyone_overlay_set_upload_pending(int pending);
void everyone_overlay_set_debug(int recording, int render_local_player);
void everyone_overlay_set_config_values(
    const struct everyone_overlay_config_values *values);

#ifdef __cplusplus
}
#endif

#endif // EVERYONE_OVERLAY_H

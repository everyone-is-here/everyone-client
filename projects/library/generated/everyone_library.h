#ifndef EVERYONE_LIBRARY_H
#define EVERYONE_LIBRARY_H

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

#define ABI_VERSION 4

#define KIND_PLAYER_JOIN 0

#define KIND_PLAYER_UPDATE 1

#define KIND_NOTE 2

#define KIND_COLLECTIBLE_NEARBY 3

#define KIND_CONNECTED 5

#define KIND_DISCONNECTED 6

#define KIND_SCENE_DUMP 7

#define KIND_SETTINGS_RELOADED 8

#define MAX_PETS 4

#define MAX_RENDER_PLAYERS 64

#define MAX_RENDER_COLLECTIBLES 64

#define SEARCH_LOCAL_PLAYER 0

#define SEARCH_MAIN_CAMERA 1

#define SEARCH_ORIGIN 2

#define SEARCH_INCLUDE 1

#define SEARCH_EXCLUDE 0

#define SAMPLE_RATE 48000

#define FRAME_SAMPLES 960

#define MAX_QUEUED_SAMPLES (FRAME_SAMPLES * 25)

#define OPUS_MAX_PACKET_SIZE 4000

#define DEFAULT_UI_SCALE 1.0

#define DEFAULT_BACKGROUND_OPACITY 0.5

#define MIN_BACKGROUND_OPACITY 0.0

#define MAX_BACKGROUND_OPACITY 1.0

#define DEFAULT_EVERYONE_MENU_OPACITY 1.0

#define MIN_EVERYONE_MENU_OPACITY 0.3

#define MAX_EVERYONE_MENU_OPACITY 1.0

#define DEFAULT_IN_GAME_UI_OPACITY 0.5

#define MIN_IN_GAME_UI_OPACITY 0.2

#define MAX_IN_GAME_UI_OPACITY 1.0

#define LISTENER_PLAYER 0

#define LISTENER_CAMERA 1

#define NOTE_REVEAL_DISTANCE 1.0

#define CHAT_DISPLAY_LINES 50

#define MESH_CUBE 0

#define MATERIAL_PRIMARY 0

#define MATERIAL_SECONDARY 1

#define SHAPE_PLAYER 0

#define SHAPE_PET 1

#define SHAPE_COLLECTIBLE 2

#define SHAPE_NOTE_DOT 3

#define HRTF_BLOCK_LEN 120

#define HRTF_INTERPOLATION_STEPS 8

#define HRTF_BLOCK (HRTF_BLOCK_LEN * HRTF_INTERPOLATION_STEPS)

typedef struct EveryoneSearchQuery {
  int32_t component_len;
  int32_t tag_len;
  int32_t object_name_len;
  int32_t child_path_len;
  uint8_t component[128];
  uint8_t tag[128];
  uint8_t object_name[128];
  uint8_t child_path[128];
} EveryoneSearchQuery;

typedef struct EveryoneRenderingSettings {
  int32_t shader_name_len;
  int32_t render_queue;
  int32_t layer;
  int32_t sort_order;
  float primary_color[3];
  float secondary_color[3];
  uint8_t shader_name[128];
} EveryoneRenderingSettings;

typedef struct EveryoneRenderLocal {
  int32_t has_player;
  int32_t has_camera;
  int32_t pet_count;
  float player_position[3];
  float player_rotation[4];
  float pet_positions[12];
  float pet_rotations[16];
  float camera_position[3];
  float camera_forward[3];
  float camera_right[3];
  float camera_up[3];
  float camera_scale_x;
  float camera_scale_y;
  float camera_fov;
} EveryoneRenderLocal;

typedef struct EveryoneRenderPlayer {
  int32_t id;
  int32_t pet_count;
  int32_t scale_signs[3];
  float position[3];
  float rotation[4];
  float pet_positions[12];
  float pet_rotations[16];
  float primary_color[3];
  float secondary_color[3];
} EveryoneRenderPlayer;

typedef struct EveryoneRenderCollectible {
  int32_t id;
  float position[3];
  int32_t origin;
} EveryoneRenderCollectible;

typedef struct EveryoneRenderFrame {
  struct EveryoneRenderLocal *local;
  struct EveryoneRenderPlayer *players;
  int32_t max_players;
  int32_t player_count;
  struct EveryoneRenderCollectible *collectibles;
  int32_t max_collectibles;
  int32_t collectible_count;
} EveryoneRenderFrame;

typedef struct EveryoneClientEvent {
  int32_t kind;
  int32_t player_id;
  int32_t scene;
  int32_t origin;
  int32_t pet_count;
  int32_t scale_signs[3];
  float position[3];
  float rotation[4];
  int32_t collectible_id;
} EveryoneClientEvent;

typedef struct ShapeBox {
  float position[3];
  float rotation[4];
  float scale[3];
  int32_t mesh;
  int32_t material;
} ShapeBox;











































int32_t everyone_library_abi_version(void);

int32_t everyone_library_init(const char *rai_pal_host, const char *log_path);

void everyone_library_submit_scene_dump(const char *scene_name, const char *text);

void everyone_library_shutdown(void);

void everyone_library_set_camera_mode(int32_t first_person);

void everyone_library_set_engine_space(float units_per_meter,
                                       float right_x,
                                       float right_y,
                                       float right_z,
                                       float forward_x,
                                       float forward_y,
                                       float forward_z,
                                       float up_x,
                                       float up_y,
                                       float up_z);

void everyone_library_set_player_pose(float position_x,
                                      float position_y,
                                      float position_z,
                                      float rotation_x,
                                      float rotation_y,
                                      float rotation_z,
                                      float rotation_w);

void everyone_library_set_camera(float position_x,
                                 float position_y,
                                 float position_z,
                                 float rotation_x,
                                 float rotation_y,
                                 float rotation_z,
                                 float rotation_w,
                                 float scale_x,
                                 float scale_y,
                                 float fov);

void everyone_library_set_camera_viewport(float x,
                                          float y,
                                          float width,
                                          float height,
                                          float screen_width,
                                          float screen_height);

void everyone_library_set_local_scene(int32_t scene,
                                      int32_t origin,
                                      int32_t scale_sign_x,
                                      int32_t scale_sign_y,
                                      int32_t scale_sign_z);

void everyone_library_set_overlay_rendering(int32_t enabled);

float everyone_library_units_per_meter(void);

int32_t everyone_library_origin_id(const char *path);

void everyone_library_set_origin_transform(int32_t id,
                                           float position_x,
                                           float position_y,
                                           float position_z,
                                           float rotation_x,
                                           float rotation_y,
                                           float rotation_z,
                                           float rotation_w);

void everyone_library_clear_origins(void);

int32_t everyone_library_object_search_count(int32_t kind, int32_t include);

int32_t everyone_library_object_search_query(int32_t kind,
                                             int32_t include,
                                             int32_t index,
                                             struct EveryoneSearchQuery *out);

int32_t everyone_library_rendering_settings(struct EveryoneRenderingSettings *out);

int32_t everyone_library_render_frame(struct EveryoneRenderFrame *frame);

int32_t everyone_library_poll_event(struct EveryoneClientEvent *out);

int32_t everyone_library_shape_box_count(int32_t shape);

int32_t everyone_library_shape_box(int32_t shape, int32_t index, struct ShapeBox *out);

#endif  /* EVERYONE_LIBRARY_H */

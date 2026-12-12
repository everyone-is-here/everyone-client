#ifndef EVERYONE_LIBRARY_FUNCTIONS_H
#define EVERYONE_LIBRARY_FUNCTIONS_H

#include "everyone_library.h"

typedef int32_t (*everyone_library_abi_version_fn)(void);
typedef int32_t (*everyone_library_init_fn)(const char *rai_pal_host, const char *log_path);
typedef void (*everyone_library_submit_scene_dump_fn)(const char *scene_name, const char *text);
typedef void (*everyone_library_shutdown_fn)(void);
typedef void (*everyone_library_set_camera_mode_fn)(int32_t first_person);
typedef void (*everyone_library_set_engine_space_fn)(float units_per_meter, float right_x, float right_y, float right_z, float forward_x, float forward_y, float forward_z, float up_x, float up_y, float up_z);
typedef void (*everyone_library_set_player_pose_fn)(float position_x, float position_y, float position_z, float rotation_x, float rotation_y, float rotation_z, float rotation_w);
typedef void (*everyone_library_set_camera_fn)(float position_x, float position_y, float position_z, float rotation_x, float rotation_y, float rotation_z, float rotation_w, float scale_x, float scale_y, float fov);
typedef void (*everyone_library_set_camera_viewport_fn)(float x, float y, float width, float height, float screen_width, float screen_height);
typedef void (*everyone_library_set_local_scene_fn)(int32_t scene, int32_t origin, int32_t scale_sign_x, int32_t scale_sign_y, int32_t scale_sign_z);
typedef void (*everyone_library_set_overlay_rendering_fn)(int32_t enabled);
typedef float (*everyone_library_units_per_meter_fn)(void);
typedef int32_t (*everyone_library_origin_id_fn)(const char *path);
typedef void (*everyone_library_set_origin_transform_fn)(int32_t id, float position_x, float position_y, float position_z, float rotation_x, float rotation_y, float rotation_z, float rotation_w);
typedef void (*everyone_library_clear_origins_fn)(void);
typedef int32_t (*everyone_library_object_search_count_fn)(int32_t kind, int32_t include);
typedef int32_t (*everyone_library_object_search_query_fn)(int32_t kind, int32_t include, int32_t index, struct EveryoneSearchQuery *out);
typedef int32_t (*everyone_library_rendering_settings_fn)(struct EveryoneRenderingSettings *out);
typedef int32_t (*everyone_library_world_text_scale_fn)(void);
typedef int32_t (*everyone_library_render_frame_fn)(struct EveryoneRenderFrame *frame);
typedef int32_t (*everyone_library_poll_event_fn)(struct EveryoneClientEvent *out);
typedef int32_t (*everyone_library_shape_box_count_fn)(int32_t shape);
typedef int32_t (*everyone_library_shape_box_fn)(int32_t shape, int32_t index, struct ShapeBox *out);

#endif

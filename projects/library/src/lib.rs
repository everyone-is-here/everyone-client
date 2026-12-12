#[cfg(feature = "audio")]
pub mod audio;
mod client;
mod config;
mod debug;
mod events;
mod game_id;
mod global_settings;
mod local;
mod logging;
mod mcp;
mod network;
#[cfg(feature = "overlay")]
mod overlay;
mod rai_pal;
pub mod render;
mod settings;
pub mod shapes;
mod spatial;
#[cfg(feature = "audio")]
pub mod voice;

use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock};

pub use client::{Client, OriginTransform, PetRender, Status, SystemMessageKind};
pub use config::Config;
pub use events::{
    Event, EventQueue, KIND_COLLECTIBLE_NEARBY, KIND_CONNECTED, KIND_DISCONNECTED, KIND_INSPECT,
    KIND_LIST_CHILDREN, KIND_LIST_OBJECTS, KIND_NOTE, KIND_PLAYER_JOIN, KIND_PLAYER_UPDATE,
    KIND_SEARCH_OBJECTS,
};
pub use local::{LocalState, origin_id};

pub fn set_camera_mode(first_person: Option<bool>) {
    if settings::set_camera_mode(first_person) {
        #[cfg(feature = "overlay")]
        overlay::refresh_configs();
    }
}

pub fn inspection_query_count(id: i32, include: bool) -> i32 {
    mcp::query_count(id, if include { 1 } else { 0 })
}

pub fn inspection_query(
    id: i32,
    include: bool,
    index: i32,
) -> Option<(String, String, String, String)> {
    mcp::query(id, if include { 1 } else { 0 }, index).map(|query| {
        (
            query.component,
            query.tag,
            query.object_name,
            query.child_path,
        )
    })
}

pub fn submit_inspection_result(id: i32, text: &str) {
    mcp::submit_result(id, text);
}

pub fn inspection_offset(id: i32) -> i32 {
    mcp::page_offset(id)
}

pub fn inspection_limit(id: i32) -> i32 {
    mcp::page_limit(id)
}

#[repr(C)]
pub struct EveryoneInspectionFilter {
    pub path_len: i32,
    pub name_len: i32,
    pub depth: i32,
    pub path: [u8; PATH_CAPACITY],
    pub name_contains: [u8; NAME_CAPACITY],
}

#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn everyone_library_inspection_filter(
    id: i32,
    out: *mut EveryoneInspectionFilter,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if out.is_null() {
            return 0;
        }
        let Some((path, name_contains, depth)) = mcp::inspection_filter(id) else {
            return 0;
        };
        let mut result: EveryoneInspectionFilter = unsafe { std::mem::zeroed() };
        result.path_len = copy_string(&path, result.path.as_mut_slice());
        result.name_len = copy_string(&name_contains, result.name_contains.as_mut_slice());
        result.depth = depth;
        unsafe { std::ptr::write(out, result) };
        1
    }))
    .unwrap_or(0)
}

// Re-exported so engine bindings can build the local-state types without
// depending on `everyone-protocol` directly.
pub use everyone_protocol::message_types::{
    Bool3 as ProtocolBool3, EveryoneCommand, Quaternion as ProtocolQuaternion,
    Vector3 as ProtocolVector3,
};

use everyone_protocol::message_types::{Bool3, Quaternion, Vector3};

pub const VERSION: &str = env!("EVERYONE_VERSION");

const NAME_CAPACITY: usize = 128;
const PATH_CAPACITY: usize = 512;
const CLIENT_ERROR: i32 = 0i32.wrapping_sub(1);

pub const MAX_PETS: usize = everyone_protocol::MAX_PETS;

#[repr(C)]
pub struct EveryoneRenderPlayer {
    pub id: i32,
    pub pet_count: i32,
    pub scale_signs: [i32; 3],
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub pet_positions: [f32; 3 * MAX_PETS],
    pub pet_rotations: [f32; 4 * MAX_PETS],
}

#[repr(C)]
pub struct EveryoneRenderCollectible {
    pub id: i32,
    pub position: [f32; 3],
    pub origin: i32,
}

#[repr(C)]
pub struct EveryoneRenderLocal {
    pub has_player: i32,
    pub has_camera: i32,
    pub pet_count: i32,
    pub player_position: [f32; 3],
    pub player_rotation: [f32; 4],
    pub pet_positions: [f32; 3 * MAX_PETS],
    pub pet_rotations: [f32; 4 * MAX_PETS],
    pub camera_position: [f32; 3],
    pub camera_forward: [f32; 3],
    pub camera_right: [f32; 3],
    pub camera_up: [f32; 3],
    pub camera_scale_x: f32,
    pub camera_scale_y: f32,
    pub camera_fov: f32,
}

// Fixed-size byte arrays avoid any cross-FFI allocation or ownership question.
#[repr(C)]
pub struct EveryoneClientEvent {
    pub kind: i32,
    pub player_id: i32,
    pub scene: i32,
    pub origin: i32,
    pub pet_count: i32,
    pub scale_signs: [i32; 3],
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub collectible_id: i32,
    pub request_id: i32,
}

static CLIENT: OnceLock<Arc<Client>> = OnceLock::new();

pub fn start_client(rai_pal_host: Option<&str>, log_path: Option<&str>) -> Arc<Client> {
    if let Some(log_path) = log_path {
        logging::init_file(log_path);
    }

    #[cfg(feature = "overlay")]
    crate::overlay::set_log_path(log_path);

    let config = Config::new(rai_pal_host);
    global_settings::load(&config);

    match settings::load_remote(&config) {
        Ok(loaded) => settings::set(loaded),
        Err(error) => {
            log::warn!("Failed to download game config: {error:#}. Using defaults.");
            settings::set(settings::Settings::default());
        }
    }

    Client::start(config)
}

fn c_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    Some(
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned(),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_init(
    rai_pal_host: *const c_char,
    log_path: *const c_char,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if CLIENT.get().is_some() {
            return 0;
        }

        let rai_pal_host = c_string(rai_pal_host);
        let log_path = c_string(log_path);

        let client = start_client(rai_pal_host.as_deref(), log_path.as_deref());
        let _ = CLIENT.set(client);
        0
    }))
    .unwrap_or(CLIENT_ERROR)
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_submit_scene_dump(text: *const c_char, copied: i32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(text) = c_string(text) else {
            return;
        };
        if let Some(client) = CLIENT.get() {
            client.submit_scene_dump(&text, copied != 0);
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_shutdown() {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(client) = CLIENT.get() {
            client.shutdown();
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_set_camera_mode(first_person: i32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        set_camera_mode(match first_person {
            1 => Some(true),
            0 => Some(false),
            _ => None,
        });
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_set_engine_space(
    units_per_meter: f32,
    right_x: f32,
    right_y: f32,
    right_z: f32,
    forward_x: f32,
    forward_y: f32,
    forward_z: f32,
    up_x: f32,
    up_y: f32,
    up_z: f32,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(client) = CLIENT.get() {
            client.local.set_engine_space(
                units_per_meter,
                [right_x, right_y, right_z],
                [forward_x, forward_y, forward_z],
                [up_x, up_y, up_z],
            );
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_set_player_pose(
    position_x: f32,
    position_y: f32,
    position_z: f32,
    rotation_x: f32,
    rotation_y: f32,
    rotation_z: f32,
    rotation_w: f32,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(client) = CLIENT.get() {
            client.local.set_player_pose(
                Vector3 {
                    x: position_x,
                    y: position_y,
                    z: position_z,
                },
                Quaternion {
                    x: rotation_x,
                    y: rotation_y,
                    z: rotation_z,
                    w: rotation_w,
                },
            );
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_set_camera(
    position_x: f32,
    position_y: f32,
    position_z: f32,
    rotation_x: f32,
    rotation_y: f32,
    rotation_z: f32,
    rotation_w: f32,
    scale_x: f32,
    scale_y: f32,
    fov: f32,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(client) = CLIENT.get() {
            client.local.set_camera_pose(
                Vector3 {
                    x: position_x,
                    y: position_y,
                    z: position_z,
                },
                Quaternion {
                    x: rotation_x,
                    y: rotation_y,
                    z: rotation_z,
                    w: rotation_w,
                },
                scale_x,
                scale_y,
                fov,
            );
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_set_camera_viewport(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    screen_width: f32,
    screen_height: f32,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(client) = CLIENT.get() {
            client
                .local
                .set_camera_viewport(x, y, width, height, screen_width, screen_height);
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_set_local_scene(
    scene: i32,
    origin: i32,
    scale_sign_x: i32,
    scale_sign_y: i32,
    scale_sign_z: i32,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(client) = CLIENT.get() {
            client.set_local_scene(
                scene,
                origin,
                Bool3 {
                    x: scale_sign_x != 0,
                    y: scale_sign_y != 0,
                    z: scale_sign_z != 0,
                },
            );
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_set_overlay_rendering(enabled: i32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(client) = CLIENT.get() {
            client.local.set_overlay_rendering(enabled != 0);
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_units_per_meter() -> f32 {
    catch_unwind(AssertUnwindSafe(|| {
        CLIENT
            .get()
            .map_or(1.0, |client| client.local.units_per_meter())
    }))
    .unwrap_or(1.0)
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_origin_id(path: *const c_char) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        c_string(path).map_or(0, |path| local::origin_id(&path))
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn everyone_library_set_origin_transform(
    id: i32,
    position_x: f32,
    position_y: f32,
    position_z: f32,
    rotation_x: f32,
    rotation_y: f32,
    rotation_z: f32,
    rotation_w: f32,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(client) = CLIENT.get() else {
            return;
        };
        let inv = 1.0 / client.local.units_per_meter();
        client.set_origin_transform(
            id,
            Vector3 {
                x: position_x * inv,
                y: position_y * inv,
                z: position_z * inv,
            },
            Quaternion {
                x: rotation_x,
                y: rotation_y,
                z: rotation_z,
                w: rotation_w,
            },
        );
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_clear_origins() {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(client) = CLIENT.get() {
            client.clear_origins();
        }
    }));
}

pub const SEARCH_LOCAL_PLAYER: i32 = 0;
pub const SEARCH_MAIN_CAMERA: i32 = 1;
pub const SEARCH_ORIGIN: i32 = 2;

pub const SEARCH_INCLUDE: i32 = 1;
pub const SEARCH_EXCLUDE: i32 = 0;

#[repr(C)]
pub struct EveryoneSearchQuery {
    pub component_len: i32,
    pub tag_len: i32,
    pub object_name_len: i32,
    pub child_path_len: i32,
    pub component: [u8; NAME_CAPACITY],
    pub tag: [u8; NAME_CAPACITY],
    pub object_name: [u8; NAME_CAPACITY],
    pub child_path: [u8; NAME_CAPACITY],
}

fn object_search(client: &Client, kind: i32) -> Option<settings::ObjectSearch> {
    let settings = client.settings();
    match kind {
        SEARCH_LOCAL_PLAYER => Some(settings.local_player),
        SEARCH_MAIN_CAMERA => Some(settings.main_camera),
        SEARCH_ORIGIN => Some(settings.origin),
        _ => None,
    }
}

fn object_search_queries(
    search: &settings::ObjectSearch,
    include: i32,
) -> &[settings::SearchQuery] {
    if include != 0 {
        &search.include
    } else {
        &search.exclude
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_object_search_count(kind: i32, include: i32) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(client) = CLIENT.get() else {
            return 0;
        };
        let Some(search) = object_search(client, kind) else {
            return 0;
        };
        object_search_queries(&search, include).len() as i32
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn everyone_library_object_search_query(
    kind: i32,
    include: i32,
    index: i32,
    out: *mut EveryoneSearchQuery,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if out.is_null() || index < 0 {
            return 0;
        }
        let Some(client) = CLIENT.get() else {
            return 0;
        };
        let Some(search) = object_search(client, kind) else {
            return 0;
        };
        let Some(query) = object_search_queries(&search, include).get(index as usize) else {
            return 0;
        };

        let mut result: EveryoneSearchQuery = unsafe { std::mem::zeroed() };
        result.component_len = copy_string(&query.component, result.component.as_mut_slice());
        result.tag_len = copy_string(&query.tag, result.tag.as_mut_slice());
        result.object_name_len = copy_string(&query.object_name, result.object_name.as_mut_slice());
        result.child_path_len = copy_string(&query.child_path, result.child_path.as_mut_slice());
        unsafe { std::ptr::write(out, result) };
        1
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_inspection_offset(id: i32) -> i32 {
    catch_unwind(AssertUnwindSafe(|| mcp::page_offset(id))).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_inspection_limit(id: i32) -> i32 {
    catch_unwind(AssertUnwindSafe(|| mcp::page_limit(id))).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_inspection_query_count(id: i32, include: i32) -> i32 {
    catch_unwind(AssertUnwindSafe(|| mcp::query_count(id, include))).unwrap_or(0)
}

#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn everyone_library_inspection_query(
    id: i32,
    include: i32,
    index: i32,
    out: *mut EveryoneSearchQuery,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if out.is_null() || index < 0 {
            return 0;
        }
        let Some(query) = mcp::query(id, include, index) else {
            return 0;
        };

        let mut result: EveryoneSearchQuery = unsafe { std::mem::zeroed() };
        result.component_len = copy_string(&query.component, result.component.as_mut_slice());
        result.tag_len = copy_string(&query.tag, result.tag.as_mut_slice());
        result.object_name_len = copy_string(&query.object_name, result.object_name.as_mut_slice());
        result.child_path_len = copy_string(&query.child_path, result.child_path.as_mut_slice());
        unsafe { std::ptr::write(out, result) };
        1
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_submit_inspection_result(id: i32, text: *const c_char) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(text) = c_string(text) else {
            return;
        };
        mcp::submit_result(id, &text);
    }));
}

#[repr(C)]
pub struct EveryoneRenderingSettings {
    pub shader_name_len: i32,
    pub render_queue: i32,
    pub layer: i32,
    pub sort_order: i32,
    pub shader_name: [u8; NAME_CAPACITY],
}

#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn everyone_library_rendering_settings(out: *mut EveryoneRenderingSettings) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if out.is_null() {
            return 0;
        }
        let Some(client) = CLIENT.get() else {
            return 0;
        };

        let mut result: EveryoneRenderingSettings = unsafe { std::mem::zeroed() };
        let settings = client.settings();
        result.render_queue = settings.rendering.render_queue;
        result.layer = settings.rendering.layer;
        result.sort_order = settings.rendering.sort_order;
        result.shader_name_len = copy_string(
            &settings.rendering.shader_name,
            result.shader_name.as_mut_slice(),
        );
        unsafe { std::ptr::write(out, result) };
        1
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_world_text_scale() -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        i32::from(
            crate::settings::resolved_world_text_scale() == crate::settings::WorldTextScale::Static,
        )
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn everyone_library_render_frame(
    local: *mut EveryoneRenderLocal,
    players: *mut EveryoneRenderPlayer,
    max_players: i32,
    player_count: *mut i32,
    collectibles: *mut EveryoneRenderCollectible,
    max_collectibles: i32,
    collectible_count: *mut i32,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(client) = CLIENT.get() else {
            return 0;
        };

        client.advance_render();
        let frame = crate::render::frame(client);
        let units = client.local.units_per_meter();
        let scale3 = |value: [f32; 3]| [value[0] * units, value[1] * units, value[2] * units];

        if !local.is_null() {
            let mut out: EveryoneRenderLocal = unsafe { std::mem::zeroed() };
            out.has_player = i32::from(client.local.has_transform());
            let player_position = client.local.position();
            let player_rotation = client.local.rotation();
            out.player_position = scale3([player_position.x, player_position.y, player_position.z]);
            out.player_rotation = [
                player_rotation.x,
                player_rotation.y,
                player_rotation.z,
                player_rotation.w,
            ];
            out.pet_count = frame.local_pets.len() as i32;
            for (index, pet) in frame.local_pets.iter().take(MAX_PETS).enumerate() {
                let pet_position = scale3(pet.position);
                out.pet_positions[index * 3..index * 3 + 3].copy_from_slice(&pet_position);
                out.pet_rotations[index * 4..index * 4 + 4].copy_from_slice(&pet.rotation);
            }
            if let Some((camera, projection)) = &frame.camera {
                let (forward, right, up) = crate::spatial::camera_basis(*camera);
                out.has_camera = 1;
                out.camera_position = scale3(camera.position);
                out.camera_forward = forward;
                out.camera_right = right;
                out.camera_up = up;
                out.camera_scale_x = projection[0];
                out.camera_scale_y = projection[1];
                out.camera_fov = projection[2];
            }
            unsafe { std::ptr::write(local, out) };
        }

        if !players.is_null() && !player_count.is_null() {
            let mut count = 0usize;
            for player in &frame.players {
                if count >= max_players.max(0) as usize {
                    break;
                }
                let mut out: EveryoneRenderPlayer = unsafe { std::mem::zeroed() };
                out.id = player.id;
                out.pet_count = player.pets.len() as i32;
                out.scale_signs = player.scale_signs;
                out.position = scale3(player.position);
                out.rotation = player.rotation;
                for (index, pet) in player.pets.iter().take(MAX_PETS).enumerate() {
                    let pet_position = scale3(pet.position);
                    out.pet_positions[index * 3..index * 3 + 3].copy_from_slice(&pet_position);
                    out.pet_rotations[index * 4..index * 4 + 4].copy_from_slice(&pet.rotation);
                }
                unsafe { std::ptr::write(players.add(count), out) };
                count += 1;
            }
            unsafe { *player_count = count as i32 };
        }

        if !collectible_count.is_null() {
            unsafe { *collectible_count = 0 };
        }

        if !collectibles.is_null() && !collectible_count.is_null() {
            let mut count = 0usize;
            for collectible in &frame.collectibles {
                if count >= max_collectibles.max(0) as usize {
                    break;
                }
                let mut out: EveryoneRenderCollectible = unsafe { std::mem::zeroed() };
                out.id = collectible.id;
                out.position = scale3(collectible.position);
                out.origin = collectible.origin;
                unsafe { std::ptr::write(collectibles.add(count), out) };
                count += 1;
            }
            unsafe { *collectible_count = count as i32 };
        }

        frame.players.len() as i32
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn everyone_library_poll_event(out: *mut EveryoneClientEvent) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if out.is_null() {
            return 0;
        }
        let Some(client) = CLIENT.get() else {
            return 0;
        };
        let Some(event) = client.events.pop() else {
            return 0;
        };

        let mut position = [event.position.x, event.position.y, event.position.z];
        let mut rotation = [
            event.rotation.x,
            event.rotation.y,
            event.rotation.z,
            event.rotation.w,
        ];

        let units = client.local.units_per_meter();
        if event.kind == KIND_NOTE {
            let settings = client.settings();
            let inv_units = 1.0 / units;
            let offset = settings.note.position_offset;
            position[0] += offset[0] * inv_units;
            position[1] += offset[1] * inv_units;
            position[2] += offset[2] * inv_units;
            rotation = crate::render::euler_to_quaternion(settings.note.euler_angles_offset);
        }

        let mut c_event: EveryoneClientEvent = unsafe { std::mem::zeroed() };
        c_event.kind = event.kind;
        c_event.player_id = event.player_id;
        c_event.scene = event.scene;
        c_event.origin = event.origin;
        c_event.pet_count = event.pet_count as i32;
        c_event.scale_signs = [
            i32::from(event.scale_signs.x),
            i32::from(event.scale_signs.y),
            i32::from(event.scale_signs.z),
        ];
        c_event.position = [
            position[0] * units,
            position[1] * units,
            position[2] * units,
        ];
        c_event.rotation = rotation;
        c_event.collectible_id = event.collectible_id;
        c_event.request_id = event.request_id;

        unsafe { std::ptr::write(out, c_event) };
        1
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn everyone_library_shape_box_count(shape: i32) -> i32 {
    shapes::boxes(shape).len() as i32
}

#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn everyone_library_shape_box(
    shape: i32,
    index: i32,
    out: *mut shapes::ShapeBox,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if out.is_null() || index < 0 {
            return 0;
        }
        let Some(box_) = shapes::boxes(shape).get(index as usize) else {
            return 0;
        };
        unsafe { std::ptr::write(out, *box_) };
        1
    }))
    .unwrap_or(0)
}

fn copy_string(source: &str, destination: &mut [u8]) -> i32 {
    let mut length = source.len().min(destination.len().saturating_sub(1));
    while length > 0 && !source.is_char_boundary(length) {
        length -= 1;
    }
    if let (Some(target), Some(bytes)) = (
        destination.get_mut(..length),
        source.as_bytes().get(..length),
    ) {
        target.copy_from_slice(bytes);
    }
    length as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_strings_and_truncates_on_char_boundary() {
        let mut buffer = [0u8; 5];
        // "aééé" is 7 bytes; a 5-byte buffer can hold 4 bytes, which would
        // split the third 'é' (bytes 3-4), so the copy must stop at 3 bytes.
        let length = copy_string("aééé", buffer.as_mut_slice());
        assert_eq!(length, 3);
        assert_eq!(
            buffer.get(..length as usize).unwrap_or(&buffer),
            "aé".as_bytes()
        );
    }
}

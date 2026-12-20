use super::imgui::{self, Color};
use super::imgui_ffi as raw;
use super::theme;
use crate::client::{Client, OriginTransform};
use crate::render::Frame;
use super::{ChatFilter, OverlayState};
use crate::settings::{self, WorldTextScale};
use crate::shapes::{self, ShapeBox};
use everyone_protocol::message_types::PlayerColors;
use crate::spatial;

const WORLD_TEXT_SCALE: f32 = 2.0;
const CHAT_WIDTH: f32 = 630.0;
const CHAT_MAX_HEIGHT: f32 = 200.0;
const PLAYER_NAME_TEXT_SCALE: f32 = WORLD_TEXT_SCALE * 2.0 / 3.0;
const SHAPE_MIN_DISTANCE: f32 = 0.3;
const SHAPE_MAX_DISTANCE: f32 = 30.0;
const PLAYER_LABEL_OFFSET: f32 = 0.3;
const PLAYER_NAME_FULL_SIZE_DISTANCE: f32 = 5.0;
const SHADE_AMBIENT: f32 = 0.45;
const SHADE_DIFFUSE: f32 = 0.55;
const DEG_TO_RAD: f32 = 0.017_453_292;

const CORNERS: [[f32; 3]; 8] = [
    [-0.5, -0.5, -0.5],
    [0.5, -0.5, -0.5],
    [0.5, 0.5, -0.5],
    [-0.5, 0.5, -0.5],
    [-0.5, -0.5, 0.5],
    [0.5, -0.5, 0.5],
    [0.5, 0.5, 0.5],
    [-0.5, 0.5, 0.5],
];

const FACES: [[usize; 4]; 6] = [
    [1, 2, 6, 5],
    [0, 4, 7, 3],
    [3, 7, 6, 2],
    [0, 1, 5, 4],
    [4, 5, 6, 7],
    [0, 3, 2, 1],
];

const LIGHT: [f32; 3] = [-0.4, 0.6, -0.7];

struct ViewportTransform {
    scale: f32,
    offset: [f32; 2],
}

impl ViewportTransform {
    fn fit(display_size: [f32; 2], screen_size: [f32; 2]) -> Self {
        if display_size[0] <= 0.0
            || display_size[1] <= 0.0
            || screen_size[0] <= 0.0
            || screen_size[1] <= 0.0
        {
            return Self {
                scale: 1.0,
                offset: [0.0, 0.0],
            };
        }

        let scale = (display_size[0] / screen_size[0]).min(display_size[1] / screen_size[1]);
        Self {
            scale,
            offset: [
                (display_size[0] - screen_size[0] * scale) * 0.5,
                (display_size[1] - screen_size[1] * scale) * 0.5,
            ],
        }
    }

    fn point(&self, point: [f32; 2]) -> [f32; 2] {
        [
            self.offset[0] + point[0] * self.scale,
            self.offset[1] + point[1] * self.scale,
        ]
    }

    fn size(&self, size: [f32; 2]) -> [f32; 2] {
        [size[0] * self.scale, size[1] * self.scale]
    }
}

struct Projection {
    origin: [f32; 2],
    size: [f32; 2],
    use_scale: bool,
    orthographic: bool,
    scale_x: f32,
    scale_y: f32,
    tan_half_x: f32,
    tan_half_y: f32,
}

struct ShapeInstance {
    shape: &'static [ShapeBox],
    position: [f32; 3],
    rotation: [f32; 4],
    signs: [f32; 3],
    distance: f32,
    colors: PlayerColors,
}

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
    client
        .origin_transform(origin)
        .unwrap_or(OriginTransform::IDENTITY)
        .relative_to(local_transform, position, rotation)
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn shape_visible(distance: f32) -> bool {
    (SHAPE_MIN_DISTANCE..=SHAPE_MAX_DISTANCE).contains(&distance)
}

fn shape_alpha(distance: f32) -> f32 {
    let span = SHAPE_MAX_DISTANCE - SHAPE_MIN_DISTANCE;
    if span <= 0.0 {
        return if distance <= SHAPE_MIN_DISTANCE {
            1.0
        } else {
            0.0
        };
    }
    ((SHAPE_MAX_DISTANCE - distance) / span).clamp(0.0, 1.0)
}

fn shade(color: Color, factor: f32) -> Color {
    let r = ((color & 0xFF) as f32 * factor) as u32;
    let g = (((color >> 8) & 0xFF) as f32 * factor) as u32;
    let b = (((color >> 16) & 0xFF) as f32 * factor) as u32;
    (color & 0xFF00_0000) | (b << 16) | (g << 8) | r
}

fn axis_angle(axis: [f32; 3], angle: f32) -> [f32; 4] {
    let length = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if length <= 0.0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let scale = (angle * 0.5).sin() / length;
    [
        axis[0] * scale,
        axis[1] * scale,
        axis[2] * scale,
        (angle * 0.5).cos(),
    ]
}

fn project_point(projection: &Projection, cam: [f32; 3]) -> Option<([f32; 2], f32)> {
    if projection.use_scale && projection.orthographic {
        return Some((
            [
                projection.origin[0] + projection.size[0] * 0.5 + cam[0] * projection.scale_x,
                projection.origin[1] + projection.size[1] * 0.5 - cam[1] * projection.scale_y,
            ],
            projection.scale_x,
        ));
    }

    if cam[2] <= 0.01 {
        return None;
    }

    if projection.use_scale {
        Some((
            [
                projection.origin[0]
                    + projection.size[0] * 0.5
                    + (cam[0] / cam[2]) * projection.scale_x,
                projection.origin[1] + projection.size[1] * 0.5
                    - (cam[1] / cam[2]) * projection.scale_y,
            ],
            projection.scale_x / cam[2],
        ))
    } else {
        let ndc_x = cam[0] / (cam[2] * projection.tan_half_x);
        let ndc_y = cam[1] / (cam[2] * projection.tan_half_y);
        Some((
            [
                projection.origin[0] + (ndc_x * 0.5 + 0.5) * projection.size[0],
                projection.origin[1] + (0.5 - ndc_y * 0.5) * projection.size[1],
            ],
            0.5 * projection.size[0] / (cam[2] * projection.tan_half_x),
        ))
    }
}

fn draw_backdrop_text(
    draw: *mut raw::ImDrawList,
    font: *mut raw::ImFont,
    size: f32,
    position: raw::ImVec2_c,
    tint: Color,
    text: &str,
) {
    let text_size = imgui::calc_text_size(font, size, text);
    let pad_x = size * 0.25;
    let pad_y = size * 0.15;
    imgui::add_rect_filled(
        draw,
        imgui::vec2(position.x - pad_x, position.y - pad_y),
        imgui::vec2(
            position.x + text_size.x + pad_x,
            position.y + text_size.y + pad_y,
        ),
        theme::text_backdrop(),
    );
    imgui::add_text(draw, font, size, position, tint, text);
}

#[allow(clippy::too_many_arguments)]
fn draw_shape(
    draw: *mut raw::ImDrawList,
    projection: &Projection,
    camera_position: [f32; 3],
    camera_forward: [f32; 3],
    camera_right: [f32; 3],
    camera_up: [f32; 3],
    engine_right: [f32; 3],
    engine_up: [f32; 3],
    engine_forward: [f32; 3],
    shape: &[ShapeBox],
    origin: [f32; 3],
    rotation: [f32; 4],
    signs: [f32; 3],
    alpha: f32,
    primary_color: Color,
    secondary_color: Color,
) {
    let mut order: Vec<usize> = (0..shape.len()).collect();

    let depth = |index: usize| {
        let box_ = shape[index];
        let shaped = [
            box_.position[0] * signs[0],
            box_.position[1] * signs[1],
            box_.position[2] * signs[2],
        ];
        let engine_local = [
            shaped[0] * engine_right[0] + shaped[1] * engine_up[0] + shaped[2] * engine_forward[0],
            shaped[0] * engine_right[1] + shaped[1] * engine_up[1] + shaped[2] * engine_forward[1],
            shaped[0] * engine_right[2] + shaped[1] * engine_up[2] + shaped[2] * engine_forward[2],
        ];
        let instance = spatial::rotate_vector(rotation, engine_local);
        distance(
            [
                instance[0] + origin[0],
                instance[1] + origin[1],
                instance[2] + origin[2],
            ],
            camera_position,
        )
    };
    order.sort_by(|a, b| {
        depth(*b)
            .partial_cmp(&depth(*a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for index in order {
        let box_ = shape[index];
        let mut world = [[0.0; 3]; 8];
        let mut screen = [imgui::vec2(0.0, 0.0); 8];
        let mut visible = true;

        for (i, corner) in CORNERS.iter().enumerate() {
            let local = [
                corner[0] * box_.scale[0],
                corner[1] * box_.scale[1],
                corner[2] * box_.scale[2],
            ];
            let rotated = spatial::rotate_vector(box_.rotation, local);
            let shape_local = [
                (rotated[0] + box_.position[0]) * signs[0],
                (rotated[1] + box_.position[1]) * signs[1],
                (rotated[2] + box_.position[2]) * signs[2],
            ];
            let engine_local = [
                shape_local[0] * engine_right[0]
                    + shape_local[1] * engine_up[0]
                    + shape_local[2] * engine_forward[0],
                shape_local[0] * engine_right[1]
                    + shape_local[1] * engine_up[1]
                    + shape_local[2] * engine_forward[1],
                shape_local[0] * engine_right[2]
                    + shape_local[1] * engine_up[2]
                    + shape_local[2] * engine_forward[2],
            ];
            let instance = spatial::rotate_vector(rotation, engine_local);
            world[i] = [
                instance[0] + origin[0],
                instance[1] + origin[1],
                instance[2] + origin[2],
            ];

            let dx = world[i][0] - camera_position[0];
            let dy = world[i][1] - camera_position[1];
            let dz = world[i][2] - camera_position[2];
            let cam = [
                dx * camera_right[0] + dy * camera_right[1] + dz * camera_right[2],
                dx * camera_up[0] + dy * camera_up[1] + dz * camera_up[2],
                dx * camera_forward[0] + dy * camera_forward[1] + dz * camera_forward[2],
            ];
            match project_point(projection, cam) {
                Some((position, _)) => screen[i] = imgui::vec2(position[0], position[1]),
                None => {
                    visible = false;
                    break;
                }
            }
        }

        if !visible {
            continue;
        }

        let mut center = [0.0; 3];
        for point in &world {
            center[0] += point[0];
            center[1] += point[1];
            center[2] += point[2];
        }
        center[0] *= 0.125;
        center[1] *= 0.125;
        center[2] *= 0.125;

        let alpha = (alpha * 255.0 + 0.5) as u8;
        let base = if box_.material == shapes::MATERIAL_PRIMARY {
            theme::with_alpha(primary_color, alpha)
        } else {
            theme::with_alpha(secondary_color, alpha)
        };

        for face in FACES {
            let a = world[face[0]];
            let b = world[face[1]];
            let c = world[face[2]];
            let d = world[face[3]];

            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let mut normal = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let centroid = [
                (a[0] + b[0] + c[0] + d[0]) * 0.25,
                (a[1] + b[1] + c[1] + d[1]) * 0.25,
                (a[2] + b[2] + c[2] + d[2]) * 0.25,
            ];
            let outward = [
                centroid[0] - center[0],
                centroid[1] - center[1],
                centroid[2] - center[2],
            ];
            if normal[0] * outward[0] + normal[1] * outward[1] + normal[2] * outward[2] < 0.0 {
                normal = [-normal[0], -normal[1], -normal[2]];
            }
            let to_camera = [
                camera_position[0] - centroid[0],
                camera_position[1] - centroid[1],
                camera_position[2] - centroid[2],
            ];
            if normal[0] * to_camera[0] + normal[1] * to_camera[1] + normal[2] * to_camera[2] <= 0.0
            {
                continue;
            }

            let nx = normal[0] * camera_right[0]
                + normal[1] * camera_right[1]
                + normal[2] * camera_right[2];
            let ny = normal[0] * camera_up[0] + normal[1] * camera_up[1] + normal[2] * camera_up[2];
            let nz = normal[0] * camera_forward[0]
                + normal[1] * camera_forward[1]
                + normal[2] * camera_forward[2];
            let length = (nx * nx + ny * ny + nz * nz).sqrt();
            let diffuse = if length > 0.0 {
                ((nx * LIGHT[0] + ny * LIGHT[1] + nz * LIGHT[2]) / length).max(0.0)
            } else {
                0.0
            };

            let quad = [
                screen[face[0]],
                screen[face[1]],
                screen[face[2]],
                screen[face[3]],
            ];
            imgui::add_convex_poly_filled(
                draw,
                &quad,
                shade(base, SHADE_AMBIENT + SHADE_DIFFUSE * diffuse),
            );
        }
    }
}

pub fn preview_size() -> raw::ImVec2_c {
    let scale = imgui::ui_scale();
    imgui::vec2(220.0 * scale, 260.0 * scale)
}

pub fn draw_preview(colors: PlayerColors, min: raw::ImVec2_c) {
    let size = preview_size();
    let width = size.x;
    let height = size.y;
    let draw = imgui::window_draw_list();
    let max = imgui::vec2(min.x + width, min.y + height);
    imgui::add_rect_filled(draw, min, max, 0xFF2A_2A2A);
    imgui::push_clip_rect(draw, min, max);

    let aspect = width / height;
    let tan_half_x = (35.0_f32.to_radians() * 0.5).tan();
    let tan_half_y = tan_half_x / aspect;
    let projection = Projection {
        origin: [min.x, min.y],
        size: [width, height],
        use_scale: false,
        orthographic: false,
        scale_x: 0.0,
        scale_y: 0.0,
        tan_half_x,
        tan_half_y,
    };
    draw_shape(
        draw,
        &projection,
        [0.0, 0.0, 1.2],
        [0.0, 0.0, -1.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        shapes::boxes(shapes::SHAPE_PLAYER),
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        1.0,
        crate::user_colors::color_u32(colors.primary),
        crate::user_colors::color_u32(colors.secondary),
    );
    imgui::pop_clip_rect(draw);
}

fn draw_screen_texts(frame: &Frame, startup_keys: Option<&[String]>) {
    let nearby: Vec<&str> = frame
        .notes
        .iter()
        .filter(|note| note.revealed)
        .map(|note| note.text.as_str())
        .collect();
    if nearby.is_empty() && startup_keys.is_none() {
        return;
    }

    let size = imgui::display_size();
    imgui::set_next_window_pos_pivot(
        imgui::vec2(size.x * 0.5, size.y * 0.75),
        imgui::vec2(0.5, 0.5),
    );
    imgui::begin_window(
        "##screen_texts",
        imgui::WINDOW_NO_TITLE_BAR
            | imgui::WINDOW_NO_RESIZE
            | imgui::WINDOW_NO_MOVE
            | imgui::WINDOW_NO_COLLAPSE
            | imgui::WINDOW_NO_BRING_TO_FRONT
            | imgui::WINDOW_NO_SAVED_SETTINGS
            | imgui::WINDOW_ALWAYS_AUTO_RESIZE,
    );
    for text in nearby {
        imgui::text(text);
    }
    if let Some(keys) = startup_keys {
        super::ui::draw_startup_message(keys);
    }
    imgui::end_window();
}

pub fn draw(client: &Client, frame: &Frame, startup_keys: Option<&[String]>) {
    let display_size = imgui::display_size();
    if display_size.x <= 0.0 || display_size.y <= 0.0 {
        return;
    }

    let Some((camera, projection_values)) = &frame.camera else {
        draw_screen_texts(frame, startup_keys);
        return;
    };

    let (camera_forward, camera_right, camera_up) = spatial::camera_basis(*camera);
    let camera_position = camera.position;
    let (mut camera_scale_x, mut camera_scale_y, camera_fov) = (
        projection_values[0],
        projection_values[1],
        projection_values[2],
    );

    let mut viewport_origin = [0.0, 0.0];
    let mut viewport_size = [display_size.x, display_size.y];
    if let Some(viewport) = frame.viewport
        && viewport.size[0] > 0.0
        && viewport.size[1] > 0.0
    {
        let transform = ViewportTransform::fit(
            [display_size.x, display_size.y],
            viewport.screen_size,
        );
        viewport_origin = transform.point(viewport.origin);
        viewport_size = transform.size(viewport.size);
        camera_scale_x *= transform.scale;
        camera_scale_y *= transform.scale;
    }

    let tan_half_x = (camera_fov * 0.5).tan();
    let tan_half_y = tan_half_x / (viewport_size[0] / viewport_size[1]);
    let use_scale = camera_scale_x > 0.0 && camera_scale_y > 0.0;
    let projection = Projection {
        origin: viewport_origin,
        size: viewport_size,
        use_scale,
        orthographic: use_scale && camera_fov <= 0.0,
        scale_x: camera_scale_x,
        scale_y: camera_scale_y,
        tan_half_x,
        tan_half_y,
    };

    let (engine_right, engine_up, engine_forward) = client.local.engine_axes();
    let local_origin = client.local.origin();
    let local_transform = client
        .origin_transform(local_origin)
        .unwrap_or(OriginTransform::IDENTITY);
    let world_text_static = settings::resolved_world_text_scale() == WorldTextScale::Static;
    let mut instances = Vec::new();
    let local_colors = crate::user_colors::get();

    if client.local.overlay_rendering() {
        for player in &frame.players {
            let (position, rotation) = to_local(
                client,
                local_origin,
                local_transform,
                player.origin,
                player.position,
                player.rotation,
            );
            let player_distance = distance(position, camera_position);
            if shape_visible(player_distance) {
                instances.push(ShapeInstance {
                    shape: shapes::boxes(shapes::SHAPE_PLAYER),
                    position,
                    rotation,
                    signs: [
                        player.scale_signs[0] as f32,
                        player.scale_signs[1] as f32,
                        player.scale_signs[2] as f32,
                    ],
                    distance: player_distance,
                    colors: player.colors,
                });
            }

            for pet in &player.pets {
                let (position, rotation) = to_local(
                    client,
                    local_origin,
                    local_transform,
                    player.origin,
                    pet.position,
                    pet.rotation,
                );
                let pet_distance = distance(position, camera_position);
                if shape_visible(pet_distance) {
                    instances.push(ShapeInstance {
                        shape: shapes::boxes(shapes::SHAPE_PET),
                        position,
                        rotation,
                        signs: [1.0, 1.0, 1.0],
                        distance: pet_distance,
                        colors: player.colors,
                    });
                }
            }
        }

        for note in &frame.notes {
            if note.revealed {
                continue;
            }
            let note_distance = distance(note.position, camera_position);
            if shape_visible(note_distance) {
                instances.push(ShapeInstance {
                    shape: shapes::boxes(shapes::SHAPE_NOTE_DOT),
                    position: note.position,
                    rotation: note.rotation,
                    signs: [1.0, 1.0, 1.0],
                    distance: note_distance,
                    colors: PlayerColors::DEFAULT,
                });
            }
        }

        if !frame.collectibles.is_empty() {
            let spin = imgui::time() as f32;
            let spin_right = axis_angle(engine_right, spin * 30.0 * DEG_TO_RAD);
            let spin_up = axis_angle(engine_up, spin * 50.0 * DEG_TO_RAD);
            let rotation = spatial::quaternion_multiply(spin_right, spin_up);

            for collectible in &frame.collectibles {
                let (position, _) = to_local(
                    client,
                    local_origin,
                    local_transform,
                    collectible.origin,
                    collectible.position,
                    [0.0, 0.0, 0.0, 1.0],
                );
                let distance = distance(position, camera_position);
                if shape_visible(distance) {
                    instances.push(ShapeInstance {
                        shape: shapes::boxes(shapes::SHAPE_COLLECTIBLE),
                        position,
                        rotation,
                        signs: [1.0, 1.0, 1.0],
                        distance,
                        colors: PlayerColors::DEFAULT,
                    });
                }
            }
        }

        for pet in &frame.local_pets {
            let pet_distance = distance(pet.position, camera_position);
            if shape_visible(pet_distance) {
                instances.push(ShapeInstance {
                    shape: shapes::boxes(shapes::SHAPE_PET),
                    position: pet.position,
                    rotation: pet.rotation,
                    signs: [1.0, 1.0, 1.0],
                    distance: pet_distance,
                    colors: local_colors,
                });
            }
        }
    }

    instances.sort_by(|a, b| {
        b.distance
            .partial_cmp(&a.distance)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for instance in instances {
        draw_shape(
            imgui::background_draw_list(),
            &projection,
            camera_position,
            camera_forward,
            camera_right,
            camera_up,
            engine_right,
            engine_up,
            engine_forward,
            instance.shape,
            instance.position,
            instance.rotation,
            instance.signs,
            shape_alpha(instance.distance),
            crate::user_colors::color_u32(instance.colors.primary),
            crate::user_colors::color_u32(instance.colors.secondary),
        );
    }

    for player in &frame.players {
        let name = player.name.as_str();
        if name.is_empty() {
            continue;
        }

        let (position, _) = to_local(
            client,
            local_origin,
            local_transform,
            player.origin,
            player.position,
            player.rotation,
        );
        let dx = position[0] - camera_position[0];
        let dy = position[1] - camera_position[1];
        let dz = position[2] - camera_position[2];
        let player_distance = (dx * dx + dy * dy + dz * dz).sqrt();
        if player_distance < SHAPE_MIN_DISTANCE {
            continue;
        }
        if !projection.orthographic && player_distance > SHAPE_MAX_DISTANCE {
            continue;
        }

        let cam = [
            dx * camera_right[0] + dy * camera_right[1] + dz * camera_right[2],
            dx * camera_up[0] + dy * camera_up[1] + dz * camera_up[2],
            dx * camera_forward[0] + dy * camera_forward[1] + dz * camera_forward[2],
        ];
        let Some((position, pixels_per_unit)) = project_point(&projection, cam) else {
            continue;
        };

        let full_size = world_text_static
            || projection.orthographic
            || player_distance <= PLAYER_NAME_FULL_SIZE_DISTANCE;
        let name_scale = if full_size {
            1.0
        } else {
            PLAYER_NAME_FULL_SIZE_DISTANCE / player_distance
        };
        let name_font_size = imgui::font_size() * PLAYER_NAME_TEXT_SCALE * name_scale;
        let text_size = imgui::calc_text_size(imgui::font(), name_font_size, name);
        draw_backdrop_text(
            imgui::background_draw_list(),
            imgui::font(),
            name_font_size,
            imgui::vec2(
                position[0] - text_size.x * 0.5,
                position[1] - PLAYER_LABEL_OFFSET * pixels_per_unit - text_size.y,
            ),
            theme::text(),
            name,
        );
    }

    draw_screen_texts(frame, startup_keys);
}

pub fn draw_chat(frame: &Frame, state: &mut OverlayState, main_bottom: f32) {
    if frame.chat.is_empty() {
        state.chat_marker.clear();
        return;
    }

    let filter = state.chat_filter;
    let visible = |line: &&crate::render::FrameChat| match filter {
        ChatFilter::All => true,
        ChatFilter::Chat => line.system.is_none(),
        ChatFilter::System => line.system.is_some(),
    };
    let marker = frame
        .chat
        .iter()
        .rev()
        .find(visible)
        .map(|line| format!("{:?}:{}: {}", filter, line.player_name, line.text))
        .unwrap_or_default();
    let scroll_to_bottom = marker != state.chat_marker;
    state.chat_marker = marker;

    let display_size = imgui::display_size();
    let scale = imgui::ui_scale();
    let margin = theme::window_margin();
    let width = CHAT_WIDTH * scale;
    let available = (display_size.y - margin - main_bottom - margin).max(1.0);
    let max_height = available.min(CHAT_MAX_HEIGHT * scale);
    imgui::set_next_window_pos_pivot(
        imgui::vec2(margin, display_size.y - margin),
        imgui::vec2(0.0, 1.0),
    );
    imgui::set_next_window_size(imgui::vec2(width, max_height));
    imgui::begin_window(
        "##chat",
        imgui::WINDOW_NO_TITLE_BAR
            | imgui::WINDOW_NO_RESIZE
            | imgui::WINDOW_NO_MOVE
            | imgui::WINDOW_NO_COLLAPSE
            | imgui::WINDOW_NO_BRING_TO_FRONT
            | imgui::WINDOW_NO_SAVED_SETTINGS,
    );

    if imgui::begin_tab_bar("##chat_filter") {
        for (value, label) in [
            (ChatFilter::All, "All"),
            (ChatFilter::Chat, "Chat"),
            (ChatFilter::System, "System"),
        ] {
            if imgui::begin_tab_item(label, 0) {
                state.chat_filter = value;
                imgui::end_tab_item();
            }
        }
        imgui::end_tab_bar();
    }

    if imgui::begin_child("##chat_lines", imgui::vec2(0.0, 0.0), 0) {
        for line in frame.chat.iter().filter(visible) {
            let tint = match line.system {
                Some(crate::client::SystemMessageKind::Info) => theme::text_disabled(),
                Some(crate::client::SystemMessageKind::Error) => theme::ERROR,
                Some(crate::client::SystemMessageKind::Success) => theme::SUCCESS,
                None => theme::text(),
            };
            let text = format!("{}: {}", line.player_name, line.text);
            imgui::text_colored_wrapped(tint, &text);
        }
        if scroll_to_bottom {
            imgui::scroll_here_y(1.0);
        }
    }
    imgui::end_child();

    imgui::end_window();
}

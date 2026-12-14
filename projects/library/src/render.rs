use std::time::{Duration, Instant};

use crate::client::{Client, OriginTransform, PetRender, SystemMessageKind};
use crate::spatial::{Transform, quaternion_multiply, rotate_vector};

const SMOOTH_TIME: f32 = 0.2;
const IDLE_TIMEOUT: f32 = 1.0;
const PET_OFFSET: f32 = 0.2;
const PET_MIN_DISTANCE: f32 = 1.0;
const PET_SPEED: f32 = 1.0;
const PET_FOLLOW_MIN_DISTANCE: f32 = 0.65;
const PET_FOLLOW_SPEED: f32 = 1.6;
const PET_ROTATION_SPEED: f32 = 3.0;
pub const NOTE_REVEAL_DISTANCE: f32 = 1.0;
pub const CHAT_TAG_DURATION: Duration = Duration::from_secs(10);
pub const CHAT_DISPLAY_LINES: usize = 50;

pub struct FramePlayer {
    pub id: i32,
    pub name: String,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub origin: i32,
    pub scale_signs: [i32; 3],
    pub pets: Vec<PetRender>,
}

pub struct FrameCollectible {
    pub id: i32,
    pub position: [f32; 3],
    pub origin: i32,
}

pub struct FrameNote {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub text: String,
    pub revealed: bool,
}

pub struct FrameChat {
    pub player_name: String,
    pub text: String,
    pub system: Option<SystemMessageKind>,
}

pub struct Frame {
    pub camera: Option<(Transform, [f32; 3])>,
    pub viewport: Option<[f32; 6]>,
    pub players: Vec<FramePlayer>,
    pub local_pets: Vec<PetRender>,
    pub notes: Vec<FrameNote>,
    pub collectibles: Vec<FrameCollectible>,
    pub chat: Vec<FrameChat>,
    pub own_chat: Vec<String>,
}

pub fn advance(client: &Client) {
    let dt = {
        let mut last = client
            .render_clock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = Instant::now();
        let dt = now.duration_since(*last).as_secs_f32();
        *last = now;
        dt.clamp(0.0, 0.1)
    };

    advance_players(client, dt);
    crate::debug::advance(client);
    advance_pets(client, dt);
}

fn advance_players(client: &Client, dt: f32) {
    let mut players = client
        .players
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let weight = 1.0 - (-dt / SMOOTH_TIME).exp();

    for player in players.values_mut() {
        player.idle += dt;

        let target_position = [player.position.x, player.position.y, player.position.z];
        let target_rotation = [
            player.rotation.x,
            player.rotation.y,
            player.rotation.z,
            player.rotation.w,
        ];

        if !player.seeded {
            player.render_position = target_position;
            player.render_rotation = target_rotation;
            player.seeded = true;
            continue;
        }

        for (axis, target) in target_position.iter().enumerate() {
            player.render_position[axis] += (*target - player.render_position[axis]) * weight;
        }
        player.render_rotation = nlerp(player.render_rotation, target_rotation, weight);
    }
}

fn advance_pets(client: &Client, dt: f32) {
    let settings = client.settings();
    let (right_axis, up_axis, forward_axis) = client.local.engine_axes();
    let up = up_axis;
    let local_pet_count = client.local_pet_count() as usize;
    let players = client.players();

    let mut pets = client
        .pets
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    pets.retain(|id, _| {
        if *id == -1 {
            return local_pet_count > 0;
        }
        players
            .iter()
            .any(|player| player.id == *id && player.pet_count > 0 && player.idle <= IDLE_TIMEOUT)
    });

    for player in &players {
        if player.pet_count == 0 || player.idle > IDLE_TIMEOUT {
            continue;
        }
        let owner = player.render_position;
        let count = (player.pet_count as usize).min(everyone_protocol::MAX_PETS);
        let pets = pets.entry(player.id).or_insert_with(|| {
            vec![
                PetRender {
                    position: owner,
                    rotation: [0.0, 0.0, 0.0, 1.0],
                };
                count
            ]
        });
        step_pet_chain(
            pets,
            owner,
            count,
            up,
            right_axis,
            up_axis,
            forward_axis,
            dt,
        );
    }

    if local_pet_count > 0 && client.local.has_transform() {
        let position = client.local.position();
        let rotation = client.local.rotation();
        let owner = offset_position(
            [position.x, position.y, position.z],
            [rotation.x, rotation.y, rotation.z, rotation.w],
            settings.remote_player.position_offset,
            1.0 / client.local.units_per_meter(),
        );
        let count = local_pet_count.min(everyone_protocol::MAX_PETS);
        let pets = pets.entry(-1).or_insert_with(|| {
            vec![
                PetRender {
                    position: owner,
                    rotation: [0.0, 0.0, 0.0, 1.0],
                };
                count
            ]
        });
        step_pet_chain(
            pets,
            owner,
            count,
            up,
            right_axis,
            up_axis,
            forward_axis,
            dt,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn step_pet_chain(
    pets: &mut Vec<PetRender>,
    owner: [f32; 3],
    count: usize,
    up: [f32; 3],
    right_axis: [f32; 3],
    up_axis: [f32; 3],
    forward_axis: [f32; 3],
    dt: f32,
) {
    if pets.len() < count {
        pets.resize(
            count,
            PetRender {
                position: owner,
                rotation: [0.0, 0.0, 0.0, 1.0],
            },
        );
    }
    pets.truncate(count);

    for index in 0..count {
        let (follow, min_distance, speed, offset) = if index == 0 {
            (owner, PET_MIN_DISTANCE, PET_SPEED, true)
        } else {
            (
                pets[index - 1].position,
                PET_FOLLOW_MIN_DISTANCE,
                PET_FOLLOW_SPEED,
                false,
            )
        };
        pets[index] = pet_step(
            pets[index],
            follow,
            owner,
            min_distance,
            speed,
            offset,
            up,
            right_axis,
            up_axis,
            forward_axis,
            dt,
        );
    }
}

pub fn frame(client: &Client) -> Frame {
    let settings = client.settings();
    let camera = client.local.camera().map(|(transform, projection)| {
        (
            Transform {
                position: transform.position,
                rotation: [0.0, 0.0, 0.0, 1.0],
                right_axis: transform.right_axis,
                forward_axis: transform.forward_axis,
                up_axis: transform.up_axis,
            },
            projection,
        )
    });
    let viewport = camera
        .as_ref()
        .and_then(|_| client.local.camera_viewport());

    let players = client.players();
    let chat = client.chat();
    let pets = client
        .pets
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();

    let inv_units = 1.0 / client.local.units_per_meter();
    let remote_offset = settings.remote_player.position_offset;
    let remote_euler = settings.remote_player.euler_angles_offset;
    let note_offset = settings.note.position_offset;
    let note_euler = settings.note.euler_angles_offset;

    let frame_players = players
        .iter()
        .filter(|player| player.idle <= IDLE_TIMEOUT)
        .map(|player| {
            let (position, rotation) = apply_offset(
                player.render_position,
                player.render_rotation,
                remote_offset,
                remote_euler,
                inv_units,
            );
            let pet_offset = offset_delta(player.render_rotation, remote_offset, inv_units);
            let pets = pets
                .get(&player.id)
                .map(|pets| {
                    pets.iter()
                        .take(player.pet_count as usize)
                        .map(|pet| PetRender {
                            position: add(pet.position, pet_offset),
                            rotation: pet.rotation,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let name = chat
                .iter()
                .rev()
                .find(|message| {
                    message.system.is_none()
                        && message.player_name == player.name
                        && message.received_at.elapsed() < CHAT_TAG_DURATION
                })
                .map_or_else(
                    || player.name.clone(),
                    |message| format!("{}: {}", player.name, message.text),
                );
            FramePlayer {
                id: player.id,
                name,
                position,
                rotation,
                origin: player.origin,
                scale_signs: [
                    i32::from(player.scale_signs.x),
                    i32::from(player.scale_signs.y),
                    i32::from(player.scale_signs.z),
                ],
                pets,
            }
        })
        .collect();

    let local_pets = pets.get(&-1).cloned().unwrap_or_default();

    let listener_position = client
        .local
        .listener_transform()
        .map(|transform| transform.position)
        .unwrap_or_else(|| {
            let position = client.local.position();
            [position.x, position.y, position.z]
        });

    let local_origin = client.local.origin();
    let local_transform = client
        .origin_transform(local_origin)
        .unwrap_or(OriginTransform::IDENTITY);

    let notes = client
        .notes()
        .into_iter()
        .map(|note| {
            let note_transform = client
                .origin_transform(note.origin)
                .unwrap_or(OriginTransform::IDENTITY);
            let (world_position, world_rotation) = note_transform.local_to_world(
                [note.position.x, note.position.y, note.position.z],
                [0.0, 0.0, 0.0, 1.0],
            );
            let (mut position, rotation) =
                local_transform.world_to_local(world_position, world_rotation);
            position[0] += note_offset[0] * inv_units;
            position[1] += note_offset[1] * inv_units;
            position[2] += note_offset[2] * inv_units;
            let dx = position[0] - listener_position[0];
            let dy = position[1] - listener_position[1];
            let dz = position[2] - listener_position[2];
            let distance = (dx * dx + dy * dy + dz * dz).sqrt();
            FrameNote {
                position,
                rotation: quaternion_multiply(rotation, euler_to_quaternion(note_euler)),
                text: note.text,
                revealed: distance < NOTE_REVEAL_DISTANCE,
            }
        })
        .collect();

    let collectibles = client
        .collectibles()
        .into_iter()
        .map(|collectible| FrameCollectible {
            id: collectible.id,
            position: [
                collectible.position.x,
                collectible.position.y,
                collectible.position.z,
            ],
            origin: collectible.origin,
        })
        .collect();

    let chat_start = chat.len().saturating_sub(CHAT_DISPLAY_LINES);
    let mut own_chat: Vec<String> = chat
        .iter()
        .filter(|message| message.is_self && message.received_at.elapsed() < CHAT_TAG_DURATION)
        .map(|message| format!("{}: {}", message.player_name, message.text))
        .collect();
    if own_chat.len() > CHAT_DISPLAY_LINES {
        own_chat.drain(..own_chat.len() - CHAT_DISPLAY_LINES);
    }
    let chat = chat
        .into_iter()
        .skip(chat_start)
        .map(|message| FrameChat {
            player_name: message.player_name,
            text: message.text,
            system: message.system,
        })
        .collect();

    Frame {
        camera,
        viewport,
        players: frame_players,
        local_pets,
        notes,
        collectibles,
        chat,
        own_chat,
    }
}

fn nlerp(from: [f32; 4], to: [f32; 4], weight: f32) -> [f32; 4] {
    let dot = from[0] * to[0] + from[1] * to[1] + from[2] * to[2] + from[3] * to[3];
    let target = if dot < 0.0 {
        [-to[0], -to[1], -to[2], -to[3]]
    } else {
        to
    };

    let mut result = [0.0; 4];
    for index in 0..4 {
        result[index] = from[index] + (target[index] - from[index]) * weight;
    }

    let length = (result[0] * result[0]
        + result[1] * result[1]
        + result[2] * result[2]
        + result[3] * result[3])
        .sqrt();
    if length <= f32::EPSILON {
        return [0.0, 0.0, 0.0, 1.0];
    }

    [
        result[0] / length,
        result[1] / length,
        result[2] / length,
        result[3] / length,
    ]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn offset_delta(rotation: [f32; 4], offset: [f32; 3], inv_units: f32) -> [f32; 3] {
    rotate_vector(
        rotation,
        [
            offset[0] * inv_units,
            offset[1] * inv_units,
            offset[2] * inv_units,
        ],
    )
}

fn offset_position(
    position: [f32; 3],
    rotation: [f32; 4],
    offset: [f32; 3],
    inv_units: f32,
) -> [f32; 3] {
    add(position, offset_delta(rotation, offset, inv_units))
}

fn apply_offset(
    position: [f32; 3],
    rotation: [f32; 4],
    offset: [f32; 3],
    euler: [f32; 3],
    inv_units: f32,
) -> ([f32; 3], [f32; 4]) {
    (
        offset_position(position, rotation, offset, inv_units),
        quaternion_multiply(rotation, euler_to_quaternion(euler)),
    )
}

pub(crate) fn euler_to_quaternion(euler: [f32; 3]) -> [f32; 4] {
    let to_radians = std::f32::consts::PI / 180.0;
    let (half_x, half_y, half_z) = (
        euler[0] * to_radians * 0.5,
        euler[1] * to_radians * 0.5,
        euler[2] * to_radians * 0.5,
    );
    let (sin_x, cos_x) = half_x.sin_cos();
    let (sin_y, cos_y) = half_y.sin_cos();
    let (sin_z, cos_z) = half_z.sin_cos();

    quaternion_multiply(
        quaternion_multiply([0.0, sin_y, 0.0, cos_y], [sin_x, 0.0, 0.0, cos_x]),
        [0.0, 0.0, sin_z, cos_z],
    )
}

#[allow(clippy::too_many_arguments)]
fn pet_step(
    current: PetRender,
    follow: [f32; 3],
    look: [f32; 3],
    min_distance: f32,
    speed: f32,
    offset: bool,
    up: [f32; 3],
    right_axis: [f32; 3],
    up_axis: [f32; 3],
    forward_axis: [f32; 3],
    dt: f32,
) -> PetRender {
    let offset_amount = if offset { PET_OFFSET } else { 0.0 };
    let center = [
        follow[0] - up[0] * offset_amount,
        follow[1] - up[1] * offset_amount,
        follow[2] - up[2] * offset_amount,
    ];
    let target = closest_point_on_circle(current.position, center, up, min_distance);
    let factor = (speed * dt).clamp(0.0, 1.0);
    let position = [
        current.position[0] + (target[0] - current.position[0]) * factor,
        current.position[1] + (target[1] - current.position[1]) * factor,
        current.position[2] + (target[2] - current.position[2]) * factor,
    ];

    let forward = [
        look[0] - position[0],
        look[1] - position[1],
        look[2] - position[2],
    ];
    let rotation = if forward[0] * forward[0] + forward[1] * forward[1] + forward[2] * forward[2]
        > 0.0001
    {
        let target = crate::spatial::look_rotation(forward, up, right_axis, up_axis, forward_axis);
        nlerp(
            current.rotation,
            target,
            (PET_ROTATION_SPEED * dt).clamp(0.0, 1.0),
        )
    } else {
        current.rotation
    };

    PetRender { position, rotation }
}

fn closest_point_on_circle(
    point: [f32; 3],
    center: [f32; 3],
    normal: [f32; 3],
    radius: f32,
) -> [f32; 3] {
    let translated = [
        point[0] - center[0],
        point[1] - center[1],
        point[2] - center[2],
    ];
    let dot = normal[0] * translated[0] + normal[1] * translated[1] + normal[2] * translated[2];
    let mut projected = [
        translated[0] - normal[0] * dot,
        translated[1] - normal[1] * dot,
        translated[2] - normal[2] * dot,
    ];
    let mut length =
        (projected[0] * projected[0] + projected[1] * projected[1] + projected[2] * projected[2])
            .sqrt();
    if length <= f32::EPSILON {
        projected = if normal[0].abs() < normal[1].abs() {
            [normal[1], -normal[0], 0.0]
        } else {
            [0.0, normal[2], -normal[1]]
        };
        length = (projected[0] * projected[0]
            + projected[1] * projected[1]
            + projected[2] * projected[2])
            .sqrt();
        if length <= f32::EPSILON {
            return center;
        }
    }

    [
        center[0] + projected[0] / length * radius,
        center[1] + projected[1] / length * radius,
        center[2] + projected[2] / length * radius,
    ]
}

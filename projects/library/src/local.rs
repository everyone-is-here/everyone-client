

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};

use everyone_protocol::message_types::{Bool3, Quaternion, Vector3};

use crate::spatial::Transform;

pub const LISTENER_PLAYER: i32 = 0;
pub const LISTENER_CAMERA: i32 = 1;

#[derive(Clone, Copy)]
pub struct CameraViewport {
    pub origin: [f32; 2],
    pub size: [f32; 2],
    pub screen_size: [f32; 2],
}

pub fn origin_id(path: &str) -> i32 {
    let mut hash: u32 = 2_166_136_261;
    for byte in path.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash as i32
}

pub struct LocalState {
    engine_units_per_meter: AtomicU32,
    base_scale: AtomicU32,
    basis_forward: [AtomicU32; 3],
    basis_right: [AtomicU32; 3],
    basis_up: [AtomicU32; 3],

    player_position: [AtomicU32; 3],
    player_rotation: [AtomicU32; 4],
    has_player: AtomicBool,

    camera_position: [AtomicU32; 3],
    camera_rotation: [AtomicU32; 4],
    camera_scale_x: AtomicU32,
    camera_scale_y: AtomicU32,
    camera_fov: AtomicU32,
    camera_viewport: [AtomicU32; 6],
    has_camera_viewport: AtomicBool,
    has_camera: AtomicBool,
    overlay_rendering: AtomicBool,

    listener_source: AtomicI32,

    scene: AtomicI32,
    has_scene: AtomicBool,
    origin: AtomicI32,
    scale_signs: [AtomicBool; 3],
}

fn store3(slots: &[AtomicU32; 3], value: [f32; 3]) {
    for (slot, value) in slots.iter().zip(value) {
        slot.store(value.to_bits(), Ordering::Relaxed);
    }
}

fn load3(slots: &[AtomicU32; 3]) -> [f32; 3] {
    [
        f32::from_bits(slots[0].load(Ordering::Relaxed)),
        f32::from_bits(slots[1].load(Ordering::Relaxed)),
        f32::from_bits(slots[2].load(Ordering::Relaxed)),
    ]
}

impl LocalState {
    pub const fn new() -> Self {
        Self {
            engine_units_per_meter: AtomicU32::new(1.0_f32.to_bits()),
            base_scale: AtomicU32::new(1.0_f32.to_bits()),
            basis_forward: [
                AtomicU32::new(0.0_f32.to_bits()),
                AtomicU32::new(0.0_f32.to_bits()),
                AtomicU32::new(1.0_f32.to_bits()),
            ],
            basis_right: [
                AtomicU32::new(1.0_f32.to_bits()),
                AtomicU32::new(0.0_f32.to_bits()),
                AtomicU32::new(0.0_f32.to_bits()),
            ],
            basis_up: [
                AtomicU32::new(0.0_f32.to_bits()),
                AtomicU32::new(1.0_f32.to_bits()),
                AtomicU32::new(0.0_f32.to_bits()),
            ],
            player_position: [const { AtomicU32::new(0) }; 3],
            player_rotation: [const { AtomicU32::new(0) }; 4],
            has_player: AtomicBool::new(false),
            camera_position: [const { AtomicU32::new(0) }; 3],
            camera_rotation: [const { AtomicU32::new(0) }; 4],
            camera_scale_x: AtomicU32::new(0),
            camera_scale_y: AtomicU32::new(0),
            camera_fov: AtomicU32::new(0),
            camera_viewport: [const { AtomicU32::new(0) }; 6],
            has_camera_viewport: AtomicBool::new(false),
            has_camera: AtomicBool::new(false),
            overlay_rendering: AtomicBool::new(false),
            listener_source: AtomicI32::new(LISTENER_PLAYER),
            scene: AtomicI32::new(-1),
            has_scene: AtomicBool::new(false),
            origin: AtomicI32::new(0),
            scale_signs: [const { AtomicBool::new(false) }; 3],
        }
    }

    pub fn set_engine_space(
        &self,
        units_per_meter: f32,
        right: [f32; 3],
        forward: [f32; 3],
        up: [f32; 3],
    ) {
        let units = if units_per_meter.abs() <= f32::EPSILON {
            1.0
        } else {
            units_per_meter
        };
        self.engine_units_per_meter
            .store(units.to_bits(), Ordering::Relaxed);
        store3(&self.basis_right, right);
        store3(&self.basis_forward, forward);
        store3(&self.basis_up, up);
    }

    pub fn set_base_scale(&self, scale: f32) {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        self.base_scale.store(scale.to_bits(), Ordering::Relaxed);
    }

    pub fn base_scale(&self) -> f32 {
        f32::from_bits(self.base_scale.load(Ordering::Relaxed))
    }

    pub fn engine_axes(&self) -> ([f32; 3], [f32; 3], [f32; 3]) {
        (
            load3(&self.basis_right),
            load3(&self.basis_up),
            load3(&self.basis_forward),
        )
    }

    pub fn units_per_meter(&self) -> f32 {
        f32::from_bits(self.engine_units_per_meter.load(Ordering::Relaxed)) * self.base_scale()
    }

    pub fn set_player_pose(&self, position: Vector3, rotation: Quaternion) {
        let inv = 1.0 / self.units_per_meter();
        store3(
            &self.player_position,
            [position.x * inv, position.y * inv, position.z * inv],
        );
        for (slot, value) in self
            .player_rotation
            .iter()
            .zip([rotation.x, rotation.y, rotation.z, rotation.w])
        {
            slot.store(value.to_bits(), Ordering::Relaxed);
        }
        self.has_player.store(true, Ordering::Release);
    }

    pub fn set_camera(
        &self,
        position: Vector3,
        rotation: Quaternion,
        scale_x: f32,
        scale_y: f32,
        fov: f32,
        viewport: CameraViewport,
    ) {
        let units = self.units_per_meter();
        let inv = 1.0 / units;
        store3(
            &self.camera_position,
            [position.x * inv, position.y * inv, position.z * inv],
        );
        for (slot, value) in self
            .camera_rotation
            .iter()
            .zip([rotation.x, rotation.y, rotation.z, rotation.w])
        {
            slot.store(value.to_bits(), Ordering::Relaxed);
        }

        let scale_units = if fov <= 0.0 { units } else { 1.0 };
        self.camera_scale_x
            .store((scale_x * scale_units).to_bits(), Ordering::Relaxed);
        self.camera_scale_y
            .store((scale_y * scale_units).to_bits(), Ordering::Relaxed);
        self.camera_fov.store(fov.to_bits(), Ordering::Relaxed);

        for (slot, value) in self.camera_viewport.iter().zip([
            viewport.origin[0],
            viewport.origin[1],
            viewport.size[0],
            viewport.size[1],
            viewport.screen_size[0],
            viewport.screen_size[1],
        ]) {
            slot.store(value.to_bits(), Ordering::Relaxed);
        }
        self.has_camera_viewport.store(
            viewport.size[0] > 0.0
                && viewport.size[1] > 0.0
                && viewport.screen_size[0] > 0.0
                && viewport.screen_size[1] > 0.0,
            Ordering::Relaxed,
        );
        self.has_camera.store(true, Ordering::Release);
    }

    pub fn camera_viewport(&self) -> Option<CameraViewport> {
        self.has_camera_viewport.load(Ordering::Acquire).then(|| {
            let value = |index: usize| {
                f32::from_bits(self.camera_viewport[index].load(Ordering::Relaxed))
            };
            CameraViewport {
                origin: [value(0), value(1)],
                size: [value(2), value(3)],
                screen_size: [value(4), value(5)],
            }
        })
    }

    pub fn set_overlay_rendering(&self, enabled: bool) {
        self.overlay_rendering.store(enabled, Ordering::Relaxed);
    }

    pub fn overlay_rendering(&self) -> bool {
        self.overlay_rendering.load(Ordering::Relaxed)
    }

    pub fn set_listener_source(&self, source: i32) {
        let clamped = if source == LISTENER_CAMERA {
            LISTENER_CAMERA
        } else {
            LISTENER_PLAYER
        };
        self.listener_source.store(clamped, Ordering::Relaxed);
    }

    pub fn listener_source(&self) -> i32 {
        self.listener_source.load(Ordering::Relaxed)
    }

    fn world_axes(&self, rotation: [f32; 4]) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let transform = Transform {
            position: [0.0; 3],
            rotation,
            right_axis: load3(&self.basis_right),
            forward_axis: load3(&self.basis_forward),
            up_axis: load3(&self.basis_up),
        };
        crate::spatial::camera_basis(transform)
    }

    pub fn camera(&self) -> Option<(Transform, [f32; 3])> {
        if !self.has_camera.load(Ordering::Acquire) {
            return None;
        }

        Some((
            self.camera_transform(),
            [
                f32::from_bits(self.camera_scale_x.load(Ordering::Relaxed)),
                f32::from_bits(self.camera_scale_y.load(Ordering::Relaxed)),
                f32::from_bits(self.camera_fov.load(Ordering::Relaxed)),
            ],
        ))
    }

    fn rotation_array(&self, slots: &[AtomicU32; 4]) -> [f32; 4] {
        [
            f32::from_bits(slots[0].load(Ordering::Relaxed)),
            f32::from_bits(slots[1].load(Ordering::Relaxed)),
            f32::from_bits(slots[2].load(Ordering::Relaxed)),
            f32::from_bits(slots[3].load(Ordering::Relaxed)),
        ]
    }

    fn player_transform(&self) -> Transform {
        let (forward, right, up) = self.world_axes(self.rotation_array(&self.player_rotation));
        Transform {
            position: load3(&self.player_position),
            rotation: [0.0, 0.0, 0.0, 1.0],
            right_axis: right,
            forward_axis: forward,
            up_axis: up,
        }
    }

    fn camera_transform(&self) -> Transform {
        let (forward, right, up) = self.world_axes(self.rotation_array(&self.camera_rotation));
        Transform {
            position: load3(&self.camera_position),
            rotation: [0.0, 0.0, 0.0, 1.0],
            right_axis: right,
            forward_axis: forward,
            up_axis: up,
        }
    }

    pub fn listener_transform(&self) -> Option<Transform> {
        if self.listener_source() == LISTENER_CAMERA && self.has_camera.load(Ordering::Acquire) {
            return Some(self.camera_transform());
        }

        if !self.has_player.load(Ordering::Acquire) {
            return None;
        }
        Some(self.player_transform())
    }

    pub fn set_scene(&self, scene: i32, origin: i32, scale_signs: Bool3) {
        self.scene.store(scene, Ordering::Relaxed);
        self.has_scene.store(true, Ordering::Release);
        self.origin.store(origin, Ordering::Relaxed);
        for (slot, value) in
            self.scale_signs
                .iter()
                .zip([scale_signs.x, scale_signs.y, scale_signs.z])
        {
            slot.store(value, Ordering::Relaxed);
        }
    }

    pub fn has_transform(&self) -> bool {
        self.has_player.load(Ordering::Acquire)
    }

    pub fn scene(&self) -> i32 {
        self.scene.load(Ordering::Relaxed)
    }

    pub fn has_scene(&self) -> bool {
        self.has_scene.load(Ordering::Acquire)
    }

    pub fn origin(&self) -> i32 {
        self.origin.load(Ordering::Relaxed)
    }

    pub fn scale_signs(&self) -> Bool3 {
        Bool3 {
            x: self.scale_signs[0].load(Ordering::Relaxed),
            y: self.scale_signs[1].load(Ordering::Relaxed),
            z: self.scale_signs[2].load(Ordering::Relaxed),
        }
    }

    pub fn position(&self) -> Vector3 {
        Vector3 {
            x: f32::from_bits(self.player_position[0].load(Ordering::Relaxed)),
            y: f32::from_bits(self.player_position[1].load(Ordering::Relaxed)),
            z: f32::from_bits(self.player_position[2].load(Ordering::Relaxed)),
        }
    }

    pub fn rotation(&self) -> Quaternion {
        let rotation = self.rotation_array(&self.player_rotation);
        Quaternion {
            x: rotation[0],
            y: rotation[1],
            z: rotation[2],
            w: rotation[3],
        }
    }
}

impl Default for LocalState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity_rotation() -> Quaternion {
        Quaternion {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            w: 1.0,
        }
    }

    #[test]
    fn roundtrips_player_and_camera_poses() {
        let state = LocalState::new();
        assert!(state.listener_transform().is_none());

        state.set_player_pose(
            Vector3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            identity_rotation(),
        );
        state.set_camera(
            Vector3 {
                x: 4.0,
                y: 5.0,
                z: 6.0,
            },
            identity_rotation(),
            10.0,
            20.0,
            1.5,
            CameraViewport {
                origin: [0.0, 0.0],
                size: [1280.0, 720.0],
                screen_size: [1280.0, 720.0],
            },
        );
        state.set_scene(
            7,
            9,
            Bool3 {
                x: true,
                y: false,
                z: true,
            },
        );

        let player = state.listener_transform().expect("player listener");
        assert_eq!(player.position, [1.0, 2.0, 3.0]);
        assert_eq!(player.right_axis, [1.0, 0.0, 0.0]);
        assert_eq!(player.forward_axis, [0.0, 0.0, 1.0]);

        state.set_listener_source(LISTENER_CAMERA);
        let camera = state.listener_transform().expect("camera listener");
        assert_eq!(camera.position, [4.0, 5.0, 6.0]);

        let (_, projection) = state.camera().expect("camera");
        assert_eq!(projection, [10.0, 20.0, 1.5]);
        assert!(!state.overlay_rendering());
        state.set_overlay_rendering(true);
        assert!(state.overlay_rendering());

        assert_eq!(state.scene(), 7);
        assert!(state.has_scene());
        assert_eq!(state.origin(), 9);
        assert!(state.scale_signs().x);
        assert!(!state.scale_signs().y);
        assert!(state.scale_signs().z);
        assert_eq!(state.rotation().w, 1.0);
    }

    #[test]
    fn scales_positions_and_rotates_axes() {
        let state = LocalState::new();
        state.set_engine_space(100.0, [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        state.set_player_pose(
            Vector3 {
                x: 100.0,
                y: 200.0,
                z: 300.0,
            },
            identity_rotation(),
        );

        let player = state.listener_transform().expect("player listener");
        assert_eq!(player.position, [1.0, 2.0, 3.0]);
        assert_eq!(player.right_axis, [0.0, 1.0, 0.0]);
        assert_eq!(player.forward_axis, [1.0, 0.0, 0.0]);
    }

    #[test]
    fn converts_orthographic_camera_scale_to_metres() {
        let state = LocalState::new();
        state.set_base_scale(2.0);
        state.set_camera(
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            identity_rotation(),
            10.0,
            20.0,
            0.0,
            CameraViewport {
                origin: [0.0, 0.0],
                size: [1280.0, 720.0],
                screen_size: [1280.0, 720.0],
            },
        );

        let (_, projection) = state.camera().expect("camera");
        assert_eq!(projection, [20.0, 40.0, 0.0]);
    }
}

// Engine-agnostic spatialization: the mod supplies the listener transform and
// the local axes that point right (+X in Unity/Godot, +Y in Unreal) and forward
// (+Z in Unity, -Z in Godot, +X in Unreal), so the library never assumes an
// engine basis or does euler decomposition.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub right_axis: [f32; 3],
    pub forward_axis: [f32; 3],
    pub up_axis: [f32; 3],
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            right_axis: [1.0, 0.0, 0.0],
            // Unity's forward; Godot and Unreal override it.
            forward_axis: [0.0, 0.0, 1.0],
            up_axis: [0.0, 1.0, 0.0],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SpatialConfig {
    pub min_distance: f32,
    pub max_distance: f32,
}

impl Default for SpatialConfig {
    fn default() -> Self {
        Self {
            min_distance: 1.0,
            max_distance: 30.0,
        }
    }
}

/// Distance between listener and source.
pub fn distance(listener: Transform, source_position: [f32; 3]) -> f32 {
    length([
        source_position[0] - listener.position[0],
        source_position[1] - listener.position[1],
        source_position[2] - listener.position[2],
    ])
}

/// Linear distance attenuation applied to the HRTF output.
pub fn distance_gain(distance: f32, config: &SpatialConfig) -> f32 {
    if distance <= config.min_distance {
        1.0
    } else {
        ((config.max_distance - distance) / (config.max_distance - config.min_distance))
            .clamp(0.0, 1.0)
    }
}

/// Unit vector from `source_position` to the listener, in the listener's head
/// frame (HRTF convention: +X right, +Y up, +Z forward). This is what the HRTF
/// renderer consumes, so it only needs positions and orientations.
///
/// The X component is negated to match Fyrox's reference integration: the HRTF
/// sphere puts a source on the right ear at +X, which corresponds to the
/// negated world right axis here (the renderer's basis uses
/// `[up.cross(look), up, look]`).
pub fn head_relative(listener: Transform, source_position: [f32; 3]) -> [f32; 3] {
    let to_listener = [
        listener.position[0] - source_position[0],
        listener.position[1] - source_position[1],
        listener.position[2] - source_position[2],
    ];

    let rotation = normalize_quaternion(listener.rotation);
    let right = normalize_or(
        rotate_vector(rotation, listener.right_axis),
        [1.0, 0.0, 0.0],
    );
    let forward = normalize_or(
        rotate_vector(rotation, listener.forward_axis),
        [0.0, 0.0, 1.0],
    );
    // Right-handed head frame: up = forward x right.
    let up = normalize_or(cross(forward, right), [0.0, 1.0, 0.0]);

    normalize_or(
        [
            -dot(right, to_listener),
            dot(up, to_listener),
            dot(forward, to_listener),
        ],
        [0.0, 0.0, 1.0],
    )
}

/// World-space camera basis (forward, right, up) for the local listener.
/// Used to project remote players to the screen in the overlay.
pub fn camera_basis(listener: Transform) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let rotation = normalize_quaternion(listener.rotation);
    let right = normalize_or(
        rotate_vector(rotation, listener.right_axis),
        [1.0, 0.0, 0.0],
    );
    let forward = normalize_or(
        rotate_vector(rotation, listener.forward_axis),
        [0.0, 0.0, 1.0],
    );
    let up = normalize_or(rotate_vector(rotation, listener.up_axis), [0.0, 1.0, 0.0]);

    (forward, right, up)
}

/// Rotation that maps the engine's local forward axis onto `forward` and keeps
/// its local up axis as close to `up` as possible. The engine's local axes are
/// given as vectors in the canonical shape frame (X right, Y up, Z forward).
pub(crate) fn look_rotation(
    forward: [f32; 3],
    up: [f32; 3],
    right_axis: [f32; 3],
    up_axis: [f32; 3],
    forward_axis: [f32; 3],
) -> [f32; 4] {
    let f = normalize_or(forward, [0.0, 0.0, 1.0]);
    let up_input = normalize_or(up, [0.0, 1.0, 0.0]);
    let d = dot(up_input, f);
    let u = normalize_or(
        [
            up_input[0] - f[0] * d,
            up_input[1] - f[1] * d,
            up_input[2] - f[2] * d,
        ],
        [0.0, 1.0, 0.0],
    );
    let mut r = cross(u, f);
    if dot(cross(right_axis, up_axis), forward_axis) < 0.0 {
        r = [-r[0], -r[1], -r[2]];
    }

    let m = [
        [
            r[0] * right_axis[0] + u[0] * up_axis[0] + f[0] * forward_axis[0],
            r[0] * right_axis[1] + u[0] * up_axis[1] + f[0] * forward_axis[1],
            r[0] * right_axis[2] + u[0] * up_axis[2] + f[0] * forward_axis[2],
        ],
        [
            r[1] * right_axis[0] + u[1] * up_axis[0] + f[1] * forward_axis[0],
            r[1] * right_axis[1] + u[1] * up_axis[1] + f[1] * forward_axis[1],
            r[1] * right_axis[2] + u[1] * up_axis[2] + f[1] * forward_axis[2],
        ],
        [
            r[2] * right_axis[0] + u[2] * up_axis[0] + f[2] * forward_axis[0],
            r[2] * right_axis[1] + u[2] * up_axis[1] + f[2] * forward_axis[1],
            r[2] * right_axis[2] + u[2] * up_axis[2] + f[2] * forward_axis[2],
        ],
    ];
    quaternion_from_matrix(m)
}

fn quaternion_from_matrix(m: [[f32; 3]; 3]) -> [f32; 4] {
    let (m00, m01, m02) = (m[0][0], m[0][1], m[0][2]);
    let (m10, m11, m12) = (m[1][0], m[1][1], m[1][2]);
    let (m20, m21, m22) = (m[2][0], m[2][1], m[2][2]);

    let trace = m00 + m11 + m22;
    if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    }
}

fn normalize_or(vector: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let length = length(vector);
    if length <= f32::EPSILON || !length.is_finite() {
        return fallback;
    }
    [vector[0] / length, vector[1] / length, vector[2] / length]
}

fn normalize_quaternion(q: [f32; 4]) -> [f32; 4] {
    let length = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if length <= f32::EPSILON || !length.is_finite() {
        return [0.0, 0.0, 0.0, 1.0];
    }
    [q[0] / length, q[1] / length, q[2] / length, q[3] / length]
}

pub(crate) fn quaternion_multiply(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

pub(crate) fn rotate_vector(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let u = [x, y, z];
    let uv = cross(u, v);
    let uuv = cross(u, uv);

    [
        v[0] + 2.0 * (w * uv[0] + uuv[0]),
        v[1] + 2.0 * (w * uv[1] + uuv[1]),
        v[2] + 2.0 * (w * uv[2] + uuv[2]),
    ]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0].mul_add(b[0], a[1].mul_add(b[1], a[2] * b[2]))
}

fn length(vector: [f32; 3]) -> f32 {
    dot(vector, vector).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yaw(angle: f32) -> [f32; 4] {
        [0.0, (angle / 2.0).sin(), 0.0, (angle / 2.0).cos()]
    }

    #[test]
    fn distance_gain_falls_off_with_distance() {
        let config = SpatialConfig::default();
        assert!((distance_gain(config.min_distance, &config) - 1.0).abs() < 1e-6);
        assert!(distance_gain(config.max_distance, &config) <= 0.0);
        assert!(distance_gain(5.0, &config) > distance_gain(20.0, &config));
    }

    #[test]
    fn head_relative_uses_the_forward_axis() {
        // Default (Unity) basis: +X right, +Z forward. A source straight ahead
        // yields a unit vector along -Z (source -> listener points backward).
        let ahead = head_relative(Transform::default(), [0.0, 0.0, 2.0]);
        assert!((ahead[0]).abs() < 1e-5);
        assert!((ahead[1]).abs() < 1e-5);
        assert!((ahead[2] + 1.0).abs() < 1e-5);

        let right = head_relative(Transform::default(), [2.0, 0.0, 0.0]);
        assert!((right[0] - 1.0).abs() < 1e-5);

        let above = head_relative(Transform::default(), [0.0, 2.0, 0.0]);
        assert!((above[1] + 1.0).abs() < 1e-5);
    }

    #[test]
    fn head_relative_honours_godot_forward_axis() {
        // Godot faces -Z; a source in front also maps to -Z in the head frame.
        let listener = Transform {
            forward_axis: [0.0, 0.0, -1.0],
            ..Transform::default()
        };
        let ahead = head_relative(listener, [0.0, 0.0, -2.0]);
        assert!((ahead[0]).abs() < 1e-5);
        assert!((ahead[1]).abs() < 1e-5);
        assert!((ahead[2] + 1.0).abs() < 1e-5);
    }

    #[test]
    fn camera_basis_honours_godot_forward_axis() {
        let listener = Transform {
            forward_axis: [0.0, 0.0, -1.0],
            ..Transform::default()
        };
        let (forward, right, up) = camera_basis(listener);
        assert!((forward[2] + 1.0).abs() < 1e-5);
        assert!((right[0] - 1.0).abs() < 1e-5);
        assert!((up[1] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn head_relative_follows_rotation() {
        // Yaw the listener -90 degrees about Y: its forward (+Z) now points along
        // world -X, so a source at world -X is straight ahead.
        let listener = Transform {
            rotation: yaw(-std::f32::consts::FRAC_PI_2),
            ..Transform::default()
        };
        let ahead = head_relative(listener, [-2.0, 0.0, 0.0]);
        assert!((ahead[2] + 1.0).abs() < 1e-5);
        assert!((ahead[0]).abs() < 1e-5);
    }
}

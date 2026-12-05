#[repr(C)]
#[derive(Clone, Copy)]
pub struct ShapeBox {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub mesh: i32,
    pub material: i32,
}

pub const MESH_CUBE: i32 = 0;

pub const MATERIAL_PRIMARY: i32 = 0;
pub const MATERIAL_SECONDARY: i32 = 1;

pub const SHAPE_PLAYER: i32 = 0;
pub const SHAPE_PET: i32 = 1;
pub const SHAPE_COLLECTIBLE: i32 = 2;
pub const SHAPE_NOTE_DOT: i32 = 3;

const IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

const fn cube(position: [f32; 3], scale: [f32; 3], material: i32) -> ShapeBox {
    ShapeBox {
        position,
        rotation: IDENTITY,
        scale,
        mesh: MESH_CUBE,
        material,
    }
}

static PLAYER: [ShapeBox; 3] = [
    cube([0.0, 0.0, 0.0], [0.48, 0.4, 0.4], MATERIAL_PRIMARY),
    cube([0.096, 0.04, 0.21], [0.096, 0.02, 0.02], MATERIAL_SECONDARY),
    cube(
        [-0.096, 0.04, 0.21],
        [0.096, 0.02, 0.02],
        MATERIAL_SECONDARY,
    ),
];

static PET: [ShapeBox; 3] = [
    cube([0.0, 0.0, 0.0], [0.1, 0.08, 0.1], MATERIAL_PRIMARY),
    cube([0.03, 0.0, 0.06], [0.04, 0.04, 0.02], MATERIAL_SECONDARY),
    cube([-0.03, 0.0, 0.06], [0.04, 0.04, 0.02], MATERIAL_SECONDARY),
];

static COLLECTIBLE: [ShapeBox; 4] = [
    cube([0.0, 0.0, 0.0], [0.2, 0.2, 0.2], MATERIAL_SECONDARY),
    cube([0.0, 0.0, 0.0], [0.1, 0.4, 0.1], MATERIAL_PRIMARY),
    cube([0.0, 0.0, 0.0], [0.1, 0.1, 0.4], MATERIAL_PRIMARY),
    cube([0.0, 0.0, 0.0], [0.4, 0.1, 0.1], MATERIAL_PRIMARY),
];

static NOTE_DOT: [ShapeBox; 2] = [
    cube([0.0, 0.025, 0.0], [0.1, 0.05, 0.1], MATERIAL_PRIMARY),
    cube([0.0, -0.025, 0.0], [0.1, 0.05, 0.1], MATERIAL_SECONDARY),
];

pub fn boxes(shape: i32) -> &'static [ShapeBox] {
    match shape {
        SHAPE_PLAYER => &PLAYER,
        SHAPE_PET => &PET,
        SHAPE_COLLECTIBLE => &COLLECTIBLE,
        SHAPE_NOTE_DOT => &NOTE_DOT,
        _ => &[],
    }
}

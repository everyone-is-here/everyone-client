use num_enum::TryFromPrimitive;

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromPrimitive)]
#[repr(i32)]
pub enum MessageType {
    Join = 0,
    PlayerInfo = 1,
    PlayerUpdate = 2,
    JoinAccepted = 3,
    Note = 4,
    Command = 5,
    CollectibleNearby = 6,
    Chat = 8,
    Notice = 9,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromPrimitive)]
#[repr(i32)]
pub enum NoticeSeverity {
    Info = 0,
    Error = 1,
    Success = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromPrimitive)]
#[repr(i32)]
pub enum ClientAction {
    Join = 0,
    Update = 1,
    Chat = 3,
    Command = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromPrimitive)]
#[repr(i32)]
pub enum EveryoneCommand {
    SpawnPlayer = 0,
    Record = 2,
    CollectibleCreate = 4,
    Twin = 5,
    Note = 6,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromPrimitive)]
#[repr(u8)]
pub enum PlayerFeature {
    RewardLow = 0,
    RewardHigh = 1,
    CollectibleCollector = 2,
    Notes = 3,
    Chat = 4,
    Voice = 5,
    CollectibleDropper = 6,
    Twin = 7,
    CustomColors = 8,
}

impl PlayerFeature {
    pub const ALL: [Self; 9] = [
        Self::RewardLow,
        Self::RewardHigh,
        Self::CollectibleCollector,
        Self::Notes,
        Self::Chat,
        Self::Voice,
        Self::CollectibleDropper,
        Self::Twin,
        Self::CustomColors,
    ];

    const fn bit(self) -> u32 {
        1u32 << (self as u8)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayerFeatures(u32);

impl PlayerFeatures {
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub fn set(&mut self, feature: PlayerFeature, allowed: bool) {
        if allowed {
            self.0 |= feature.bit();
        } else {
            self.0 &= !feature.bit();
        }
    }

    pub const fn allows(self, feature: PlayerFeature) -> bool {
        self.0 & feature.bit() != 0
    }

    pub fn from_allowed(mut allowed: impl FnMut(PlayerFeature) -> bool) -> Self {
        let mut result = Self::default();
        for feature in PlayerFeature::ALL {
            result.set(feature, allowed(feature));
        }
        result
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Bool3 {
    pub x: bool,
    pub y: bool,
    pub z: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Vector3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vector3 {
    pub fn to_db_string(self) -> String {
        format!("{},{},{}", self.x, self.y, self.z)
    }

    pub fn from_db_string(value: &str) -> Self {
        let parts: Vec<&str> = value.split(',').collect();
        if parts.len() != 3 {
            return Self::default();
        }
        let x = parts[0].parse::<f32>().unwrap_or(0.0);
        let y = parts[1].parse::<f32>().unwrap_or(0.0);
        let z = parts[2].parse::<f32>().unwrap_or(0.0);
        Self { x, y, z }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Quaternion {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl PlayerColor {
    pub const WHITE: Self = Self {
        r: 1.0,
        g: 1.0,
        b: 1.0,
    };
    pub const BLACK: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
    };

    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b }
    }

    pub const fn from_array(value: [f32; 3]) -> Self {
        Self {
            r: value[0],
            g: value[1],
            b: value[2],
        }
    }

    pub const fn to_array(self) -> [f32; 3] {
        [self.r, self.g, self.b]
    }

    pub fn sanitize(self, fallback: Self) -> Self {
        let component = |value: f32, default: f32| {
            if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                default
            }
        };
        Self {
            r: component(self.r, fallback.r),
            g: component(self.g, fallback.g),
            b: component(self.b, fallback.b),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerColors {
    pub primary: PlayerColor,
    pub secondary: PlayerColor,
}

impl PlayerColors {
    pub const DEFAULT: Self = Self {
        primary: PlayerColor::WHITE,
        secondary: PlayerColor::BLACK,
    };

    pub const fn from_arrays(primary: [f32; 3], secondary: [f32; 3]) -> Self {
        Self {
            primary: PlayerColor::from_array(primary),
            secondary: PlayerColor::from_array(secondary),
        }
    }

    pub fn sanitize(self) -> Self {
        Self {
            primary: self.primary.sanitize(PlayerColor::WHITE),
            secondary: self.secondary.sanitize(PlayerColor::BLACK),
        }
    }
}

impl Default for PlayerColors {
    fn default() -> Self {
        Self::DEFAULT
    }
}

pub fn read_f32_be(data: &[u8], offset: usize) -> Option<f32> {
    let end = offset.checked_add(4)?;
    let bytes: [u8; 4] = data.get(offset..end)?.try_into().ok()?;
    Some(f32::from_bits(u32::from_be_bytes(bytes)))
}

pub fn write_f32_be(out: &mut Vec<u8>, value: f32) {
    out.extend_from_slice(&value.to_bits().to_be_bytes());
}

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
}

impl PlayerFeature {
    pub const ALL: [Self; 8] = [
        Self::RewardLow,
        Self::RewardHigh,
        Self::CollectibleCollector,
        Self::Notes,
        Self::Chat,
        Self::Voice,
        Self::CollectibleDropper,
        Self::Twin,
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

pub fn read_f32_be(data: &[u8], offset: usize) -> Option<f32> {
    let end = offset.checked_add(4)?;
    let bytes: [u8; 4] = data.get(offset..end)?.try_into().ok()?;
    Some(f32::from_bits(u32::from_be_bytes(bytes)))
}

pub fn write_f32_be(out: &mut Vec<u8>, value: f32) {
    out.extend_from_slice(&value.to_bits().to_be_bytes());
}

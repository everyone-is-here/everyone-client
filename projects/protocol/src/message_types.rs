use num_enum::TryFromPrimitive;

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromPrimitive)]
#[repr(i32)]
pub enum MessageType {
    PlayerJoin = 0,
    // UNUSED = 1,
    PlayerUpdate = 2,
    PlayerInfoRequest = 3,
    Note = 4,
    Command = 5,
    CollectibleNearby = 6,
    CollectibleTouched = 7,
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
    PlayerInfo = 2,
    Chat = 3,
    Command = 4,
    Collectible = 5,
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

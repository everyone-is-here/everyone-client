pub mod codec;
pub mod game_name;
pub mod message_types;
pub mod payloads;
pub mod voice;

pub const MAX_MESSAGE_SIZE: usize = 64 * 1024;
pub const MAX_PETS: usize = 4;
pub const MAX_NOTE_LENGTH: usize = 100;
pub const MAX_CHAT_LENGTH: usize = 100;
pub const COLLECTIBLE_TOUCH_HALF_EXTENT: f32 = 1.0;

pub const TWIN_PLAYER_ID: i32 = -2;

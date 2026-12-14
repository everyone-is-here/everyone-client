use std::sync::Mutex;

use everyone_protocol::message_types::{PlayerColor, PlayerColors};

static COLORS: Mutex<PlayerColors> = Mutex::new(PlayerColors::DEFAULT);

pub fn get() -> PlayerColors {
    *COLORS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn set(colors: PlayerColors) {
    *COLORS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = colors.sanitize();
}

pub fn color_u32(color: PlayerColor) -> u32 {
    let color = color.sanitize(PlayerColor::BLACK);
    let r = (color.r * 255.0).round() as u32;
    let g = (color.g * 255.0).round() as u32;
    let b = (color.b * 255.0).round() as u32;
    0xFF00_0000 | r | (g << 8) | (b << 16)
}

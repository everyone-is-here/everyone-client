use std::path::Path;

pub fn game_id() -> String {
    let stem = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(Path::file_stem)
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();

    everyone_protocol::game_name::normalize_game_name(&stem)
}

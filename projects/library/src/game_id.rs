use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

static COMBINING_MARKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\p{Script=Latin}|\p{Script=Greek}|\p{Script=Cyrillic})\p{M}+").unwrap()
});
static NON_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}\p{M}]+").unwrap());

pub fn game_id() -> String {
    let stem = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(Path::file_stem)
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();

    normalize_executable_name(&stem)
}

fn normalize_executable_name(name: &str) -> String {
    let decomposed = name.nfkd().collect::<String>();
    let stripped = COMBINING_MARKS.replace_all(&decomposed, "$1");
    NON_WORD.replace_all(&stripped, "").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_executable_names() {
        assert_eq!(normalize_executable_name("White Knuckle"), "whiteknuckle");
        assert_eq!(normalize_executable_name("  Spaced   Out  "), "spacedout");
        assert_eq!(normalize_executable_name("Café"), "cafe");
        assert_eq!(normalize_executable_name("Game.exe"), "gameexe");
    }
}

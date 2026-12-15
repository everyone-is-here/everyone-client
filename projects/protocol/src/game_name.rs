use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

const MAX_GAME_NAME_BYTES: usize = 128;

static COMBINING_MARKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\p{Script=Latin}|\p{Script=Greek}|\p{Script=Cyrillic})\p{M}+").unwrap()
});
static NON_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}\p{M}]+").unwrap());

pub fn normalize_game_name(name: &str) -> String {
    let decomposed = name.nfkd().collect::<String>();
    let stripped = COMBINING_MARKS.replace_all(&decomposed, "$1");
    let normalized = NON_WORD.replace_all(&stripped, "").to_lowercase();
    let mut end = normalized.len().min(MAX_GAME_NAME_BYTES);
    while end > 0 && !normalized.is_char_boundary(end) {
        end -= 1;
    }
    normalized[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_game_names() {
        assert_eq!(normalize_game_name("White Knuckle"), "whiteknuckle");
        assert_eq!(normalize_game_name("  Spaced   Out  "), "spacedout");
        assert_eq!(normalize_game_name("Café"), "cafe");
        assert_eq!(normalize_game_name("Game.exe"), "gameexe");
    }
}

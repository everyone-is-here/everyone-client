use std::path::Path;

use unicode_normalization::UnicodeNormalization;

pub fn game_id() -> String {
    let stem = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(Path::file_stem)
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();

    slug(&stem)
}

fn slug(name: &str) -> String {
    let lower = name.to_lowercase();
    let stripped: String = lower
        .nfd()
        .filter(|character| !unicode_normalization::char::is_combining_mark(*character))
        .collect();

    stripped.split_whitespace().collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_names() {
        assert_eq!(slug("White Knuckle"), "white-knuckle");
        assert_eq!(slug("  Spaced   Out  "), "spaced-out");
        assert_eq!(slug("Café"), "cafe");
    }
}

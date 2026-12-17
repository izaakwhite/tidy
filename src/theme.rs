//! The palette: every category colour lives here.

use crate::checks::{Category, Severity};
use colored::Color;
use std::sync::LazyLock;

/// "Should use" pink, RGB(255, 121, 198), on 24-bit terminals.
pub const PINK: Color = Color::TrueColor { r: 255, g: 121, b: 198 };

/// Whether the environment (looked up through `var`) advertises 24-bit colour.
pub fn truecolor_from(var: impl Fn(&str) -> Option<String>) -> bool {
    let has = |k: &str, words: &[&str]| var(k).is_some_and(|v| words.iter().any(|w| v.to_ascii_lowercase().contains(w)));
    has("COLORTERM", &["truecolor", "24bit"])
        || var("WT_SESSION").is_some_and(|v| !v.is_empty())
        || var("TERM_PROGRAM").is_some_and(|v| matches!(v.as_str(), "vscode" | "iTerm.app" | "WezTerm"))
        || has("TERM", &["truecolor", "24bit"])
}

static TRUECOLOR: LazyLock<bool> = LazyLock::new(|| truecolor_from(|k| std::env::var(k).ok()));

/// Pink for this terminal: truecolor if supported, else bright magenta
/// (which most themes render pinkish).
pub fn pink() -> Color {
    if *TRUECOLOR { PINK } else { Color::BrightMagenta }
}

/// Category colour: red / yellow for duplicate errors / warnings, pink for
/// "should use", cyan for "should move".
pub fn category(cat: Category, sev: Severity) -> Color {
    match (cat, sev) {
        (Category::Duplicate, Severity::Error) => Color::Red,
        (Category::Duplicate, Severity::Warning) => Color::Yellow,
        (Category::Use, _) => pink(),
        (Category::Move, _) => Color::Cyan,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn truecolor_detection() {
        assert!(truecolor_from(env(&[("COLORTERM", "truecolor")])));
        assert!(truecolor_from(env(&[("COLORTERM", "24bit")])));
        assert!(truecolor_from(env(&[("WT_SESSION", "8a7c-1f")])));
        assert!(truecolor_from(env(&[("TERM_PROGRAM", "vscode")])));
        assert!(truecolor_from(env(&[("TERM_PROGRAM", "iTerm.app")])));
        assert!(truecolor_from(env(&[("TERM_PROGRAM", "WezTerm")])));
        assert!(truecolor_from(env(&[("TERM", "xterm-truecolor")])));
        assert!(!truecolor_from(env(&[])));
        assert!(!truecolor_from(env(&[("TERM", "xterm-256color"), ("COLORTERM", "yes")])));
        assert!(!truecolor_from(env(&[("TERM_PROGRAM", "Apple_Terminal"), ("WT_SESSION", "")])));
    }

    #[test]
    fn use_is_pink() {
        assert!(matches!(category(Category::Use, Severity::Error), PINK | Color::BrightMagenta));
        assert_eq!(category(Category::Move, Severity::Warning), Color::Cyan);
    }
}

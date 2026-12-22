use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

const MIN_BYTES: usize = 1024;
const MAX_AVERAGE_LINE: usize = 250;

static LITERALS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"url\([^)\n]*\)|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\\n])*`"#)
        .expect("valid literal pattern")
});

pub fn has_minified_name(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains(".min."))
}

pub fn has_minified_content(path: &Path, src: &str) -> bool {
    if src.len() < MIN_BYTES || !is_minifiable(path) || !has_long_lines(src) {
        return false;
    }
    has_long_lines(&LITERALS.replace_all(src, ""))
}

fn is_minifiable(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    ["css", "scss", "less", "pcss", "styl", "js", "mjs", "cjs"]
        .iter()
        .any(|m| ext.eq_ignore_ascii_case(m))
}

fn has_long_lines(src: &str) -> bool {
    src.len() > MAX_AVERAGE_LINE * src.lines().count().max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detected(name: &str, src: &str) -> bool {
        has_minified_content(Path::new(name), src)
    }

    #[test]
    fn names() {
        assert!(has_minified_name(Path::new("a/app.min.css")));
        assert!(has_minified_name(Path::new("App.MIN.js")));
        assert!(!has_minified_name(Path::new("a.min.d/admin.css")));
    }

    #[test]
    fn long_lines_of_code_are_minified() {
        let css = ".a{color:red;margin:0}".repeat(100);
        assert!(detected("a.css", &css));
        assert!(detected("a.js", &"var a=b(c);".repeat(200)));
        assert!(!detected("a.css", ".a{color:red;margin:0}"));
        assert!(!detected("a.css", &".a { color: red; }\n".repeat(100)));
    }

    #[test]
    fn long_literals_and_markup_are_hand_written() {
        let data = "A".repeat(5000);
        assert!(!detected("a.css", &format!(".a {{\n  background: url(data:image/png;base64,{data});\n}}\n")));
        assert!(!detected("a.scss", &format!("$icon: \"data:image/svg+xml,{data}\";\n")));
        assert!(!detected("a.js", &format!("export const path = '{data}';\n")));
        for name in ["a.html", "a.hbs", "a.php", "a.tsx", "a.vue", "a.svelte", "a.ts"] {
            assert!(!detected(name, &format!("<svg><path d=\"{data}\"/></svg> {data}\n")), "{name}");
        }
    }
}

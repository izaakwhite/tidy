//! Safe, span-based source rewrites.

use std::path::PathBuf;

/// Replace `start..end` (byte offsets into the original source) with `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// How risky a fix is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Safety {
    /// Cannot change rendering; applied by default.
    Safe,
    /// May change rendering; applied only with `--unsafe-fixes`.
    Unsafe,
}

/// A group of edits to one file that must be applied together.
#[derive(Debug, Clone)]
pub struct Fix {
    pub file: PathBuf,
    pub edits: Vec<Edit>,
    pub safety: Safety,
    /// Human readable, e.g. "removed duplicate class `card`".
    pub description: String,
}

fn overlaps(a: &Edit, b: &Edit) -> bool {
    if a.start == a.end && b.start == b.end {
        return a.start == b.start;
    }
    a.start < b.end && b.start < a.end
}

/// Apply `fixes` to `src`. A fix whose edits overlap an already accepted fix
/// is skipped as a whole. Returns the new source and, for every input fix,
/// whether it was applied.
pub fn apply_to_str(src: &str, fixes: &[&Fix]) -> (String, Vec<bool>) {
    let mut accepted: Vec<&Edit> = Vec::new();
    let mut applied = Vec::with_capacity(fixes.len());
    for fix in fixes {
        let valid = fix.edits.iter().all(|e| {
            e.start <= e.end
                && e.end <= src.len()
                && src.is_char_boundary(e.start)
                && src.is_char_boundary(e.end)
        });
        let clash = fix
            .edits
            .iter()
            .any(|e| accepted.iter().any(|a| overlaps(a, e)));
        if valid && !clash {
            accepted.extend(fix.edits.iter());
            applied.push(true);
        } else {
            applied.push(false);
        }
    }
    // Apply from the end so earlier offsets stay valid. For equal starts the
    // zero-width insert goes first so it lands after a replacement ending there.
    accepted.sort_by(|a, b| b.start.cmp(&a.start).then(a.end.cmp(&b.end)));
    let mut out = src.to_string();
    for e in accepted {
        out.replace_range(e.start..e.end, &e.text);
    }
    (out, applied)
}

/// The byte range to delete to remove the declaration at `span` (its trimmed
/// `prop: value` text) together with its `;` and trailing blanks. A
/// declaration alone on its line takes the whole line, newline included, so
/// the surrounding formatting is untouched.
pub fn decl_removal(src: &str, span: (usize, usize)) -> (usize, usize) {
    let b = src.as_bytes();
    let (start, mut end) = span;
    let blank = |c: u8| c == b' ' || c == b'\t';
    let mut i = end;
    while i < b.len() && blank(b[i]) {
        i += 1;
    }
    if b.get(i) == Some(&b';') {
        end = i + 1;
    }
    while end < b.len() && blank(b[end]) {
        end += 1;
    }
    let line_start = src[..start].rfind('\n').map_or(0, |p| p + 1);
    let alone_before = b[line_start..start].iter().all(|&c| blank(c));
    let newline = match (b.get(end), b.get(end + 1)) {
        (Some(b'\n'), _) => Some(end + 1),
        (Some(b'\r'), Some(b'\n')) => Some(end + 2),
        _ => None,
    };
    match newline {
        Some(nl) if alone_before => (line_start, nl),
        _ => (start, end),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decl_removal_keeps_formatting() {
        let css = ".w {\n  color: red;\n  color: red;\n}\n";
        let s = css.find("color").unwrap();
        let (a, b) = decl_removal(css, (s, s + "color: red".len()));
        let mut out = css.to_string();
        out.replace_range(a..b, "");
        assert_eq!(out, ".w {\n  color: red;\n}\n");
        let css = ".w{color:red ; color:red}";
        let (a, b) = decl_removal(css, (3, 12));
        assert_eq!(&css[a..b], "color:red ; ");
        let crlf = "a {\r\n\tx: 1;\r\n\tx: 1;\r\n}";
        let (a, b) = decl_removal(crlf, (6, 10));
        assert_eq!(&crlf[a..b], "\tx: 1;\r\n");
    }

    fn fix(edits: &[(usize, usize, &str)]) -> Fix {
        Fix {
            file: PathBuf::from("x"),
            edits: edits
                .iter()
                .map(|&(start, end, t)| Edit { start, end, text: t.into() })
                .collect(),
            description: String::new(),
            safety: Safety::Safe,
        }
    }

    #[test]
    fn applies_descending_and_skips_overlaps() {
        let src = r#"<p class="a a" style="x:1">"#;
        let dedupe = fix(&[(10, 13, "a")]);
        let use_class = fix(&[(13, 13, " b"), (14, 26, "")]);
        let clash = fix(&[(11, 12, "zzz")]);
        let (out, applied) = apply_to_str(src, &[&dedupe, &use_class, &clash]);
        assert_eq!(out, r#"<p class="a b">"#);
        assert_eq!(applied, vec![true, true, false]);
    }
}

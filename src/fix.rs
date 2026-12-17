//! Safe, span-based source rewrites.

use std::path::PathBuf;

/// Replace `start..end` (byte offsets into the original source) with `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// A group of edits to one file that must be applied together.
#[derive(Debug, Clone)]
pub struct Fix {
    pub file: PathBuf,
    pub edits: Vec<Edit>,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fix(edits: &[(usize, usize, &str)]) -> Fix {
        Fix {
            file: PathBuf::from("x"),
            edits: edits
                .iter()
                .map(|&(start, end, t)| Edit { start, end, text: t.into() })
                .collect(),
            description: String::new(),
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

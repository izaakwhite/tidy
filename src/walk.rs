//! File discovery (respects .gitignore) and path helpers.

use crate::css::Syntax;
use crate::markup::MarkupKind;
use ignore::WalkBuilder;
use ignore::overrides::OverrideBuilder;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Directories that are never scanned, gitignored or not.
pub const ALWAYS_SKIP: &[&str] = &["node_modules", "dist", "build", "target", ".git"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Style(Syntax),
    Markup(MarkupKind),
}

pub fn classify(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?;
    Syntax::from_ext(ext)
        .map(Kind::Style)
        .or_else(|| MarkupKind::from_ext(ext).map(Kind::Markup))
}

/// Absolute path without touching the filesystem (no `\\?\` prefixes).
pub fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Comparison key: absolute, `/`-separated, case-folded on Windows.
pub fn key(p: &Path) -> String {
    let s = absolute(p).to_string_lossy().replace('\\', "/");
    let s = s.trim_end_matches('/').to_string();
    if cfg!(windows) { s.to_lowercase() } else { s }
}

/// Is `path` equal to or inside `dir` (both given as [`key`]s)?
pub fn key_within(path: &str, dir: &str) -> bool {
    path == dir || (path.starts_with(dir) && path[dir.len()..].starts_with('/'))
}

/// Display path: relative to the current directory when possible, `/`-separated.
pub fn rel(path: &Path) -> String {
    let abs = absolute(path);
    let shown = std::env::current_dir()
        .ok()
        .and_then(|cwd| abs.strip_prefix(&cwd).ok().map(Path::to_path_buf))
        .unwrap_or(abs);
    shown.to_string_lossy().replace('\\', "/")
}

/// Collect stylesheets and markup files under `roots` (files are taken as-is).
pub fn walk(roots: &[PathBuf], excludes: &[String]) -> Result<Vec<(PathBuf, Kind)>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for root in roots {
        let root = absolute(root);
        if root.is_file() {
            if let Some(kind) = classify(&root)
                && seen.insert(key(&root))
            {
                out.push((root, kind));
            }
            continue;
        }
        let mut ob = OverrideBuilder::new(&root);
        for glob in excludes {
            ob.add(&format!("!{glob}"))
                .map_err(|e| format!("invalid --exclude `{glob}`: {e}"))?;
        }
        let overrides = ob.build().map_err(|e| e.to_string())?;
        let walker = WalkBuilder::new(&root)
            .overrides(overrides)
            .require_git(false)
            .filter_entry(|e| {
                !(e.file_type().is_some_and(|t| t.is_dir())
                    && e.file_name().to_str().is_some_and(|n| ALWAYS_SKIP.contains(&n)))
            })
            .build();
        for entry in walker {
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    eprintln!("tidy: warning: {e}");
                    continue;
                }
            };
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let path = entry.into_path();
            if let Some(kind) = classify(&path)
                && seen.insert(key(&path))
            {
                out.push((path, kind));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_extensions() {
        assert_eq!(classify(Path::new("a/b.SCSS")), Some(Kind::Style(Syntax::Scss)));
        assert_eq!(classify(Path::new("x.tsx")), Some(Kind::Markup(MarkupKind::Jsx)));
        assert_eq!(classify(Path::new("x.twig")), Some(Kind::Markup(MarkupKind::Template)));
        assert_eq!(classify(Path::new("x.rs")), None);
        assert_eq!(classify(Path::new("Makefile")), None);
    }

    #[test]
    fn within() {
        assert!(key_within("/a/b/c.css", "/a/b"));
        assert!(key_within("/a/b", "/a/b"));
        assert!(!key_within("/a/bc/d.css", "/a/b"));
    }
}

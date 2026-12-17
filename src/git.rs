//! Minimal git integration for pre-commit use.

use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Root of the work tree containing `dir`, if any.
pub fn toplevel(dir: &Path) -> Option<PathBuf> {
    let out = git(dir, &["rev-parse", "--show-toplevel"]).ok()?;
    let p = out.trim();
    (!p.is_empty()).then(|| PathBuf::from(p))
}

/// Files staged for commit (added, copied, modified, renamed), as absolute paths.
pub fn staged_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let out = git(
        root,
        &["diff", "--cached", "--name-only", "--diff-filter=ACMR", "-z"],
    )?;
    Ok(out
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(|s| root.join(s))
        .collect())
}

/// Whether `file` has changes in the work tree that are not staged.
pub fn has_unstaged(root: &Path, file: &Path) -> Result<bool, String> {
    let status = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["diff", "--quiet", "--"])
        .arg(file)
        .status()
        .map_err(|e| format!("could not run git: {e}"))?;
    match status.code() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(format!("git diff failed for {}", file.display())),
    }
}

/// Stage `file` (after tidy fixed it).
pub fn add(root: &Path, file: &Path) -> Result<(), String> {
    let f = file.to_string_lossy();
    git(root, &["add", "--", &f]).map(|_| ()).map_err(|e| format!("git add {f}: {e}"))
}

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn git(dir: &Path, args: &[&str]) -> Output {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    out
}

fn repo(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tidy-it-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    git(&dir, &["config", "user.email", "t@example.com"]);
    git(&dir, &["config", "user.name", "t"]);
    git(&dir, &["config", "core.autocrlf", "false"]);
    for (f, src) in files {
        std::fs::write(dir.join(f), src).unwrap();
    }
    git(&dir, &["add", "."]);
    dir
}

fn tidy(dir: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_tidy")).current_dir(dir).args(args).output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned())
}

fn staged(dir: &Path, file: &str) -> String {
    String::from_utf8(git(dir, &["show", &format!(":{file}")]).stdout).unwrap()
}

const HTML: &str = "<div class=\"a a\">x</div>\n";
const CSS: &str = ".w {\n  color: red;\n  color: red;\n}\n";

#[test]
fn staged_applies_safe_fixes_and_restages() {
    let dir = repo("restage", &[("i.html", HTML), ("s.css", CSS)]);
    let (code, out) = tidy(&dir, &["--staged", "--agent"]);
    assert_eq!(code, 0, "every error was fixed and re-staged:\n{out}");
    assert!(out.contains("NOTE fixed & re-staged: i.html") && out.contains("NOTE fixed & re-staged: s.css"), "{out}");
    assert!(out.contains("(re-staged)"), "{out}");
    assert_eq!(staged(&dir, "i.html"), "<div class=\"a\">x</div>\n");
    assert_eq!(staged(&dir, "s.css"), ".w {\n  color: red;\n}\n");
    git(&dir, &["diff", "--quiet"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn staged_skips_partially_staged_files() {
    let dir = repo("partial", &[("i.html", HTML), ("s.css", CSS)]);
    let wip = format!("{HTML}<!-- wip -->\n");
    std::fs::write(dir.join("i.html"), &wip).unwrap();
    let (code, out) = tidy(&dir, &["--staged", "--no-color"]);
    assert_eq!(code, 1, "the unfixed error in i.html remains:\n{out}");
    assert!(out.contains("skipped auto-fix for i.html (has unstaged changes); stage or stash them and re-run"), "{out}");
    assert_eq!(std::fs::read_to_string(dir.join("i.html")).unwrap(), wip, "partially staged file untouched");
    assert_eq!(staged(&dir, "i.html"), HTML);
    assert_eq!(staged(&dir, "s.css"), ".w {\n  color: red;\n}\n", "the other file is still fixed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dry_and_unsafe_fixes() {
    let css = ".center-text { text-align: center; color: #333 }\n";
    let html = "<p style=\"text-align:center;color:#333\">x</p>\n";
    let dir = repo("unsafe", &[("i.html", html), ("s.css", css)]);
    let (code, out) = tidy(&dir, &["--staged", "-n", "-a"]);
    assert_eq!(code, 1);
    assert!(out.contains("(suggested fix: rerun with --unsafe-fixes)"), "{out}");
    assert!(out.contains("fixable=0 suggested=1 applied=0"), "{out}");
    let (code, _) = tidy(&dir, &["--staged"]);
    assert_eq!(code, 1);
    assert_eq!(std::fs::read_to_string(dir.join("i.html")).unwrap(), html);
    let (code, out) = tidy(&dir, &["--staged", "-U", "-a"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(staged(&dir, "i.html"), "<p class=\"center-text\">x</p>\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn staged_reports_a_repeated_style_when_only_one_use_is_staged() {
    let one = "<p style=\"opacity: 0.5\">x</p>\n";
    let dir = repo("repeated", &[("a.html", one)]);
    git(&dir, &["commit", "-qm", "base"]);
    std::fs::write(dir.join("b.html"), one).unwrap();
    git(&dir, &["add", "b.html"]);
    let (code, out) = tidy(&dir, &["--staged", "-n", "-a"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("WARN move/inline a.html:1,b.html:1 |") && out.contains("2 uses in 2 files"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

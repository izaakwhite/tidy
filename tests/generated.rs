use std::path::{Path, PathBuf};
use std::process::Command;

const DUPLICATE: &str = ".w{color:red;color:red}";

fn fixture(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tidy-gen-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (f, src) in files {
        std::fs::write(dir.join(f), src).unwrap();
    }
    dir
}

fn tidy(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_tidy")).current_dir(dir).args(args).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn git(dir: &Path, args: &[&str]) {
    assert!(Command::new("git").arg("-C").arg(dir).args(args).status().unwrap().success(), "git {args:?}");
}

#[test]
fn minified_files_are_neither_indexed_nor_reported_nor_fixed() {
    let minified = DUPLICATE.repeat(60);
    let dir = fixture(
        "skip",
        &[("a.min.css", DUPLICATE), ("built.css", &minified), ("hand.css", ".w {\n  color: blue;\n}\n")],
    );
    let out = tidy(&dir, &["-a"]);
    assert!(out.starts_with("SUMMARY clean files=1 skipped=2 "), "{out}");
    let out = tidy(&dir, &["-a", "a.min.css", "built.css"]);
    assert!(out.contains("skipped=2") && !out.contains("duplicate/"), "{out}");
    assert_eq!(std::fs::read_to_string(dir.join("a.min.css")).unwrap(), DUPLICATE);
    assert_eq!(std::fs::read_to_string(dir.join("built.css")).unwrap(), minified);
    let out = tidy(&dir, &["-C"]);
    assert!(out.contains("1 file · 2 skipped as generated"), "{out}");

    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "a.min.css", "built.css"]);
    let out = tidy(&dir, &["--staged", "-a"]);
    assert!(out.contains("skipped=2") && !out.contains("duplicate/"), "{out}");

    let out = tidy(&dir, &["-n", "-a", "--include-generated"]);
    assert!(out.contains("a.min.css:1") && out.contains("built.css:1"), "{out}");
    assert!(out.contains(" files=3 fixable=") && !out.contains("skipped="), "{out}");
    let out = tidy(&dir, &["-n", "-C", "--include-generated"]);
    assert!(out.contains("3 files scanned") && !out.contains("generated ·") && !out.contains("skipped as"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

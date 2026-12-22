mod common;

use common::{Repo, repo};

const HTML: &str = "<div class=\"a a\">x</div>\n<p style=\"zz: 1\">y</p>\n";

fn site(name: &str, config: &str) -> Repo {
    repo(name, &[("tidy.toml", config), ("i.html", HTML), ("vendor/v.html", HTML), ("sub/s.html", HTML)])
}

#[test]
fn excludes_and_disable_apply_from_any_subdirectory() {
    let site = site("cfg-exclude", "exclude = [\"vendor/**\"]\ndisable = [\"move\"]\n");
    let (code, out, _) = site.tidy(&["-n", "-a"]);
    assert_eq!(code, 1);
    assert!(out.contains("i.html:1") && out.contains("sub/s.html:1"), "{out}");
    assert!(!out.contains("vendor") && !out.contains("move/"), "{out}");
    let (_, out, _) = site.tidy_in("vendor", &["-n", "-a"]);
    assert!(out.contains("SUMMARY clean files=0"), "{out}");
    let (_, out, _) = site.tidy_in("sub", &["-n", "-a"]);
    assert!(out.contains("s.html:1") && !out.contains("move/"), "{out}");
    let (_, out, _) = site.tidy(&["-n", "-a", "-m"]);
    assert!(out.contains("move/inline") && !out.contains("vendor"), "{out}");
    let (_, out, _) = site.tidy(&["-n", "-a", "-e", "sub/**"]);
    assert!(!out.contains("vendor") && !out.contains("sub/"), "{out}");
}

#[test]
fn file_values_apply_and_cli_flags_win() {
    let css = ".a{a:1;b:2;c:3;d:4}\n.b{a:1;b:2;c:3;d:0}\n";
    let site = repo("cfg-values", &[("tidy.toml", "threshold = 0.9\nstrict = true\n"), ("s.css", css)]);
    let (code, out, _) = site.tidy(&["-n", "-a"]);
    assert!(code == 0 && out.contains("SUMMARY clean"), "{out}");
    let (code, out, _) = site.tidy(&["-n", "-a", "-r", "0.5"]);
    assert!(code == 1 && out.contains("duplicate/partial"), "{out}");
}

#[test]
fn discovery_stops_at_the_git_root() {
    let outer = repo("cfg-outer", &[("inner/i.html", HTML)]);
    std::fs::write(outer.path("tidy.toml"), "nope = 1\n").unwrap();
    outer.git_in("inner", &["init", "-q"]);
    let (code, _, err) = outer.tidy_in("inner", &["-n"]);
    assert_eq!((code, err.as_str()), (1, ""));
}

#[test]
fn bad_config_exits_2_naming_file_and_key() {
    for (config, key) in [
        ("colour = 1", "colour"),
        ("disable = [\"duplicate/nope\"]", "disable"),
        ("threshold = 7", "threshold"),
        ("exclude = [\"a{\"]", "exclude"),
    ] {
        let site = site(&format!("cfg-bad-{key}"), config);
        let (code, _, err) = site.tidy(&["-n"]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("tidy.toml") && err.contains(key), "{err}");
    }
}

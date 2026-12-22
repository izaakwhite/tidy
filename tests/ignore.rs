mod common;

use common::repo;

#[test]
fn ignored_findings_are_not_reported_counted_or_fixed() {
    let html = "<!-- tidy-ignore-next-line -->\n<div class=\"a a\">x</div>\n<div class=\"b b\">y</div>\n";
    let css = "/* tidy-ignore-file duplicate/props */\n.w {\n  color: red;\n  color: red;\n}\n";
    let site = repo("ignore-fix", &[("i.html", html), ("s.css", css)]);
    let (code, out, _) = site.tidy(&["-a"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("applied=1 ignored=2 time_ms="), "{out}");
    assert_eq!(site.read("i.html"), html.replace("b b", "b"));
    assert_eq!(site.read("s.css"), css);
    let (code, out, _) = site.tidy(&["-n", "-a"]);
    assert!(code == 0 && out.starts_with("SUMMARY clean files=2 ignored=2 "), "{out}");
    let (_, out, _) = site.tidy(&["-n", "-C"]);
    assert!(out.contains("2 ignored"), "{out}");
}

#[test]
fn ignoring_one_repeated_style_keeps_the_other_uses() {
    let style = "<p style=\"top: 3px\">x</p>\n";
    let site = repo(
        "ignore-group",
        &[("a.html", &format!("<!-- tidy-ignore-file -->\n{style}{style}")), ("b.html", style), ("c.html", style)],
    );
    let (_, out, _) = site.tidy(&["-n", "-a"]);
    assert!(out.contains("b.html:1,c.html:1") && !out.contains("a.html"), "{out}");
    assert!(out.contains("2 uses in 2 files") && out.contains("ignored=1"), "{out}");
}

#[test]
fn staged_honours_comments_in_unstaged_files() {
    let css = "/* tidy-ignore-next-line */\n.a { x: 1; y: 2 }\n";
    let site = repo("ignore-staged", &[("s.css", css)]);
    site.git(&["commit", "-qm", "base"]);
    site.write("t.css", ".b { x: 1; y: 2 }\n");
    site.git(&["add", "t.css"]);
    let (code, out, _) = site.tidy(&["--staged", "-a", "-S"]);
    assert!(code == 0 && out.contains("ignored=1"), "{out}");
}

mod common;

use common::{Repo, repo};

const HTML: &str = "<div class=\"a a\">x</div>\n<p style=\"text-align:center;color:#333\">y</p>\n";
const CSS: &str = ".center-text { text-align: center; color: #333 }\n.w {\n  color: red;\n  color: red;\n}\n";

fn baselined(name: &str) -> Repo {
    let site = repo(name, &[("src/i.html", HTML), ("src/s.css", CSS)]);
    let (code, out, err) = site.tidy(&["--baseline", "-U"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("wrote 3 findings to tidy-baseline.json"), "{out}");
    assert_eq!((site.read("src/i.html"), site.read("src/s.css")), (HTML.into(), CSS.into()));
    site.git(&["add", "."]);
    site.git(&["commit", "-qm", "base"]);
    site
}

#[test]
fn baseline_is_sorted_stable_and_hides_findings_across_line_shifts() {
    let site = baselined("base-shift");
    let first = site.read("tidy-baseline.json");
    let entries: Vec<&str> = first.lines().filter(|l| l.contains("\"check\"")).collect();
    assert!(entries.len() == 3 && entries.is_sorted() && first.contains("\"src/i.html\""), "{first}");
    site.write("src/i.html", &format!("<br>\n\n{HTML}"));
    site.write("src/s.css", &format!(".new {{ top: 0 }}\n\n{CSS}"));
    let (code, out, _) = site.tidy(&["-a", "-S", "-U"]);
    assert!(code == 0 && out.contains("SUMMARY clean files=2 baselined=3 "), "{out}");
    assert!(site.read("src/i.html").ends_with(HTML) && site.read("src/s.css").ends_with(CSS));
    let (_, out, _) = site.tidy_in("src", &["-n", "-a"]);
    assert!(out.contains("baselined=3"), "{out}");
    let (code, _, _) = site.tidy_in("src", &["--baseline", "-q"]);
    assert_eq!((code, site.read("tidy-baseline.json")), (0, first));
}

#[test]
fn a_second_copy_is_new_and_the_only_one_fixed() {
    let site = baselined("base-copy");
    site.write("src/i.html", &format!("{HTML}<div class=\"a a\">z</div>\n"));
    let (code, out, _) = site.tidy(&["-n", "-a"]);
    assert_eq!(code, 1);
    assert!(out.contains("errors=1 ") && out.contains("baselined=3") && out.contains("duplicate/classes"), "{out}");
    let (code, out, _) = site.tidy(&["-a"]);
    assert!(code == 0 && out.contains("applied=1"), "{out}");
    assert_eq!(site.read("src/i.html").matches("class=\"a a\"").count(), 1);
}

#[test]
fn staged_matches_like_a_full_run() {
    let site = baselined("base-staged");
    site.write("src/i.html", &format!("<br>\n{HTML}"));
    site.git(&["add", "src/i.html"]);
    let (code, out, _) = site.tidy(&["--staged", "-a", "-S"]);
    assert!(code == 0 && out.contains("baselined=2"), "{out}");
    assert_eq!(site.read("src/i.html"), format!("<br>\n{HTML}"));

    site.write("src/t.css", ".center-text { text-align: center; color: #333 }\n");
    site.git(&["add", "src/t.css"]);
    let (full_code, full, _) = site.tidy(&["-n", "-a"]);
    let (code, staged, _) = site.tidy(&["--staged", "-n", "-a"]);
    let findings = |out: &str| out.lines().filter(|l| !l.starts_with("SUMMARY")).map(String::from).collect::<Vec<_>>();
    assert_eq!((full_code, code), (1, 1), "{full}\n{staged}");
    assert_eq!(findings(&staged), findings(&full));
    assert!(staged.contains("duplicate/selectors") && !staged.contains("duplicate/classes"), "{staged}");
}

#[test]
fn removing_a_repeated_use_stays_baselined_and_adding_one_is_new() {
    let style = "<p style=\"top: 3px\">x</p>\n";
    let site = repo("base-group", &[("a.html", &style.repeat(3))]);
    assert_eq!(site.tidy(&["--baseline"]).0, 0);
    let run = |uses: usize| {
        site.write("a.html", &style.repeat(uses));
        site.tidy(&["-n", "-a", "-S"]).0
    };
    assert_eq!([run(2), run(3), run(4)], [0, 0, 1]);
}

#[test]
fn a_baseline_always_covers_the_whole_project() {
    let site = baselined("base-whole");
    let first = site.read("tidy-baseline.json");
    for partial in ["src", "-m", "-d=props"] {
        assert_eq!(site.tidy(&["--baseline", partial]).0, 2, "{partial}");
    }
    site.git_in("src", &["status"]);
    site.write("top.html", "<i class=\"b b\"></i>");
    assert_eq!(site.tidy_in("src", &["--baseline"]).0, 0);
    let second = site.read("tidy-baseline.json");
    assert!(second != first && second.contains("top.html") && second.contains("src/i.html"), "{second}");
}

#[test]
fn baseline_sits_next_to_the_config() {
    let site = repo("base-config", &[("web/tidy.toml", "strict = true\n"), ("web/i.html", HTML)]);
    let (code, out, _) = site.tidy_in("web", &["--baseline"]);
    assert_eq!(code, 0, "{out}");
    assert!(site.read("web/tidy-baseline.json").contains("\"web/i.html\""));
    let (code, out, _) = site.tidy_in("web", &["-n", "-a"]);
    assert!(code == 0 && out.contains("SUMMARY clean"), "{out}");
}

#[test]
fn a_corrupt_baseline_exits_2_and_can_be_rewritten() {
    let site = baselined("base-corrupt");
    site.write("tidy-baseline.json", "<<<<<<< HEAD\n");
    for args in [&["-n"][..], &["--staged"]] {
        let (code, _, err) = site.tidy(args);
        assert!(code == 2 && err.contains("tidy-baseline.json"), "{err}");
    }
    let (code, _, _) = site.tidy(&["--baseline"]);
    assert_eq!(code, 0);
    assert_eq!(site.tidy(&["-n"]).0, 0);
    assert_eq!(site.tidy(&["--baseline", "--staged"]).0, 2);
}

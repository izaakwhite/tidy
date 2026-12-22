use crate::check_name::CheckName;
use crate::checks::{Category, Finding, Project};
use crate::walk::rel;
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(/\*+|//+|<!--+|<%-?#|\{#-?|\{\{!-*)[\s*]*tidy-ignore-(next-line|file)").unwrap()
});

const CLOSERS: &[&str] = &["--}}", "*/", "-->", "-%>", "%>", "-#}", "#}", "}}"];

#[derive(Debug, Default)]
struct FileRules {
    whole: Vec<Option<CheckName>>,
    lines: HashMap<usize, Vec<Option<CheckName>>>,
}

#[derive(Debug, Default)]
pub struct Suppressions(HashMap<PathBuf, FileRules>);

struct Directive {
    whole_file: bool,
    target_line: usize,
    line: usize,
    names: String,
}

fn line_at(src: &str, offset: usize) -> usize {
    src[..offset].matches('\n').count() + 1
}

fn closer_at(text: &str) -> Option<usize> {
    CLOSERS.iter().filter_map(|c| text.find(c)).min()
}

fn directives(src: &str) -> Vec<Directive> {
    let mut out = Vec::new();
    for found in DIRECTIVE.captures_iter(src) {
        let (Some(all), Some(opener), Some(kind)) = (found.get(0), found.get(1), found.get(2)) else { continue };
        let rest = &src[all.end()..];
        let delimited = rest.is_empty() || rest.starts_with(char::is_whitespace) || closer_at(rest) == Some(0);
        if !delimited {
            continue;
        }
        let newline = rest.find('\n').unwrap_or(rest.len());
        let body_end = if opener.as_str().starts_with("//") {
            closer_at(&rest[..newline]).unwrap_or(newline)
        } else {
            closer_at(rest).unwrap_or(newline)
        };
        out.push(Directive {
            whole_file: kind.as_str() == "file",
            target_line: line_at(src, all.end() + body_end) + 1,
            line: line_at(src, all.start()),
            names: rest[..body_end.min(newline)].to_string(),
        });
    }
    out
}

fn checks(path: &Path, directive: &Directive) -> Vec<Option<CheckName>> {
    let words: Vec<&str> = directive
        .names
        .split(|c: char| c.is_whitespace() || c == ',')
        .take_while(|w| *w != "--")
        .filter(|w| !w.is_empty() && *w != "*")
        .collect();
    if words.is_empty() {
        return vec![None];
    }
    words
        .iter()
        .filter_map(|word| {
            let check = CheckName::parse(word);
            if check.is_none() {
                eprintln!("tidy: warning: {}:{}: unknown check `{word}` in tidy-ignore comment", rel(path), directive.line);
            }
            check.map(Some)
        })
        .collect()
}

fn matches(rules: &[Option<CheckName>], category: Category, sub: &str) -> bool {
    rules.iter().any(|r| r.is_none_or(|c| c.covers(category, sub)))
}

impl Suppressions {
    pub fn collect(project: &Project) -> Self {
        let styles = project.styles.iter().map(|(p, s)| (p, s.as_str()));
        let markups = project.markups.iter().map(|m| (&m.path, m.src.as_str()));
        let mut all = Suppressions::default();
        let mut sources: Vec<(&PathBuf, &str)> = styles.chain(markups).collect();
        sources.sort();
        for (path, src) in sources {
            all.add(path, src);
        }
        all
    }

    fn add(&mut self, path: &Path, src: &str) {
        for directive in directives(src) {
            let checks = checks(path, &directive);
            let rules = self.0.entry(path.to_path_buf()).or_default();
            if directive.whole_file {
                rules.whole.extend(checks);
            } else {
                rules.lines.entry(directive.target_line).or_default().extend(checks);
            }
        }
    }

    pub fn hides(&self, file: &Path, line: usize, category: Category, sub: &str) -> bool {
        self.0.get(file).is_some_and(|rules| {
            matches(&rules.whole, category, sub)
                || rules.lines.get(&line).is_some_and(|r| matches(r, category, sub))
        })
    }

    pub fn covers(&self, finding: &Finding) -> bool {
        finding.locations.iter().any(|l| self.hides(&l.file, l.line, finding.category, finding.sub))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::testutil::*;

    fn found(src: &str) -> Vec<(bool, usize, String)> {
        directives(src).into_iter().map(|d| (d.whole_file, d.target_line, d.names.trim().to_string())).collect()
    }

    #[test]
    fn every_comment_syntax_is_recognised() {
        for (open, close) in [
            ("/*", "*/"),
            ("/**", "*/"),
            ("//", ""),
            ("<!--", "-->"),
            ("{/*", "*/}"),
            ("<%#", "%>"),
            ("<%-#", "-%>"),
            ("{#", "#}"),
            ("{{!", "}}"),
            ("{{!--", "--}}"),
        ] {
            for (space, names) in [(" ", "duplicate/props"), (" ", ""), ("", "")] {
                let src = format!("x\n{open}{space}tidy-ignore-next-line{space}{names}{space}{close}\ny");
                assert_eq!(found(&src), vec![(false, 3, names.to_string())], "{src}");
            }
        }
        assert_eq!(found("/*\n * tidy-ignore-file move\n */"), vec![(true, 4, "move".into())]);
        assert_eq!(found("/* tidy-ignore-next-line\n   why\n*/\n.a{}"), vec![(false, 4, String::new())]);
    }

    #[test]
    fn lookalikes_are_not_directives() {
        for src in ["tidy-ignore-file", "/* tidy-ignore-files */", "// tidy-ignore-next-lines", "/* see tidy-ignore-file */"] {
            assert!(found(src).is_empty(), "{src}");
        }
    }

    fn remaining(css: &str, html: &str) -> Vec<String> {
        let p = project(&[("a.css", css)], &[("i.html", html)]);
        let s = Suppressions::collect(&p);
        subs(&run_all(&p).into_iter().filter(|f| !s.covers(f)).collect::<Vec<_>>())
    }

    #[test]
    fn next_line_matches_any_location_and_respects_names() {
        let css = ".a { x: 1; y: 2 }\n/* tidy-ignore-next-line */\n.b { x: 1; y: 2 }\n";
        assert!(remaining(css, "").is_empty());
        let other = css.replace("next-line", "next-line duplicate/props move");
        assert_eq!(remaining(&other, ""), vec!["duplicate/blocks"]);
        let category = css.replace("next-line", "next-line duplicate -- on purpose");
        assert!(remaining(&category, "").is_empty());
        let typo = css.replace("next-line", "next-line duplicate/blokcs");
        assert_eq!(remaining(&typo, ""), vec!["duplicate/blocks"]);
    }

    #[test]
    fn ignore_file_matches_any_location() {
        let html = "<!-- tidy-ignore-file use -->\n<p class=\"b b\" style=\"x:1;y:2\">t</p>\n";
        assert_eq!(remaining(".a { x: 1; y: 2 }", html), vec!["duplicate/classes"]);
        assert!(remaining("/* tidy-ignore-file */\n.a { x: 1 }\n.a { x: 1 }", "").is_empty());
        let related = remaining("/* tidy-ignore-file */\n.a { x: 1; y: 2 }", "<p style=\"x:1;y:2\">t</p>");
        assert_eq!(related, vec!["use/exact"], "the class a `use` finding points to is not one of its locations");
    }
}

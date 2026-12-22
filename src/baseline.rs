use crate::checks::{Category, Finding, Location, Project, effective};
use crate::css::Rule;
use crate::walk::rel;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const FILE_NAME: &str = "tidy-baseline.json";
const VERSION: u64 = 1;

static LINE_PAIR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" \(lines \d+ and \d+\)").unwrap());

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Fingerprint {
    check: String,
    files: Vec<String>,
    key: String,
}

#[derive(Debug, Default)]
pub struct Baseline(Vec<(Fingerprint, usize)>);

struct Describer<'a> {
    rules: HashMap<(&'a Path, usize, (usize, usize)), &'a Rule>,
    root: PathBuf,
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| crate::walk::absolute(p))
}

impl<'a> Describer<'a> {
    fn new(project: &'a Project, root: &Path) -> Self {
        let rules = project.rules.iter().map(|r| ((r.file.as_path(), r.line, r.span), r)).collect();
        Describer { rules, root: canonical(root) }
    }

    fn path(&self, file: &Path) -> String {
        let real = canonical(file);
        real.strip_prefix(&self.root).unwrap_or(&real).to_string_lossy().replace('\\', "/")
    }

    fn rule(&self, location: &Location) -> Option<&'a Rule> {
        let span = location.span?;
        self.rules.get(&(location.file.as_path(), location.line, span)).copied()
    }

    fn fingerprint(&self, finding: &Finding) -> Fingerprint {
        let rules: Vec<&Rule> = finding.locations.iter().filter_map(|l| self.rule(l)).collect();
        let key = match (finding.category, finding.sub, rules.as_slice()) {
            (Category::Duplicate, "selectors", [first, ..]) => in_context(&first.selector, first),
            (Category::Duplicate, "blocks", [first, ..]) => {
                let body: Vec<String> = effective(&first.decls).iter().map(|(p, v)| format!("{p}: {v}")).collect();
                in_context(&format!("{{ {} }}", body.join("; ")), first)
            }
            (Category::Duplicate, "partial", [first, second]) => {
                let mut pair = [first.selector.as_str(), second.selector.as_str()];
                pair.sort_unstable();
                in_context(&pair.join(" ~ "), first)
            }
            (Category::Duplicate, "conflict", _) => {
                finding.summary.split(';').next().unwrap_or_default().to_string()
            }
            (Category::Move, "inline", _) => {
                let text = finding.summary.split(" matches no existing class").next().unwrap_or_default();
                text[text.find('{').unwrap_or(0)..].to_string()
            }
            (Category::Move, "style-block", _) => "<style> block".to_string(),
            _ => without_positions(finding),
        };
        let mut files: Vec<String> = finding
            .locations
            .iter()
            .map(|l| match self.rule(l) {
                Some(rule) if finding.sub == "blocks" => format!("{} {}", self.path(&l.file), rule.selector),
                _ => self.path(&l.file),
            })
            .collect();
        files.sort();
        Fingerprint {
            check: format!("{}/{}", finding.category.slug(), finding.sub),
            files,
            key: key.split_whitespace().collect::<Vec<_>>().join(" "),
        }
    }
}

fn in_context(subject: &str, rule: &Rule) -> String {
    if rule.context.is_empty() { subject.to_string() } else { format!("{subject} inside {}", rule.context) }
}

fn without_positions(finding: &Finding) -> String {
    let mut text = LINE_PAIR.replace_all(&finding.summary, "").into_owned();
    for l in finding.related.iter().chain(&finding.locations) {
        let position = format!("{}:{}", rel(&l.file), l.line);
        for wrapped in [format!(" ({position})"), format!("{position}, ")] {
            text = text.replace(&wrapped, "");
        }
    }
    text
}

fn contains_all(recorded: &[String], found: &[String]) -> bool {
    let mut rest = recorded.iter();
    found.iter().all(|f| rest.any(|r| r == f))
}

fn json(text: &str) -> String {
    Value::from(text).to_string()
}

fn render(entries: &BTreeMap<Fingerprint, usize>) -> String {
    let lines: Vec<String> = entries
        .iter()
        .map(|(print, count)| {
            let files: Vec<String> = print.files.iter().map(|f| json(f)).collect();
            format!(
                "    {{\"check\": {}, \"files\": [{}], \"key\": {}, \"count\": {count}}}",
                json(&print.check),
                files.join(", "),
                json(&print.key)
            )
        })
        .collect();
    let body = if lines.is_empty() { String::new() } else { format!("\n{}\n  ", lines.join(",\n")) };
    format!("{{\n  \"version\": {VERSION},\n  \"findings\": [{body}]\n}}\n")
}

fn entry(value: &Value) -> Option<(Fingerprint, usize)> {
    let text = |key: &str| value.get(key)?.as_str().map(str::to_string);
    let files = value.get("files")?.as_array()?;
    let mut files: Vec<String> = files.iter().map(|f| f.as_str().map(str::to_string)).collect::<Option<_>>()?;
    files.sort();
    let count = usize::try_from(value.get("count")?.as_u64()?).ok()?;
    Some((Fingerprint { check: text("check")?, files, key: text("key")? }, count))
}

fn parse(text: &str) -> Result<Baseline, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if value.get("version").and_then(Value::as_u64) != Some(VERSION) {
        return Err(format!("expected \"version\": {VERSION}"));
    }
    let findings = value.get("findings").and_then(Value::as_array).ok_or("expected a \"findings\" list")?;
    findings
        .iter()
        .enumerate()
        .map(|(i, v)| entry(v).ok_or_else(|| format!("finding {} is malformed", i + 1)))
        .collect::<Result<_, _>>()
        .map(Baseline)
}

pub fn load(file: &Path) -> Result<Option<Baseline>, String> {
    let fail = |e: String| format!("{}: {e} (fix it, or rewrite it with --baseline)", rel(file));
    match std::fs::read_to_string(file) {
        Ok(text) => parse(&text).map(Some).map_err(fail),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(fail(e.to_string())),
    }
}

pub fn write(file: &Path, findings: &[Finding], project: &Project, root: &Path) -> Result<(), String> {
    let describer = Describer::new(project, root);
    let mut entries: BTreeMap<Fingerprint, usize> = BTreeMap::new();
    for f in findings {
        *entries.entry(describer.fingerprint(f)).or_default() += 1;
    }
    std::fs::write(file, render(&entries)).map_err(|e| format!("writing {}: {e}", rel(file)))
}

impl Baseline {
    pub fn split(&self, findings: Vec<Finding>, project: &Project, root: &Path) -> (Vec<Finding>, Vec<Finding>) {
        let describer = Describer::new(project, root);
        let prints: Vec<Fingerprint> = findings.iter().map(|f| describer.fingerprint(f)).collect();
        let known = self.matching(&prints);
        let (known, new): (Vec<_>, Vec<_>) = findings.into_iter().zip(known).partition(|(_, k)| *k);
        let strip = |v: Vec<(Finding, bool)>| v.into_iter().map(|(f, _)| f).collect();
        (strip(known), strip(new))
    }

    fn matching(&self, prints: &[Fingerprint]) -> Vec<bool> {
        let mut left: Vec<usize> = self.0.iter().map(|(_, count)| *count).collect();
        let mut by_subject: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
        for (i, (print, _)) in self.0.iter().enumerate() {
            by_subject.entry((&print.check, &print.key)).or_default().push(i);
        }
        let mut known = vec![false; prints.len()];
        for exact in [true, false] {
            for (print, known) in prints.iter().zip(&mut known) {
                if *known {
                    continue;
                }
                let candidates = by_subject.get(&(print.check.as_str(), print.key.as_str()));
                let found = candidates.into_iter().flatten().copied().find(|&i| {
                    let recorded = &self.0[i].0.files;
                    left[i] > 0
                        && if exact { *recorded == print.files } else { contains_all(recorded, &print.files) }
                });
                if let Some(i) = found {
                    left[i] -= 1;
                    *known = true;
                }
            }
        }
        known
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::testutil::*;

    fn prints(css: &str, html: &str) -> Vec<Fingerprint> {
        let p = project(&[("a.css", css)], &[("i.html", html)]);
        let d = Describer::new(&p, Path::new("."));
        let mut out: Vec<Fingerprint> = run_all(&p).iter().map(|f| d.fingerprint(f)).collect();
        out.sort();
        out
    }

    const CSS: &str = ".center-text { text-align: center; color: #333 }\n\
        .w { color: red; color: red; margin: 0; margin: 1px }\n\
        .x { a: 1; b: 2; c: 3; d: 4 }\n.y { a: 1; b: 2; c: 3; d: 0 }\n\
        .z { color: blue !important }\n@media (x) { .z { a: 1; b: 2 } .q { a: 1; b: 2 } .q { e: 1 } }\n";
    const HTML: &str = "<p class=\"a a p-2 p-4\" style=\"text-align:center;color:#333\">x</p>\n\
        <p style=\"text-align:center;color:#333;top:0\">x</p>\n<p class=\"z w\" style=\"color:red\">y</p>\n\
        <style>.s { k: 1 }</style>\n";

    #[test]
    fn fingerprints_survive_line_shifts() {
        let before = prints(CSS, HTML);
        let after = prints(&format!("\n\n.new {{ zz: 1 }}\n\n{CSS}"), &format!("\n\n<br>\n{HTML}"));
        assert!(before.len() > 8, "{before:#?}");
        assert_eq!(before, after);
        assert!(before.iter().all(|p| !p.key.contains("a.css:") && !p.key.contains("i.html:")), "{before:#?}");
    }

    #[test]
    fn counts_and_growth_are_new_but_shrinking_is_not() {
        let recorded = |css: &str| {
            let entries = prints(css, "").into_iter().fold(BTreeMap::new(), |mut m, p| {
                *m.entry(p).or_default() += 1;
                m
            });
            parse(&render(&entries)).unwrap()
        };
        let two = ".a { x: 1 }\n.a { x: 2 }\n";
        let three = format!("{two}.a {{ x: 3 }}\n");
        assert_eq!(recorded(two).matching(&prints(&three, "")), vec![false]);
        assert_eq!(recorded(&three).matching(&prints(two, "")), vec![true]);
        let props = ".w { c: 1; c: 1 }";
        let twice = ".w { c: 1; c: 1; c: 1 }";
        assert_eq!(recorded(props).matching(&prints(twice, "")), vec![true, false]);
    }

    #[test]
    fn corrupt_files_are_rejected() {
        for bad in ["", "{", "[]", "{\"version\": 2, \"findings\": []}", "{\"version\": 1}", "{\"version\":1,\"findings\":[{}]}"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(&render(&BTreeMap::new())).unwrap().0.is_empty());
    }
}

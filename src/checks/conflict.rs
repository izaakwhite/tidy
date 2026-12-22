
use super::{Category, Finding, Location, Project, Severity, effective};
use crate::css::Rule;
use crate::markup::{ClassAttr, Markup};
use crate::tailwind::{self, Overlap, Utility};
use crate::walk::rel;
use colored::Colorize;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static SINGLE_CLASS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\.(-?[A-Za-z_][\w-]*)$").unwrap());
static CLASS_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.(-?[A-Za-z_][\w-]*)").unwrap());

const STATE_CLASSES: &[&str] = &[
    "active", "disabled", "selected", "open", "closed", "current", "checked", "expanded", "collapsed", "focused",
    "invalid", "valid", "loading",
];

fn compose(message: &str, notes: &[String], hint: &str) -> String {
    let mut s = message.to_string();
    for n in notes {
        s.push('\n');
        s.push_str(n);
    }
    s.push('\n');
    s.push_str(hint);
    s
}

fn and_list(items: &[impl AsRef<str>]) -> String {
    match items {
        [] => String::new(),
        [one] => one.as_ref().to_string(),
        [init @ .., last] => {
            format!("{} and {}", init.iter().map(|s| s.as_ref()).collect::<Vec<_>>().join(", "), last.as_ref())
        }
    }
}

fn token_span(m: &Markup, c: &ClassAttr, token: &str) -> (usize, usize) {
    let (s, e) = c.value_span;
    let raw = &m.src[s..e];
    let mut pos = 0;
    for part in raw.split_whitespace() {
        let Some(off) = raw[pos..].find(part).map(|o| o + pos) else { break };
        pos = off + part.len();
        if part == token {
            return (s + off, s + pos);
        }
    }
    (s, e)
}

fn token_loc(m: &Markup, c: &ClassAttr, token: &str, label: String) -> Location {
    let span = token_span(m, c, token);
    let line = m.src[..span.0].matches('\n').count() + 1;
    Location::at(&m.path, line, span, label)
}

pub fn conflict(project: &Project, prefix: &str) -> Vec<Finding> {
    let index = StyleIndex::new(&project.rules);
    let mut out = Vec::new();
    for m in &project.markups {
        for c in m.classes.iter().filter(|c| !c.branching) {
            let mut seen = HashSet::new();
            let tokens: Vec<&str> = c.tokens.iter().map(String::as_str).filter(|t| seen.insert(*t)).collect();
            let utils: Vec<Utility> = tokens.iter().filter_map(|t| tailwind::parse(t, prefix)).collect();
            tailwind_findings(m, c, &utils, &mut out);
            let plain: Vec<&str> =
                tokens.iter().copied().filter(|t| tailwind::parse(t, prefix).is_none()).collect();
            stylesheet_findings(m, c, &plain, &index, &mut out);
        }
    }
    out
}


fn tailwind_findings(m: &Markup, c: &ClassAttr, utils: &[Utility], out: &mut Vec<Finding>) {
    let mut groups: Vec<Vec<&Utility>> = Vec::new();
    for u in utils {
        match groups.iter_mut().find(|g| g[0].overlap(u) == Overlap::Full) {
            Some(g) => g.push(u),
            None => groups.push(vec![u]),
        }
    }
    for g in groups.iter().filter(|g| g.len() > 1) {
        out.push(full_finding(m, c, g));
    }
    for (i, a) in groups.iter().enumerate() {
        for b in &groups[i + 1..] {
            if let Overlap::Partial(shared) = a[0].overlap(b[0]) {
                out.push(partial_finding(m, c, a[0], b[0], &shared));
            }
        }
    }
}

fn full_finding(m: &Markup, c: &ClassAttr, g: &[&Utility]) -> Finding {
    let names: Vec<&str> = g.iter().map(|u| u.token).collect();
    let label = &g[0].label;
    let both = if names.len() == 2 { "both" } else { "all" };
    let why = "only one applies (which one depends on Tailwind's CSS order, not class order)";
    let alternatives = names.join(" or ");
    let summary = format!("{} {both} set {label}; {why}", and_list(&names));
    let action = if names.len() == 2 {
        format!("remove one of {}", names.join(" / "))
    } else {
        format!("remove all but one of {}", names.join(" / "))
    };
    let bold: Vec<String> = names.iter().map(|n| n.bold().to_string()).collect();
    let message = format!("{} {both} set {label}", and_list(&bold));
    let notes = vec![why.dimmed().to_string()];
    let hint = format!("→ keep one: remove {alternatives}").green().to_string();
    let locations = g
        .iter()
        .enumerate()
        .map(|(i, u)| {
            let l = if i == 0 { format!("sets {label}") } else { format!("also sets {label}") };
            token_loc(m, c, u.token, l)
        })
        .collect();
    Finding {
        category: Category::Duplicate,
        sub: "conflict",
        severity: Severity::Error,
        locations,
        summary,
        action,
        details: compose(&message, &notes, &hint),
        message,
        notes,
        hint,
        related: Vec::new(),
        fix: None,
    }
}

fn partial_finding(m: &Markup, c: &ClassAttr, a: &Utility, b: &Utility, shared: &[String]) -> Finding {
    let on = and_list(shared);
    let summary = format!(
        "{} ({}) and {} ({}) overlap on {on}; there, which one applies depends on Tailwind's CSS order, not class order",
        a.token, a.label, b.token, b.label
    );
    let action = format!(
        "if {} should override {} on {on}, keep both; otherwise remove one of {} / {}",
        b.token, a.token, a.token, b.token
    );
    let message = format!("{} and {} overlap on {on}", a.token.bold(), b.token.bold());
    let notes = vec![
        format!("{} sets {}, {} sets {}; Tailwind's CSS order decides the overlap", a.token, a.label, b.token, b.label)
            .dimmed()
            .to_string(),
    ];
    let hint = format!("→ intended refinement? fine; otherwise remove {} or {}", a.token, b.token).green().to_string();
    Finding {
        category: Category::Duplicate,
        sub: "conflict",
        severity: Severity::Warning,
        locations: vec![
            token_loc(m, c, a.token, format!("sets {}", a.label)),
            token_loc(m, c, b.token, format!("also sets {on}")),
        ],
        summary,
        action,
        details: compose(&message, &notes, &hint),
        message,
        notes,
        hint,
        related: Vec::new(),
        fix: None,
    }
}


struct StyleIndex<'a> {
    rules: HashMap<&'a str, Vec<&'a Rule>>,
    compound: HashSet<(&'a str, &'a str)>,
}

impl<'a> StyleIndex<'a> {
    fn new(rules: &'a [Rule]) -> Self {
        let mut by_class: HashMap<&str, Vec<&Rule>> = HashMap::new();
        let mut compound = HashSet::new();
        for r in rules {
            if let Some(name) = SINGLE_CLASS.captures(&r.selector).and_then(|c| c.get(1)) {
                by_class.entry(name.as_str()).or_default().push(r);
                continue;
            }
            for part in r.selector.split(',') {
                let part = part.trim();
                if part.contains([' ', '>', '+', '~']) {
                    continue;
                }
                let names: Vec<&str> = CLASS_NAME.captures_iter(part).filter_map(|c| c.get(1)).map(|m| m.as_str()).collect();
                for (i, a) in names.iter().enumerate() {
                    for b in &names[i + 1..] {
                        compound.insert((*a, *b));
                        compound.insert((*b, *a));
                    }
                }
            }
        }
        StyleIndex { rules: by_class, compound }
    }

    fn rules_for(&self, class: &str, m: &Markup) -> Vec<&'a Rule> {
        self.rules.get(class).into_iter().flatten().copied().filter(|r| r.applies_to(&m.path)).collect()
    }
}

fn is_modifier(base: &str, other: &str) -> bool {
    other.strip_prefix(base).is_some_and(|rest| {
        ["--", "__", "-", "_"].iter().any(|sep| rest.strip_prefix(sep).is_some_and(|r| !r.is_empty()))
    })
}

fn is_state(name: &str) -> bool {
    STATE_CLASSES.contains(&name) || name.starts_with("is-") || name.starts_with("has-")
}

pub fn intentional(a: &str, b: &str, compound: &HashSet<(&str, &str)>) -> bool {
    is_modifier(a, b) || is_modifier(b, a) || is_state(a) || is_state(b) || compound.contains(&(a, b))
}

struct Clash<'r> {
    prop: &'r str,
    a: (&'r Rule, &'r str),
    b: (&'r Rule, &'r str),
}

fn clashes<'r>(ra: &[&'r Rule], rb: &[&'r Rule]) -> Vec<Clash<'r>> {
    let mut out: Vec<Clash> = Vec::new();
    for &x in ra {
        let mx = effective(&x.decls);
        for &y in rb.iter().filter(|y| y.context == x.context) {
            let my = effective(&y.decls);
            for (p, va) in &mx {
                let Some(vb) = my.get(p) else { continue };
                if va == vb || va.ends_with("!important") != vb.ends_with("!important") {
                    continue;
                }
                if !out.iter().any(|c| c.prop == *p) {
                    out.push(Clash { prop: p, a: (x, va), b: (y, vb) });
                }
            }
        }
    }
    out
}

fn decl_loc(r: &Rule, prop: &str, class: &str) -> Location {
    match r.decls.iter().rev().find(|d| d.prop == prop && d.span != (0, 0)) {
        Some(d) => Location::at(&r.file, d.line, d.span, format!(".{class}")),
        None => Location::at(&r.file, r.line, r.span, format!(".{class}")),
    }
}

fn stylesheet_findings(m: &Markup, c: &ClassAttr, plain: &[&str], index: &StyleIndex, out: &mut Vec<Finding>) {
    for (i, a) in plain.iter().enumerate() {
        let ra = index.rules_for(a, m);
        for b in &plain[i + 1..] {
            let rb = index.rules_for(b, m);
            if intentional(a, b, &index.compound) {
                continue;
            }
            let cl = clashes(&ra, &rb);
            if cl.is_empty() {
                continue;
            }
            out.push(stylesheet_finding(m, c, a, b, &cl));
        }
    }
}

fn stylesheet_finding(m: &Markup, c: &ClassAttr, a: &str, b: &str, cl: &[Clash]) -> Finding {
    let props: Vec<&str> = cl.iter().map(|x| x.prop).collect();
    let props_text = and_list(&props);
    let values: Vec<String> = cl.iter().map(|x| format!("{} ({} vs {})", x.prop, x.a.1, x.b.1)).collect();
    let first = &cl[0];
    let (fa, fb) = (first.a.0, first.b.0);
    let order = if fa.file == fb.file {
        let winner = if (fb.line, fb.span) > (fa.line, fa.span) { b } else { a };
        let file = fa.file.file_name().map_or_else(|| rel(&fa.file), |n| n.to_string_lossy().into_owned());
        format!("wins: .{winner} (later in {file})")
    } else {
        format!("depends on stylesheet load order ({} vs {})", rel(&fa.file), rel(&fb.file))
    };
    let summary = format!(".{a} and .{b} both set {} on one element; {order}", values.join(", "));
    let action = format!(
        "set {props_text} in only one of .{a} / .{b}, or drop one class here"
    );
    let message = format!("{} and {} both set {}", format!(".{a}").bold(), format!(".{b}").bold(), props_text.bold());
    let notes = vec![values.join(", ").yellow().to_string(), order.dimmed().to_string()];
    let hint = format!("→ keep {props_text} in one place: .{a} or .{b}").green().to_string();
    let mut related = Vec::new();
    for x in cl {
        related.push(decl_loc(x.a.0, x.prop, a));
        related.push(decl_loc(x.b.0, x.prop, b));
    }
    Finding {
        category: Category::Duplicate,
        sub: "conflict",
        severity: Severity::Warning,
        locations: vec![
            token_loc(m, c, a, format!("sets {props_text}")),
            token_loc(m, c, b, format!("also sets {props_text}")),
        ],
        summary,
        action,
        details: compose(&message, &notes, &hint),
        message,
        notes,
        hint,
        related,
        fix: None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    fn run(css: &[(&str, &str)], markup: &str) -> Vec<Finding> {
        let p = project(css, &[("a.tsx", markup)]);
        conflict(&p, "")
    }

    fn tw(class: &str) -> Vec<Finding> {
        run(&[], &format!(r#"<div className="{class}" />"#))
    }

    #[test]
    fn tailwind_full_conflict_message_and_carets() {
        let f = tw("p-2 flex p-4");
        assert_eq!(f.len(), 1);
        let x = &f[0];
        assert_eq!(x.severity, Severity::Error);
        assert_eq!(
            x.summary,
            "p-2 and p-4 both set padding; only one applies (which one depends on Tailwind's CSS order, not class order)"
        );
        assert_eq!(x.action, "remove one of p-2 / p-4");
        assert!(x.hint.contains("keep one: remove p-2 or p-4"));
        assert!(x.fix.is_none());
        assert_eq!(x.locations.len(), 2);
        assert_eq!(x.locations[0].label, "sets padding");
        assert_eq!(x.locations[1].label, "also sets padding");
        let src = r#"<div className="p-2 flex p-4" />"#;
        let (s, e) = x.locations[1].span.unwrap();
        assert_eq!(&src[s..e], "p-4");
    }

    #[test]
    fn tailwind_cases() {
        assert_eq!(tw("p-2 p-4 p-6").len(), 1, "one finding per family");
        assert!(tw("p-2 p-4 p-6")[0].summary.starts_with("p-2, p-4 and p-6 all set padding"));
        assert_eq!(tw("md:p-2 md:p-4").len(), 1);
        assert_eq!(tw("text-red-500 text-blue-600").len(), 1);
        assert_eq!(tw("!p-2 !p-[3px]").len(), 1);
        for clean in ["p-2 md:p-4", "text-sm text-red-500", "px-2 py-4", "flex items-center justify-between", "p-4 p-4"] {
            assert!(tw(clean).is_empty(), "{clean}");
        }
    }

    #[test]
    fn tailwind_partial_overlap_is_a_softer_warning() {
        let f = tw("p-4 px-2");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].severity, Severity::Warning);
        assert!(f[0].summary.starts_with("p-4 (padding) and px-2 (horizontal padding) overlap on padding-left and padding-right"), "{}", f[0].summary);
        assert!(tw("m-2 mt-4")[0].summary.contains("overlap on margin-top"));
        assert!(tw("inset-0 top-2")[0].summary.contains("overlap on top"));
        assert!(tw("rounded rounded-t-lg")[0].summary.contains("border-top-left-radius and border-top-right-radius"));
    }

    #[test]
    fn tailwind_prefix() {
        let p = project(&[], &[("a.tsx", r#"<i className="tw-p-2 tw-p-4 p-2 p-4" />"#)]);
        let f = conflict(&p, "tw-");
        assert_eq!(f.len(), 1);
        assert!(f[0].summary.starts_with("tw-p-2 and tw-p-4"));
    }

    const CSS: &str = ".card { padding: 8px; color: #111 }\n.compact { padding: 4px }\n.btn { padding: 8px }\n.btn--large { padding: 12px }\n.btn-large { padding: 14px }\n.card_compact { padding: 2px }\n.is-active { padding: 0 }\n.a { margin: 0 }\n.b { margin: 1px }\n.a.b { margin: 2px }\n.same1 { gap: 1px }\n.same2 { gap: 1px }\n.imp { top: 0 !important }\n.top { top: 1px }\n";

    #[test]
    fn stylesheet_same_file_later_rule_wins() {
        let f = run(&[("global.css", CSS)], r#"<div class="card compact" />"#);
        assert_eq!(f.len(), 1);
        let x = &f[0];
        assert_eq!(x.severity, Severity::Warning);
        assert_eq!(x.summary, ".card and .compact both set padding (8px vs 4px) on one element; wins: .compact (later in global.css)");
        assert_eq!(x.related.len(), 2, "both rule definitions are shown");
        assert_eq!(x.related[0].label, ".card");
        assert_eq!(x.locations[1].label, "also sets padding");
    }

    #[test]
    fn stylesheet_cross_file_depends_on_load_order() {
        let f = run(&[("a.css", ".card { padding: 8px }"), ("b.css", ".tight { padding: 2px }")], r#"<p class="tight card" />"#);
        assert_eq!(f.len(), 1);
        assert!(f[0].summary.ends_with("depends on stylesheet load order (b.css vs a.css)"), "{}", f[0].summary);
    }

    #[test]
    fn stylesheet_modifier_and_override_exemptions() {
        for clean in [
            "btn btn--large",
            "btn btn-large",
            "card card_compact",
            "card is-active",
            "a b",
            "same1 same2",
            "imp top",
            "card",
            "card p-4",
        ] {
            let f = run(&[("global.css", CSS)], &format!(r#"<div class="{clean}" />"#));
            assert!(f.is_empty(), "{clean}: {:?}", f.iter().map(|f| &f.summary).collect::<Vec<_>>());
        }
        assert!(is_modifier("btn", "btn--large") && is_modifier("card", "card_compact"));
        assert!(!is_modifier("btn", "btnx") && !is_modifier("btn", "btn-") && !is_modifier("card", "compact"));
    }

    #[test]
    fn stylesheet_contexts_must_match() {
        let css = ".x { padding: 1px }\n@media (min-width: 1px) { .y { padding: 2px } }";
        assert!(run(&[("a.css", css)], r#"<i class="x y" />"#).is_empty());
    }
}

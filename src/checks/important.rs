use super::use_::style_loc;
use super::{Category, Finding, Location, Project, Severity};
use crate::css::{self, Decl, Rule};
use crate::markup::{self, InlineStyle, Markup};
use crate::walk::rel;
use colored::Colorize;
use regex::Regex;
use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

const ESCAPED: u32 = 0xF0000;
static CLASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.(-?[A-Za-z_\u{F0000}-\u{FFFFD}][\w\u{F0000}-\u{FFFFD}-]*)").unwrap());
static TYPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([A-Za-z][\w-]*)").unwrap());
static PSEUDO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"::?[A-Za-z-]+").unwrap());
static EXPR_CLASS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"["'`]([^"'`$]*)["'`]|\b(?:styles|classes|css)\s*(?:\.\s*([A-Za-z_][\w-]*)|\[\s*["']([^"']+)["']\s*\])|\bclass:([A-Za-z_][\w-]*)"#)
        .unwrap()
});
static CLASS_EXPR_ATTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?:^|[\s])(?:className|class|:class|v-bind:class|\[class\])\s*=\s*"#).unwrap());

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub classes: Vec<String>,
    pub tag: Option<String>,
    pub states: Vec<String>,
    pub contextual: bool,
}

pub fn target(sel: &str) -> Option<Target> {
    let sel = css::normalize_selector(sel);
    let mut depth = 0i32;
    let mut start = 0;
    for (i, ch) in sel.char_indices() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ' ' if depth <= 0 => start = i + 1,
            _ => {}
        }
    }
    let last = &sel[start..];
    if matches!(last, ">" | "+" | "~") || last.is_empty() {
        return None;
    }
    let mut flat = String::new();
    let mut depth = 0i32;
    let mut chars = last.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if let Some(e) = chars.next().and_then(|e| char::from_u32(ESCAPED + e as u32))
                    && depth <= 0
                {
                    flat.push(e);
                }
            }
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            c if depth <= 0 => flat.push(c),
            _ => {}
        }
    }
    let mut states = Vec::new();
    for p in PSEUDO.find_iter(&flat) {
        let p = p.as_str();
        let name = p.trim_start_matches(':').to_ascii_lowercase();
        if p.starts_with("::") || matches!(name.as_str(), "before" | "after" | "first-line" | "first-letter") {
            return None;
        }
        states.push(p.to_string());
    }
    let without_pseudo = PSEUDO.replace_all(&flat, "");
    let classes: Vec<String> = CLASS
        .captures_iter(&without_pseudo)
        .map(|c| c[1].chars().map(unescape).collect())
        .collect();
    if classes.is_empty() {
        return None;
    }
    let tag = TYPE.captures(&without_pseudo).map(|c| c[1].to_ascii_lowercase());
    Some(Target { classes, tag, states, contextual: start > 0 })
}


fn unescape(c: char) -> char {
    (c as u32).checked_sub(ESCAPED).and_then(char::from_u32).unwrap_or(c)
}
impl Target {
    fn matches(&self, tokens: &[String], tag_name: &str) -> bool {
        self.classes.iter().all(|c| tokens.iter().any(|t| t == c))
            && self.tag.as_ref().is_none_or(|t| t.eq_ignore_ascii_case(tag_name))
    }
}

struct RuleDecl<'a> {
    rule: &'a Rule,
    decl: &'a Decl,
    selector: String,
    target: Target,
}

fn reaches(rule: &Rule, m: &Markup) -> bool {
    let imported = || rule.file.file_name().is_some_and(|n| m.src.contains(n.to_string_lossy().as_ref()));
    rule.applies_to(&m.path) || (css::is_css_module(&rule.file) && imported())
}

fn is_important(d: &Decl) -> bool {
    d.value.ends_with("!important")
}

fn bare(v: &str) -> &str {
    v.strip_suffix("!important").unwrap_or(v).trim_end()
}

fn rule_decls(rules: &[Rule]) -> Vec<RuleDecl<'_>> {
    let mut out = Vec::new();
    for rule in rules {
        for sel in css::split_top_level(&rule.selector, ',') {
            let Some(t) = target(sel) else { continue };
            for decl in &rule.decls {
                out.push(RuleDecl { rule, decl, selector: sel.trim().to_string(), target: t.clone() });
            }
        }
    }
    out
}

fn decl_loc(project: &Project, rd: &RuleDecl, label: &str) -> Location {
    let (s, e) = rd.decl.span;
    let span = project
        .source(&rd.rule.file)
        .and_then(|src| src.get(s..e))
        .and_then(|text| if is_important(rd.decl) { text.rfind('!') } else { None })
        .map(|i| (s + i, e))
        .unwrap_or((s, e));
    Location::at(&rd.rule.file, rd.decl.line, span, label)
}

fn caveats(rd: &RuleDecl) -> (String, Vec<String>) {
    let mut short = Vec::new();
    let mut notes = Vec::new();
    if !rd.target.states.is_empty() {
        let st = rd.target.states.join("");
        short.push(format!("only while {st}"));
        notes.push(format!("lower confidence: the rule applies only while {st}"));
    }
    if !rd.rule.context.is_empty() {
        short.push(format!("inside {}", rd.rule.context));
        notes.push(format!("applies only inside {}", rd.rule.context));
    }
    if rd.target.contextual {
        notes.push(format!("applies only where the full selector {} matches", rd.selector));
    }
    let short = if short.is_empty() { String::new() } else { format!(" ({})", short.join(", ")) };
    (short, notes)
}

fn fix_into(rd: &RuleDecl) -> String {
    if rd.target.contextual || !rd.target.states.is_empty() {
        rd.selector.clone()
    } else {
        format!(".{}", rd.target.classes[0])
    }
}

fn rule_text(rd: &RuleDecl) -> String {
    format!("{} {{ {}: {} }}", rd.selector, rd.decl.prop, rd.decl.value)
}

fn finding(locations: Vec<Location>, summary: String, action: String, message: String, notes: Vec<String>, hint: String) -> Finding {
    let mut details = vec![message.clone()];
    details.extend(notes.iter().map(|n| n.dimmed().to_string()));
    details.push(hint.clone());
    Finding {
        category: Category::Move,
        sub: "important",
        severity: Severity::Warning,
        locations,
        summary,
        action,
        details: details.join("\n"),
        message,
        notes: notes.into_iter().map(|n| n.dimmed().to_string()).collect(),
        hint,
        related: Vec::new(),
        fix: None,
    }
}

fn rule_beats_inline(project: &Project, m: &Markup, style: &InlineStyle, rd: &RuleDecl, weak: bool) -> Finding {
    let prop = rd.decl.prop.as_str();
    let (short, mut notes) = caveats(rd);
    let into = fix_into(rd);
    let hint = format!("→ keep {prop} in one place: remove it from the inline style (and drop !important), or move the inline {prop} into a class")
        .green()
        .to_string();
    let action = format!("keep {prop} in one place: remove it from the inline style and drop !important, or move it into {into}");
    let (summary, message) = if weak {
        notes.insert(0, format!("the element gets {} through a class expression", into));
        (
            format!(
                "{} sets {prop} !important to beat an inline style ({}:{}) on an element that gets the class through an expression{short}",
                rd.selector,
                rel(&m.path),
                style.line
            ),
            format!(
                "{} overrides an inline {prop}; the style is split across two places",
                format!("`{}`", rule_text(rd)).bold()
            ),
        )
    } else {
        (
            format!("{} sets {prop} !important to beat the inline style{short}", rd.selector),
            format!(
                "{} overrides the inline style {prop} on this element; the style is split across two places",
                format!("`{}`", rule_text(rd)).bold()
            ),
        )
    };
    let inline_loc = style_loc(m, style, format!("inline {prop}"));
    let rule_loc = decl_loc(project, rd, "!important");
    let locations = if weak { vec![rule_loc, inline_loc] } else { vec![inline_loc, rule_loc] };
    finding(locations, summary, action, message, notes, hint)
}

fn inline_beats_rule(project: &Project, m: &Markup, style: &InlineStyle, d: &Decl, rd: &RuleDecl) -> Finding {
    let prop = d.prop.as_str();
    let (short, notes) = caveats(rd);
    let hint = format!("→ keep {prop} in one place: drop it from {}, or remove the inline {prop} and its !important", rd.selector)
        .green()
        .to_string();
    finding(
        vec![style_loc(m, style, format!("inline {prop} !important")), decl_loc(project, rd, "overridden")],
        format!(
            "inline {prop} !important beats {} ({}:{}){short}",
            rd.selector,
            rel(&rd.rule.file),
            rd.decl.line
        ),
        format!(
            "keep {prop} in one place: set it only in {} ({prop}: {}) and remove it from the inline style, or drop it from {}",
            fix_into(rd),
            bare(&d.value),
            rd.selector
        ),
        format!(
            "inline {} overrides {} on this element; the style is split across two places",
            format!("`{prop}: {}`", d.value).bold(),
            format!("`{} {{ {prop}: {} }}`", rd.selector, rd.decl.value).bold()
        ),
        notes,
        hint,
    )
}

fn expression_classes(src: &str, pos: usize) -> Vec<String> {
    let Some(tag) = markup::enclosing_tag(src, pos) else { return Vec::new() };
    let text = &src[tag.span.0..tag.span.1];
    let mut out = Vec::new();
    for attr in CLASS_EXPR_ATTR.find_iter(text) {
        let at = tag.span.0 + attr.end();
        if !tag.is_top_level(tag.span.0 + attr.start() + 1) {
            continue;
        }
        let value = match src.as_bytes().get(at) {
            Some(b'{') => markup::match_brace(src, at).map(|c| &src[at..=c]),
            Some(&q @ (b'"' | b'\'')) => src[at + 1..].find(q as char).map(|c| &src[at..at + 2 + c]),
            _ => None,
        };
        let Some(value) = value else { continue };
        let value = value.trim_matches(['"', '\'']);
        for c in EXPR_CLASS.captures_iter(value) {
            if let Some(lit) = c.get(1) {
                out.extend(lit.as_str().split_whitespace().map(str::to_string));
            }
            out.extend([c.get(2), c.get(3)].into_iter().flatten().map(|m| m.as_str().to_string()));
        }
    }
    let svelte: Vec<String> = EXPR_CLASS
        .captures_iter(text)
        .filter_map(|c| c.get(4).map(|m| m.as_str().to_string()))
        .collect();
    out.extend(svelte);
    out
}

pub fn fights(project: &Project) -> Vec<Finding> {
    let decls = rule_decls(&project.rules);
    let mut out = Vec::new();
    let mut reported: HashSet<(&Path, (usize, usize))> = HashSet::new();
    let mut weak = Vec::new();
    for m in &project.markups {
        for style in &m.styles {
            if style.dynamic || style.decls.is_empty() {
                continue;
            }
            if let Some(ec) = &style.element_classes {
                let tag_name = markup::tag_name(&m.code, ec.tag);
                let mut done: HashSet<(&Path, (usize, usize))> = HashSet::new();
                for rd in decls.iter().filter(|rd| rd.rule.applies_to(&m.path) && rd.target.matches(&ec.tokens, tag_name)) {
                    let Some(inline) = style.decls.iter().rev().find(|d| d.prop == rd.decl.prop) else { continue };
                    let key = (rd.rule.file.as_path(), rd.decl.span);
                    if is_important(rd.decl) {
                        if done.insert(key) {
                            reported.insert(key);
                            out.push(rule_beats_inline(project, m, style, rd, false));
                        }
                    } else if is_important(inline) && done.insert(key) {
                        out.push(inline_beats_rule(project, m, style, inline, rd));
                    }
                }
            } else {
                let tokens = expression_classes(&m.code, style.span.0);
                if tokens.is_empty() {
                    continue;
                }
                let tag_name = markup::enclosing_tag(&m.code, style.span.0)
                    .map(|t| t.name(&m.code).to_string())
                    .unwrap_or_default();
                for rd in decls
                    .iter()
                    .filter(|rd| is_important(rd.decl) && reaches(rd.rule, m) && rd.target.matches(&tokens, &tag_name))
                 {
                    if style.decls.iter().any(|d| d.prop == rd.decl.prop) {
                        weak.push((m, style, rd));
                    }
                }
            }
        }
    }
    for (m, style, rd) in weak {
        if reported.insert((rd.rule.file.as_path(), rd.decl.span)) {
            out.push(rule_beats_inline(project, m, style, rd, true));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    fn fights_in(css: &str, tsx: &str) -> Vec<Finding> {
        let p = project(&[("f.css", css)], &[("c.tsx", tsx)]);
        let f = fights(&p);
        assert!(f.iter().all(|x| x.sub == "important" && x.fix.is_none() && x.severity == Severity::Warning));
        f
    }

    #[test]
    fn last_compound_matching() {
        let t = |s| target(s).map(|t| (t.classes, t.tag, t.states, t.contextual));
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(t(".title"), Some((v(&["title"]), None, vec![], false)));
        assert_eq!(t(".card .title"), Some((v(&["title"]), None, vec![], true)));
        assert_eq!(t(".card > div.title"), Some((v(&["title"]), Some("div".into()), vec![], true)));
        assert_eq!(t(".title:hover"), Some((v(&["title"]), None, v(&[":hover"]), false)));
        assert_eq!(t(".a.b:not(.c)"), Some((v(&["a", "b"]), None, v(&[":not"]), false)));
        assert_eq!(t(".title .icon"), Some((v(&["icon"]), None, vec![], true)));
        assert_eq!(t(".title div"), None, "last compound has no class");
        assert_eq!(t(".title::before"), None, "pseudo-element is another box");
        assert_eq!(t(".title:after"), None);
        assert_eq!(t("[data-x='.y']"), None);
        assert_eq!(t(r".md\:p-4"), Some((v(&["md:p-4"]), None, vec![], false)));
    }

    #[test]
    fn rule_important_beats_inline() {
        let css = ".title {\n  color: red !important;\n  margin: 0;\n}";
        let f = fights_in(css, "<h1 className=\"title\" style={{ color: 'blue', margin: 4 }}/>");
        assert_eq!(f.len(), 1, "margin is not !important");
        assert_eq!(f[0].summary, ".title sets color !important to beat the inline style");
        assert_eq!(
            f[0].action,
            "keep color in one place: remove it from the inline style and drop !important, or move it into .title"
        );
        assert!(f[0].message.contains("`.title { color: red !important }` overrides the inline style color on this element"));
        assert_eq!((f[0].locations[0].file.to_str(), f[0].locations[0].line), (Some("c.tsx"), 1));
        let rule = &f[0].locations[1];
        assert_eq!(rule.line, 2);
        assert_eq!(&css[rule.span.unwrap().0..rule.span.unwrap().1], "!important");
    }

    #[test]
    fn compound_descendant_and_pseudo() {
        let css = ".card .title { color: red !important }\ndiv.title { padding: 0 !important }\np.title { margin: 0 !important }\n.title:hover { background: #fff !important }";
        let f = fights_in(css, "<div className=\"title\" style={{ color: 'blue', padding: 4, margin: 2, background: '#000' }}/>");
        let s: Vec<&str> = f.iter().map(|f| f.summary.as_str()).collect();
        assert_eq!(
            s,
            vec![
                ".card .title sets color !important to beat the inline style",
                "div.title sets padding !important to beat the inline style",
                ".title:hover sets background !important to beat the inline style (only while :hover)",
            ],
            "p.title does not match a div"
        );
        assert!(f[0].action.ends_with("move it into .card .title"));
        assert!(f[2].notes.iter().any(|n| n.contains("lower confidence")));
    }

    #[test]
    fn inline_important_beats_rule() {
        let f = fights_in(".note { color: #333 }", "<p className=\"note\" style={{ color: '#0f766e !important' }}/>");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].summary, "inline color !important beats .note (f.css:1)");
        assert_eq!(f[0].locations.len(), 2);
        let html = r#"<p class="note" style="color: red !important">x</p>"#;
        let p = project(&[("f.css", ".note { color: #333 }")], &[("i.html", html)]);
        assert_eq!(fights(&p).len(), 1);
    }

    #[test]
    fn rule_only_signal_and_dedupe() {
        let css = ".banner { color: red !important }\n.title { color: red !important }";
        let tsx = "<h2 className={cx('banner', on && 'x')} style={{ color: 'blue' }}/>\n<h2 className={cx('banner')} style={{ color: 'green' }}/>\n<h1 className={styles.title} style={{ color: 'blue' }}/>\n<h1 className=\"title\" style={{ color: 'blue' }}/>";
        let f = fights_in(css, tsx);
        let s: Vec<(&str, usize)> = f.iter().map(|f| (f.locations[0].file.to_str().unwrap(), f.locations[0].line)).collect();
        assert_eq!(s, vec![("c.tsx", 4), ("f.css", 1)]);
        assert!(f[1].summary.contains("through an expression"));
        assert!(f[1].summary.contains("c.tsx:1"));
    }

    #[test]
    fn clean_cases() {
        let css = ".card { padding: 16px !important }\n.u-hidden { display: none !important }\n.title { color: red !important }\n.plain { color: red }";
        let tsx = "<div className=\"card\" style={{ color: 'blue' }}/>\n<div className=\"u-hidden\"/>\n<p style={{ color: 'blue' }}/>\n<p className=\"plain\" style={{ color: 'blue' }}/>\n<p className=\"title\" style={{ color: c }}/>";
        assert!(fights_in(css, tsx).is_empty());
    }

    #[test]
    fn selected_by_move_flag() {
        let p = project(&[("f.css", ".t { color: red !important }")], &[("c.tsx", "<p className=\"t\" style={{ color: 'blue' }}/>")]);
        let mut all = subs(&run_single_use(&p));
        all.sort();
        assert_eq!(all, vec!["move/important", "move/inline"]);
        let sel = crate::checks::Selection::from_cli(&<crate::cli::Cli as clap::Parser>::parse_from(["tidy", "-m=important"]));
        let f = crate::checks::run(&p, &crate::checks::Options::default(), &sel);
        assert_eq!(subs(&f), vec!["move/important"]);
    }
}

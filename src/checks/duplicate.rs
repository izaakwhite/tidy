use super::{Category, Finding, Location, Options, Project, Severity, decl_text, effective, outranks, similarity};
use crate::css::{Decl, Rule};
use crate::fix::{Edit, Fix, Safety, decl_removal};
use crate::markup::Markup;
use crate::walk::rel;
use colored::Colorize;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

static VENDOR_PSEUDO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|[^\\]):-(?:webkit|moz|ms|o)-").unwrap());

fn cannot_be_grouped(selector: &str) -> bool {
    VENDOR_PSEUDO.is_match(selector)
}

fn ctx_suffix(ctx: &str) -> String {
    if ctx.is_empty() { String::new() } else { format!(" inside {ctx}") }
}

fn ctx_line(ctx: &str) -> String {
    if ctx.is_empty() { String::new() } else { format!("\n{}", ctx.dimmed()) }
}

fn ctx_note(ctx: &str) -> Vec<String> {
    if ctx.is_empty() { Vec::new() } else { vec![ctx.dimmed().to_string()] }
}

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

fn loc(r: &Rule) -> String {
    format!("{}:{}", rel(&r.file), r.line)
}

pub fn rule_loc(r: &Rule, label: &str) -> Location {
    Location::at(&r.file, r.line, r.span, label)
}

pub fn classes(markups: &[Markup]) -> Vec<Finding> {
    let mut out = Vec::new();
    for m in markups {
        for c in m.classes.iter().filter(|c| !c.branching) {
            let mut seen = HashSet::new();
            let mut dups: Vec<&str> = Vec::new();
            for t in &c.tokens {
                if !seen.insert(t.as_str()) && !dups.contains(&t.as_str()) {
                    dups.push(t);
                }
            }
            if dups.is_empty() {
                continue;
            }
            let mut seen = HashSet::new();
            let rendered: Vec<String> = c
                .tokens
                .iter()
                .map(|t| {
                    if seen.insert(t.as_str()) {
                        t.to_string()
                    } else {
                        t.red().strikethrough().to_string()
                    }
                })
                .collect();
            let mut seen = HashSet::new();
            let deduped: Vec<&str> = c
                .tokens
                .iter()
                .map(String::as_str)
                .filter(|t| seen.insert(*t))
                .collect();
            let attr = m.kind.class_attr();
            let names = dups.iter().map(|d| format!("\"{d}\"")).collect::<Vec<_>>().join(", ");
            let bold_names = dups.iter().map(|d| d.bold().to_string()).collect::<Vec<_>>().join(", ");

            let (s, e) = c.value_span;
            let raw = &m.src[s..e];
            let fix = c.fixable.then(|| Fix {
                file: m.path.clone(),
                edits: vec![Edit { start: s, end: e, text: deduped.join(" ") }],
                safety: Safety::Safe,
                description: format!("removed duplicate class {names}"),
            });
            let message = format!("{bold_names} repeated in {attr}=\"{}\"", rendered.join(" "));
            let action = if c.fixable {
                format!("set {attr}=\"{}\"", deduped.join(" "))
            } else {
                format!("remove the repeated {names} from {attr}")
            };
            let hint = if c.fixable {
                format!("→ {attr}=\"{}\"", deduped.join(" "))
            } else {
                format!("→ remove the repeated {names}")
            }
            .green()
            .to_string();
            out.push(Finding {
                category: Category::Duplicate,
                sub: "classes",
                severity: Severity::Error,
                locations: vec![Location::at(&m.path, c.line, repeat_span(raw, s, dups[0]).unwrap_or((s, e)), "repeated")],
                summary: format!("{attr}=\"{}\" repeats {names}", c.tokens.join(" ")),
                action,
                details: format!("{message}\n{hint}"),
                message,
                notes: Vec::new(),
                hint,
                related: Vec::new(),
                fix,
            });
        }
    }
    out
}

fn repeat_span(raw: &str, base: usize, token: &str) -> Option<(usize, usize)> {
    let mut seen = false;
    let mut pos = 0;
    for part in raw.split_whitespace() {
        let off = pos + raw[pos..].find(part)?;
        pos = off + part.len();
        if part == token {
            if seen {
                return Some((base + off, base + pos));
            }
            seen = true;
        }
    }
    None
}

pub fn selectors(rules: &[Rule]) -> Vec<Finding> {
    let mut groups: BTreeMap<(&str, &str, Option<&Path>), Vec<&Rule>> = BTreeMap::new();
    for r in rules {
        groups.entry((r.selector.as_str(), r.context.as_str(), r.scope())).or_default().push(r);
    }
    let mut out = Vec::new();
    for ((sel, ctx, _), mut rs) in groups {
        if rs.len() < 2 {
            continue;
        }
        rs.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        let maps: Vec<_> = rs.iter().map(|r| effective(&r.decls)).collect();
        let identical = maps.windows(2).all(|w| w[0] == w[1]);
        let files: HashSet<_> = rs.iter().map(|r| &r.file).collect();

        let mut conflicts: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for m in &maps {
            for (p, v) in m {
                let e = conflicts.entry(p).or_default();
                if !e.contains(v) {
                    e.push(v);
                }
            }
        }
        conflicts.retain(|p, vals| vals.len() > 1 || maps.iter().any(|m| !m.contains_key(p)));
        let conflict_text: Vec<String> = conflicts
            .iter()
            .filter(|(_, v)| v.len() > 1)
            .map(|(p, v)| format!("{p} ({})", v.join(" / ")))
            .collect();

        let where_ = if files.len() > 1 { format!(" across {} files", files.len()) } else { String::new() };
        let first = loc(rs[0]);
        let others: Vec<String> = rs[1..].iter().map(|r| loc(r)).collect();
        let (summary, action, hint) = if identical {
            (
                format!("{sel} defined {}x{where_}{} with identical bodies", rs.len(), ctx_suffix(ctx)),
                format!("delete the copies at {}; keep {first}", others.join(", ")),
                "→ identical copies: delete all but one".to_string(),
            )
        } else {
            (
                format!(
                    "{sel} defined {}x{where_}{}{}",
                    rs.len(),
                    ctx_suffix(ctx),
                    if conflict_text.is_empty() { String::new() } else { format!("; conflicting: {}", conflict_text.join(", ")) }
                ),
                format!("merge the rules at {} into the one at {first}, then delete them", others.join(", ")),
                "→ merge into one rule".to_string(),
            )
        };
        let message = format!("{} defined {}x{where_}", sel.bold(), rs.len());
        let mut notes = ctx_note(ctx);
        if !identical && !conflict_text.is_empty() {
            notes.push(format!("conflicting: {}", conflict_text.join(", ").yellow()));
        }
        let hint = hint.green().to_string();
        let details = compose(&message, &notes, &hint);
        out.push(Finding {
            category: Category::Duplicate,
            sub: "selectors",
            severity: if identical { Severity::Error } else { Severity::Warning },
            locations: rs
                .iter()
                .enumerate()
                .map(|(i, r)| rule_loc(r, if i == 0 { "first defined here" } else { "defined again" }))
                .collect(),
            summary,
            action,
            details,
            message,
            notes,
            hint,
            related: Vec::new(),
            fix: None,
        });
    }
    out
}

type BlockKey<'a> = (&'a str, Vec<(&'a str, &'a str)>, Option<&'a Path>, Option<&'a str>);

pub fn blocks(rules: &[Rule], opts: &Options) -> Vec<Finding> {
    let mut groups: BTreeMap<BlockKey, Vec<&Rule>> = BTreeMap::new();
    for r in rules {
        let map = effective(&r.decls);
        if map.len() < opts.min_decls.max(1) {
            continue;
        }
        let only_with = cannot_be_grouped(&r.selector).then_some(r.selector.as_str());
        groups
            .entry((r.context.as_str(), map.into_iter().collect(), r.scope(), only_with))
            .or_default()
            .push(r);
    }
    let mut out = Vec::new();
    for ((ctx, decls, _, _), mut rs) in groups {
        if rs.len() < 2 {
            continue;
        }
        rs.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        let mut sels: Vec<&str> = Vec::new();
        for r in &rs {
            if !sels.contains(&r.selector.as_str()) {
                sels.push(&r.selector);
            }
        }
        let body = decl_text(decls.iter().copied());
        let same_selector = sels.len() == 1;
        let (summary, action, hint, severity) = if same_selector {
            let others: Vec<String> = rs[1..].iter().map(|r| loc(r)).collect();
            (
                format!("{} has {} identical copies {{ {body} }}{}", sels[0], rs.len(), ctx_suffix(ctx)),
                format!("delete the copies at {}", others.join(", ")),
                "→ same selector, same body: delete the copies".to_string(),
                Severity::Error,
            )
        } else {
            let combined = sels.join(", ");
            (
                format!("{} share identical declarations {{ {body} }}{}", sels.join(" / "), ctx_suffix(ctx)),
                format!("replace them with one rule `{combined} {{ {body} }}` (or one shared class)"),
                format!("→ combine: {combined} {{ … }}"),
                Severity::Warning,
            )
        };
        let names: Vec<String> = sels.iter().map(|s| s.bold().to_string()).collect();
        let message = format!("{} — {} identical declarations", names.join(", "), decls.len());
        let mut notes = ctx_note(ctx);
        notes.push(body.dimmed().to_string());
        let hint = hint.green().to_string();
        out.push(Finding {
            category: Category::Duplicate,
            sub: "blocks",
            severity,
            locations: rs
                .iter()
                .enumerate()
                .map(|(i, r)| rule_loc(r, if i == 0 { "same declarations" } else { "same declarations again" }))
                .collect(),
            summary,
            action,
            details: compose(&message, &notes, &hint),
            message,
            notes,
            hint,
            related: Vec::new(),
            fix: None,
        });
    }
    out
}

const VENDOR: &[&str] = &["-webkit-", "-moz-", "-ms-", "-o-"];
const MODERN_FNS: &[&str] = &[
    "var(", "gradient(", "calc(", "env(", "min(", "max(", "clamp(", "color-mix(", "image-set(",
    "fit-content(", "oklch(", "oklab(", "lab(", "lch(",
];
const MODERN_UNITS: &[&str] = &["dvh", "svh", "lvh", "dvw", "svw", "lvw", "cqw", "cqh", "cqi"];

static COLOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3,4})\b|\b(?:rgba?|hsla?)\([^()]*\)").unwrap()
});
static COLOR_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z]+$").unwrap());

const NOT_COLOR_NAMES: &[&str] = &["none", "transparent", "inherit", "initial", "unset", "revert", "currentcolor"];

fn has_alpha(color: &str) -> bool {
    if let Some(hex) = color.strip_prefix('#') {
        return matches!(hex.len(), 4 | 8);
    }
    let lower = color.to_ascii_lowercase();
    lower.starts_with("rgba") || lower.starts_with("hsla") || lower.contains('/') || lower.matches(',').count() == 3
}

fn is_alpha_color_fallback(prev: &str, cur: &str) -> bool {
    let shape = |v: &str| COLOR.replace_all(v, "\u{1}").into_owned();
    let alpha_count = |v: &str| COLOR.find_iter(v).filter(|c| has_alpha(c.as_str())).count();
    let named_to_color = COLOR_NAME.is_match(prev)
        && !NOT_COLOR_NAMES.contains(&prev.to_ascii_lowercase().as_str())
        && shape(cur) == "\u{1}";
    alpha_count(prev) == 0 && alpha_count(cur) > 0 && (named_to_color || shape(prev) == shape(cur))
}

fn adds_alt_text(prev: &str, cur: &str) -> bool {
    cur.strip_prefix(prev)
        .and_then(|rest| rest.trim_start().strip_prefix('/'))
        .is_some_and(|alt| alt.trim_start().starts_with(['"', '\'']))
}

fn bare(value: &str) -> &str {
    value.strip_suffix("!important").unwrap_or(value).trim_end()
}

pub fn is_fallback(prev: &str, cur: &str) -> bool {
    let (prev, cur) = (bare(prev), bare(cur));
    if is_alpha_color_fallback(prev, cur) || adds_alt_text(prev, cur) {
        return true;
    }
    let vendor = |v: &str| VENDOR.iter().any(|p| v.contains(p));
    if vendor(prev) || vendor(cur) {
        return true;
    }
    let has = |v: &str, list: &[&str]| list.iter().any(|f| v.contains(f));
    (has(cur, MODERN_FNS) && !has(prev, MODERN_FNS))
        || (has(cur, MODERN_UNITS) && !has(prev, MODERN_UNITS))
}

fn decl_loc(r: &Rule, d: &Decl, label: &str) -> Location {
    if d.span == (0, 0) { Location::new(&r.file, d.line) } else { Location::at(&r.file, d.line, d.span, label) }
}

fn ignored_finding(r: &Rule, winner: &Decl, ignored: &Decl) -> Finding {
    let ignored_text = format!("{}: {}", ignored.prop, ignored.value);
    let message = format!(
        "{} sets {} twice ({} then {})",
        r.selector.bold(),
        ignored.prop.bold(),
        winner.value.bold(),
        ignored.value
    );
    let hint = format!(
        "{} {} {}",
        "→ ignored because of !important: delete".green(),
        ignored_text.red().strikethrough(),
        format!("at line {}", ignored.line).green()
    );
    let notes = ctx_note(&r.context);
    Finding {
        category: Category::Duplicate,
        sub: "props",
        severity: Severity::Warning,
        locations: vec![decl_loc(r, winner, "wins (!important)"), decl_loc(r, ignored, "ignored")],
        summary: format!(
            "{} sets {} twice ({} then {}), second is ignored because the first is !important{}",
            r.selector,
            ignored.prop,
            winner.value,
            ignored.value,
            ctx_suffix(&r.context)
        ),
        action: format!("delete `{ignored_text}` at line {}", ignored.line),
        details: compose(&message, &notes, &hint),
        message,
        notes,
        hint,
        related: Vec::new(),
        fix: None,
    }
}

pub fn props(project: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    for r in &project.rules {
        let mut last: HashMap<&str, usize> = HashMap::new();
        for (i, d) in r.decls.iter().enumerate() {
            let Some(prev_i) = last.insert(d.prop.as_str(), i) else { continue };
            let prev = &r.decls[prev_i];
            if outranks(&prev.value, &d.value) {
                last.insert(d.prop.as_str(), prev_i);
                out.push(ignored_finding(r, prev, d));
                continue;
            }
            let (severity, summary, action, details) = if prev.value == d.value {
                (
                    Severity::Error,
                    format!("{} sets `{}: {}` twice (lines {} and {}); redundant", r.selector, d.prop, d.value, prev.line, d.line),
                    format!("delete the first `{}: {}` at line {} (the later copy wins)", d.prop, d.value, prev.line),
                    format!(
                        "{} {{ {}; {}: {} }}\n{}",
                        r.selector.bold(),
                        format!("{}: {}", d.prop, d.value).red().strikethrough(),
                        d.prop,
                        d.value,
                        format!("→ redundant: delete line {}", prev.line).green()
                    ),
                )
            } else if is_fallback(&prev.value, &d.value) {
                continue;
            } else {
                (
                    Severity::Warning,
                    format!(
                        "{} sets {} twice ({} then {}), first is overridden",
                        r.selector, d.prop, prev.value, d.value
                    ),
                    format!("delete `{}: {}` at line {}", prev.prop, prev.value, prev.line),
                    format!(
                        "{} {{ {}; {}: {} }}\n{}",
                        r.selector.bold(),
                        format!("{}: {}", prev.prop, prev.value).strikethrough(),
                        d.prop,
                        d.value.bold(),
                        format!("→ overridden: delete line {}", prev.line).green()
                    ),
                )
            };
            let (labels, message, hint) = if severity == Severity::Error {
                (
                    ["redundant", "kept"],
                    format!("{} sets {} twice", r.selector.bold(), format!("{}: {}", d.prop, d.value).bold()),
                    format!(
                        "{} {} {}",
                        "→ redundant: delete".green(),
                        format!("{}: {}", d.prop, d.value).red().strikethrough(),
                        format!("at line {}", prev.line).green()
                    ),
                )
            } else {
                (
                    ["overridden", "wins"],
                    format!(
                        "{} sets {} twice ({} then {})",
                        r.selector.bold(),
                        d.prop.bold(),
                        prev.value,
                        d.value.bold()
                    ),
                    format!(
                        "{} {} {}",
                        "→ overridden: delete".green(),
                        format!("{}: {}", prev.prop, prev.value).red().strikethrough(),
                        format!("at line {}", prev.line).green()
                    ),
                )
            };
            let fix = (severity == Severity::Error && prev.span != (0, 0))
                .then(|| project.source(&r.file))
                .flatten()
                .map(|src| {
                    Fix {
                        file: r.file.clone(),
                        edits: decl_removal(src, prev.span)
                            .into_iter()
                            .map(|(start, end)| Edit { start, end, text: String::new() })
                            .collect(),
                        safety: Safety::Safe,
                        description: format!("removed duplicate `{}: {}` at line {}", prev.prop, prev.value, prev.line),
                    }
                });
            out.push(Finding {
                category: Category::Duplicate,
                sub: "props",
                severity,
                locations: vec![decl_loc(r, prev, labels[0]), decl_loc(r, d, labels[1])],
                summary: format!("{summary}{}", ctx_suffix(&r.context)),
                action,
                details: format!("{details}{}", ctx_line(&r.context)),
                message,
                notes: ctx_note(&r.context),
                hint,
                related: Vec::new(),
                fix,
            });
        }
    }
    out
}

pub fn partial(rules: &[Rule], opts: &Options) -> Vec<Finding> {
    let min_shared = opts.min_decls.max(3);
    let maps: Vec<BTreeMap<&str, &str>> = rules.iter().map(|r| effective(&r.decls)).collect();
    let mut postings: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (i, m) in maps.iter().enumerate() {
        if m.len() < min_shared {
            continue;
        }
        for (p, v) in m {
            postings.entry((p, v)).or_default().push(i);
        }
    }
    let mut out = Vec::new();
    for (i, a) in maps.iter().enumerate() {
        if a.len() < min_shared {
            continue;
        }
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for (p, v) in a {
            for &j in &postings[&(*p, *v)] {
                if j > i {
                    *counts.entry(j).or_default() += 1;
                }
            }
        }
        for (j, shared) in counts {
            let b = &maps[j];
            let (ra, rb) = (&rules[i], &rules[j]);
            if shared < min_shared || a == b || ra.context != rb.context || ra.scope() != rb.scope() || ra.selector == rb.selector {
                continue;
            }
            if cannot_be_grouped(&ra.selector) || cannot_be_grouped(&rb.selector) {
                continue;
            }
            let (_, sim) = similarity(a, b);
            if sim < opts.threshold {
                continue;
            }
            let shared_props: Vec<&str> = a.iter().filter(|(p, v)| b.get(*p) == Some(*v)).map(|(p, _)| *p).collect();
            let mut diffs = Vec::new();
            let mut props: Vec<&str> = a.keys().chain(b.keys()).copied().collect();
            props.sort();
            props.dedup();
            for p in props {
                match (a.get(p), b.get(p)) {
                    (Some(x), Some(y)) if x == y => {}
                    (x, y) => diffs.push(format!("{p}: {} vs {}", x.unwrap_or(&"(none)"), y.unwrap_or(&"(none)"))),
                }
            }
            let union = shared_props.len() + diffs.len();
            let pct = (sim * 100.0).round();
            let message = format!("{} ≈ {} — {shared}/{union} shared ({pct}%)", ra.selector.bold(), rb.selector.bold());
            let mut notes = ctx_note(&ra.context);
            notes.push(format!("shared: {}", shared_props.join(", ").dimmed()));
            notes.push(format!("differs: {}", diffs.join(", ").yellow()));
            let hint = "→ extract the shared declarations into one class".green().to_string();
            out.push(Finding {
                category: Category::Duplicate,
                sub: "partial",
                severity: Severity::Warning,
                locations: vec![rule_loc(ra, "similar rule"), rule_loc(rb, "similar rule")],
                summary: format!(
                    "{} and {} share {shared}/{union} declarations ({pct}%){}; differ in {}",
                    ra.selector,
                    rb.selector,
                    ctx_suffix(&ra.context),
                    diffs.join(", ")
                ),
                action: format!(
                    "move {{ {} }} into one shared class used by both, keep only {} in each rule",
                    decl_text(shared_props.iter().map(|p| (*p, a[p]))),
                    diffs.iter().map(|d| d.split(':').next().unwrap_or("")).collect::<Vec<_>>().join(", ")
                ),
                details: compose(&message, &notes, &hint),
                message,
                notes,
                hint,
                related: Vec::new(),
                fix: None,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;
    use crate::fix::apply_to_str;

    #[test]
    fn duplicate_classes_and_fix() {
        let src = r#"<div class="card shadow card"></div><i class="a b"></i><b className={`x ${y} x`}/>"#;
        let p = project(&[], &[("a.html", src)]);
        let f = classes(&p.markups);
        assert_eq!(f.len(), 2);
        assert!(f[0].summary.contains("\"card\""));
        assert_eq!(f[0].fix.as_ref().unwrap().safety, Safety::Safe);
        let (out, ok) = apply_to_str(src, &[f[0].fix.as_ref().unwrap()]);
        assert!(ok[0]);
        assert!(out.starts_with(r#"<div class="card shadow">"#));
        assert!(f[1].fix.is_none(), "template literal with ${{}} is not fixable");
    }

    #[test]
    fn template_code_and_concatenation_are_never_touched() {
        let sources = [
            ("a.erb", "<div class=\"btn <%= foo %> <%= bar %>\">"),
            ("a.php", "<div class=\"btn <?php echo a(); ?> <?php echo b(); ?>\">"),
            ("a.js", "const h = '<p class=\"a ' + b + ' c ' + d + '\">x</p>';"),
            ("a.hbs", "<p class=\"{{#if x}} a {{else}} a b {{/if}}\">"),
        ];
        assert!(classes(&project(&[], &sources).markups).is_empty());
        let f = classes(&project(&[], &[("b.erb", "<p class=\"btn <%= foo %> btn\">")]).markups);
        assert_eq!(f.len(), 1);
        assert!(f[0].fix.is_none());
        assert_eq!(f[0].action, "remove the repeated \"btn\" from class");
    }

    #[test]
    fn scoped_rules_are_compared_within_their_file_only() {
        let css = ".root { a: 1; b: 2; c: 3 }";
        let vue = "<style scoped>.t { d: 1; e: 2; f: 3 }</style>";
        let p = project(&[("A.module.css", css), ("B.module.css", css)], &[("A.vue", vue), ("B.vue", vue)]);
        assert!(super::super::run(&p, &Options::default(), &super::super::Selection::all()).is_empty());
        let twice = format!("{css}\n{css}");
        let p = project(&[("A.module.css", &twice)], &[]);
        assert_eq!(selectors(&p.rules).len(), 1);
        assert_eq!(blocks(&p.rules, &Options::default()).len(), 1);
    }

    #[test]
    fn vendor_pseudo_rules_are_never_merged_with_other_selectors() {
        let css = "::-webkit-input-placeholder { color: red; font-style: italic; margin: 0 }\n\
:-moz-placeholder { color: red; font-style: italic; margin: 0 }\n\
::-ms-input-placeholder { color: red; font-style: italic; margin: 0; top: 0 }\n\
.i:not(:placeholder-shown) { padding-top: 1px; padding-bottom: 2px }\n\
.i:-webkit-autofill { padding-top: 1px; padding-bottom: 2px }";
        let p = project(&[("a.css", css)], &[]);
        assert!(blocks(&p.rules, &Options::default()).is_empty());
        assert!(partial(&p.rules, &Options::default()).is_empty());
        let same = "::-webkit-slider-thumb { top: 0; left: 0 }\n::-webkit-slider-thumb { top: 0; left: 0 }";
        let p = project(&[("a.css", same)], &[]);
        let f = blocks(&p.rules, &Options::default());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].severity, Severity::Error);
        let tailwind = ".sm\\:-ms-2 { top: 0; left: 0 }\n.b { top: 0; left: 0 }";
        let p = project(&[("a.css", tailwind)], &[]);
        assert_eq!(blocks(&p.rules, &Options::default()).len(), 1);
    }

    fn prop_findings(body: &str) -> usize {
        props(&project(&[("a.css", &format!(".a {{ {body} }}"))], &[])).len()
    }

    #[test]
    fn opaque_color_before_an_alpha_color_is_a_fallback() {
        for body in [
            "background: #f2f2f2 !important; background: rgba(0,0,0,.06) !important",
            "color: #000; color: hsla(0, 0%, 0%, .5)",
            "color: red; color: rgb(255 0 0 / 50%)",
            "color: rgb(0, 0, 0); color: #00000080",
            "color: #000; color: #0008",
            "border: 1px solid #ccc; border: 1px solid rgba(0,0,0,.1)",
        ] {
            assert_eq!(prop_findings(body), 0, "{body}");
        }
        for body in [
            "background: rgba(0,0,0,.06) !important; background: #f2f2f2 !important",
            "color: #000; color: #fff",
            "color: none; color: rgba(0,0,0,.5)",
            "border: 1px solid #ccc; border: 2px solid rgba(0,0,0,.1)",
        ] {
            assert_eq!(prop_findings(body), 1, "{body}");
        }
    }

    #[test]
    fn content_alt_text_after_a_plain_value_is_a_fallback() {
        assert_eq!(prop_findings("content: \"#\"; content: \"#\" / \"\";"), 0);
        assert_eq!(prop_findings("content: \"#\" / \"\"; content: \"#\";"), 1);
        assert_eq!(prop_findings("grid-area: 1; grid-area: 1 / 2"), 1);
    }

    #[test]
    fn important_beats_a_later_normal_declaration() {
        let p = project(&[("a.css", ".i { color: red !important; color: blue; color: green }")], &[]);
        let f = props(&p);
        assert_eq!(f.len(), 2);
        assert!(f[0].summary.contains("second is ignored"), "{}", f[0].summary);
        assert_eq!(f[0].action, "delete `color: blue` at line 1");
        assert_eq!(f[1].action, "delete `color: green` at line 1");
        assert_eq!(effective(&p.rules[0].decls)["color"], "red !important");
    }

    #[test]
    fn duplicate_selectors_across_files_and_media() {
        let p = project(
            &[
                ("a.css", ".btn{padding:1px}\n@media (x){.c{a:1}}\n@media (x){.c{a:1}}\n.c{a:2}"),
                ("b.scss", ".btn{padding:2px}"),
            ],
            &[],
        );
        let f = selectors(&p.rules);
        assert_eq!(f.len(), 2);
        let btn = f.iter().find(|f| f.summary.starts_with(".btn")).unwrap();
        assert_eq!(btn.locations.len(), 2);
        assert_eq!(btn.severity, Severity::Warning);
        assert!(btn.summary.contains("padding (1px / 2px)"));
        let media = f.iter().find(|f| f.summary.starts_with(".c")).unwrap();
        assert_eq!(media.severity, Severity::Error);
        assert!(media.summary.contains("@media (x)"));
    }

    #[test]
    fn duplicate_blocks_order_insensitive() {
        let p = project(
            &[("a.css", ".a{color:red;margin:0}\n.b{margin:0;color:RED}\n.c{color:red}\n.d{color:red}")],
            &[],
        );
        assert!(blocks(&p.rules, &Options::default()).is_empty());
        let p = project(&[("a.css", ".a{color:#F00;margin:0}\n.b{margin:0;color:#f00}\n.c{color:red}\n.d{color:red}")], &[]);
        let f = blocks(&p.rules, &Options::default());
        assert_eq!(f.len(), 1, "single-decl rules are below --min-decls");
        assert!(f[0].action.contains(".a, .b {"));
    }

    #[test]
    fn duplicate_props_with_fallbacks() {
        let p = project(
            &[(
                "a.css",
                ".w{color:red;color:red}\n.o{margin:0;margin:10px}\n.f{display:-webkit-box;display:flex;width:10px;width:calc(1px + 2px);height:100vh;height:100dvh}",
            )],
            &[],
        );
        let f = props(&p);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].severity, Severity::Error);
        assert_eq!(f[1].severity, Severity::Warning);
        assert!(f[1].summary.contains("(0 then 10px), first is overridden"));
    }

    #[test]
    fn identical_props_fix_removes_the_earlier_copy() {
        let css = ".w {\n  margin-top: 0;\n  margin: 10px;\n  margin-top: 0;\n}\n.o { color: red; color: blue }\n";
        let p = project(&[("a.css", css)], &[]);
        let f = props(&p);
        assert_eq!(f.len(), 2);
        let fix = f[0].fix.as_ref().expect("identical duplicate is fixable");
        assert_eq!(fix.safety, Safety::Safe);
        assert!(f[1].fix.is_none(), "overridden values are report-only");
        let (out, ok) = apply_to_str(css, &[fix]);
        assert!(ok[0]);
        assert_eq!(out, ".w {\n  margin: 10px;\n  margin-top: 0;\n}\n.o { color: red; color: blue }\n");
    }

    #[test]
    fn partial_overlap() {
        let p = project(
            &[(
                "a.css",
                ".a{a:1;b:2;c:3;d:4;e:5}\n.b{a:1;b:2;c:3;d:4;e:0}\n.c{a:1;b:2;x:1;y:1}\n.d{a:1;b:2;c:3;d:4;e:5}",
            )],
            &[],
        );
        let f = partial(&p.rules, &Options::default());
        assert_eq!(f.len(), 2);
        assert!(f[0].summary.contains("share 4/5"));
        assert!(f[0].summary.contains("e: 5 vs 0"));
    }
}

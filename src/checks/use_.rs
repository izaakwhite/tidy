use super::{Category, Finding, Location, Options, Severity, decl_compact, decl_text, effective, similarity};
use super::duplicate::rule_loc;
use crate::css::{Rule, split_top_level};
use crate::fix::{Edit, Fix, Safety};
use crate::markup::{ClassAttr, InlineStyle, Markup, StyleKind};
use crate::walk::rel;
use colored::Colorize;
use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::LazyLock;

static SINGLE_CLASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\.(-?[A-Za-z_][\w-]*)$").unwrap());

#[derive(Debug)]
pub struct ClassDef<'a> {
    pub name: &'a str,
    pub rule: &'a Rule,
    pub map: BTreeMap<&'a str, &'a str>,
}

impl ClassDef<'_> {
    fn location(&self) -> String {
        format!("{}:{}", rel(&self.rule.file), self.rule.line)
    }
}

pub struct ClassIndex<'a> {
    pub defs: Vec<ClassDef<'a>>,
    mentions: HashMap<String, Vec<(&'a Rule, Mention)>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mention {
    Alone,
    Extended,
}

static CLASS_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.(-?[A-Za-z_][\w-]*)").unwrap());

fn outside_brackets(selector: &str) -> String {
    let mut depth = 0i32;
    selector
        .chars()
        .filter(|&c| {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                _ => return depth <= 0,
            }
            false
        })
        .collect()
}

fn mentions(selector: &str) -> Vec<(String, Mention)> {
    let flat = outside_brackets(selector);
    let compounds: Vec<&str> =
        flat.split(|c: char| c.is_whitespace() || matches!(c, '>' | '+' | '~')).filter(|c| !c.is_empty()).collect();
    let mut out = Vec::new();
    for (i, compound) in compounds.iter().enumerate() {
        let is_subject = i + 1 == compounds.len();
        for found in CLASS_NAME.captures_iter(compound) {
            let name = found[1].to_string();
            let bare_class = found[0].len() == compound.len();
            match (is_subject && bare_class, compounds.len()) {
                (false, _) => out.push((name, Mention::Extended)),
                (true, 1) => out.push((name, Mention::Alone)),
                (true, _) => {}
            }
        }
    }
    out
}

type Pairs = Vec<(String, String)>;

#[derive(Debug)]
pub enum Match<'i, 'a> {
    Exact(Vec<&'i ClassDef<'a>>),
    Superset { def: &'i ClassDef<'a>, extra: Pairs },
    Similar { def: &'i ClassDef<'a>, shared: usize, sim: f64, missing: Pairs, extra: Pairs },
    None,
}

fn owned<'x>(it: impl Iterator<Item = (&'x &'x str, &'x &'x str)>) -> Pairs {
    it.map(|(p, v)| (p.to_string(), v.to_string())).collect()
}

fn pairs_text(p: &Pairs) -> String {
    decl_text(p.iter().map(|(a, b)| (a.as_str(), b.as_str())))
}

impl<'a> ClassIndex<'a> {
    pub fn new(rules: &'a [Rule]) -> Self {
        let defs = rules
            .iter()
            .filter(|r| r.context.is_empty())
            .filter_map(|r| {
                let name = SINGLE_CLASS.captures(&r.selector)?.get(1)?.as_str();
                Some(ClassDef { name, rule: r, map: effective(&r.decls) })
            })
            .filter(|d| !d.map.is_empty())
            .collect();
        let mut by_name: HashMap<String, Vec<(&Rule, Mention)>> = HashMap::new();
        for rule in rules {
            for selector in split_top_level(&rule.selector, ',') {
                for (name, mention) in mentions(selector) {
                    by_name.entry(name).or_default().push((rule, mention));
                }
            }
        }
        ClassIndex { defs, mentions: by_name }
    }

    fn is_component(&self, def: &ClassDef, markup: &Path) -> bool {
        self.mentions.get(def.name).into_iter().flatten().filter(|(r, _)| r.applies_to(markup)).any(
            |&(rule, mention)| {
                mention == Mention::Extended || !rule.context.is_empty() || effective(&rule.decls) != def.map
            },
        )
    }

    pub fn classify<'i>(&'i self, style: &InlineStyle, markup: &Path, opts: &Options) -> Match<'i, 'a> {
        let inline = effective(&style.decls);
        let usable = || {
            self.defs
                .iter()
                .filter(|d| d.rule.applies_to(markup))
                .filter(|d| inline.len() != 1 || !self.is_component(d, markup))
        };
        let mut exact: Vec<&ClassDef> = Vec::new();
        for d in usable() {
            if d.map == inline && !exact.iter().any(|e| e.name == d.name) {
                exact.push(d);
            }
        }
        if !exact.is_empty() {
            return Match::Exact(exact);
        }
        let superset = usable()
            .filter(|d| d.map.len() < inline.len() && d.map.iter().all(|(p, v)| inline.get(p) == Some(v)))
            .max_by_key(|d| (d.map.len(), std::cmp::Reverse(d.rule.line)));
        if let Some(def) = superset {
            let extra = owned(inline.iter().filter(|(p, _)| !def.map.contains_key(*p)));
            return Match::Superset { def, extra };
        }
        let mut best: Option<(&ClassDef, usize, f64)> = None;
        for d in usable() {
            let (shared, sim) = similarity(&inline, &d.map);
            if shared >= opts.min_decls && sim >= opts.threshold && best.is_none_or(|(_, _, s)| sim > s) {
                best = Some((d, shared, sim));
            }
        }
        match best {
            Some((def, shared, sim)) => Match::Similar {
                def,
                shared,
                sim,
                missing: owned(def.map.iter().filter(|(p, v)| inline.get(*p) != Some(*v))),
                extra: owned(inline.iter().filter(|(p, v)| def.map.get(*p) != Some(*v))),
            },
            None => Match::None,
        }
    }
}

pub fn element_class<'m>(m: &'m Markup, style: &InlineStyle) -> Option<&'m ClassAttr> {
    let tag_start = m.code[..style.span.0].rfind('<')?;
    let tag_end = m.code[style.span.1..]
        .find('<')
        .map(|p| p + style.span.1)
        .unwrap_or(m.code.len());
    m.classes
        .iter()
        .find(|c| c.value_span.0 > tag_start && c.value_span.0 < tag_end)
}

pub fn style_loc(m: &Markup, style: &InlineStyle, label: impl Into<String>) -> Location {
    Location::at(&m.path, style.line, style.span, label)
}

pub struct Words {
    pub noun: &'static str,
    pub sattr: &'static str,
    pub nested: &'static str,
    pub sx: bool,
    pub remove: String,
}

pub fn words(style: &InlineStyle) -> Words {
    let sattr = style.kind.attr_noun();
    Words {
        noun: style.kind.noun(),
        sattr,
        nested: if style.nested { " (nested selectors ignored)" } else { "" },
        sx: style.kind == StyleKind::Sx,
        remove: if style.nested {
            format!("remove those props from the {sattr} (keep the nested selectors)")
        } else {
            format!("remove the {sattr}")
        },
    }
}

fn style_text(m: &Markup, style: &InlineStyle) -> String {
    m.src[style.span.0..style.span.1].to_string()
}

fn exact_fix(m: &Markup, style: &InlineStyle, name: &str) -> Option<Fix> {
    if style.kind != StyleKind::Attr {
        return None;
    }
    let bytes = m.src.as_bytes();
    let mut start = style.span.0;
    while start > 0 && matches!(bytes[start - 1], b' ' | b'\t') {
        start -= 1;
    }
    let remove = Edit { start, end: style.span.1, text: String::new() };
    let mut edits = Vec::new();
    match element_class(m, style) {
        Some(c) if c.tokens.iter().any(|t| t == name) => edits.push(remove),
        Some(c) if c.fixable => {
            let (_, end) = c.value_span;
            let sep = if c.value_span.0 == end { "" } else { " " };
            edits.push(Edit { start: end, end, text: format!("{sep}{name}") });
            edits.push(remove);
        }
        Some(_) => return None,
        None => edits.push(Edit {
            start: style.span.0,
            end: style.span.1,
            text: format!("{}=\"{name}\"", m.kind.class_attr()),
        }),
    }
    Some(Fix {
        file: m.path.clone(),
        edits,
        safety: Safety::Unsafe,
        description: format!("replaced inline style with class \"{name}\""),
    })
}

pub fn exact_finding(m: &Markup, style: &InlineStyle, defs: &[&ClassDef]) -> Finding {
    let def = defs[0];
    let attr = m.kind.class_attr();
    let class_attr = element_class(m, style);
    let already = class_attr.is_some_and(|c| c.tokens.iter().any(|t| t == def.name));
    let inline = decl_compact(style.decls.iter().map(|d| (d.prop.as_str(), d.value.as_str())));
    let alts: Vec<String> = defs[1..].iter().map(|d| format!(".{}", d.name)).collect();
    let alt_text = if alts.is_empty() { String::new() } else { format!(" (also matches {})", alts.join(", ")) };
    let Words { noun, sattr, nested, sx, remove } = words(style);
    let (summary, action) = if already {
        (
            format!("{noun} {inline} repeats .{} which the element already has{alt_text}{nested}", def.name),
            remove,
        )
    } else {
        (
            format!("{noun} {inline} equals .{} ({}){alt_text}{nested}", def.name, def.location()),
            if class_attr.is_some() || style.nested {
                format!("{remove}, add class \"{}\" to {attr}", def.name)
            } else {
                format!("replace the {sattr} with {attr}=\"{}\"", def.name)
            },
        )
    };
    let action = if sx && !already { format!("use .{} instead of sx: {action}", def.name) } else { action };
    let fix = exact_fix(m, style, def.name);
    let also = if alts.is_empty() { String::new() } else { format!(" {}", format!("also: {}", alts.join(", ")).dimmed()) };
    let hint = if already {
        format!("→ element already has the class: drop the {noun}").green().to_string()
    } else {
        format!("→ use .{}{}", def.name, if sx { " instead of sx" } else { "" }).green().to_string()
    };
    let details = format!(
        "{}\nidentical to {} {}{also}{nested}\n{hint}",
        style_text(m, style).strikethrough(),
        format!(".{}", def.name).bold(),
        format!("({})", def.location()).dimmed(),
    );
    let message = if already {
        format!("{noun} repeats {}, which the element already has{also}{nested}", format!(".{}", def.name).bold())
    } else {
        format!("{noun} is identical to {}{also}{nested}", format!(".{}", def.name).bold())
    };
    Finding {
        category: Category::Use,
        sub: "exact",
        severity: Severity::Error,
        locations: vec![style_loc(m, style, format!("same as .{}", def.name))],
        summary,
        action,
        details,
        message,
        notes: Vec::new(),
        hint,
        related: vec![rule_loc(def.rule, "defined here")],
        fix,
    }
}

pub fn partial_finding(m: &Markup, style: &InlineStyle, mat: &Match) -> Finding {
    let attr = m.kind.class_attr();
    let Words { noun, nested, sx, remove, .. } = words(style);
    let (short, keep_in) = if sx { ("sx", "in sx") } else { ("style", "inline") };
    let inline = decl_compact(style.decls.iter().map(|d| (d.prop.as_str(), d.value.as_str())));
    let (summary, action, details) = match mat {
        Match::Superset { def, extra } => (
            format!(
                "{noun} {inline} contains all of .{} ({}) plus {}{nested}",
                def.name,
                def.location(),
                pairs_text(extra)
            ),
            format!(
                "add class \"{}\" to {attr} and reduce the {short} to {{{}}}",
                def.name,
                pairs_text(extra)
            ),
            format!(
                "{}\ncontains every declaration of {} {}{nested}\nleftover: {}\n{}",
                style_text(m, style),
                format!(".{}", def.name).bold(),
                format!("({})", def.location()).dimmed(),
                pairs_text(extra).yellow(),
                format!("→ use .{} + keep {}", def.name, pairs_text(extra)).green()
            ),
        ),
        Match::Similar { def, shared, sim, missing, extra } => {
            let pct = (sim * 100.0).round();
            let total = def.map.len();
            let missing_t = if missing.is_empty() { "nothing".into() } else { pairs_text(missing) };
            let extra_t = if extra.is_empty() { "nothing".into() } else { pairs_text(extra) };
            (
                format!(
                    "{noun} {inline} matches {shared}/{total} declarations of .{} ({}, {pct}% similar); missing {missing_t}; extra {extra_t}{nested}",
                    def.name,
                    def.location()
                ),
                if extra.is_empty() {
                    format!(
                        "{remove} and add class \"{}\" to {attr} (it also sets {missing_t}; check that is wanted)",
                        def.name
                    )
                } else {
                    format!(
                        "add class \"{}\" to {attr}, keep only {{{extra_t}}} {keep_in} (the class also sets {missing_t})",
                        def.name
                    )
                },
                format!(
                    "{}\n≈ {} {} — {shared}/{total} shared ({pct}%){nested}\nmissing: {}  extra: {}\n{}",
                    style_text(m, style),
                    format!(".{}", def.name).bold(),
                    format!("({})", def.location()).dimmed(),
                    missing_t.yellow(),
                    extra_t.yellow(),
                    format!("→ consider .{}", def.name).green()
                ),
            )
        }
        _ => unreachable!("partial_finding called with an exact/none match"),
    };
    let lines: Vec<&str> = details.lines().collect();
    let def = match mat {
        Match::Superset { def, .. } | Match::Similar { def, .. } => *def,
        _ => unreachable!(),
    };
    let label = match mat {
        Match::Superset { .. } => format!("contains .{}", def.name),
        _ => format!("similar to .{}", def.name),
    };
    Finding {
        category: Category::Use,
        sub: "partial",
        severity: Severity::Warning,
        locations: vec![style_loc(m, style, label)],
        summary,
        action,
        message: format!(
            "{noun} {}",
            lines[1].replace(&format!(" {}", format!("({})", def.location()).dimmed()), "")
        ),
        notes: lines[2..lines.len() - 1].iter().map(|s| s.to_string()).collect(),
        hint: lines[lines.len() - 1].to_string(),
        related: vec![rule_loc(def.rule, "defined here")],
        details,
        fix: None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use crate::fix::apply_to_str;

    const CSS: &str = ".center-text { text-align: center; color: #333 }\n.alert { background: #fee; border: 1px solid red; padding: 12px; border-radius: 6px }\n.right { text-align: right }\n@media (x) { .m { color: blue } }";

    #[test]
    fn exact_matches_and_fix() {
        let html = r#"<div class="announcement" style="text-align:center; color:#333">a</div>
<p style="COLOR: #333 ;  Text-Align : center;">b</p>
<p style="color: blue">c</p>"#;
        let p = project(&[("g.css", CSS)], &[("i.html", html)]);
        let f = run_single_use(&p);
        assert_eq!(subs(&f), vec!["use/exact", "use/exact", "move/inline"], "classes in @media are not candidates");
        let fixes: Vec<_> = f.iter().filter_map(|f| f.fix.as_ref()).collect();
        let (out, ok) = apply_to_str(html, &fixes);
        assert_eq!(ok, vec![true, true]);
        assert!(out.starts_with(r#"<div class="announcement center-text">a</div>"#), "{out}");
        assert!(fixes.iter().all(|x| x.safety == crate::fix::Safety::Unsafe), "use/exact is only suggested");
        assert!(out.contains(r#"<p class="center-text">b</p>"#), "{out}");
    }

    #[test]
    fn one_property_styles_do_not_suggest_component_classes() {
        let html = "<p style=\"display: none\">a</p>";
        for extra in [
            ".list { .nested { color: red } }",
            ".list > li { color: red }",
            ".list:hover { color: red }",
            ".list.open { display: block }",
            "ul.list { margin: 0 }",
            "@media (x) { .list { display: block } }",
            ".list { color: red }",
        ] {
            let css = format!(".list {{ display: none }}\n{extra}");
            let p = project(&[("g.scss", &css)], &[("i.html", html)]);
            let found = subs(&run_single_use(&p));
            assert!(found.contains(&"move/inline".to_string()) && !found.contains(&"use/exact".to_string()), "{extra}");
        }
        for extra in ["table .list { display: table-cell }", ".list { display: none }", ".other:not(.list) { color: red }"] {
            let css = format!(".list {{ display: none }}\n{extra}");
            let p = project(&[("g.scss", &css)], &[("i.html", html)]);
            assert!(subs(&run_all(&p)).contains(&"use/exact".to_string()), "{extra}");
        }
        let css = ".c { color: red; margin: 0 }\n.c:hover { color: blue }";
        let p = project(&[("g.css", css)], &[("i.html", "<p style=\"color: red; margin: 0\">a</p>")]);
        assert_eq!(subs(&run_all(&p)), vec!["use/exact"]);
    }

    #[test]
    fn jsx_exact_is_report_only() {
        let tsx = "<p style={{ textAlign: 'right' }}>x</p>\n<p className=\"right\" style={{ textAlign: 'right' }}/>";
        let p = project(&[("g.css", CSS)], &[("c.tsx", tsx)]);
        let f = run_all(&p);
        assert_eq!(subs(&f), vec!["use/exact", "use/exact"]);
        assert!(f[0].fix.is_none());
        assert!(f[0].action.contains("replace the style attribute with className=\"right\""));
        assert!(f[1].summary.contains("already has"));
    }

    #[test]
    fn partial_superset_and_similar() {
        let html = r#"<p style="text-align: center; color: #333; font-weight: bold">a</p>
<p style="background:#fee; border:1px solid red; padding:12px">b</p>"#;
        let p = project(&[("g.css", CSS)], &[("i.html", html)]);
        let f = run_all(&p);
        assert_eq!(subs(&f), vec!["use/partial", "use/partial"]);
        assert!(f[0].summary.contains("contains all of .center-text"));
        assert!(f[0].action.contains("{font-weight: bold}"));
        assert!(f[1].summary.contains("3/4 declarations of .alert"));
        assert!(f[1].summary.contains("missing border-radius: 6px"));
    }

    #[test]
    fn dynamic_styles_are_skipped() {
        let tsx = "<div style={{ width: `${p}%` }}/><div style={{ color: c }}/>";
        let p = project(&[("g.css", CSS)], &[("c.tsx", tsx)]);
        assert!(run_all(&p).is_empty());
    }

    #[test]
    fn scoped_classes_are_only_suggested_in_their_own_file() {
        let module = ".root { text-align: right }";
        let other = "<style scoped>.far { text-align: right }</style>";
        let own = "<p style=\"text-align: right\"/><style scoped>.near { text-align: right }</style>";
        let p = project(&[("a.module.css", module)], &[("a.vue", other), ("b.vue", own)]);
        let f = run_all(&p);
        assert_eq!(subs(&f), vec!["use/exact"]);
        assert!(f[0].summary.contains("equals .near") && !f[0].summary.contains("also matches"), "{}", f[0].summary);
    }

    const SX_CSS: &str = ".center-text { text-align: center; color: #333 }\n.pad-2 { padding: 16px }\n.right { text-align: right }";

    #[test]
    fn sx_matches_classes_and_is_never_fixed() {
        let tsx = "<Box sx={{ textAlign: 'center', color: '#333' }}/>\n\
<Box sx={{ p: 2 }}/>\n\
<Box className=\"x\" sx={{ textAlign: 'center', color: '#333', fontWeight: 600 }}/>\n\
<Box sx={{ mt: 3, opacity: 0.5 }}/>\n\
<Box sx={{ color: 'primary.main', p: 2 }}/>\n\
<Box sx={{ p: { xs: 1, md: 2 } }}/>\n\
<Box sx={{ '&:hover': { color: 'red' } }}/>";
        let p = project(&[("g.css", SX_CSS)], &[("c.tsx", tsx)]);
        let f = run_single_use(&p);
        assert_eq!(subs(&f), vec!["use/exact", "use/exact", "use/partial", "move/inline"]);
        assert!(f.iter().all(|x| x.fix.is_none()), "sx is report-only");
        assert!(f[0].summary.starts_with("sx {text-align:center;color:#333} equals .center-text"), "{}", f[0].summary);
        assert!(f[0].action.starts_with("use .center-text instead of sx: replace the sx prop with className=\"center-text\""), "{}", f[0].action);
        assert!(f[0].message.starts_with("sx is identical to"));
        assert!(f[0].hint.contains("use .center-text instead of sx"));
        assert!(f[1].summary.contains("{padding:16px} equals .pad-2"));
        assert!(f[2].summary.starts_with("sx ") && f[2].action.contains("reduce the sx to {font-weight: 600}"));
        assert!(f[3].summary.starts_with("sx {margin-top:24px;opacity:0.5} matches no existing class"));
        assert!(f[3].hint.contains("to a shared class") && f[3].action.contains("remove the sx prop"));
        let (s, e) = f[1].locations[0].span.unwrap();
        assert_eq!(&tsx[s..e], "sx={{ p: 2 }}");
        for x in &f {
            assert!(!x.summary.contains("inline style") && !x.message.contains("inline style"), "{}", x.summary);
        }
    }

    #[test]
    fn sx_nested_selectors_are_noted() {
        let tsx = "<Box sx={{ textAlign: 'right', '&:hover': { color: 'red' } }}/>\n<Box sx={{ zIndex: 3, ':focus': { p: 1 } }}/>";
        let p = project(&[("g.css", SX_CSS)], &[("c.tsx", tsx)]);
        let f = run_single_use(&p);
        assert_eq!(subs(&f), vec!["use/exact", "move/inline"]);
        for x in &f {
            assert!(x.summary.contains("nested selectors ignored"), "{}", x.summary);
            assert!(x.message.contains("nested selectors ignored"), "{}", x.message);
            assert!(x.action.contains("keep the nested selectors"), "{}", x.action);
        }
        assert!(f[0].fix.is_none());
    }

    #[test]
    fn style_wording_is_unchanged() {
        let html = r#"<p style="text-align:center; color:#333">a</p>"#;
        let p = project(&[("g.css", SX_CSS)], &[("i.html", html)]);
        let f = run_all(&p);
        assert!(f[0].summary.starts_with("inline style "));
        assert_eq!(f[0].action, "replace the style attribute with class=\"center-text\"");
        assert!(!f[0].hint.contains("instead of sx"));
    }
}

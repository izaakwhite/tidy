use super::use_::{Words, style_loc, words};
use super::{Category, Finding, Location, Severity, decl_compact, decl_text, effective};
use crate::markup::{InlineStyle, Markup};
use colored::Colorize;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static CLASSLESS_RENDERER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?m)(?:\bfrom|\brequire\(|^\s*import)\s*["'](?:react-native|next/og|@vercel/og|satori|@react-pdf/renderer|@react-email/[\w-]+)["']"#,
    )
    .unwrap()
});

fn css_reaches(m: &Markup) -> bool {
    !CLASSLESS_RENDERER.is_match(&m.src)
}

type Use<'a> = (&'a Markup, &'a InlineStyle);

pub fn inline_findings(uses: Vec<Use>, single_use: bool) -> Vec<Finding> {
    let mut by_decls: BTreeMap<BTreeMap<&str, &str>, Vec<Use>> = BTreeMap::new();
    for (m, style) in uses.into_iter().filter(|(m, _)| css_reaches(m)) {
        by_decls.entry(effective(&style.decls)).or_default().push((m, style));
    }
    by_decls
        .into_iter()
        .filter_map(|(decls, mut uses)| {
            uses.sort_by(|a, b| (&a.0.path, a.1.span).cmp(&(&b.0.path, b.1.span)));
            match uses[..] {
                [(m, style)] => single_use.then(|| single_finding(m, style)),
                _ => Some(repeated_finding(&decls, &uses)),
            }
        })
        .collect()
}

fn repeated_finding(decls: &BTreeMap<&str, &str>, uses: &[Use]) -> Finding {
    let pairs = || decls.iter().map(|(p, v)| (*p, *v));
    let body = decl_text(pairs());
    let kinds: BTreeSet<&str> = uses.iter().map(|(_, s)| s.kind.noun()).collect();
    let noun = kinds.into_iter().collect::<Vec<_>>().join(" and ");
    let attrs: BTreeSet<&str> = uses.iter().map(|(_, s)| s.kind.attr_noun()).collect();
    let attrs = attrs.into_iter().map(|a| format!("{a}s")).collect::<Vec<_>>().join(" and ");
    let class_attrs: BTreeSet<&str> = uses.iter().map(|(m, _)| m.kind.class_attr()).collect();
    let class_attrs = class_attrs.into_iter().collect::<Vec<_>>().join("/");
    let files = uses.iter().map(|(m, _)| &m.path).collect::<BTreeSet<_>>().len();
    let count = format!("{} uses in {files} {}", uses.len(), if files == 1 { "file" } else { "files" });
    let (nested, keep) = if uses.iter().any(|(_, s)| s.nested) {
        (" (nested selectors ignored)", " (keep the nested selectors)")
    } else {
        ("", "")
    };
    let hint = format!("→ move {{ {body} }} to one shared class").green().to_string();
    let (first, style) = uses[0];
    Finding {
        category: Category::Move,
        sub: "inline",
        severity: Severity::Warning,
        locations: uses.iter().map(|(m, s)| style_loc(m, s, "no matching class")).collect(),
        summary: format!("{noun} {} matches no existing class: {count}{nested}", decl_compact(pairs())),
        action: format!(
            "create one shared class with {{ {body} }} in a stylesheet, add it to {class_attrs} at each location and remove those {attrs}{keep}"
        ),
        details: format!(
            "{}\n{}\n{hint}",
            &first.src[style.span.0..style.span.1],
            format!("{count}, no existing class matches{nested}").dimmed(),
        ),
        message: format!("{noun} {} matches no existing class: {count}{nested}", decl_compact(pairs()).bold()),
        notes: Vec::new(),
        hint,
        related: Vec::new(),
        fix: None,
    }
}

fn single_finding(m: &Markup, style: &InlineStyle) -> Finding {
    let pairs = || style.decls.iter().map(|d| (d.prop.as_str(), d.value.as_str()));
    let body = decl_text(pairs());
    let Words { noun, nested, sx, remove, .. } = words(style);
    let hint = if sx {
        format!("→ move {{ {body} }} to a shared class")
    } else {
        format!("→ move {{ {body} }} into a stylesheet class")
    }
    .green()
    .to_string();
    Finding {
        category: Category::Move,
        sub: "inline",
        severity: Severity::Warning,
        locations: vec![style_loc(m, style, "no matching class")],
        summary: format!("{noun} {} matches no existing class{nested}", decl_compact(pairs())),
        action: format!(
            "create a {}class with {{ {body} }} in a stylesheet, add it to {} and {remove}",
            if sx { "shared " } else { "" },
            m.kind.class_attr()
        ),
        details: format!(
            "{}\n{}\n{hint}",
            &m.src[style.span.0..style.span.1],
            format!("no existing class matches{nested}").dimmed(),
        ),
        message: format!("{noun} {} matches no existing class{nested}", decl_compact(pairs()).bold()),
        notes: Vec::new(),
        hint,
        related: Vec::new(),
        fix: None,
    }
}

pub fn style_blocks(markups: &[Markup]) -> Vec<Finding> {
    let mut out = Vec::new();
    for m in markups.iter().filter(|m| m.kind.style_block_should_move()) {
        for b in &m.blocks {
            let mut sels: Vec<&str> = Vec::new();
            for r in &b.rules {
                if !sels.contains(&r.selector.as_str()) {
                    sels.push(&r.selector);
                }
            }
            let list = if sels.is_empty() { "no rules".to_string() } else { sels.join(", ") };
            let bold: Vec<String> = sels.iter().map(|s| s.bold().to_string()).collect();
            let message = format!(
                "<style> defines {}",
                if bold.is_empty() { "no rules".dimmed().to_string() } else { bold.join(", ") }
            );
            let hint = "→ move to a stylesheet".green().to_string();
            out.push(Finding {
                category: Category::Move,
                sub: "style-block",
                severity: Severity::Warning,
                locations: vec![Location::at(&m.path, b.line, b.span, "move to a stylesheet")],
                summary: format!("<style> block in markup defines {list}"),
                action: format!(
                    "move the rules for {list} into a stylesheet, link it, and delete the <style> block at line {}",
                    b.line
                ),
                details: format!("{message}\n{hint}"),
                message,
                notes: Vec::new(),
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

    #[test]
    fn style_block_only_in_plain_markup() {
        let html = "<style>\n.a { color: red }\n/* .card { x: 1 } */\n</style>";
        let p = project(&[], &[("i.html", html), ("c.vue", html), ("t.twig", html)]);
        let f = super::style_blocks(&p.markups);
        assert_eq!(f.len(), 2);
        assert!(f[0].summary.ends_with("defines .a"));
    }

    #[test]
    fn unmatched_inline_moves() {
        let p = project(&[], &[("h.tsx", "<header style={{ zIndex: 50, backdropFilter: 'blur(4px)' }}/>")]);
        assert!(run_all(&p).is_empty(), "a single use reuses nothing");
        let f = run_single_use(&p);
        assert_eq!(subs(&f), vec!["move/inline"]);
        assert!(f[0].summary.contains("{z-index:50;backdrop-filter:blur(4px)}"));
        assert!(f[0].summary.ends_with("matches no existing class"), "{}", f[0].summary);
    }

    #[test]
    fn repeated_styles_across_files_are_one_finding() {
        let a = "<p style={{ zIndex: 5, opacity: 0.5 }}/>\n<p style={{ zIndex: 6 }}/>";
        let b = "<p style={{ opacity: 0.5, zIndex: 5 }}/>";
        let p = project(&[], &[("b.tsx", b), ("a.tsx", a)]);
        let f = run_all(&p);
        assert_eq!(subs(&f), vec!["move/inline"]);
        let files: Vec<_> = f[0].locations.iter().map(|l| l.file.display().to_string()).collect();
        assert_eq!(files, ["a.tsx", "b.tsx"]);
        assert_eq!(
            f[0].summary,
            "inline style {opacity:0.5;z-index:5} matches no existing class: 2 uses in 2 files"
        );
        assert!(f[0].action.contains("one shared class with { opacity: 0.5; z-index: 5 }"), "{}", f[0].action);
        assert_eq!(run_single_use(&p).len(), 2);
    }

    #[test]
    fn renderers_without_stylesheets_are_not_counted() {
        let og = "import { ImageResponse } from '@vercel/og';\n<div style={{ zIndex: 5 }}/><div style={{ zIndex: 5 }}/>";
        let web = "<div style={{ zIndex: 5 }}/>";
        let p = project(&[], &[("og.tsx", og), ("web.tsx", web)]);
        assert!(run_all(&p).is_empty());
        assert_eq!(run_single_use(&p).len(), 1);
    }

    #[test]
    fn repeated_wording_follows_the_kinds() {
        let sx = "<Box sx={{ mt: 3 }}/>\n<Box sx={{ marginTop: '24px' }}/>";
        let f = run_all(&project(&[], &[("s.tsx", sx)]));
        assert!(f[0].summary.starts_with("sx {margin-top:24px}") && f[0].summary.ends_with("2 uses in 1 file"), "{}", f[0].summary);
        assert!(f[0].action.ends_with("remove those sx props"), "{}", f[0].action);
        let mixed = "<Box sx={{ mt: 3 }}/>\n<div style={{ marginTop: 24 }}/>";
        let f = run_all(&project(&[], &[("m.tsx", mixed)]));
        assert!(f[0].summary.starts_with("inline style and sx {"), "{}", f[0].summary);
    }
}

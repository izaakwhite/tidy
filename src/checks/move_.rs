//! `move/*`: styling that should live in a stylesheet.

use super::use_::{Words, style_loc, words};
use super::{Category, Finding, Location, Severity, decl_compact, decl_text};
use crate::markup::{InlineStyle, Markup};
use colored::Colorize;

/// Inline style with no exact or partial match among existing classes.
pub fn inline_finding(m: &Markup, style: &InlineStyle) -> Finding {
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

/// `<style>` blocks in plain HTML / server templates (SFC styles are fine).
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
        let f = run_all(&p);
        assert_eq!(subs(&f), vec!["move/inline"]);
        assert!(f[0].summary.contains("{z-index:50;backdrop-filter:blur(4px)}"));
    }
}

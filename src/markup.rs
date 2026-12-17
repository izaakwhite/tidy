//! Regex-based extraction of class attributes, inline styles and `<style>`
//! blocks from markup / component files.

use crate::css::{self, Decl, LineIndex, Rule, Syntax};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkupKind {
    Html,
    Jsx,
    /// Plain .js / .ts (may contain JSX-ish strings).
    Script,
    Vue,
    Svelte,
    Astro,
    /// Server templates: php, erb, hbs, twig.
    Template,
}

impl MarkupKind {
    pub fn from_ext(ext: &str) -> Option<Self> {
        Some(match ext.to_ascii_lowercase().as_str() {
            "html" | "htm" => MarkupKind::Html,
            "jsx" | "tsx" => MarkupKind::Jsx,
            "js" | "ts" | "mjs" | "cjs" => MarkupKind::Script,
            "vue" => MarkupKind::Vue,
            "svelte" => MarkupKind::Svelte,
            "astro" => MarkupKind::Astro,
            "php" | "erb" | "hbs" | "handlebars" | "twig" => MarkupKind::Template,
            _ => return None,
        })
    }

    /// Attribute name to use when adding a class.
    pub fn class_attr(self) -> &'static str {
        match self {
            MarkupKind::Jsx | MarkupKind::Script => "className",
            _ => "class",
        }
    }

    fn has_style_blocks(self) -> bool {
        !matches!(self, MarkupKind::Jsx | MarkupKind::Script)
    }

    /// `<style>` blocks are a smell here (unlike scoped SFC styles).
    pub fn style_block_should_move(self) -> bool {
        matches!(self, MarkupKind::Html | MarkupKind::Template)
    }
}

#[derive(Debug, Clone)]
pub struct ClassAttr {
    pub line: usize,
    /// Byte span of the attribute value (inside the quotes).
    pub value_span: (usize, usize),
    pub tokens: Vec<String>,
    /// Plain string value that can be rewritten safely.
    pub fixable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleKind {
    /// `style="..."`
    Attr,
    /// JSX `style={{ ... }}`
    JsxObject,
}

#[derive(Debug, Clone)]
pub struct InlineStyle {
    pub line: usize,
    /// Byte span of the whole attribute (`style="..."`).
    pub span: (usize, usize),
    pub decls: Vec<Decl>,
    pub kind: StyleKind,
    /// Contains non-literal values; never matched or reported.
    pub dynamic: bool,
    /// The class attribute of the same element, if there is exactly one.
    /// Computed from `span` alone, so it works for any style attribute kind.
    pub element_classes: Option<ElementClasses>,
}

/// The `class` / `className` attribute on the element that carries an inline
/// style (see [`InlineStyle::element_classes`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementClasses {
    /// Index into [`Markup::classes`].
    pub index: usize,
    /// Static class tokens (same as `Markup::classes[index].tokens`).
    pub tokens: Vec<String>,
    /// Byte span of the class attribute value (inside the quotes).
    pub span: (usize, usize),
    /// Byte span of the whole enclosing tag, `<` to `>` inclusive.
    pub tag: (usize, usize),
}

#[derive(Debug, Clone)]
pub struct StyleBlock {
    pub line: usize,
    /// Byte span of the opening `<style ...>` tag.
    pub span: (usize, usize),
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone)]
pub struct Markup {
    pub path: PathBuf,
    pub kind: MarkupKind,
    pub src: String,
    pub classes: Vec<ClassAttr>,
    pub styles: Vec<InlineStyle>,
    pub blocks: Vec<StyleBlock>,
}

static CLASS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:^|[^\w:@.$-])(class|className)\s*=\s*(?:"([^"]*)"|'([^']*)'|\{\s*"([^"]*)"\s*\}|\{\s*'([^']*)'\s*\}|\{\s*`([^`]*)`\s*\})"#,
    )
    .unwrap()
});
static STYLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:^|[^\w:@.$-])(style)\s*=\s*(?:"([^"]*)"|'([^']*)'|(\{)\s*\{)"#).unwrap()
});
static STYLE_BLOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<style\b([^>]*)>(.*?)</style\s*>").unwrap());
static NUMBER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^-?(\d+\.?\d*|\.\d+)$").unwrap());
static IDENT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z_$][\w$]*$").unwrap());

const UNITLESS: &[&str] = &[
    "opacity",
    "z-index",
    "flex",
    "flex-grow",
    "flex-shrink",
    "font-weight",
    "line-height",
    "order",
    "zoom",
];

pub fn extract(path: &Path, src: String, kind: MarkupKind) -> Markup {
    let lines = LineIndex::new(&src);
    let mut classes = Vec::new();
    for caps in CLASS_RE.captures_iter(&src) {
        let attr = caps.get(1).unwrap();
        let Some((gi, value)) = (2..=6).find_map(|g| caps.get(g).map(|m| (g, m))) else {
            continue;
        };
        let raw = value.as_str();
        let template = gi == 6;
        let cleaned = if template { strip_template_exprs(raw) } else { raw.to_string() };
        let tokens = cleaned
            .split_whitespace()
            .filter(|t| !t.contains(['$', '{', '}']))
            .map(str::to_string)
            .collect();
        classes.push(ClassAttr {
            line: lines.line(attr.start()),
            value_span: (value.start(), value.end()),
            tokens,
            fixable: !template || !raw.contains("${"),
        });
    }

    let mut styles = Vec::new();
    for caps in STYLE_RE.captures_iter(&src) {
        let attr = caps.get(1).unwrap();
        let line = lines.line(attr.start());
        if let Some(open) = caps.get(4) {
            let close = match_brace(&src, open.start());
            let Some(close) = close else { continue };
            let inner = src[open.start() + 1..close].trim();
            let obj = inner
                .strip_prefix('{')
                .and_then(|s| s.strip_suffix('}'))
                .unwrap_or("");
            let (decls, dynamic) = match parse_jsx_style(obj, line) {
                Some(d) => (d, false),
                None => (Vec::new(), true),
            };
            styles.push(InlineStyle {
                line,
                span: (attr.start(), close + 1),
                decls,
                kind: StyleKind::JsxObject,
                dynamic,
                element_classes: None,
            });
        } else {
            let value = caps.get(2).or_else(|| caps.get(3)).unwrap();
            let text = value.as_str();
            let dynamic = ["{{", "{%", "<?", "<%", "${", "{"].iter().any(|m| text.contains(m));
            let decls = if dynamic { Vec::new() } else { css::parse_decl_list(text, line) };
            styles.push(InlineStyle {
                line,
                span: (attr.start(), caps.get(0).unwrap().end()),
                decls,
                kind: StyleKind::Attr,
                dynamic,
                element_classes: None,
            });
        }
    }

    for style in &mut styles {
        style.element_classes = element_classes(&src, style.span.0, &classes);
    }

    let mut blocks = Vec::new();
    if kind.has_style_blocks() {
        for caps in STYLE_BLOCK_RE.captures_iter(&src) {
            let attrs = caps.get(1).unwrap().as_str().to_ascii_lowercase();
            let body = caps.get(2).unwrap();
            let syntax = if attrs.contains("scss") || attrs.contains("sass") {
                Syntax::Scss
            } else if attrs.contains("less") {
                Syntax::Less
            } else if attrs.contains("styl") {
                Syntax::Stylus
            } else {
                Syntax::Css
            };
            let rules = css::parse_at(body.as_str(), path, lines.line(body.start()), body.start(), syntax);
            let whole = caps.get(0).unwrap();
            blocks.push(StyleBlock {
                line: lines.line(whole.start()),
                span: (whole.start(), body.start()),
                rules,
            });
        }
    }

    Markup {
        path: path.to_path_buf(),
        kind,
        src,
        classes,
        styles,
        blocks,
    }
}

/// A start tag found around some byte offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    /// Byte span, `<` to `>` inclusive.
    pub span: (usize, usize),
    /// Byte ranges inside the tag that are quoted values or `{...}`
    /// expressions; anything outside them is at the tag's top level.
    nested: Vec<(usize, usize)>,
}

impl Tag {
    /// Element name, e.g. `div`, `Box`, `my-widget`.
    pub fn name<'s>(&self, src: &'s str) -> &'s str {
        tag_name(src, self.span)
    }

    /// Whether `pos` is at the tag's top level (where attribute names are),
    /// not inside a quoted value or a `{...}` expression.
    pub fn is_top_level(&self, pos: usize) -> bool {
        pos > self.span.0 && pos < self.span.1 && !self.nested.iter().any(|&(a, b)| pos >= a && pos < b)
    }
}

/// Element name of the start tag spanning `tag` (e.g. [`ElementClasses::tag`]).
pub fn tag_name(src: &str, tag: (usize, usize)) -> &str {
    let rest = &src[tag.0 + 1..tag.1];
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.')))
        .unwrap_or(rest.len());
    &rest[..end]
}

/// Scan the start tag whose `<` is at `open`, honouring quoted values and
/// JSX / Svelte `{...}` expressions. `None` if it is not a start tag, or is
/// unterminated or unbalanced.
fn scan_tag(src: &str, open: usize) -> Option<Tag> {
    let b = src.as_bytes();
    if !b.get(open + 1).is_some_and(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut nested = Vec::new();
    let mut i = open + 1;
    while i < b.len() {
        match b[i] {
            q @ (b'"' | b'\'') => {
                let close = src[i + 1..].find(q as char)? + i + 1;
                nested.push((i, close + 1));
                i = close + 1;
                continue;
            }
            b'{' => {
                let close = match_brace(src, i)?;
                nested.push((i, close + 1));
                i = close + 1;
                continue;
            }
            b'}' | b'<' => return None,
            b'>' => return Some(Tag { span: (open, i + 1), nested }),
            _ => {}
        }
        i += 1;
    }
    None
}

/// The start tag enclosing the attribute that begins at `pos`: the nearest
/// `<name` before it whose tag, scanned forwards, holds `pos` at its top
/// level. A `<` inside a quoted value or an expression is passed over, since
/// its candidate tag does not hold `pos` at the top level.
pub fn enclosing_tag(src: &str, pos: usize) -> Option<Tag> {
    let mut end = pos;
    for _ in 0..64 {
        let open = src[..end].rfind('<')?;
        if let Some(tag) = scan_tag(src, open)
            && tag.span.1 > pos
            && tag.is_top_level(pos)
        {
            return Some(tag);
        }
        end = open;
    }
    None
}

/// Start of the attribute name whose value starts at `value_start`
/// (`class="x"`, `className={"x"}`, ...).
fn attr_name_start(src: &str, value_start: usize) -> usize {
    let before = src[..value_start].trim_end_matches(['"', '\'', '`', '{', ' ', '\t', '\r', '\n']);
    let before = before.strip_suffix('=').unwrap_or(before).trim_end();
    before.trim_end_matches(|c: char| c.is_ascii_alphanumeric()).len()
}

/// The single top-level class attribute on the tag enclosing `pos`. `None`
/// when there is no enclosing tag, no class attribute, or more than one.
fn element_classes(src: &str, pos: usize, classes: &[ClassAttr]) -> Option<ElementClasses> {
    let tag = enclosing_tag(src, pos)?;
    let mut found = classes.iter().enumerate().filter(|(_, c)| {
        c.value_span.0 > tag.span.0
            && c.value_span.1 < tag.span.1
            && tag.is_top_level(attr_name_start(src, c.value_span.0))
    });
    let (index, c) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    Some(ElementClasses { index, tokens: c.tokens.clone(), span: c.value_span, tag: tag.span })
}

/// Replace `${ ... }` expressions in a template literal with spaces.
fn strip_template_exprs(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(pos) = rest.find("${") {
        out.push_str(&rest[..pos]);
        out.push(' ');
        let after = &rest[pos + 1..];
        match match_brace(after, 0) {
            Some(close) => rest = &after[close + 1..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Find the `}` matching the `{` at byte `open`, honouring JS strings.
pub fn match_brace(s: &str, open: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    let mut i = open;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            if c == b'\\' {
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
        } else {
            match c {
                b'"' | b'\'' | b'`' => quote = Some(c),
                b'{' => depth += 1,
                b'}' => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// `backgroundColor` -> `background-color`, `WebkitTransition` ->
/// `-webkit-transition`, `msTransform` -> `-ms-transform`.
pub fn camel_to_kebab(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 4);
    if key.starts_with("ms") && key[2..].starts_with(|c: char| c.is_ascii_uppercase()) {
        out.push('-');
    }
    for ch in key.chars() {
        if ch.is_ascii_uppercase() {
            out.push('-');
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn unquote(v: &str) -> Option<&str> {
    let first = v.chars().next()?;
    if matches!(first, '"' | '\'' | '`') && v.len() >= 2 && v.ends_with(first) {
        let inner = &v[1..v.len() - 1];
        if first == '`' && inner.contains("${") {
            return None;
        }
        if inner.contains(first) && !inner.contains('\\') {
            return None;
        }
        return Some(inner);
    }
    None
}

/// Parse the inside of a JSX `style={{ ... }}` object literal. Returns `None`
/// if any part is dynamic (spreads, variables, expressions, computed keys).
pub fn parse_jsx_style(obj: &str, line: usize) -> Option<Vec<Decl>> {
    let mut decls = Vec::new();
    for entry in css::split_top_level(obj, ',') {
        let e = entry.trim();
        if e.is_empty() {
            continue;
        }
        if e.starts_with("...") {
            return None;
        }
        let parts = css::split_top_level(e, ':');
        if parts.len() != 2 {
            return None;
        }
        let key = parts[0].trim();
        let raw_val = parts[1].trim();
        let prop = if let Some(k) = unquote(key) {
            if k.contains('-') { k.to_ascii_lowercase() } else { camel_to_kebab(k) }
        } else if IDENT_RE.is_match(key) {
            camel_to_kebab(key)
        } else {
            return None;
        };
        let value = if let Some(s) = unquote(raw_val) {
            s.to_string()
        } else if NUMBER_RE.is_match(raw_val) {
            let n: f64 = raw_val.parse().ok()?;
            if n == 0.0 || UNITLESS.contains(&prop.as_str()) || prop.starts_with("--") {
                raw_val.to_string()
            } else {
                format!("{raw_val}px")
            }
        } else {
            return None;
        };
        let value = css::normalize_value(&value);
        if value.is_empty() {
            continue;
        }
        decls.push(Decl { prop, value, line, span: (0, 0) });
    }
    Some(decls)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ex(src: &str, kind: MarkupKind) -> Markup {
        extract(Path::new("x"), src.to_string(), kind)
    }

    #[test]
    fn class_attr_variants() {
        let m = ex(
            r#"<a class="a b a"></a>
<b className='c'/> <i className={"d e"}/> <i className={`f ${x ? 'g' : 'h'} f`}/>
<i data-class="nope" :class="{ x: y }"/>"#,
            MarkupKind::Jsx,
        );
        assert_eq!(m.classes.len(), 4);
        assert_eq!(m.classes[0].tokens, vec!["a", "b", "a"]);
        assert_eq!(m.classes[1].line, 2);
        assert_eq!(m.classes[2].tokens, vec!["d", "e"]);
        assert_eq!(m.classes[3].tokens, vec!["f", "f"]);
        assert!(!m.classes[3].fixable);
        let (s, e) = m.classes[0].value_span;
        assert_eq!(&m.src[s..e], "a b a");
    }

    #[test]
    fn style_attr() {
        let m = ex(r#"<p style="color: red; margin:0">x</p>"#, MarkupKind::Html);
        assert_eq!(m.styles.len(), 1);
        let s = &m.styles[0];
        assert_eq!(s.decls.len(), 2);
        assert_eq!(&m.src[s.span.0..s.span.1], r#"style="color: red; margin:0""#);
        let m = ex(r#"<p style="color: {{ c }}">"#, MarkupKind::Template);
        assert!(m.styles[0].dynamic);
    }

    #[test]
    fn jsx_style_objects() {
        let d = parse_jsx_style(
            r#" backgroundColor: '#FFF', marginTop: 8, opacity: 0.5, zIndex: 2, padding: 0, WebkitTransition: "all 1s", msTransform: 'none', "font-size": "12px", "#,
            1,
        )
        .unwrap();
        let pairs: Vec<_> = d.iter().map(|d| format!("{}:{}", d.prop, d.value)).collect();
        assert_eq!(
            pairs,
            vec![
                "background-color:#fff",
                "margin-top:8px",
                "opacity:0.5",
                "z-index:2",
                "padding:0",
                "-webkit-transition:all 1s",
                "-ms-transform:none",
                "font-size:12px",
            ]
        );
        assert!(parse_jsx_style("color: theme.primary", 1).is_none());
        assert!(parse_jsx_style("...base, color: 'red'", 1).is_none());
        assert!(parse_jsx_style("width: `${w}px`", 1).is_none());
        assert!(parse_jsx_style("[k]: 'red'", 1).is_none());
    }

    #[test]
    fn jsx_style_extraction_span() {
        let src = "<div style={{ color: 'red', fontSize: 12 }}>x</div><p style={s}/>";
        let m = ex(src, MarkupKind::Jsx);
        assert_eq!(m.styles.len(), 1);
        let s = &m.styles[0];
        assert_eq!(&src[s.span.0..s.span.1], "style={{ color: 'red', fontSize: 12 }}");
        assert_eq!(s.decls[1].value, "12px");
        let m = ex("<div style={{ color: c }}/>", MarkupKind::Jsx);
        assert!(m.styles[0].dynamic);
    }

    fn assoc(src: &str, kind: MarkupKind) -> Vec<Option<Vec<String>>> {
        ex(src, kind).styles.iter().map(|s| s.element_classes.as_ref().map(|e| e.tokens.clone())).collect()
    }

    fn toks(t: &[&str]) -> Option<Vec<String>> {
        Some(t.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn element_association_html() {
        let src = r#"<p class="a b" style="color: red">x</p><p style="color: blue" class="c">y</p><i style="margin:0">z</i>"#;
        assert_eq!(assoc(src, MarkupKind::Html), vec![toks(&["a", "b"]), toks(&["c"]), None]);
        let m = ex(src, MarkupKind::Html);
        let e = m.styles[0].element_classes.as_ref().unwrap();
        assert_eq!(e.index, 0);
        assert_eq!(&src[e.span.0..e.span.1], "a b");
        assert_eq!(&src[e.tag.0..e.tag.1], r#"<p class="a b" style="color: red">"#);
    }

    #[test]
    fn element_association_jsx_braces_and_quotes() {
        let src = r#"<div onClick={() => a > b && go("<x>")} title="a > b" className="t" style={{ color: 'red' }}>
  <span className={"u v"} data-x='>' style={{ margin: 0 }}/>
  <b render={<i className="inner"/>} style={{ padding: 0 }}/>
</div>"#;
        assert_eq!(assoc(src, MarkupKind::Jsx), vec![toks(&["t"]), toks(&["u", "v"]), None]);
    }

    #[test]
    fn element_association_multiline_and_self_closing() {
        let src = "<Box\n  className=\"card\"\n  data-a=\"1\"\n  style={{ color: 'red' }}\n/>\n<img\n  style=\"width: 10px\"\n  class=\"pic\" />";
        assert_eq!(assoc(src, MarkupKind::Jsx), vec![toks(&["card"]), toks(&["pic"])]);
        let m = ex(src, MarkupKind::Jsx);
        let e = m.styles[0].element_classes.as_ref().unwrap();
        assert!(src[e.tag.0..e.tag.1].ends_with("/>"));
    }

    #[test]
    fn element_association_none_cases() {
        // No class attribute on the element, even if a neighbour has one.
        assert_eq!(assoc(r#"<p class="a"></p><p style="color:red"></p>"#, MarkupKind::Html), vec![None]);
        // Two class attributes: ambiguous.
        assert_eq!(assoc(r#"<p class="a" class="b" style="color:red"></p>"#, MarkupKind::Html), vec![None]);
    }

    #[test]
    fn element_association_vue_and_svelte() {
        let vue = r#"<template><div :class="{ on: x > 1 }" class="row" @click="n > 0 && go()" style="color: red"></div></template>"#;
        assert_eq!(assoc(vue, MarkupKind::Vue), vec![toks(&["row"])]);
        let svelte = r#"<div class:active={x > 1} class="row" on:click={() => n++} style="color: red"></div>"#;
        assert_eq!(assoc(svelte, MarkupKind::Svelte), vec![toks(&["row"])]);
    }

    #[test]
    fn style_blocks_track_lines() {
        let src = "<html>\n<head>\n<style>\n.a { color: red }\n</style>";
        let m = ex(src, MarkupKind::Html);
        assert_eq!(m.blocks.len(), 1);
        assert_eq!(m.blocks[0].line, 3);
        assert_eq!(m.blocks[0].rules[0].line, 4);
        let m = ex(src, MarkupKind::Jsx);
        assert!(m.blocks.is_empty());
    }
}

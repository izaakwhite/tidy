use crate::class_value;
use crate::comments;
use crate::css::{self, Decl, LineIndex, Rule, Syntax};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkupKind {
    Html,
    Jsx,
    Script,
    Vue,
    Svelte,
    Astro,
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

    pub fn class_attr(self) -> &'static str {
        match self {
            MarkupKind::Jsx | MarkupKind::Script => "className",
            _ => "class",
        }
    }

    fn has_style_blocks(self) -> bool {
        !matches!(self, MarkupKind::Jsx | MarkupKind::Script)
    }

    fn scopes_style_block(self, attrs: &str) -> bool {
        let has = |names: &[&str]| attrs.split([' ', '\t', '\r', '\n', '=']).any(|a| names.contains(&a));
        match self {
            MarkupKind::Vue => has(&["scoped", "module"]),
            MarkupKind::Svelte => !has(&["global"]),
            MarkupKind::Astro => !has(&["is:global"]),
            _ => false,
        }
    }

    pub fn style_block_should_move(self) -> bool {
        matches!(self, MarkupKind::Html | MarkupKind::Template)
    }
}

#[derive(Debug, Clone)]
pub struct ClassAttr {
    pub line: usize,
    pub value_span: (usize, usize),
    pub tokens: Vec<String>,
    pub fixable: bool,
    pub branching: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleKind {
    Attr,
    JsxObject,
    Sx,
}

impl StyleKind {
    pub fn noun(self) -> &'static str {
        match self {
            StyleKind::Sx => "sx",
            _ => "inline style",
        }
    }

    pub fn attr_noun(self) -> &'static str {
        match self {
            StyleKind::Sx => "sx prop",
            _ => "style attribute",
        }
    }
}

#[derive(Debug, Clone)]
pub struct InlineStyle {
    pub line: usize,
    pub span: (usize, usize),
    pub decls: Vec<Decl>,
    pub kind: StyleKind,
    pub dynamic: bool,
    pub nested: bool,
    pub element_classes: Option<ElementClasses>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementClasses {
    pub index: usize,
    pub tokens: Vec<String>,
    pub span: (usize, usize),
    pub tag: (usize, usize),
}

#[derive(Debug, Clone)]
pub struct StyleBlock {
    pub line: usize,
    pub span: (usize, usize),
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone)]
pub struct Markup {
    pub path: PathBuf,
    pub kind: MarkupKind,
    pub src: String,
    pub code: String,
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
static SX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[^\w:@.$-])(sx)\s*=\s*(\{)\s*\{").unwrap());
static STYLE_BLOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<style\b([^>]*)>(.*?)</style\s*>").unwrap());
static NUMBER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^-?(\d+\.?\d*|\.\d+)$").unwrap());
static IDENT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z_$][\w$]*$").unwrap());

const UNITLESS: &[&str] = &[
    "animation-iteration-count",
    "aspect-ratio",
    "border-image-outset",
    "border-image-slice",
    "border-image-width",
    "box-flex",
    "box-flex-group",
    "box-ordinal-group",
    "column-count",
    "columns",
    "fill-opacity",
    "flex",
    "flex-grow",
    "flex-negative",
    "flex-order",
    "flex-positive",
    "flex-shrink",
    "flood-opacity",
    "font-weight",
    "grid-area",
    "grid-column",
    "grid-column-end",
    "grid-column-span",
    "grid-column-start",
    "grid-row",
    "grid-row-end",
    "grid-row-span",
    "grid-row-start",
    "line-clamp",
    "line-height",
    "opacity",
    "order",
    "orphans",
    "scale",
    "stop-opacity",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-miterlimit",
    "stroke-opacity",
    "stroke-width",
    "tab-size",
    "widows",
    "z-index",
    "zoom",
];

fn is_unitless(prop: &str) -> bool {
    let standard = ["-webkit-", "-moz-", "-ms-", "-o-"].iter().find_map(|p| prop.strip_prefix(p)).unwrap_or(prop);
    prop.starts_with("--") || UNITLESS.contains(&standard)
}

pub const DEFAULT_SX_SPACING: f64 = 8.0;

#[cfg(test)]
pub fn extract(path: &Path, src: String, kind: MarkupKind) -> Markup {
    extract_with(path, src, kind, DEFAULT_SX_SPACING)
}

pub fn extract_with(path: &Path, src: String, kind: MarkupKind, sx_spacing: f64) -> Markup {
    let lines = LineIndex::new(&src);
    let code = comments::blank_markup_comments(&src, kind, path);
    let mut classes = Vec::new();
    for caps in CLASS_RE.captures_iter(&code) {
        let attr = caps.get(1).unwrap();
        let Some(value) = (2..=6).find_map(|g| caps.get(g)) else {
            continue;
        };
        let parsed = class_value::parse(value.as_str());
        classes.push(ClassAttr {
            line: lines.line(attr.start()),
            value_span: (value.start(), value.end()),
            tokens: parsed.tokens,
            fixable: !parsed.dynamic,
            branching: parsed.branching,
        });
    }

    let mut styles = Vec::new();
    for caps in STYLE_RE.captures_iter(&code) {
        let attr = caps.get(1).unwrap();
        let line = lines.line(attr.start());
        if let Some(open) = caps.get(4) {
            let close = match_brace(&code, open.start());
            let Some(close) = close else { continue };
            let inner = code[open.start() + 1..close].trim();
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
                nested: false,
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
                nested: false,
                element_classes: None,
            });
        }
    }

    if matches!(kind, MarkupKind::Jsx | MarkupKind::Script) {
        for caps in SX_RE.captures_iter(&code) {
            let attr = caps.get(1).unwrap();
            let open = caps.get(2).unwrap().start();
            let Some(close) = match_brace(&code, open) else { continue };
            let inner = code[open + 1..close].trim();
            let obj = inner
                .strip_prefix('{')
                .and_then(|s| s.strip_suffix('}'))
                .unwrap_or("");
            let line = lines.line(attr.start());
            let (decls, dynamic, nested) = match parse_sx(obj, line, sx_spacing) {
                Some(sx) => (sx.decls, false, sx.nested),
                None => (Vec::new(), true, false),
            };
            styles.push(InlineStyle {
                line,
                span: (attr.start(), close + 1),
                decls,
                kind: StyleKind::Sx,
                dynamic,
                nested,
                element_classes: None,
            });
        }
        styles.sort_by_key(|s| s.span.0);
    }

    for style in &mut styles {
        style.element_classes = element_classes(&code, style.span.0, &classes);
    }

    let mut blocks = Vec::new();
    if kind.has_style_blocks() {
        for caps in STYLE_BLOCK_RE.captures_iter(&code) {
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
            let mut rules = css::parse_at(body.as_str(), path, lines.line(body.start()), body.start(), syntax);
            if kind.scopes_style_block(&attrs) {
                rules.iter_mut().for_each(|r| r.scoped = true);
            }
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
        code,
        classes,
        styles,
        blocks,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub span: (usize, usize),
    nested: Vec<(usize, usize)>,
}

impl Tag {
    pub fn name<'s>(&self, src: &'s str) -> &'s str {
        tag_name(src, self.span)
    }

    pub fn is_top_level(&self, pos: usize) -> bool {
        pos > self.span.0 && pos < self.span.1 && !self.nested.iter().any(|&(a, b)| pos >= a && pos < b)
    }
}

pub fn tag_name(src: &str, tag: (usize, usize)) -> &str {
    let rest = &src[tag.0 + 1..tag.1];
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.')))
        .unwrap_or(rest.len());
    &rest[..end]
}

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

fn attr_name_start(src: &str, value_start: usize) -> usize {
    let before = src[..value_start].trim_end_matches(['"', '\'', '`', '{', ' ', '\t', '\r', '\n']);
    let before = before.strip_suffix('=').unwrap_or(before).trim_end();
    before.trim_end_matches(|c: char| c.is_ascii_alphanumeric()).len()
}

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
            if n == 0.0 || is_unitless(&prop) {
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

#[derive(Debug, Clone)]
pub struct Sx {
    pub decls: Vec<Decl>,
    pub nested: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum SxUnit {
    Spacing,
    Sizing,
    Radius,
    Border,
    Unitless,
    Px,
}

fn sx_props(key: &str) -> Vec<String> {
    let props: &[&str] = match key {
        "m" => &["margin"],
        "mt" => &["margin-top"],
        "mr" => &["margin-right"],
        "mb" => &["margin-bottom"],
        "ml" => &["margin-left"],
        "mx" | "marginX" => &["margin-left", "margin-right"],
        "my" | "marginY" => &["margin-top", "margin-bottom"],
        "p" => &["padding"],
        "pt" => &["padding-top"],
        "pr" => &["padding-right"],
        "pb" => &["padding-bottom"],
        "pl" => &["padding-left"],
        "px" | "paddingX" => &["padding-left", "padding-right"],
        "py" | "paddingY" => &["padding-top", "padding-bottom"],
        "bgcolor" => &["background-color"],
        _ => return vec![camel_to_kebab(key)],
    };
    props.iter().map(|p| p.to_string()).collect()
}

fn sx_unit(prop: &str) -> SxUnit {
    match prop {
        p if p.starts_with("margin") || p.starts_with("padding") => SxUnit::Spacing,
        "gap" | "row-gap" | "column-gap" => SxUnit::Spacing,
        "width" | "height" | "min-width" | "max-width" | "min-height" | "max-height" => SxUnit::Sizing,
        "border-radius" => SxUnit::Radius,
        "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => SxUnit::Border,
        p if is_unitless(p) => SxUnit::Unitless,
        _ => SxUnit::Px,
    }
}

static PALETTE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(primary|secondary|error|warning|info|success|text|background|grey|common|action)\.[\w.]+$")
        .unwrap()
});

fn sx_theme_string(prop: &str, v: &str) -> bool {
    let v = v.trim();
    if PALETTE_RE.is_match(v) {
        return true;
    }
    match prop {
        "typography" | "box-shadow" => true,
        p if p.contains("color") || p == "background" || p == "fill" || p == "stroke" => v == "divider",
        "z-index" => IDENT_RE.is_match(v),
        "font-weight" => matches!(v, "light" | "regular" | "medium"),
        "max-width" => matches!(v, "xs" | "sm" | "md" | "lg" | "xl"),
        _ => false,
    }
}

fn num(n: f64) -> String {
    let r = (n * 1e4).round() / 1e4;
    if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r}") }
}

fn sx_number(prop: &str, raw: &str, n: f64, spacing: f64) -> Option<String> {
    Some(match sx_unit(prop) {
        _ if prop == "box-shadow" || prop == "typography" => return None,
        SxUnit::Unitless => raw.to_string(),
        _ if n == 0.0 => "0".to_string(),
        SxUnit::Spacing => format!("{}px", num(n * spacing)),
        SxUnit::Sizing if n > 0.0 && n <= 1.0 => format!("{}%", num(n * 100.0)),
        SxUnit::Radius => format!("{}px", num(n * 4.0)),
        SxUnit::Border => format!("{}px solid", num(n)),
        SxUnit::Sizing | SxUnit::Px => format!("{}px", num(n)),
    })
}

fn is_nested_key(key: &str) -> bool {
    key.starts_with(['&', ':', '@', '.', '>', '+', '~', '['])
}

pub fn parse_sx(obj: &str, line: usize, spacing: f64) -> Option<Sx> {
    let mut decls = Vec::new();
    let mut nested = false;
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
        let key = if let Some(k) = unquote(key) {
            k
        } else if IDENT_RE.is_match(key) {
            key
        } else {
            return None;
        };
        if is_nested_key(key) {
            nested = true;
            continue;
        }
        let props = if key.contains('-') { vec![key.to_ascii_lowercase()] } else { sx_props(key) };
        for prop in props {
            let value = if let Some(s) = unquote(raw_val) {
                if sx_theme_string(&prop, s) {
                    return None;
                }
                s.to_string()
            } else if NUMBER_RE.is_match(raw_val) {
                let n: f64 = raw_val.parse().ok()?;
                sx_number(&prop, raw_val, n, spacing)?
            } else {
                return None;
            };
            let value = css::normalize_value(&value);
            if value.is_empty() {
                continue;
            }
            decls.push(Decl { prop, value, line, span: (0, 0) });
        }
    }
    Some(Sx { decls, nested })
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
    fn unitless_numbers_get_no_px() {
        let d = parse_jsx_style("aspectRatio: 1, gridRow: 2, columnCount: 3, WebkitLineClamp: 4, columnGap: 5", 1).unwrap();
        let values: Vec<_> = d.iter().map(|d| d.value.as_str()).collect();
        assert_eq!(values, vec!["1", "2", "3", "4", "5px"]);
        assert_eq!(sx("aspectRatio: 1, gridColumn: 2"), vec!["aspect-ratio:1", "grid-column:2"]);
    }

    #[test]
    fn scoped_style_blocks() {
        let scoped = |attrs: &str, kind| ex(&format!("<style{attrs}>.a {{ color: red }}</style>"), kind).blocks[0].rules[0].scoped;
        assert!(scoped(" scoped lang=\"scss\"", MarkupKind::Vue) && scoped(" module", MarkupKind::Vue));
        assert!(!scoped("", MarkupKind::Vue) && !scoped("", MarkupKind::Html));
        assert!(scoped("", MarkupKind::Svelte) && scoped("", MarkupKind::Astro));
        assert!(!scoped(" is:global", MarkupKind::Astro));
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
        assert_eq!(assoc(r#"<p class="a"></p><p style="color:red"></p>"#, MarkupKind::Html), vec![None]);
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

    fn sx(obj: &str) -> Vec<String> {
        sx_at(obj, DEFAULT_SX_SPACING)
    }

    fn sx_at(obj: &str, spacing: f64) -> Vec<String> {
        let s = parse_sx(obj, 1, spacing).unwrap_or_else(|| panic!("dynamic: {obj}"));
        s.decls.iter().map(|d| format!("{}:{}", d.prop, d.value)).collect()
    }

    #[test]
    fn sx_spacing_shorthands() {
        assert_eq!(sx("p: 2, m: 1"), vec!["padding:16px", "margin:8px"]);
        assert_eq!(
            sx("mt: 1, mr: 2, mb: 0.5, ml: -1"),
            vec!["margin-top:8px", "margin-right:16px", "margin-bottom:4px", "margin-left:-8px"]
        );
        assert_eq!(sx("pt: 1, pr: 1, pb: 1, pl: 1").len(), 4);
        assert_eq!(sx("mx: 2"), vec!["margin-left:16px", "margin-right:16px"]);
        assert_eq!(sx("my: 'auto'"), vec!["margin-top:auto", "margin-bottom:auto"]);
        assert_eq!(sx("px: 1, py: 0"), vec!["padding-left:8px", "padding-right:8px", "padding-top:0", "padding-bottom:0"]);
        assert_eq!(sx("paddingX: 1"), vec!["padding-left:8px", "padding-right:8px"]);
        assert_eq!(sx("marginTop: 2, padding: '4px 8px'"), vec!["margin-top:16px", "padding:4px 8px"]);
        assert_eq!(sx("gap: 2, rowGap: 1, columnGap: 3"), vec!["gap:16px", "row-gap:8px", "column-gap:24px"]);
        assert_eq!(sx("bgcolor: '#FFF'"), vec!["background-color:#fff"]);
    }

    #[test]
    fn sx_custom_spacing() {
        assert_eq!(sx_at("p: 2, gap: 1.5", 4.0), vec!["padding:8px", "gap:6px"]);
        assert_eq!(sx_at("mx: 1", 10.0), vec!["margin-left:10px", "margin-right:10px"]);
        assert_eq!(sx_at("width: 100, fontSize: 12", 4.0), vec!["width:100px", "font-size:12px"]);
    }

    #[test]
    fn sx_units() {
        assert_eq!(
            sx("width: 0.5, height: 1, maxWidth: 300, minHeight: 2, minWidth: 0"),
            vec!["width:50%", "height:100%", "max-width:300px", "min-height:2px", "min-width:0"]
        );
        assert_eq!(sx("borderRadius: 2"), vec!["border-radius:8px"]);
        assert_eq!(sx("border: 1, borderTop: 2"), vec!["border:1px solid", "border-top:2px solid"]);
        assert_eq!(
            sx("opacity: 0.5, zIndex: 10, flexGrow: 1, fontWeight: 700, lineHeight: 1.5"),
            vec!["opacity:0.5", "z-index:10", "flex-grow:1", "font-weight:700", "line-height:1.5"]
        );
        assert_eq!(sx("fontSize: 14, top: 3, display: 'flex'"), vec!["font-size:14px", "top:3px", "display:flex"]);
        assert_eq!(sx("'font-size': '12px'"), vec!["font-size:12px"]);
    }

    #[test]
    fn sx_dynamic_is_skipped() {
        for obj in [
            "color: 'primary.main'",
            "bgcolor: 'background.paper', p: 2",
            "color: 'text.secondary'",
            "borderColor: 'divider'",
            "p: { xs: 1, md: 2 }",
            "m: [1, 2]",
            "color: (theme) => theme.palette.primary.main",
            "width: w",
            "width: `${w}px`",
            "...base, p: 1",
            "color: on ? 'red' : 'blue'",
            "boxShadow: 3",
            "typography: 'body1'",
            "zIndex: 'modal'",
        ] {
            assert!(parse_sx(obj, 1, 8.0).is_none(), "should be dynamic: {obj}");
        }
        assert_eq!(sx("color: 'red', textAlign: 'center'"), vec!["color:red", "text-align:center"]);
    }

    #[test]
    fn sx_nested_entries_are_skipped() {
        let s = parse_sx("p: 1, '&:hover': { color: 'red' }, '@media (min-width:600px)': { p: 2 }, ':focus': { p: 0 }, '& .child': { m: 1 }", 1, 8.0).unwrap();
        assert!(s.nested);
        assert_eq!(s.decls.len(), 1);
        assert_eq!(s.decls[0].value, "8px");
        let s = parse_sx("'&:hover': { opacity: 0.8 }", 1, 8.0).unwrap();
        assert!(s.nested && s.decls.is_empty());
        assert!(!parse_sx("p: 1", 1, 8.0).unwrap().nested);
        assert!(parse_sx("color: c, '&:hover': { color: 'red' }", 1, 8.0).is_none());
    }

    #[test]
    fn sx_extraction() {
        let src = "<Box\n  sx={{ p: 2, color: '#333' }}>x</Box>\n<Box style={{ color: 'red' }} sx={{ color: 'primary.main' }}/>\n<Box sx={styles.box}/>";
        let m = ex(src, MarkupKind::Jsx);
        assert_eq!(m.styles.len(), 3, "sx={{styles.box}} is not captured");
        let s = &m.styles[0];
        assert_eq!(s.kind, StyleKind::Sx);
        assert_eq!(s.line, 2);
        assert_eq!(&src[s.span.0..s.span.1], "sx={{ p: 2, color: '#333' }}");
        assert_eq!(s.decls[0].value, "16px");
        assert_eq!(m.styles[1].kind, StyleKind::JsxObject, "sorted by position");
        assert!(m.styles[2].dynamic && m.styles[2].kind == StyleKind::Sx);
        let m = extract_with(Path::new("x"), src.to_string(), MarkupKind::Script, 4.0);
        assert_eq!(m.styles[0].decls[0].value, "8px");
        assert!(ex("<div sx={{ p: 1 }}></div>", MarkupKind::Html).styles.is_empty());
    }
}

use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    Css,
    Scss,
    Less,
    Stylus,
}

impl Syntax {
    pub fn from_ext(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "css" | "pcss" | "postcss" => Some(Syntax::Css),
            "scss" => Some(Syntax::Scss),
            "less" => Some(Syntax::Less),
            "styl" | "stylus" => Some(Syntax::Stylus),
            _ => None,
        }
    }

    fn line_comments(self) -> bool {
        !matches!(self, Syntax::Css)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decl {
    pub prop: String,
    pub value: String,
    pub line: usize,
    pub span: (usize, usize),
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub selector: String,
    pub context: String,
    pub decls: Vec<Decl>,
    pub file: PathBuf,
    pub line: usize,
    pub span: (usize, usize),
    pub scoped: bool,
}

impl Rule {
    pub fn scope(&self) -> Option<&Path> {
        self.scoped.then_some(self.file.as_path())
    }

    pub fn applies_to(&self, markup: &Path) -> bool {
        self.scope().is_none_or(|file| file == markup)
    }
}

pub fn is_css_module(file: &Path) -> bool {
    file.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains(".module."))
}

pub fn strip_comments(src: &str, line_comments: bool) -> String {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let blank = |out: &mut Vec<u8>, from: usize, to: usize| {
        for byte in &mut out[from..to] {
            if *byte != b'\n' && *byte != b'\r' {
                *byte = b' ';
            }
        }
    };
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            if c == b'\\' {
                i += 2;
                continue;
            }
            if c == q || c == b'\n' {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            b'"' | b'\'' => {
                quote = Some(c);
                i += 1;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let end = src[i + 2..]
                    .find("*/")
                    .map(|p| i + 2 + p + 2)
                    .unwrap_or(b.len());
                blank(&mut out, i, end);
                i = end;
            }
            b'/' if line_comments
                && b.get(i + 1) == Some(&b'/')
                && (i == 0 || !matches!(b[i - 1], b':' | b'(')) =>
            {
                let end = src[i..].find('\n').map(|p| i + p).unwrap_or(b.len());
                blank(&mut out, i, end);
                i = end;
            }
            _ => i += 1,
        }
    }
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

pub struct LineIndex(Vec<usize>);

impl LineIndex {
    pub fn new(src: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(src.match_indices('\n').map(|(i, _)| i + 1));
        LineIndex(starts)
    }
    pub fn line(&self, offset: usize) -> usize {
        self.0.partition_point(|&s| s <= offset)
    }
}

static WS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static IMPORTANT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*!\s*important").unwrap());
static HEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#[0-9a-fA-F]{3,8}\b").unwrap());
static COMMA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*,\s*").unwrap());
static OPEN_PAREN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(\s+").unwrap());
static CLOSE_PAREN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+\)").unwrap());
static PROP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(--[\w-]+|-?[a-zA-Z][a-zA-Z0-9-]*)$").unwrap());

pub fn collapse_ws(s: &str) -> String {
    WS.replace_all(s.trim(), " ").into_owned()
}

pub fn normalize_value(v: &str) -> String {
    let v = collapse_ws(v);
    let v = IMPORTANT.replace_all(&v, " !important");
    let v = HEX.replace_all(&v, |c: &regex::Captures| c[0].to_ascii_lowercase());
    let v = COMMA.replace_all(&v, ", ");
    let v = OPEN_PAREN.replace_all(&v, "(");
    let v = CLOSE_PAREN.replace_all(&v, ")");
    v.trim().to_string()
}

pub fn normalize_selector(sel: &str) -> String {
    let mut out = String::with_capacity(sel.len());
    let mut depth = 0i32;
    for ch in sel.trim().chars() {
        match ch {
            '(' | '[' => {
                depth += 1;
                out.push(ch);
            }
            ')' | ']' => {
                depth -= 1;
                out.push(ch);
            }
            '>' | '+' | '~' if depth <= 0 => {
                while out.ends_with(' ') {
                    out.pop();
                }
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push(ch);
                out.push(' ');
            }
            c if c.is_whitespace() => {
                if !out.ends_with(' ') && !out.is_empty() {
                    out.push(' ');
                }
            }
            c => out.push(c),
        }
    }
    collapse_ws(&out)
}

pub fn split_top_level(s: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut start = 0;
    for (i, ch) in s.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' | '`' => quote = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            c if c == sep && depth == 0 => {
                parts.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

pub fn parse_decl(text: &str, line: usize) -> Option<Decl> {
    let t = text.trim();
    if t.is_empty() || t.starts_with(['$', '@', '%', '+', '&', '.', '#']) {
        return None;
    }
    let colon = t.find(':')?;
    let prop = t[..colon].trim();
    if !PROP.is_match(prop) {
        return None;
    }
    let value = normalize_value(&t[colon + 1..]);
    if value.is_empty() {
        return None;
    }
    let prop = if prop.starts_with("--") {
        prop.to_string()
    } else {
        prop.to_ascii_lowercase()
    };
    Some(Decl { prop, value, line, span: (0, 0) })
}

pub fn parse_decl_list(text: &str, line: usize) -> Vec<Decl> {
    split_top_level(text, ';')
        .into_iter()
        .filter_map(|d| parse_decl(d, line))
        .collect()
}

pub fn parse(src: &str, file: &Path, base_line: usize, syntax: Syntax) -> Vec<Rule> {
    parse_at(src, file, base_line, 0, syntax)
}

pub fn parse_at(src: &str, file: &Path, base_line: usize, base_offset: usize, syntax: Syntax) -> Vec<Rule> {
    let clean = strip_comments(src, syntax.line_comments());
    let parser = Parser {
        text: &clean,
        bytes: clean.as_bytes(),
        lines: LineIndex::new(&clean),
        file,
        base_line,
        base_offset,
    };
    let mut out = Vec::new();
    parser.block(0, clean.len(), None, "", &mut out);
    out
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    lines: LineIndex,
    file: &'a Path,
    base_line: usize,
    base_offset: usize,
}

const CONDITIONAL_AT_RULES: &[&str] = &["media", "supports", "container", "layer", "document", "scope"];

impl Parser<'_> {
    fn line(&self, offset: usize) -> usize {
        self.base_line + self.lines.line(offset) - 1
    }

    fn skip_ws(&self, from: usize, to: usize) -> usize {
        (from..to)
            .find(|&i| !self.bytes[i].is_ascii_whitespace())
            .unwrap_or(to)
    }

    fn matching(&self, open: usize, end: usize) -> usize {
        let mut depth = 0usize;
        let mut quote: Option<u8> = None;
        let mut i = open;
        while i < end {
            let c = self.bytes[i];
            if let Some(q) = quote {
                if c == b'\\' {
                    i += 2;
                    continue;
                }
                if c == q || c == b'\n' {
                    quote = None;
                }
            } else {
                match c {
                    b'"' | b'\'' => quote = Some(c),
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            return i;
                        }
                    }
                    _ => {}
                }
            }
            i += 1;
        }
        end
    }

    fn decl(&self, from: usize, to: usize) -> Option<Decl> {
        let start = self.skip_ws(from, to);
        let end = start + self.text[start..to].trim_end().len();
        let mut d = parse_decl(&self.text[start..to], self.line(start))?;
        d.span = (self.base_offset + start, self.base_offset + end);
        Some(d)
    }

    fn block(
        &self,
        start: usize,
        end: usize,
        parent: Option<&[String]>,
        ctx: &str,
        out: &mut Vec<Rule>,
    ) -> Vec<Decl> {
        let mut decls = Vec::new();
        let mut seg = start;
        let mut i = start;
        let mut paren = 0i32;
        let mut quote: Option<u8> = None;
        while i < end {
            let c = self.bytes[i];
            if let Some(q) = quote {
                if c == b'\\' {
                    i += 2;
                    continue;
                }
                if c == q || c == b'\n' {
                    quote = None;
                }
                i += 1;
                continue;
            }
            match c {
                b'"' | b'\'' => quote = Some(c),
                b'(' => paren += 1,
                b')' => paren = (paren - 1).max(0),
                b'#' if self.bytes.get(i + 1) == Some(&b'{') => {
                    i = self.matching(i + 1, end) + 1;
                    continue;
                }
                b';' if paren == 0 => {
                    if parent.is_some()
                        && let Some(d) = self.decl(seg, i)
                    {
                        decls.push(d);
                    }
                    seg = i + 1;
                }
                b'{' if paren == 0 => {
                    let close = self.matching(i, end);
                    let pre_start = self.skip_ws(seg, i);
                    let prelude = self.text[pre_start..i].trim();
                    self.nested(prelude, pre_start, i + 1, close.min(end), parent, ctx, out);
                    i = close + 1;
                    seg = i;
                    continue;
                }
                b'}' => seg = i + 1,
                _ => {}
            }
            i += 1;
        }
        if parent.is_some()
            && seg < end
            && let Some(d) = self.decl(seg, end)
        {
            decls.push(d);
        }
        decls
    }

    #[allow(clippy::too_many_arguments)]
    fn nested(
        &self,
        prelude: &str,
        pre_start: usize,
        body_start: usize,
        body_end: usize,
        parent: Option<&[String]>,
        ctx: &str,
        out: &mut Vec<Rule>,
    ) {
        if prelude.is_empty() {
            return;
        }
        let line = self.line(pre_start);
        let span = (self.base_offset + pre_start, self.base_offset + pre_start + prelude.len());
        if let Some(rest) = prelude.strip_prefix('@') {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '-')
                .collect::<String>()
                .to_ascii_lowercase();
            if CONDITIONAL_AT_RULES.contains(&name.as_str()) {
                let at = collapse_ws(prelude);
                let new_ctx = if ctx.is_empty() { at } else { format!("{ctx} {at}") };
                let mut inner_out = Vec::new();
                let inner = self.block(body_start, body_end, parent, &new_ctx, &mut inner_out);
                if let Some(p) = parent
                    && !inner.is_empty()
                {
                    out.push(Rule {
                        selector: p.join(", "),
                        context: new_ctx,
                        decls: inner,
                        file: self.file.to_path_buf(),
                        line,
                        span,
                        scoped: is_css_module(self.file),
                    });
                }
                out.extend(inner_out);
            }
            return;
        }
        if prelude.ends_with(':') {
            return;
        }
        let children: Vec<String> = split_top_level(prelude, ',')
            .into_iter()
            .map(normalize_selector)
            .filter(|s| !s.is_empty())
            .collect();
        if children.is_empty() {
            return;
        }
        let full = match parent {
            None => children,
            Some(parents) => combine(parents, &children),
        };
        let mut nested_out = Vec::new();
        let decls = self.block(body_start, body_end, Some(&full), ctx, &mut nested_out);
        if !decls.is_empty() {
            out.push(Rule {
                selector: full.join(", "),
                context: ctx.to_string(),
                decls,
                file: self.file.to_path_buf(),
                line,
                span,
                scoped: is_css_module(self.file),
            });
        }
        out.extend(nested_out);
    }
}

fn combine(parents: &[String], children: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for p in parents {
        for c in children {
            let s = if c.contains('&') {
                c.replace('&', p)
            } else {
                format!("{p} {c}")
            };
            out.push(normalize_selector(&s));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(src: &str) -> Vec<Rule> {
        parse(src, Path::new("t.css"), 1, Syntax::Css)
    }
    fn ps(src: &str) -> Vec<Rule> {
        parse(src, Path::new("t.scss"), 1, Syntax::Scss)
    }

    #[test]
    fn basic_rule() {
        let r = p(".a { color: red; margin: 0 }");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].selector, ".a");
        assert_eq!(r[0].decls.len(), 2);
        assert_eq!(r[0].decls[1].prop, "margin");
        assert_eq!(r[0].decls[1].value, "0");
    }

    #[test]
    fn comments_preserve_lines() {
        let src = "/* one\n two\n three */\n.a {\n  /* c */ color: red; /* { } */\n}\n.b{x:1}";
        let r = p(src);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].line, 4);
        assert_eq!(r[0].decls[0].line, 5);
        assert_eq!(r[0].decls.len(), 1);
        assert_eq!(r[1].line, 7);
    }

    #[test]
    fn scss_line_comments_but_not_urls() {
        let src = "// .x { color: red }\n.a { background: url(http://x.y/z.png); // trailing\n color: blue }";
        let r = ps(src);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].decls[0].value, "url(http://x.y/z.png)");
        assert_eq!(r[0].decls[1].prop, "color");
        assert_eq!(r[0].decls[1].line, 3);
    }

    #[test]
    fn media_context() {
        let r = p("@media (max-width:600px) {\n .a { color: red }\n @supports (display:grid) { .b { display: grid } } }");
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].context, "@media (max-width:600px)");
        assert_eq!(r[0].line, 2);
        assert_eq!(r[1].context, "@media (max-width:600px) @supports (display:grid)");
    }

    #[test]
    fn skips_keyframes_and_font_face() {
        let r = p("@import 'x.css';\n@keyframes spin { from { opacity: 0 } to { opacity: 1 } }\n@font-face { font-family: X; src: url(a) }\n.a{color:red}");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].selector, ".a");
        assert_eq!(r[0].line, 4);
    }

    #[test]
    fn scss_nesting() {
        let src = "$c: red;\n.card {\n  color: $c;\n  @include shadow(2);\n  &:hover { color: blue }\n  .title, &__body { margin: 0 }\n  @media (min-width: 1px) { padding: 0 }\n}";
        let r = ps(src);
        let sels: Vec<_> = r.iter().map(|r| (r.selector.as_str(), r.context.as_str())).collect();
        assert_eq!(
            sels,
            vec![
                (".card", ""),
                (".card:hover", ""),
                (".card .title, .card__body", ""),
                (".card", "@media (min-width: 1px)"),
            ]
        );
        assert_eq!(r[0].decls.len(), 1);
        assert_eq!(r[1].line, 5);
    }

    #[test]
    fn normalization() {
        assert_eq!(normalize_value("  #FFF   !IMPORTANT "), "#fff !important");
        assert_eq!(normalize_value("rgba( 0,0 ,  0, .5 )"), "rgba(0, 0, 0, .5)");
        assert_eq!(normalize_value("1px\n  solid #ABCDEF"), "1px solid #abcdef");
        assert_eq!(normalize_selector("ul>li   +  a:nth-child(2n+1)"), "ul > li + a:nth-child(2n+1)");
        assert_eq!(normalize_selector(" .a \n .b "), ".a .b");
    }

    #[test]
    fn decl_list() {
        let d = parse_decl_list("color: Red; background: url('a;b.png'); ; bogus", 3);
        assert_eq!(d.len(), 2);
        assert_eq!(d[1].value, "url('a;b.png')");
        assert_eq!(d[0].line, 3);
    }

    #[test]
    fn line_offset_for_style_blocks() {
        let r = parse("\n.a { color: red }", Path::new("x.html"), 10, Syntax::Css);
        assert_eq!(r[0].line, 11);
    }
}

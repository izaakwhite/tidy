//! Boxed, rustc-style diagnostics: one box per finding, with the offending
//! source shown in context and the exact span underlined.

use crate::checks::{Category, Finding, Location, Severity};
use crate::report::State;
use crate::walk::rel;
use colored::{Color, Colorize};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Widest box drawn, even on very wide terminals.
pub const MAX_WIDTH: usize = 120;
/// Narrowest box drawn, even on very narrow terminals.
const MIN_WIDTH: usize = 40;
/// Lines of context above and below a highlighted line.
const CONTEXT: usize = 2;
/// Snippets per finding before the rest are listed as `path:line`.
const MAX_SNIPPETS: usize = 3;
/// Highlighted lines shown for one multi-line span.
const MAX_SPAN_LINES: usize = 4;
const TAB: usize = 4;

// ------------------------------------------------------------------ sources

/// One file's text with its line table.
pub struct SourceFile<'a> {
    text: Cow<'a, str>,
    starts: Vec<usize>,
}

impl<'a> SourceFile<'a> {
    pub fn new(text: Cow<'a, str>) -> Self {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        SourceFile { text, starts }
    }

    fn lines(&self) -> usize {
        self.starts.len()
    }

    /// 1-based line containing byte `offset`.
    fn line_of(&self, offset: usize) -> usize {
        self.starts.partition_point(|&s| s <= offset).max(1)
    }

    fn start(&self, line: usize) -> usize {
        self.starts[line - 1]
    }

    /// Line `n` (1-based) without its line terminator.
    fn line(&self, n: usize) -> &str {
        let s = self.start(n);
        let e = self.starts.get(n).map_or(self.text.len(), |&e| e - 1);
        self.text[s..e.max(s)].trim_end_matches('\r')
    }
}

/// Source text per file, each read (or handed over) once, with cached line
/// tables. Files not added up front are read from disk on first use.
#[derive(Default)]
pub struct Sources<'a> {
    files: RefCell<HashMap<PathBuf, Option<Rc<SourceFile<'a>>>>>,
}

impl<'a> Sources<'a> {
    pub fn add(&mut self, path: &Path, text: impl Into<Cow<'a, str>>) {
        self.files
            .get_mut()
            .insert(path.to_path_buf(), Some(Rc::new(SourceFile::new(text.into()))));
    }

    fn get(&self, path: &Path) -> Option<Rc<SourceFile<'a>>> {
        self.files
            .borrow_mut()
            .entry(path.to_path_buf())
            .or_insert_with(|| std::fs::read_to_string(path).ok().map(|t| Rc::new(SourceFile::new(Cow::Owned(t)))))
            .clone()
    }
}

// ------------------------------------------------------------------ text

/// Read one escape sequence (the `\x1b` is already consumed) into `esc`.
fn read_escape(chars: &mut impl Iterator<Item = char>, esc: &mut String) {
    esc.push('\x1b');
    for c in chars {
        esc.push(c);
        if c.is_ascii_alphabetic() {
            break;
        }
    }
}

/// `s` without ANSI escape sequences.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            read_escape(&mut chars, &mut String::new());
        } else {
            out.push(c);
        }
    }
    out
}

/// Terminal cells taken by `s`, ignoring ANSI escapes.
pub fn visible_width(s: &str) -> usize {
    UnicodeWidthStr::width(strip_ansi(s).as_str())
}

fn char_width(c: char) -> usize {
    c.width().unwrap_or(0)
}

fn pad(s: &str, width: usize) -> String {
    let w = visible_width(s);
    format!("{s}{}", " ".repeat(width.saturating_sub(w)))
}

/// Word-wrap ANSI-styled text to `width` cells. Styling that is active at a
/// line break is closed at the end of the line and reopened on the next, so
/// the borders drawn around the lines never pick up a colour.
pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    for para in s.split('\n') {
        // Words and runs of spaces: (text incl. escapes, visible width, is_space).
        let mut tokens: Vec<(String, usize, bool)> = Vec::new();
        let mut chars = para.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                let mut esc = String::new();
                read_escape(&mut chars, &mut esc);
                match tokens.last_mut() {
                    Some(t) if !t.2 => t.0.push_str(&esc),
                    _ => tokens.push((esc, 0, false)),
                }
                continue;
            }
            let space = c == ' ';
            match tokens.last_mut() {
                Some(t) if t.2 == space => {
                    t.0.push(c);
                    t.1 += char_width(c);
                }
                _ => tokens.push((c.to_string(), char_width(c), space)),
            }
        }
        let mut active = String::new(); // SGR codes in effect
        let mut line = String::new();
        let mut line_w = 0;
        let flush = |line: &mut String, line_w: &mut usize, active: &str, lines: &mut Vec<String>| {
            let mut l = std::mem::take(line);
            while l.ends_with(' ') {
                l.pop();
            }
            if !active.is_empty() {
                l.push_str("\x1b[0m");
            }
            lines.push(l);
            line.push_str(active);
            *line_w = 0;
        };
        let mut indent = true; // leading spaces of a paragraph are kept
        for (text, w, space) in tokens {
            if space {
                if (line_w > 0 || indent) && line_w + w <= width {
                    line.push_str(&text);
                    line_w += w;
                } else if line_w > 0 {
                    flush(&mut line, &mut line_w, &active, &mut lines);
                }
                continue;
            }
            indent = indent && w == 0;
            if line_w > 0 && line_w + w > width {
                flush(&mut line, &mut line_w, &active, &mut lines);
            }
            // Char by char, so over-long words are hard-split.
            let mut it = text.chars();
            while let Some(c) = it.next() {
                if c == '\x1b' {
                    let mut esc = String::new();
                    read_escape(&mut it, &mut esc);
                    if esc == "\x1b[0m" || esc == "\x1b[m" {
                        active.clear();
                    } else if esc.ends_with('m') {
                        active.push_str(&esc);
                    }
                    line.push_str(&esc);
                    continue;
                }
                let cw = char_width(c);
                if line_w > 0 && line_w + cw > width {
                    flush(&mut line, &mut line_w, &active, &mut lines);
                }
                line.push(c);
                line_w += cw;
            }
        }
        while line.ends_with(' ') {
            line.pop();
        }
        lines.push(line);
    }
    lines
}

/// Tab-expanded display text of a source line.
fn expand(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut col = 0;
    for c in line.chars() {
        if c == '\t' {
            let n = TAB - col % TAB;
            out.push_str(&" ".repeat(n));
            col += n;
        } else if c.is_control() {
            out.push(' ');
            col += 1;
        } else {
            out.push(c);
            col += char_width(c);
        }
    }
    out
}

/// Display column of byte `byte` in `line` (after tab expansion).
fn col_at(line: &str, byte: usize) -> usize {
    let mut b = byte.min(line.len());
    while !line.is_char_boundary(b) {
        b -= 1;
    }
    UnicodeWidthStr::width(expand(&line[..b]).as_str())
}

/// The display columns `off .. off + width` of `text`, with `…` marking
/// content cut off on either side. Output column `k` is text column `off + k`.
fn window(text: &str, off: usize, width: usize) -> String {
    let total = UnicodeWidthStr::width(text);
    let mut cells: Vec<char> = Vec::new();
    let mut col = 0;
    for c in text.chars() {
        let w = char_width(c);
        let (start, end) = (col, col + w);
        col = end;
        if end <= off {
            continue;
        }
        if start < off {
            cells.extend(std::iter::repeat_n(' ', end - off)); // wide char split by the left edge
            continue;
        }
        if end > off + width {
            cells.extend(std::iter::repeat_n(' ', (off + width).saturating_sub(start)));
            break;
        }
        cells.push(c);
    }
    if off > 0 {
        if cells.iter().all(|c| *c == ' ') && !text.trim().is_empty() {
            cells = vec!['…']; // all content is left of the window
        } else if !cells.is_empty() {
            cells[0] = '…';
        }
    }
    if total > off + width
        && let Some(last) = cells.last_mut()
    {
        *last = '…';
    }
    cells.into_iter().collect::<String>().trim_end().to_string()
}

// ------------------------------------------------------------------ colours

/// Category colour (see [`crate::theme`]).
pub fn color(cat: Category, sev: Severity) -> Color {
    crate::theme::category(cat, sev)
}

/// Box width: the terminal width (else `COLUMNS`, else 100), capped at 120.
pub fn box_width() -> usize {
    let term = comfy_table::Table::new().width().map(usize::from).or_else(|| {
        std::env::var("COLUMNS").ok().and_then(|c| c.trim().parse::<usize>().ok()).filter(|&c| c > 0)
    });
    term.unwrap_or(100).clamp(MIN_WIDTH, MAX_WIDTH)
}

// ------------------------------------------------------------------ snippets

/// One underlined region on one source line.
struct Mark {
    line: usize,
    /// Display columns `start..end` in the expanded line.
    cols: (usize, usize),
    /// Printed after the carets (only on a span's last line).
    label: String,
}

/// Marks for a location: one per highlighted line, capped.
fn marks(src: &SourceFile, loc: &Location) -> Vec<Mark> {
    let n = src.lines();
    let Some((s, e)) = loc.span.filter(|&(s, e)| e > s && e <= src.text.len()) else {
        if loc.line < 1 || loc.line > n {
            return Vec::new();
        }
        let text = src.line(loc.line);
        let from = text.len() - text.trim_start().len();
        let to = text.trim_end().len().max(from);
        return vec![Mark { line: loc.line, cols: (col_at(text, from), col_at(text, to)), label: loc.label.clone() }];
    };
    let (l0, l1) = (src.line_of(s), src.line_of(e - 1));
    let last = l1.min(l0 + MAX_SPAN_LINES - 1);
    (l0..=last)
        .map(|l| {
            let text = src.line(l);
            let base = src.start(l);
            let from = if l == l0 { (s - base).min(text.len()) } else { text.len() - text.trim_start().len() };
            let to = if l == l1 { (e - base).min(text.len()) } else { text.trim_end().len() };
            let label = if l == last { loc.label.clone() } else { String::new() };
            Mark { line: l, cols: (col_at(text, from), col_at(text, to.max(from))), label }
        })
        .collect()
}

/// Nearby locations in one file, rendered as one snippet.
struct Group<'l> {
    file: &'l Path,
    locs: Vec<&'l Location>,
}

fn first_line(l: &Location, src: Option<&SourceFile>) -> usize {
    match (l.span, src) {
        (Some((s, _)), Some(src)) if s < src.text.len() => src.line_of(s),
        _ => l.line,
    }
}

/// Group locations by file (in first-appearance order), merging those whose
/// context windows touch.
fn group<'l>(locs: &[&'l Location], sources: &Sources) -> Vec<Group<'l>> {
    let mut files: Vec<&Path> = Vec::new();
    for l in locs {
        if !files.contains(&l.file.as_path()) {
            files.push(&l.file);
        }
    }
    let mut out = Vec::new();
    for f in files {
        let src = sources.get(f);
        let mut in_file: Vec<&Location> = locs.iter().copied().filter(|l| l.file == f).collect();
        in_file.sort_by_key(|l| first_line(l, src.as_deref()));
        let mut cur: Option<(Group, usize)> = None;
        for l in in_file {
            let line = first_line(l, src.as_deref());
            match &mut cur {
                Some((g, end)) if line <= *end + 2 * CONTEXT + 1 => {
                    g.locs.push(l);
                    *end = (*end).max(line);
                }
                _ => {
                    if let Some((g, _)) = cur.take() {
                        out.push(g);
                    }
                    cur = Some((Group { file: f, locs: vec![l] }, line));
                }
            }
        }
        out.extend(cur.map(|(g, _)| g));
    }
    out
}

fn loc_ref(l: &Location) -> String {
    format!("{}:{}", rel(&l.file), l.line)
}

/// One snippet: a dim `path:line:col` header, then numbered source lines with
/// the marked lines bold and carets under each marked span.
fn snippet(g: &Group, sources: &Sources, width: usize, col: Color) -> Vec<String> {
    let header_only = || vec![format!("  {}", loc_ref(g.locs[0])).dimmed().to_string()];
    let Some(src) = sources.get(g.file) else { return header_only() };
    let mut ms: Vec<Mark> = g.locs.iter().flat_map(|l| marks(&src, l)).collect();
    if ms.is_empty() {
        return header_only();
    }
    ms.sort_by_key(|m| (m.line, m.cols));
    let mut out = vec![format!("  {}:{}:{}", rel(g.file), ms[0].line, ms[0].cols.0 + 1).dimmed().to_string()];

    let marked = |l: usize| ms.iter().any(|m| m.line == l);
    let mut shown: Vec<usize> = ms
        .iter()
        .flat_map(|m| m.line.saturating_sub(CONTEXT).max(1)..=(m.line + CONTEXT).min(src.lines()))
        .collect();
    shown.sort_unstable();
    shown.dedup();
    // Blank context lines at the edges add nothing.
    while shown.first().is_some_and(|&l| !marked(l) && src.line(l).trim().is_empty()) {
        shown.remove(0);
    }
    while shown.last().is_some_and(|&l| !marked(l) && src.line(l).trim().is_empty()) {
        shown.pop();
    }

    let gw = shown.last().map_or(1, |l| l.to_string().len());
    let avail = width.saturating_sub(gw + 5).max(8);
    // One horizontal offset per snippet keeps the columns aligned; it is
    // chosen so the first mark is visible, shifting no further than needed.
    let (s0, e0) = ms[0].cols;
    let off = if e0 <= avail { 0 } else { s0.saturating_sub((avail / 4).min(8)).min(e0 + 2 - avail) };
    let bar = "│".dimmed();
    let mut prev: Option<usize> = None;
    for &l in &shown {
        if prev.is_some_and(|p| l > p + 1) {
            out.push(format!("  {:>gw$} {bar}", "⋮").dimmed().to_string());
        }
        prev = Some(l);
        let text = window(&expand(src.line(l)), off, avail);
        if !marked(l) {
            out.push(format!("  {} {bar} {text}", format!("{l:>gw$}").dimmed()));
            continue;
        }
        out.push(format!("  {} {bar} {}", format!("{l:>gw$}").color(col).bold(), text.bold()));
        for m in ms.iter().filter(|m| m.line == l) {
            let s = m.cols.0.saturating_sub(off).min(avail - 1);
            let e = m.cols.1.saturating_sub(off).clamp(s + 1, avail);
            let mut row = format!("{}{}", " ".repeat(s), "^".repeat(e - s).color(col).bold());
            let room = avail.saturating_sub(e + 1);
            let lw = m.label.width();
            let mut below = None;
            if lw > 0 && lw <= room {
                let _ = write!(row, " {}", m.label.color(col));
            } else if lw > 0 {
                // No room after the carets: put the label on its own row,
                // under the start of the span (or as far right as it fits).
                let at = s.min(avail.saturating_sub(lw));
                below = Some(format!("{}{}", " ".repeat(at), window(&m.label, 0, avail - at).color(col)));
            }
            out.push(format!("  {:gw$} {bar} {row}", ""));
            if let Some(b) = below {
                out.push(format!("  {:gw$} {bar} {b}", ""));
            }
        }
    }
    out
}

// ------------------------------------------------------------------ box

/// Render one finding as a box `width` cells wide.
pub fn render(f: &Finding, state: State, sources: &Sources, width: usize) -> String {
    let width = width.max(MIN_WIDTH);
    let inner = width - 4;
    let col = color(f.category, f.severity);
    let border = |s: &str| s.color(col).dimmed().to_string();

    let mut body: Vec<String> = wrap(&f.message, inner);
    for n in &f.notes {
        body.extend(wrap(n, inner));
    }

    let divider = format!("  {}", "┄".repeat(inner - 2)).dimmed().to_string();
    let mut first = true;
    let mut sep = |body: &mut Vec<String>| {
        body.push(if first { String::new() } else { divider.clone() });
        first = false;
    };
    let locs: Vec<&Location> = f.locations.iter().collect();
    let groups = group(&locs, sources);
    for g in groups.iter().take(MAX_SNIPPETS) {
        sep(&mut body);
        body.extend(snippet(g, sources, inner, col));
    }
    if groups.len() > MAX_SNIPPETS {
        let rest: Vec<String> =
            groups[MAX_SNIPPETS..].iter().flat_map(|g| g.locs.iter().map(|l| loc_ref(l))).collect();
        let text =
            format!("… +{} more location{}: {}", rest.len(), if rest.len() == 1 { "" } else { "s" }, rest.join(", "));
        body.extend(wrap(&format!("  {}", text.dimmed()), inner));
    }
    let related: Vec<&Location> = f.related.iter().collect();
    for g in group(&related, sources).iter().take(MAX_SNIPPETS) {
        sep(&mut body);
        body.extend(snippet(g, sources, inner, col));
    }

    body.push(String::new());
    let mut hint = wrap(&f.hint, inner);
    let tag = if state.fixed {
        Some("(fixed)".green().bold().to_string())
    } else if state.fixable {
        Some("(fixable)".green().to_string())
    } else if state.suggested {
        Some("(suggested fix)".green().to_string())
    } else {
        None
    };
    if let Some(tag) = tag {
        let tw = visible_width(&tag);
        match hint.last_mut() {
            Some(l) if visible_width(l) + 2 + tw <= inner => *l = format!("{}{tag}", pad(l, inner - tw)),
            _ => hint.push(format!("{}{tag}", " ".repeat(inner - tw))),
        }
    }
    body.extend(hint);

    // ╭─ TITLE ───── badge ─╮
    let title = format!("{} › {}", f.category.label(), f.sub).color(col).bold().to_string();
    let badge = match f.severity {
        Severity::Error => "error".red().bold().to_string(),
        Severity::Warning => "warning".yellow().bold().to_string(),
    };
    let fill = width.saturating_sub(visible_width(&title) + visible_width(&badge) + 8).max(1);
    let mut out = format!("{} {title} {} {badge} {}\n", border("╭─"), border(&"─".repeat(fill)), border("─╮"));
    for l in body {
        let _ = writeln!(out, "{} {} {}", border("│"), pad(&l, inner), border("│"));
    }
    let _ = writeln!(out, "{}", border(&format!("╰{}╯", "─".repeat(width - 2))));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::testutil::*;

    fn sources(files: &[(&str, &str)]) -> Sources<'static> {
        let mut s = Sources::default();
        for (n, t) in files {
            s.add(Path::new(n), t.to_string());
        }
        s
    }

    /// Every line of a box is exactly `width` cells.
    fn assert_aligned(out: &str, width: usize) {
        for l in out.lines() {
            assert_eq!(visible_width(l), width, "misaligned line: {l:?}\n{out}");
        }
    }

    /// The column (in cells) where `needle` starts in `line`.
    fn cell_col(line: &str, needle: &str) -> usize {
        let plain = strip_ansi(line);
        UnicodeWidthStr::width(&plain[..plain.find(needle).unwrap()])
    }

    const CSS: &str =
        ".container {\n  padding: 1rem;\n  margin: 0;\n  margin: 10px;\n}\n.center-text { text-align: center; color: #333 }\n";

    #[test]
    fn props_box_is_aligned_with_carets_under_the_span() {
        let p = project(&[("g.css", CSS)], &[]);
        let f = run_all(&p);
        let props = f.iter().find(|f| f.sub == "props").unwrap();
        let out = render(props, State::default(), &sources(&[("g.css", CSS)]), 70);
        assert_aligned(&out, 70);
        assert!(out.starts_with("╭─ DUPLICATE › props "), "{out}");
        assert!(out.lines().next().unwrap().ends_with(" warning ─╮"));
        assert!(out.contains(".container sets margin twice (0 then 10px)"));
        assert!(out.contains("g.css:3:3"), "{out}");
        let lines: Vec<&str> = out.lines().collect();
        // Both declarations share one snippet, each with its own carets.
        let l3 = lines.iter().position(|l| l.contains("3 │   margin: 0;")).unwrap();
        assert_eq!(cell_col(lines[l3 + 1], "^"), cell_col(lines[l3], "margin"));
        assert!(lines[l3 + 1].contains(" ^^^^^^^^^ overridden"), "{}", lines[l3 + 1]);
        let l4 = lines.iter().position(|l| l.contains("4 │   margin: 10px;")).unwrap();
        assert_eq!(cell_col(lines[l4 + 1], "^"), cell_col(lines[l4], "margin"));
        assert!(lines[l4 + 1].contains(" ^^^^^^^^^^^^ wins"));
        assert!(out.contains("1 │ .container {") && out.contains("5 │ }"));
        assert_eq!(out.matches("g.css:").count(), 1, "one merged snippet");
    }

    #[test]
    fn use_exact_shows_markup_and_class_definition() {
        let html = "<main>\n  <p class=\"a\" style=\"text-align:center;color:#333\">x</p>\n</main>\n";
        let p = project(&[("g.css", CSS)], &[("i.html", html)]);
        let f = run_all(&p);
        let exact = f.iter().find(|f| f.sub == "exact").unwrap();
        let out = render(exact, State { fixable: true, ..Default::default() }, &sources(&[("g.css", CSS), ("i.html", html)]), 80);
        assert_aligned(&out, 80);
        assert!(out.contains("i.html:2:16") && out.contains("g.css:6:1"), "{out}");
        assert!(out.contains("defined here") && out.contains("same as .center-text"), "{out}");
        assert!(out.contains("(fixable)") && out.contains("→ use .center-text"));
        let lines: Vec<&str> = out.lines().collect();
        let l = lines.iter().position(|l| l.contains("2 │   <p class")).unwrap();
        assert_eq!(cell_col(lines[l + 1], "^"), cell_col(lines[l], "style="));
    }

    #[test]
    fn long_lines_are_truncated_keeping_the_span_visible() {
        let pre: String = (0..20).map(|i| format!("a{i}: 1px; ")).collect();
        let long = format!(".a {{ {pre}color: red; color: blue; {} }}\n", pre.replace('a', "b"));
        let p = project(&[("l.css", &long)], &[]);
        let f = run_all(&p);
        let props = f.iter().find(|f| f.sub == "props").unwrap();
        let out = render(props, State::default(), &sources(&[("l.css", &long)]), 60);
        assert_aligned(&out, 60);
        let lines: Vec<&str> = out.lines().collect();
        let code = lines.iter().position(|l| l.contains("1 │ …")).unwrap_or_else(|| panic!("{out}"));
        assert!(lines[code].contains("color: red") && lines[code].ends_with("… │"), "{}", lines[code]);
        assert_eq!(cell_col(lines[code + 1], "^"), cell_col(lines[code], "color: red"));
    }

    #[test]
    fn snippets_are_capped() {
        let css: String =
            (0..6).map(|i| format!(".x {{ color: red; margin: {i}px }}{}", "\n".repeat(10))).collect();
        let p = project(&[("d.css", &css)], &[]);
        let f = run_all(&p);
        let sel = f.iter().find(|f| f.sub == "selectors").unwrap();
        assert_eq!(sel.locations.len(), 6);
        let out = render(sel, State::default(), &sources(&[("d.css", &css)]), 80);
        assert_aligned(&out, 80);
        assert_eq!(out.matches("first defined here").count() + out.matches("defined again").count(), 3);
        assert!(out.contains("… +3 more locations: d.css:31, d.css:41, d.css:51"), "{out}");
    }

    #[test]
    fn wrap_window_and_width_helpers() {
        assert_eq!(wrap("aaa bbb ccc", 7), vec!["aaa bbb", "ccc"]);
        assert_eq!(wrap("  aa bb", 5), vec!["  aa", "bb"]);
        // Styling open at a break is closed and reopened.
        assert_eq!(wrap("\x1b[32maaa bbb\x1b[0m", 3), vec!["\x1b[32maaa\x1b[0m", "\x1b[32mbbb\x1b[0m"]);
        assert_eq!(window("abcdefghij", 0, 5), "abcd…");
        assert_eq!(window("abcdefghij", 3, 4), "…ef…");
        assert_eq!(expand("\tx"), "    x");
        assert_eq!(col_at("\tab", 2), 5);
        assert_eq!(visible_width("\x1b[1mé漢\x1b[0m"), 3);
    }
}

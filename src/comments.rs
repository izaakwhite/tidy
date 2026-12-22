use crate::markup::{MarkupKind, match_brace};
use std::path::Path;

pub fn blank_markup_comments(src: &str, kind: MarkupKind, path: &Path) -> String {
    let twig = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("twig"));
    let mut scanner = Scanner { src, out: src.as_bytes().to_vec(), kind, twig };
    match kind {
        MarkupKind::Jsx | MarkupKind::Script => scanner.javascript(0, src.len()),
        MarkupKind::Astro => {
            let start = frontmatter_end(src);
            scanner.javascript(0, start);
            scanner.markup(start);
        }
        _ => scanner.markup(0),
    }
    String::from_utf8_lossy(&scanner.out).into_owned()
}

fn frontmatter_end(src: &str) -> usize {
    let body = src.trim_start();
    if !body.starts_with("---") {
        return 0;
    }
    let open = src.len() - body.len() + 3;
    src[open..].find("\n---").map_or(0, |p| open + p + 4)
}

struct Scanner<'a> {
    src: &'a str,
    out: Vec<u8>,
    kind: MarkupKind,
    twig: bool,
}

impl Scanner<'_> {
    fn byte(&self, i: usize) -> Option<u8> {
        self.src.as_bytes().get(i).copied()
    }

    fn at(&self, i: usize, text: &str) -> bool {
        self.src.as_bytes()[i..].starts_with(text.as_bytes())
    }

    fn after(&self, from: usize, close: &str) -> Option<usize> {
        let rest = &self.src.as_bytes()[from.min(self.src.len())..];
        rest.windows(close.len()).position(|w| w == close.as_bytes()).map(|p| from + p + close.len())
    }

    fn blank(&mut self, from: usize, to: usize) {
        for byte in &mut self.out[from..to] {
            if !matches!(*byte, b'\n' | b'\r') {
                *byte = b' ';
            }
        }
    }

    fn string_end(&self, open: usize) -> Option<usize> {
        let quote = self.byte(open)?;
        let mut i = open + 1;
        while let Some(c) = self.byte(i) {
            match c {
                b'\\' => i += 1,
                b'\n' if quote != b'`' => return None,
                c if c == quote => return Some(i + 1),
                _ => {}
            }
            i += 1;
        }
        None
    }

    fn skip_code(&self, from: usize, close: &str) -> Option<usize> {
        let mut i = from;
        while i < self.src.len() {
            if self.at(i, close) {
                return Some(i + close.len());
            }
            i = match self.byte(i) {
                Some(b'"' | b'\'') => self.string_end(i).unwrap_or(i + 1),
                _ => i + 1,
            };
        }
        None
    }

    fn template_comment(&mut self, i: usize) -> Option<usize> {
        if self.kind != MarkupKind::Template {
            return None;
        }
        let twig_open = self.twig && self.at(i, "{#") && (i == 0 || self.byte(i - 1) != Some(b'{'));
        let close = if self.at(i, "{{!--") || self.at(i, "{{--") {
            "--}}"
        } else if self.at(i, "<%#") {
            "%>"
        } else if twig_open {
            "#}"
        } else {
            return None;
        };
        let end = self.after(i + 2, close)?;
        self.blank(i, end);
        Some(end)
    }

    fn brace_comment(&mut self, i: usize) -> Option<usize> {
        let skip_ws = |from: usize| (from..self.src.len()).find(|&j| !self.src.as_bytes()[j].is_ascii_whitespace());
        if self.byte(i) != Some(b'{') {
            return None;
        }
        let open = skip_ws(i + 1).filter(|&j| self.at(j, "/*"))?;
        let end = self.after(open + 2, "*/")?;
        skip_ws(end).filter(|&j| self.byte(j) == Some(b'}'))?;
        self.blank(open, end);
        Some(end)
    }

    fn javascript(&mut self, from: usize, to: usize) {
        let mut i = from;
        while i < to {
            if let Some(end) = self.brace_comment(i) {
                i = end;
                continue;
            }
            let prev = i.checked_sub(1).and_then(|p| self.byte(p));
            let starts_word = prev.is_none_or(|p| !p.is_ascii_alphanumeric());
            let starts_comment = prev.is_none_or(|p| p.is_ascii_whitespace() || b"{;(,=".contains(&p));
            i = match self.byte(i) {
                Some(b'"' | b'\'') if starts_word => self.string_end(i).unwrap_or(i + 1),
                Some(b'`') => self.string_end(i).unwrap_or(i + 1),
                Some(b'/') if starts_comment && self.at(i, "/*") => self.after(i + 2, "*/").unwrap_or(i + 2),
                _ => i + 1,
            };
        }
    }

    fn markup(&mut self, from: usize) {
        let braces_hold_code = matches!(self.kind, MarkupKind::Astro | MarkupKind::Svelte);
        let mut i = from;
        while i < self.src.len() {
            if let Some(end) = self.template_comment(i) {
                i = end;
                continue;
            }
            if braces_hold_code && let Some(end) = self.brace_comment(i) {
                i = end;
                continue;
            }
            i = if self.at(i, "<!--") {
                match self.after(i + 2, "-->") {
                    Some(end) => {
                        self.blank(i, end);
                        end
                    }
                    None => i + 4,
                }
            } else if self.at(i, "<?") {
                self.skip_code(i + 2, "?>").unwrap_or(self.src.len())
            } else if self.at(i, "<%") {
                self.skip_code(i + 2, "%>").unwrap_or(i + 2)
            } else if self.at(i, "{{") {
                self.skip_code(i + 2, "}}").unwrap_or(i + 2)
            } else if braces_hold_code && self.at(i, "{") && matches!(self.byte(i + 1), Some(b'"' | b'\'' | b'`')) {
                self.string_end(i + 1).unwrap_or(i + 1)
            } else if self.byte(i) == Some(b'<') && self.byte(i + 1).is_some_and(|c| c.is_ascii_alphabetic() || c == b'/') {
                self.tag(i)
            } else {
                i + 1
            };
        }
    }

    fn tag(&mut self, open: usize) -> usize {
        let name: String = self.src[open + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-'))
            .collect::<String>()
            .to_ascii_lowercase();
        let mut i = open + 1;
        while i < self.src.len() {
            if let Some(end) = self.template_comment(i) {
                i = end;
                continue;
            }
            i = match self.byte(i) {
                Some(b'>') => {
                    let self_closing = self.byte(i - 1) == Some(b'/');
                    return match name.as_str() {
                        "script" | "style" if !self_closing => self.raw_text(i + 1, &name),
                        _ => i + 1,
                    };
                }
                Some(q @ (b'"' | b'\'')) => self.after(i + 1, if q == b'"' { "\"" } else { "'" }).unwrap_or(i + 1),
                Some(b'<') if self.at(i, "<?") => self.skip_code(i + 2, "?>").unwrap_or(i + 2),
                Some(b'<') if self.at(i, "<%") => self.skip_code(i + 2, "%>").unwrap_or(i + 2),
                Some(b'<') => return i,
                Some(b'{') if self.at(i, "{{") => self.skip_code(i + 2, "}}").unwrap_or(i + 2),
                Some(b'{') if self.kind != MarkupKind::Template => match self.brace_comment(i) {
                    Some(end) => end,
                    None => match_brace(self.src, i).map_or(i + 1, |close| close + 1),
                },
                _ => i + 1,
            };
        }
        i
    }

    fn raw_text(&mut self, from: usize, name: &str) -> usize {
        let end = self.src.as_bytes()[from..]
            .windows(name.len() + 2)
            .position(|w| w.starts_with(b"</") && w[2..].eq_ignore_ascii_case(name.as_bytes()))
            .map_or(self.src.len(), |p| from + p);
        let mut i = from;
        while i < end {
            if let Some(after) = self.template_comment(i) {
                i = after;
                continue;
            }
            i = match self.byte(i) {
                Some(b'"' | b'\'' | b'`') => self.string_end(i).unwrap_or(i + 1),
                Some(b'/') if self.at(i, "/*") => self.after(i + 2, "*/").unwrap_or(i + 2),
                _ => i + 1,
            };
        }
        i.max(end)
    }
}

#[cfg(test)]
mod tests {
    use crate::checks::testutil::{project, run_all};
    use crate::fix::apply_to_str;

    fn tokens(name: &str, src: &str) -> Vec<String> {
        let p = project(&[], &[(name, src)]);
        let m = &p.markups[0];
        let blocks = m.blocks.iter().flat_map(|b| b.rules.iter().map(|r| r.selector.clone()));
        m.classes.iter().flat_map(|c| c.tokens.clone()).chain(blocks).collect()
    }

    #[test]
    fn commented_out_markup_is_ignored() {
        let cases = [
            ("a.html", "<!-- <p class=\"x\" style=\"a:1\"></p>\n<style>.x{a:1}</style> --><p class=\"ok\">"),
            ("a.blade.php", "{{-- <p class=\"x\"></p> --}}<p {{-- class=\"x\" --}} class=\"ok\">"),
            ("a.hbs", "{{!-- <p class=\"x\"></p> --}}<p class=\"ok\">"),
            ("a.twig", "{# <p class=\"x\"></p> #}<p class=\"ok\">"),
            ("a.erb", "<%# <p class=\"x\"></p> %><p class=\"ok\">"),
            ("a.tsx", "<p>Don't {/* <i className=\"x\"/> */}</p>\n{/*\n<i className=\"x\"/>\n*/}<p className=\"ok\"/>"),
            ("a.vue", "<template><!-- <p class=\"x\"></p> --><p class=\"ok\"></p></template>"),
            ("a.astro", "---\nconst a = 1;\n---\n{/* <p class=\"x\"></p> */}<p class=\"ok\"></p>"),
        ];
        for (name, src) in cases {
            assert_eq!(tokens(name, src), vec!["ok"], "{name}");
        }
    }

    #[test]
    fn comment_like_text_in_strings_is_not_a_comment() {
        let cases = [
            ("a.html", "<p title=\"<!--\" class=\"ok\"></p><!-- -->"),
            ("b.html", "<script>var s = '<!--';</script><p class=\"ok\"></p><!-- -->"),
            ("a.tsx", "const a = '{/*'; const b = <p title=\"{/*\" className=\"ok\"/>; const c = '*/}';"),
            ("b.tsx", "<a href=\"http://x.y\"/>; <p className=\"ok\"/>"),
            ("a.hbs", "<p title='{{!--' class=\"ok\"></p>{{!-- --}}"),
            ("a.php", "<?php echo '<!--'; ?><p class=\"ok\"></p><!-- -->"),
            ("a.svelte", "{'<!--'}<p class=\"ok\"></p><!-- -->"),
        ];
        for (name, src) in cases {
            assert_eq!(tokens(name, src), vec!["ok"], "{name}");
        }
    }

    #[test]
    fn blanking_keeps_offsets_so_fixes_apply_to_the_original() {
        let html = "<!-- héllo — 日本語\n<p class=\"a a\"></p> -->\n<p class=\"card card\" style=\"color: red\">é</p>";
        let p = project(&[("g.css", ".red { color: red }")], &[("i.html", html)]);
        let m = &p.markups[0];
        assert_eq!(m.code.len(), html.len());
        assert_eq!(m.code.matches('\n').count(), 2);
        let f = run_all(&p);
        assert!(f.iter().all(|f| f.locations[0].line == 3));
        let fixes: Vec<_> = f.iter().filter_map(|f| f.fix.as_ref()).collect();
        let (out, ok) = apply_to_str(html, &fixes);
        assert!(ok.iter().all(|&o| o), "{ok:?}");
        assert_eq!(out, html.replace("class=\"card card\" style=\"color: red\"", "class=\"card red\""));
    }
}

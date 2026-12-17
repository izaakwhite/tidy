//! The reusability checks. Each produces [`Finding`]s; selection by the
//! `-d/-u/-m` flags happens here.

pub mod conflict;
pub mod duplicate;
pub mod important;
pub mod move_;
pub mod use_;

use crate::cli::{Cli, DUP_SUBS, MOVE_SUBS, USE_SUBS};
use crate::css::{Decl, Rule};
use crate::fix::Fix;
use crate::markup::Markup;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Duplicate,
    Use,
    Move,
}

impl Category {
    pub const ALL: [Category; 3] = [Category::Duplicate, Category::Use, Category::Move];

    /// Banner / table label, e.g. `SHOULD USE`.
    pub fn label(self) -> &'static str {
        match self {
            Category::Duplicate => "DUPLICATE",
            Category::Use => "SHOULD USE",
            Category::Move => "SHOULD MOVE",
        }
    }

    /// Machine name used in `--agent` output, e.g. `use`.
    pub fn slug(self) -> &'static str {
        match self {
            Category::Duplicate => "duplicate",
            Category::Use => "use",
            Category::Move => "move",
        }
    }

    pub fn subs(self) -> &'static [&'static str] {
        match self {
            Category::Duplicate => DUP_SUBS,
            Category::Use => USE_SUBS,
            Category::Move => MOVE_SUBS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Location {
    pub file: PathBuf,
    pub line: usize,
    /// Byte span in the file to underline in the boxed view, if known.
    pub span: Option<(usize, usize)>,
    /// Short caret label for the boxed view, e.g. `overridden`.
    pub label: String,
}

impl Location {
    pub fn new(file: &std::path::Path, line: usize) -> Self {
        Location { file: file.to_path_buf(), line, span: None, label: String::new() }
    }

    /// A location with an underlined byte span and a caret label.
    pub fn at(file: &std::path::Path, line: usize, span: (usize, usize), label: impl Into<String>) -> Self {
        Location { file: file.to_path_buf(), line, span: Some(span), label: label.into() }
    }
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub category: Category,
    pub sub: &'static str,
    pub severity: Severity,
    pub locations: Vec<Location>,
    /// Plain-text description of what is wrong (no ANSI).
    pub summary: String,
    /// Plain-text, mechanical action to resolve it (no ANSI).
    pub action: String,
    /// Styled multi-line details for the `--table` view.
    pub details: String,
    /// Styled headline for the boxed view.
    pub message: String,
    /// Styled extra lines for the boxed view (context, conflicts, ...).
    pub notes: Vec<String>,
    /// Styled `→ ...` suggestion for the boxed view.
    pub hint: String,
    /// Extra snippets shown in the boxed view only (e.g. the class a `use/*`
    /// inline style matches). Not part of `locations`: no effect on scope or
    /// `--agent` output.
    pub related: Vec<Location>,
    pub fix: Option<Fix>,
}

impl Finding {
    pub fn sort_key(&self) -> (Option<&Location>, Category, usize) {
        let sub_idx = self.category.subs().iter().position(|s| *s == self.sub).unwrap_or(0);
        (self.locations.first(), self.category, sub_idx)
    }
}

/// Everything parsed from the indexed files.
#[derive(Debug, Default)]
pub struct Project {
    /// Rules from stylesheets and from `<style>` blocks in markup.
    pub rules: Vec<Rule>,
    pub markups: Vec<Markup>,
    /// Stylesheet sources by path (markup sources live in `markups`).
    pub styles: HashMap<PathBuf, String>,
}

impl Project {
    /// Source text of an indexed file.
    pub fn source(&self, path: &Path) -> Option<&str> {
        self.styles
            .get(path)
            .map(String::as_str)
            .or_else(|| self.markups.iter().find(|m| m.path == path).map(|m| m.src.as_str()))
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub threshold: f64,
    pub min_decls: usize,
    pub tw_prefix: String,
}

impl Default for Options {
    fn default() -> Self {
        Options { threshold: 0.75, min_decls: 2, tw_prefix: String::new() }
    }
}

/// Which category/subcategory pairs to run.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    dup: Option<Vec<String>>,
    use_: Option<Vec<String>>,
    move_: Option<Vec<String>>,
}

impl Selection {
    #[cfg(test)]
    pub fn all() -> Self {
        Selection::default()
    }

    pub fn from_cli(cli: &Cli) -> Self {
        Selection { dup: cli.dup.clone(), use_: cli.use_.clone(), move_: cli.move_.clone() }
    }

    pub fn enabled(&self, cat: Category, sub: &str) -> bool {
        if self.dup.is_none() && self.use_.is_none() && self.move_.is_none() {
            return true;
        }
        let subs = match cat {
            Category::Duplicate => &self.dup,
            Category::Use => &self.use_,
            Category::Move => &self.move_,
        };
        subs.as_ref()
            .is_some_and(|v| v.is_empty() || v.iter().any(|s| s == "all" || s == sub))
    }
}

/// Effective declarations of a rule: property -> value, later wins.
pub fn effective(decls: &[Decl]) -> BTreeMap<&str, &str> {
    decls.iter().map(|d| (d.prop.as_str(), d.value.as_str())).collect()
}

/// Number of identical `prop: value` pairs and the similarity
/// `shared / |union of property names|` (a Jaccard index in which a property
/// present in both with different values counts once, as a non-match).
pub fn similarity(a: &BTreeMap<&str, &str>, b: &BTreeMap<&str, &str>) -> (usize, f64) {
    let shared = a.iter().filter(|(p, v)| b.get(*p) == Some(*v)).count();
    let union = a.len() + b.keys().filter(|p| !a.contains_key(*p)).count();
    let sim = if union == 0 { 0.0 } else { shared as f64 / union as f64 };
    (shared, sim)
}

/// `a: b; c: d` (plain).
pub fn decl_text<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    pairs
        .into_iter()
        .map(|(p, v)| format!("{p}: {v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

/// `{a:b;c:d}` (compact, for one-line agent output).
pub fn decl_compact<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let inner: Vec<String> = pairs.into_iter().map(|(p, v)| format!("{p}:{v}")).collect();
    format!("{{{}}}", inner.join(";"))
}

pub fn run(project: &Project, opts: &Options, sel: &Selection) -> Vec<Finding> {
    use Category::*;
    let mut out = Vec::new();
    if sel.enabled(Duplicate, "classes") {
        out.extend(duplicate::classes(&project.markups));
    }
    if sel.enabled(Duplicate, "selectors") {
        out.extend(duplicate::selectors(&project.rules));
    }
    if sel.enabled(Duplicate, "blocks") {
        out.extend(duplicate::blocks(&project.rules, opts));
    }
    if sel.enabled(Duplicate, "props") {
        out.extend(duplicate::props(project));
    }
    if sel.enabled(Duplicate, "partial") {
        out.extend(duplicate::partial(&project.rules, opts));
    }
    if sel.enabled(Duplicate, "conflict") {
        out.extend(conflict::conflict(project, &opts.tw_prefix));
    }

    let want_use = sel.enabled(Use, "exact") || sel.enabled(Use, "partial");
    if want_use || sel.enabled(Move, "inline") {
        let index = use_::ClassIndex::new(&project.rules);
        for m in &project.markups {
            for style in &m.styles {
                if style.dynamic || style.decls.is_empty() {
                    continue;
                }
                match index.classify(style, opts) {
                    use_::Match::Exact(defs) => {
                        if sel.enabled(Use, "exact") {
                            out.push(use_::exact_finding(m, style, &defs));
                        }
                    }
                    use_::Match::None => {
                        if sel.enabled(Move, "inline") {
                            out.push(move_::inline_finding(m, style));
                        }
                    }
                    partial => {
                        if sel.enabled(Use, "partial") {
                            out.push(use_::partial_finding(m, style, &partial));
                        }
                    }
                }
            }
        }
    }
    if sel.enabled(Move, "important") {
        out.extend(important::fights(project));
    }
    if sel.enabled(Move, "style-block") {
        out.extend(move_::style_blocks(&project.markups));
    }
    out.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    out
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;
    use crate::css::{self, Syntax};
    use crate::markup::{self, MarkupKind};
    use std::path::Path;

    pub fn project(css_files: &[(&str, &str)], markup_files: &[(&str, &str)]) -> Project {
        colored::control::set_override(false);
        let mut p = Project::default();
        for (name, src) in css_files {
            let syntax = Syntax::from_ext(name.rsplit('.').next().unwrap()).unwrap();
            p.rules.extend(css::parse(src, Path::new(name), 1, syntax));
            p.styles.insert(Path::new(name).to_path_buf(), src.to_string());
        }
        for (name, src) in markup_files {
            let kind = MarkupKind::from_ext(name.rsplit('.').next().unwrap()).unwrap();
            let m = markup::extract(Path::new(name), src.to_string(), kind);
            for b in &m.blocks {
                p.rules.extend(b.rules.iter().cloned());
            }
            p.markups.push(m);
        }
        p
    }

    pub fn run_all(p: &Project) -> Vec<Finding> {
        run(p, &Options::default(), &Selection::all())
    }

    pub fn subs(findings: &[Finding]) -> Vec<String> {
        findings.iter().map(|f| format!("{}/{}", f.category.slug(), f.sub)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_rules() {
        let s = Selection::all();
        assert!(s.enabled(Category::Move, "inline"));
        let s = Selection { dup: Some(vec!["props".into()]), ..Default::default() };
        assert!(s.enabled(Category::Duplicate, "props"));
        assert!(!s.enabled(Category::Duplicate, "blocks"));
        assert!(!s.enabled(Category::Use, "exact"));
        let s = Selection { use_: Some(vec!["all".into()]), ..Default::default() };
        assert!(s.enabled(Category::Use, "partial"));
    }

    #[test]
    fn similarity_counts_value_mismatch_once() {
        let a: BTreeMap<&str, &str> = [("a", "1"), ("b", "2"), ("c", "3"), ("d", "4"), ("e", "5")].into();
        let b: BTreeMap<&str, &str> = [("a", "1"), ("b", "2"), ("c", "3"), ("d", "4"), ("e", "0")].into();
        let (shared, sim) = similarity(&a, &b);
        assert_eq!(shared, 4);
        assert!((sim - 0.8).abs() < 1e-9);
    }
}

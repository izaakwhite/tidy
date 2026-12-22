use crate::checks::{Category, Finding, Severity};
use crate::diag::{self, Sources};
use crate::walk::rel;
use colored::{ColoredString, Colorize};
use comfy_table::presets::UTF8_FULL;
use comfy_table::{ColumnConstraint, ContentArrangement, Table};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct RunInfo {
    pub files: usize,
    pub ignored: usize,
    pub baselined: usize,
    pub skipped: usize,
    pub dry: bool,
    pub unsafe_fixes: bool,
    pub restaged: usize,
    pub elapsed: Duration,
    pub phases: Option<Vec<(&'static str, Duration)>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct State {
    pub fixable: bool,
    pub suggested: bool,
    pub fixed: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    pub errors: usize,
    pub warnings: usize,
    pub fixable: usize,
    pub suggested: usize,
    pub applied: usize,
}

pub fn format_duration(d: Duration) -> String {
    let us = d.as_secs_f64() * 1e6;
    if us < 1000.0 {
        format!("{} µs", us.round() as u64)
    } else if us < 1e6 {
        format!("{:.1} ms", us / 1000.0)
    } else {
        format!("{:.2} s", us / 1e6)
    }
}

fn ms(d: Duration) -> String {
    format!("{:.1}", d.as_secs_f64() * 1000.0)
}

pub fn tally(findings: &[Finding], states: &[State]) -> Tally {
    let mut t = Tally::default();
    for (f, s) in findings.iter().zip(states) {
        if s.fixed {
            t.applied += 1;
        } else if s.fixable {
            t.fixable += 1;
        } else if s.suggested {
            t.suggested += 1;
        }
        if s.fixed {
            continue;
        }
        match f.severity {
            Severity::Error => t.errors += 1,
            Severity::Warning => t.warnings += 1,
        }
    }
    t
}

fn loc_text(f: &Finding) -> Vec<String> {
    let mut v: Vec<String> = f.locations.iter().map(|l| format!("{}:{}", rel(&l.file), l.line)).collect();
    if f.sub == "conflict" {
        v.dedup();
    }
    v
}

fn fix_hint(info: &RunInfo) -> &'static str {
    if info.dry { "run tidy without --dry" } else { "skipped this run, see NOTE lines" }
}

fn hidden(info: &RunInfo) -> Vec<(&'static str, usize)> {
    [("ignored", info.ignored), ("baselined", info.baselined)].into_iter().filter(|(_, n)| *n > 0).collect()
}

fn hidden_fields(info: &RunInfo) -> String {
    hidden(info).iter().map(|(name, n)| format!(" {name}={n}")).collect()
}

fn phases_with_report(info: &RunInfo, report: Duration) -> Option<Vec<(&'static str, Duration)>> {
    info.phases.as_ref().map(|p| {
        let mut p = p.clone();
        p.push(("report", report));
        p
    })
}

pub fn agent(findings: &[Finding], states: &[State], info: &RunInfo, brief: bool) -> String {
    let started = Instant::now();
    let t = tally(findings, states);
    let mut out = String::new();
    if !findings.is_empty() {
        let mut order: Vec<usize> = (0..findings.len()).collect();
        order.sort_by(|&a, &b| findings[a].sort_key().cmp(&findings[b].sort_key()));
        if brief {
            for cat in Category::ALL {
                for sub in cat.subs() {
                    let n = findings.iter().filter(|f| f.category == cat && f.sub == *sub).count();
                    if n > 0 {
                        let _ = writeln!(out, "count {}/{}={n}", cat.slug(), sub);
                    }
                }
            }
        } else {
            for i in order {
                let (f, s) = (&findings[i], states[i]);
                let sev = match f.severity {
                    Severity::Error => "ERROR",
                    Severity::Warning => "WARN",
                };
                let action = if s.fixed {
                    format!(
                        "already applied by tidy ({})",
                        f.fix.as_ref().map(|x| x.description.as_str()).unwrap_or("fixed")
                    )
                } else if s.fixable {
                    format!("{} (auto-fixable: {})", f.action, fix_hint(info))
                } else if s.suggested {
                    format!("{} (suggested fix: rerun with --unsafe-fixes)", f.action)
                } else {
                    f.action.clone()
                };
                let _ = writeln!(
                    out,
                    "{sev} {}/{} {} | {} | fix: {}",
                    f.category.slug(),
                    f.sub,
                    loc_text(f).join(","),
                    one_line(&f.summary),
                    one_line(&action)
                );
            }
        }
    }
    if let Some(phases) = phases_with_report(info, started.elapsed()) {
        let parts: Vec<String> = phases.iter().map(|(n, d)| format!("{n}={}ms", ms(*d))).collect();
        let _ = writeln!(out, "timing {}", parts.join(" "));
    }
    if findings.is_empty() {
        let _ = writeln!(
            out,
            "SUMMARY clean files={}{}{} time_ms={}",
            info.files,
            skipped_field(info),
            hidden_fields(info),
            ms(info.elapsed)
        );
    } else {
        let _ = writeln!(
            out,
            "SUMMARY errors={} warnings={} files={}{} fixable={} suggested={} applied={}{} time_ms={}",
            t.errors,
            t.warnings,
            info.files,
            skipped_field(info),
            t.fixable,
            t.suggested,
            t.applied,
            hidden_fields(info),
            ms(info.elapsed)
        );
    }
    out
}

fn skipped_field(info: &RunInfo) -> String {
    if info.skipped == 0 { String::new() } else { format!(" skipped={}", info.skipped) }
}

fn scanned(info: &RunInfo) -> String {
    let files = plural(info.files, "file", "files");
    if info.skipped == 0 {
        return files;
    }
    format!("{files} · {} skipped as generated", info.skipped)
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").replace('|', "/")
}

fn paint(cat: Category, sev: Severity, s: &str) -> ColoredString {
    s.color(crate::theme::category(cat, sev)).bold()
}

fn banner(cat: Category) -> &'static str {
    match cat {
        Category::Duplicate => "DUPLICATE STYLING",
        Category::Use => "SHOULD USE AN EXISTING CLASS",
        Category::Move => "SHOULD MOVE TO A STYLESHEET",
    }
}

fn new_table() -> Table {
    let mut t = Table::new();
    t.load_style(UTF8_FULL.with_rounded_corners())
        .set_content_arrangement(ContentArrangement::Dynamic);
    if t.width().is_none() {
        t.set_width(120);
    }
    t
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Boxes,
    Table,
    Brief,
}

pub fn human(findings: &[Finding], states: &[State], info: &RunInfo, view: View, sources: &Sources) -> String {
    let started = Instant::now();
    let mut out = String::new();
    if findings.is_empty() {
        let mut t = new_table();
        let counts: String = hidden(info).iter().map(|(name, n)| format!("{n} {name} · ")).collect();
        let mut text = format!("No reuse issues · {} · {counts}{}", scanned(info), format_duration(info.elapsed))
            .green()
            .bold()
            .to_string();
        if let Some(p) = phases_with_report(info, started.elapsed()) {
            for r in phase_rows(&p) {
                text.push('\n');
                text.push_str(&r);
            }
        }
        t.add_row(vec![text]);
        let _ = writeln!(out, "{t}");
        return out;
    }
    if view == View::Boxes {
        out.push_str(&boxes(findings, states, sources, diag::box_width()));
    }
    if view == View::Table {
        for cat in Category::ALL {
            let idx: Vec<usize> = (0..findings.len()).filter(|&i| findings[i].category == cat).collect();
            if idx.is_empty() {
                continue;
            }
            let sev = if idx.iter().any(|&i| findings[i].severity == Severity::Error) {
                Severity::Error
            } else {
                Severity::Warning
            };
            let _ = writeln!(out, "\n{}", section_banner(cat, sev, idx.len(), diag::box_width()));
            let mut t = new_table();
            t.set_header(vec![
                "Error Type".bold().to_string(),
                "Location".bold().to_string(),
                "Details".bold().to_string(),
            ]);
            t.set_constraints(vec![ColumnConstraint::ContentWidth, ColumnConstraint::ContentWidth]);
            for i in idx {
                let (f, s) = (&findings[i], states[i]);
                let mut kind =
                    paint(f.category, f.severity, &format!("{} › {}", f.category.label(), f.sub)).to_string();
                kind.push('\n');
                kind.push_str(&match f.severity {
                    Severity::Error => "error".red().to_string(),
                    Severity::Warning => "warning".yellow().to_string(),
                });
                if s.fixed {
                    let _ = write!(kind, " {}", "fixed".green().bold());
                } else if s.fixable {
                    let _ = write!(kind, " {}", "fixable".green());
                } else if s.suggested {
                    let _ = write!(kind, " {}", "suggested fix".green());
                }
                let locs = loc_text(f).iter().map(|l| l.dimmed().to_string()).collect::<Vec<_>>().join("\n");
                t.add_row(vec![kind, locs, f.details.clone()]);
            }
            let _ = writeln!(out, "{t}");
        }
    }
    let phases = phases_with_report(info, started.elapsed());
    let _ = writeln!(out, "{}", summary_box(findings, states, info, phases.as_deref()));
    out
}

fn section_banner(cat: Category, sev: Severity, n: usize, width: usize) -> String {
    let title = format!("{} ({n})", banner(cat));
    let rule = "─".repeat(width.saturating_sub(diag::visible_width(&title) + 1).max(3));
    format!("{} {}", paint(cat, sev, &title), rule.dimmed())
}

fn section_severity(findings: &[Finding], idx: &[usize]) -> Severity {
    if idx.iter().any(|&i| findings[i].severity == Severity::Error) { Severity::Error } else { Severity::Warning }
}

fn boxes(findings: &[Finding], states: &[State], sources: &Sources, width: usize) -> String {
    let mut out = String::new();
    let mut first = true;
    for cat in Category::ALL {
        let mut idx: Vec<usize> = (0..findings.len()).filter(|&i| findings[i].category == cat).collect();
        if idx.is_empty() {
            continue;
        }
        idx.sort_by_key(|&i| {
            let f = &findings[i];
            let sub = cat.subs().iter().position(|s| *s == f.sub).unwrap_or(0);
            (sub, f.locations.first().map(|l| (l.file.clone(), l.line)))
        });
        if !first {
            out.push('\n');
        }
        first = false;
        let _ = writeln!(out, "\n{}\n", section_banner(cat, section_severity(findings, &idx), idx.len(), width));
        for (n, &i) in idx.iter().enumerate() {
            if n > 0 {
                out.push('\n');
            }
            out.push_str(&diag::render(&findings[i], states[i], sources, width));
        }
    }
    out.push('\n');
    out
}

const LABEL_W: usize = 13;

fn row(label: &str, value: impl std::fmt::Display, bold: bool) -> String {
    let l = format!("{label:<LABEL_W$}");
    format!("{}{value}", if bold { l.bold().to_string() } else { l.dimmed().to_string() })
}

fn phase_rows(p: &[(&str, Duration)]) -> Vec<String> {
    p.iter().map(|(n, d)| row(n, format_duration(*d).dimmed(), false)).collect()
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn summary_box(findings: &[Finding], states: &[State], info: &RunInfo, phases: Option<&[(&str, Duration)]>) -> Table {
    let tl = tally(findings, states);
    let dot = format!(" {} ", "·".dimmed());
    let mut lines = vec!["tidy summary".bold().to_string(), String::new()];
    for cat in Category::ALL {
        let parts: Vec<String> = cat
            .subs()
            .iter()
            .filter_map(|sub| {
                let in_sub: Vec<&Finding> = findings.iter().filter(|f| f.category == cat && f.sub == *sub).collect();
                if in_sub.is_empty() {
                    return None;
                }
                let sev = if in_sub.iter().any(|f| f.severity == Severity::Error) {
                    Severity::Error
                } else {
                    Severity::Warning
                };
                Some(format!("{} {}", sub, paint(cat, sev, &in_sub.len().to_string())))
            })
            .collect();
        if !parts.is_empty() {
            lines.push(row(cat.label(), parts.join(&dot), true));
        }
    }
    lines.push(String::new());
    lines.push(row(
        "Result",
        [
            plural(tl.errors, "error", "errors").red().bold().to_string(),
            plural(tl.warnings, "warning", "warnings").yellow().bold().to_string(),
            format!("{} scanned", plural(info.files, "file", "files")).dimmed().to_string(),
        ]
        .into_iter()
        .chain((info.skipped > 0).then(|| format!("{} skipped as generated", info.skipped).dimmed().to_string()))
        .collect::<Vec<_>>()
        .join(&dot),
        false,
    ));
    for (name, n) in hidden(info) {
        let label = format!("{}{}", name[..1].to_uppercase(), &name[1..]);
        lines.push(row(&label, plural(n, "finding", "findings").dimmed(), false));
    }
    let kind = if info.unsafe_fixes { "" } else { " safe" };
    let mut fixes = Vec::new();
    if info.dry {
        if tl.fixable + tl.suggested > 0 {
            fixes.push(format!("dry run: {}{kind}, {} suggested (rerun without -n)", tl.fixable, tl.suggested).green().to_string());
        }
    } else {
        if tl.applied > 0 {
            fixes.push(format!("{}{kind} applied", tl.applied).green().bold().to_string());
        }
        if info.restaged > 0 {
            fixes.push(format!("{} re-staged", plural(info.restaged, "file", "files")).green().to_string());
        }
        if tl.suggested > 0 {
            fixes.push(format!("{} suggested (rerun with -U)", tl.suggested).green().to_string());
        }
        if tl.fixable > 0 {
            fixes.push(format!("{} skipped (see notes above)", tl.fixable).yellow().to_string());
        }
    }
    if !fixes.is_empty() {
        lines.push(row("Fixes", fixes.join(&dot), false));
    }
    lines.push(row("Time", format_duration(info.elapsed), false));
    if let Some(p) = phases {
        lines.extend(phase_rows(p));
    }
    let mut t = new_table();
    t.add_row(vec![lines.join("\n")]);
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::testutil::*;

    fn sample() -> (Vec<Finding>, Vec<State>) {
        let p = project(
            &[("g.css", ".center-text { text-align: center; color: #333 }\n.w { color: red; color: red }")],
            &[("i.html", "<p class=\"a a\" style=\"text-align:center;color:#333\">x</p>")],
        );
        let f = run_all(&p);
        let s = f
            .iter()
            .map(|f| {
                let safe = f.fix.as_ref().map(|x| x.safety == crate::fix::Safety::Safe);
                State { fixable: safe == Some(true), suggested: safe == Some(false), fixed: false }
            })
            .collect();
        (f, s)
    }

    fn info() -> RunInfo {
        RunInfo { files: 2, dry: true, elapsed: Duration::from_micros(42_300), ..Default::default() }
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(Duration::from_micros(850)), "850 µs");
        assert_eq!(format_duration(Duration::from_micros(42_345)), "42.3 ms");
        assert_eq!(format_duration(Duration::from_millis(999)), "999.0 ms");
        assert_eq!(format_duration(Duration::from_millis(1250)), "1.25 s");
    }

    #[test]
    fn agent_lines_are_plain_and_well_formed() {
        let (f, s) = sample();
        let out = agent(&f, &s, &info(), false);
        assert!(!out.contains('\x1b'), "no ANSI escapes");
        assert!(!out.contains('│') && !out.contains('╭'), "no box drawing");
        let line_re = regex::Regex::new(
            r"^(ERROR|WARN) (duplicate|use|move)/[a-z-]+ [^ |]+:\d+(,[^ |]+:\d+)* \| [^|]+ \| fix: [^|]+$",
        )
        .unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 4);
        for l in &lines[..lines.len() - 1] {
            assert!(line_re.is_match(l), "bad line: {l}");
        }
        assert!(out.contains(
            "ERROR use/exact i.html:1 | inline style {text-align:center;color:#333} equals .center-text (g.css:1)"
        ));
        assert!(out.contains("ERROR duplicate/props g.css:2,g.css:2 |"));
        assert!(out.contains("(auto-fixable: run tidy without --dry)"));
        assert!(out.contains("| fix: delete the first `color: red` at line 2 (the later copy wins) (auto-fixable"));
        assert!(out.contains("add class \"center-text\" to class (suggested fix: rerun with --unsafe-fixes)"), "{out}");
        assert_eq!(
            *lines.last().unwrap(),
            "SUMMARY errors=3 warnings=0 files=2 fixable=2 suggested=1 applied=0 time_ms=42.3"
        );
    }

    #[test]
    fn agent_brief_clean_and_timings() {
        let (f, s) = sample();
        let out = agent(&f, &s, &info(), true);
        assert_eq!(
            out,
            "count duplicate/classes=1\ncount duplicate/props=1\ncount use/exact=1\nSUMMARY errors=3 warnings=0 files=2 fixable=2 suggested=1 applied=0 time_ms=42.3\n"
        );
        assert_eq!(agent(&[], &[], &info(), false), "SUMMARY clean files=2 time_ms=42.3\n");
        let mut i = info();
        i.phases = Some(vec![("walk", Duration::from_millis(2)), ("parse", Duration::from_millis(3))]);
        let out = agent(&[], &[], &i, false);
        assert!(out.starts_with("timing walk=2.0ms parse=3.0ms report="), "{out}");
        assert!(out.ends_with("SUMMARY clean files=2 time_ms=42.3\n"));
    }

    #[test]
    fn hidden_counts_show_only_above_zero() {
        let (f, s) = sample();
        let src = Sources::default();
        assert!(!agent(&f, &s, &info(), false).contains("ignored"));
        assert!(!human(&f, &s, &info(), View::Brief, &src).contains("Ignored"));
        let only = RunInfo { baselined: 1, ..info() };
        assert!(agent(&f, &s, &only, false).contains(" applied=0 baselined=1 time_ms="));
        assert!(human(&f, &s, &only, View::Brief, &src).contains("Baselined    1 finding "));
        let i = RunInfo { ignored: 2, ..info() };
        assert!(agent(&f, &s, &i, false).contains(" applied=0 ignored=2 time_ms="));
        assert!(human(&f, &s, &i, View::Brief, &src).contains("Ignored      2 findings"));
        assert_eq!(agent(&[], &[], &i, false), "SUMMARY clean files=2 ignored=2 time_ms=42.3\n");
        assert!(human(&[], &[], &i, View::Boxes, &src).contains("2 files · 2 ignored · 42.3 ms"));
    }

    #[test]
    fn brief_human_has_only_summary_box() {
        let (f, s) = sample();
        let src = Sources::default();
        let full = human(&f, &s, &info(), View::Table, &src);
        let brief = human(&f, &s, &info(), View::Brief, &src);
        assert!(full.contains("Error Type") && full.contains("DUPLICATE STYLING"));
        let boxed = human(&f, &s, &info(), View::Boxes, &src);
        assert!(boxed.contains("DUPLICATE STYLING (2) ───") && boxed.contains("╭─ DUPLICATE › classes"));
        assert!(!boxed.contains("Error Type") && boxed.contains("tidy summary"));
        assert!(!brief.contains("Error Type") && !brief.contains("DUPLICATE STYLING"));
        assert!(brief.contains("tidy summary") && brief.contains("3 errors"));
        assert!(brief.contains("Fixes        dry run: 2 safe, 1 suggested (rerun without -n)"), "{brief}");
        assert!(boxed.contains("(fixable)") && boxed.contains("(suggested fix)"));
        assert!(brief.contains("Time") && brief.contains("42.3 ms"));
        let clean = human(&[], &[], &info(), View::Boxes, &src);
        assert!(clean.contains("No reuse issues · 2 files · 42.3 ms") && clean.contains("42.3 ms"));
    }

    #[test]
    fn summary_rows_share_one_label_column_and_no_glyphs() {
        let (f, s) = sample();
        let mut i = info();
        i.phases = Some(vec![("walk", Duration::from_millis(2))]);
        let out = human(&f, &s, &i, View::Boxes, &Sources::default());
        for glyph in ['✖', '⚠', '✔', '✓', '■', '●'] {
            assert!(!out.contains(glyph), "glyph {glyph} in:\n{out}");
        }
        let col = |label: &str| {
            let l = out
                .lines()
                .find(|l| l.starts_with(&format!("│ {label} ")))
                .unwrap_or_else(|| panic!("{label}:\n{out}"));
            let rest = &l["│ ".len()..];
            label.chars().count() + rest[label.len()..].chars().take_while(|c| *c == ' ').count()
        };
        for label in ["DUPLICATE", "SHOULD USE", "Result", "Fixes", "Time", "walk"] {
            assert_eq!(col(label), LABEL_W, "{label}:\n{out}");
        }
        assert!(out.contains("│ Result       3 errors · 0 warnings · 2 files scanned"), "{out}");
    }

    #[test]
    fn agent_output_is_ascii() {
        let p = project(
            &[("a.css", ".a{a:1;b:2;c:3;d:4;e:5}\n.b{a:1;b:2;c:3;d:4;f:0}\n.x{color:red;color:red}\n.x{margin:0}")],
            &[("i.html", "<p class=\"a a\" style=\"a:1;b:2;c:3;d:4\">x</p>\n<p style=\"zz:1\">y</p><style>.s{z:1}</style>")],
        );
        let f = run_all(&p);
        let s: Vec<State> = f.iter().map(|f| State { fixable: f.fix.is_some(), ..Default::default() }).collect();
        assert!(f.len() >= 5, "{}", f.len());
        for brief in [false, true] {
            let out = agent(&f, &s, &info(), brief);
            assert!(out.is_ascii(), "non-ASCII agent output:\n{out}");
        }
    }

    #[test]
    fn fixed_findings_no_longer_count() {
        let (f, mut s) = sample();
        for st in s.iter_mut().filter(|st| st.fixable) {
            st.fixed = true;
        }
        assert_eq!(tally(&f, &s), Tally { errors: 1, warnings: 0, fixable: 0, suggested: 1, applied: 2 });
    }
}

//! Output: boxed colour tables for humans, one-line records for agents.

use crate::checks::{Category, Finding, Severity};
use crate::walk::rel;
use colored::{ColoredString, Colorize};
use comfy_table::presets::UTF8_FULL;
use comfy_table::{ColumnConstraint, ContentArrangement, Table};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// Run-level facts needed for the summary.
#[derive(Debug, Clone, Default)]
pub struct RunInfo {
    pub files: usize,
    pub dry: bool,
    pub staged: bool,
    /// Whether fixes were allowed to be written this run.
    pub writes: bool,
    /// Walk + parse + checks + fixes.
    pub elapsed: Duration,
    /// Per-phase timings (`--timings`); `report` is appended while rendering.
    pub phases: Option<Vec<(&'static str, Duration)>>,
}

/// Per-finding state after the fix phase.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct State {
    pub fixable: bool,
    pub fixed: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    pub errors: usize,
    pub warnings: usize,
    pub fixable: usize,
    pub applied: usize,
}

/// `850 µs`, `42.3 ms`, `1.25 s`.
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

/// A fixed finding no longer counts, except in `--staged` mode where the
/// index still holds the unfixed content until it is re-staged.
pub fn tally(findings: &[Finding], states: &[State], staged: bool) -> Tally {
    let mut t = Tally::default();
    for (f, s) in findings.iter().zip(states) {
        if s.fixed {
            t.applied += 1;
        } else if s.fixable {
            t.fixable += 1;
        }
        if s.fixed && !staged {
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
    f.locations.iter().map(|l| format!("{}:{}", rel(&l.file), l.line)).collect()
}

fn fix_hint(info: &RunInfo) -> &'static str {
    if info.staged && !info.dry {
        "run tidy --staged --fix"
    } else {
        "run tidy without --dry"
    }
}

fn phases_with_report(info: &RunInfo, report: Duration) -> Option<Vec<(&'static str, Duration)>> {
    info.phases.as_ref().map(|p| {
        let mut p = p.clone();
        p.push(("report", report));
        p
    })
}

// ------------------------------------------------------------------ agent

/// Plain, stable, one-finding-per-line output for LLM agents.
pub fn agent(findings: &[Finding], states: &[State], info: &RunInfo, brief: bool) -> String {
    let started = Instant::now();
    let t = tally(findings, states, info.staged);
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
        let _ = writeln!(out, "SUMMARY clean files={} time_ms={}", info.files, ms(info.elapsed));
    } else {
        let _ = writeln!(
            out,
            "SUMMARY errors={} warnings={} files={} fixable={} applied={} time_ms={}",
            t.errors,
            t.warnings,
            info.files,
            t.fixable,
            t.applied,
            ms(info.elapsed)
        );
    }
    out
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").replace('|', "/")
}

// ------------------------------------------------------------------ human

fn paint(cat: Category, sev: Severity, s: &str) -> ColoredString {
    match (cat, sev) {
        (Category::Duplicate, Severity::Error) => s.red(),
        (Category::Duplicate, Severity::Warning) => s.yellow(),
        (Category::Use, _) => s.magenta(),
        (Category::Move, _) => s.cyan(),
    }
    .bold()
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

/// Boxed, coloured report. With `brief`, only the summary box.
pub fn human(findings: &[Finding], states: &[State], info: &RunInfo, brief: bool) -> String {
    let started = Instant::now();
    let mut out = String::new();
    if findings.is_empty() {
        let mut t = new_table();
        let mut text = format!(
            "{}  {}",
            "✔ No CSS reusability issues".green().bold(),
            format!("· {} files · {}", info.files, format_duration(info.elapsed)).dimmed()
        );
        if let Some(p) = phases_with_report(info, started.elapsed()) {
            text.push('\n');
            text.push_str(&phase_text(&p));
        }
        t.add_row(vec![text]);
        let _ = writeln!(out, "{t}");
        return out;
    }
    if !brief {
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
            let _ = writeln!(
                out,
                "\n{} {}",
                paint(cat, sev, &format!("■ {}", banner(cat))),
                format!("({})", idx.len()).dimmed()
            );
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
                    let _ = write!(kind, " {}", "✔ fixed".green().bold());
                } else if s.fixable {
                    let _ = write!(kind, " {}", "fixable".green());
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

fn phase_text(p: &[(&str, Duration)]) -> String {
    p.iter()
        .map(|(n, d)| format!("{:<12}{}", n, format_duration(*d)).dimmed().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn summary_box(findings: &[Finding], states: &[State], info: &RunInfo, phases: Option<&[(&str, Duration)]>) -> Table {
    let tl = tally(findings, states, info.staged);
    let mut lines = vec!["tidy summary".bold().to_string()];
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
            let label = format!("{:<12}", cat.label());
            lines.push(format!("{}{}", label.bold(), parts.join(&format!(" {} ", "·".dimmed()))));
        }
    }
    lines.push(String::new());
    lines.push(format!(
        "{}   {}   {}",
        format!("✖ {} error{}", tl.errors, if tl.errors == 1 { "" } else { "s" }).red().bold(),
        format!("⚠ {} warning{}", tl.warnings, if tl.warnings == 1 { "" } else { "s" }).yellow().bold(),
        format!("{} files scanned", info.files).dimmed()
    ));
    if tl.applied > 0 {
        lines.push(
            format!("✔ {} fix{} applied", tl.applied, if tl.applied == 1 { "" } else { "es" })
                .green()
                .bold()
                .to_string(),
        );
    }
    if tl.fixable > 0 {
        let msg = if info.dry {
            format!("dry run: {} fixable — rerun without --dry to apply", tl.fixable)
        } else if info.staged && !info.writes {
            format!("{} fixable — rerun with --staged --fix to apply", tl.fixable)
        } else {
            format!("{} fixable but skipped (overlapping edits) — rerun tidy", tl.fixable)
        };
        lines.push(msg.green().to_string());
    }
    lines.push(format!("{:<12}{}", "Time", format_duration(info.elapsed)).dimmed().to_string());
    if let Some(p) = phases {
        lines.push(phase_text(p));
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
        let s = f.iter().map(|f| State { fixable: f.fix.is_some(), fixed: false }).collect();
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
        assert_eq!(
            *lines.last().unwrap(),
            "SUMMARY errors=3 warnings=0 files=2 fixable=2 applied=0 time_ms=42.3"
        );
    }

    #[test]
    fn agent_brief_clean_and_timings() {
        let (f, s) = sample();
        let out = agent(&f, &s, &info(), true);
        assert_eq!(
            out,
            "count duplicate/classes=1\ncount duplicate/props=1\ncount use/exact=1\nSUMMARY errors=3 warnings=0 files=2 fixable=2 applied=0 time_ms=42.3\n"
        );
        assert_eq!(agent(&[], &[], &info(), false), "SUMMARY clean files=2 time_ms=42.3\n");
        let mut i = info();
        i.phases = Some(vec![("walk", Duration::from_millis(2)), ("parse", Duration::from_millis(3))]);
        let out = agent(&[], &[], &i, false);
        assert!(out.starts_with("timing walk=2.0ms parse=3.0ms report="), "{out}");
        assert!(out.ends_with("SUMMARY clean files=2 time_ms=42.3\n"));
    }

    #[test]
    fn brief_human_has_only_summary_box() {
        let (f, s) = sample();
        let full = human(&f, &s, &info(), false);
        let brief = human(&f, &s, &info(), true);
        assert!(full.contains("Error Type") && full.contains("DUPLICATE STYLING"));
        assert!(!brief.contains("Error Type") && !brief.contains("DUPLICATE STYLING"));
        assert!(brief.contains("tidy summary") && brief.contains("3 errors"));
        assert!(brief.contains("dry run: 2 fixable"));
        assert!(brief.contains("Time") && brief.contains("42.3 ms"));
        let clean = human(&[], &[], &info(), false);
        assert!(clean.contains("No CSS reusability issues") && clean.contains("2 files") && clean.contains("42.3 ms"));
    }

    #[test]
    fn fixed_findings_count_only_in_staged_mode() {
        let (f, mut s) = sample();
        for st in s.iter_mut().filter(|st| st.fixable) {
            st.fixed = true;
        }
        assert_eq!(tally(&f, &s, false), Tally { errors: 1, warnings: 0, fixable: 0, applied: 2 });
        assert_eq!(tally(&f, &s, true).errors, 3);
    }
}

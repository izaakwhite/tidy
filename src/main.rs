//! tidy - a CSS reusability checker for pre-commit hooks.

mod checks;
mod cli;
mod css;
mod diag;
mod fix;
mod git;
mod markup;
mod report;
mod tailwind;
mod theme;
mod update;
mod walk;

use checks::{Finding, Options, Project, Selection};
use clap::Parser;
use cli::Cli;
use colored::Colorize;
use fix::Safety;
use report::{RunInfo, State};
use std::collections::{BTreeMap, HashSet};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;
use walk::{Kind, key, key_within};

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("tidy: error: {e}");
            ExitCode::from(2)
        }
    }
}

fn setup_color(cli: &Cli) {
    let env_off = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    let forced = std::env::var_os("CLICOLOR_FORCE").is_some_and(|v| !v.is_empty() && v != "0");
    let on = !(cli.no_color || cli.agent || env_off) && (forced || std::io::stdout().is_terminal());
    #[cfg(windows)]
    if on {
        let _ = colored::control::set_virtual_terminal(true);
    }
    colored::control::set_override(on);
}

/// Which files findings may be reported for.
struct Scope {
    files: HashSet<String>,
    dirs: Vec<String>,
}

impl Scope {
    fn new(files: &[PathBuf], dirs: &[PathBuf]) -> Self {
        Scope {
            files: files.iter().map(|f| key(f)).collect(),
            dirs: dirs.iter().map(|d| key(d)).collect(),
        }
    }

    fn contains(&self, p: &Path) -> bool {
        let k = key(p);
        self.files.contains(&k) || self.dirs.iter().any(|d| key_within(&k, d))
    }
}

/// `None` = report everything that was indexed.
fn in_scope(scope: &Option<Scope>, p: &Path) -> bool {
    scope.as_ref().is_none_or(|s| s.contains(p))
}

fn run(cli: &Cli) -> Result<ExitCode, String> {
    setup_color(cli);
    if cli.update {
        // The only networked path; it never scans.
        update::run(cli.dry)?;
        return Ok(ExitCode::SUCCESS);
    }
    let started = Instant::now();
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;

    // ---- scopes: what to index (whole repo for files) vs. what to report
    let mut file_args = Vec::new();
    let mut dir_args = Vec::new();
    for p in &cli.paths {
        if !p.exists() {
            return Err(format!("no such file or directory: {}", p.display()));
        }
        let abs = walk::absolute(p);
        if abs.is_file() {
            file_args.push(abs)
        } else {
            dir_args.push(abs)
        }
    }
    let mut index_roots: Vec<PathBuf> = dir_args.clone();
    for f in &file_args {
        let root = git::toplevel(f.parent().unwrap_or(&cwd)).unwrap_or_else(|| cwd.clone());
        if !index_roots.iter().any(|x| key(x) == key(&root)) {
            index_roots.push(root);
        }
    }
    let mut scope = (!file_args.is_empty()).then(|| Scope::new(&file_args, &dir_args));
    let mut staged_root: Option<PathBuf> = None;

    if cli.staged {
        let probe = dir_args
            .first()
            .cloned()
            .or_else(|| file_args.first().and_then(|f| f.parent().map(Path::to_path_buf)))
            .unwrap_or_else(|| cwd.clone());
        let root = git::toplevel(&probe).ok_or("--staged needs to run inside a git repository")?;
        let path_filter = Scope::new(&file_args, &dir_args);
        let files: HashSet<String> = git::staged_files(&root)?
            .iter()
            .filter(|f| walk::classify(f).is_some() && path_filter.contains(f))
            .map(|f| key(f))
            .collect();
        if files.is_empty() {
            let info = RunInfo { elapsed: started.elapsed(), ..Default::default() };
            return Ok(finish(cli, &[], &[], &info, &[], &diag::Sources::default()));
        }
        staged_root = Some(root.clone());
        index_roots = vec![root];
        scope = Some(Scope { files, dirs: Vec::new() });
    }

    // ---- walk
    let t = Instant::now();
    let files = walk::walk(&index_roots, &cli.exclude)?;
    let t_walk = t.elapsed();

    // ---- parse
    let t = Instant::now();
    let mut project = Project::default();
    for (path, kind) in &files {
        let src = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("tidy: warning: skipping {}: {e}", walk::rel(path));
                continue;
            }
        };
        match *kind {
            Kind::Style(syntax) => {
                project.rules.extend(css::parse(&src, path, 1, syntax));
                project.styles.insert(path.clone(), src);
            }
            Kind::Markup(mk) => {
                let m = markup::extract_with(path, src, mk, cli.sx_spacing);
                for b in &m.blocks {
                    project.rules.extend(b.rules.iter().cloned());
                }
                project.markups.push(m);
            }
        }
    }
    let t_parse = t.elapsed();

    // ---- checks
    let t = Instant::now();
    let opts = Options {
        threshold: cli.threshold,
        min_decls: cli.min_decls.max(1),
        tw_prefix: cli.tw_prefix.clone().unwrap_or_default(),
    };
    let findings: Vec<Finding> = checks::run(&project, &opts, &Selection::from_cli(cli))
        .into_iter()
        .filter(|f| f.locations.iter().any(|l| in_scope(&scope, &l.file)))
        .collect();
    let t_checks = t.elapsed();

    // ---- fixes (never outside the report scope)
    let t = Instant::now();
    let writes = !cli.dry;
    let mut states: Vec<State> = findings
        .iter()
        .map(|f| {
            let fx = f.fix.as_ref().filter(|x| in_scope(&scope, &x.file));
            let safe = fx.is_some_and(|x| x.safety == Safety::Safe);
            State {
                fixable: fx.is_some() && (safe || cli.unsafe_fixes),
                suggested: fx.is_some() && !safe && !cli.unsafe_fixes,
                ..Default::default()
            }
        })
        .collect();
    let mut notes = Vec::new();
    let mut restaged_files = 0;
    if writes {
        let mut by_file: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
        for (i, f) in findings.iter().enumerate() {
            if let (true, Some(fx)) = (states[i].fixable, &f.fix) {
                by_file.entry(fx.file.clone()).or_default().push(i);
            }
        }
        for (file, idx) in by_file {
            let Some(src) = project.source(&file) else { continue };
            let shown = walk::rel(&file);
            // A partially staged file is left alone: fixing and re-staging it
            // would also stage the unstaged changes.
            if let Some(root) = &staged_root
                && git::has_unstaged(root, &file)?
            {
                let msg = format!("skipped auto-fix for {shown} (has unstaged changes); stage or stash them and re-run");
                notes.push(if cli.agent { format!("NOTE {msg}") } else { msg.yellow().bold().to_string() });
                continue;
            }
            let fixes: Vec<&fix::Fix> = idx.iter().filter_map(|&i| findings[i].fix.as_ref()).collect();
            let (new_src, applied) = fix::apply_to_str(src, &fixes);
            if !applied.contains(&true) {
                continue;
            }
            std::fs::write(&file, new_src).map_err(|e| format!("writing {shown}: {e}"))?;
            let restaged = match &staged_root {
                Some(root) => {
                    git::add(root, &file)?;
                    true
                }
                None => false,
            };
            for ((&i, fx), ok) in idx.iter().zip(&fixes).zip(applied) {
                if ok {
                    states[i].fixed = true;
                    let line = findings[i].locations.first().map_or(0, |l| l.line);
                    notes.push(fix_note(cli, &format!("{shown}:{line}"), &fx.description, restaged));
                }
            }
            restaged_files += usize::from(restaged);
            if restaged {
                notes.push(if cli.agent {
                    format!("NOTE fixed & re-staged: {shown}")
                } else {
                    format!("{} {}", "fixed & re-staged:".green().bold(), shown.bold())
                });
            }
        }
    }
    let t_fix = t.elapsed();

    let info = RunInfo {
        files: files.len(),
        dry: cli.dry,
        unsafe_fixes: cli.unsafe_fixes,
        restaged: restaged_files,
        elapsed: started.elapsed(),
        phases: cli
            .timings
            .then(|| vec![("walk", t_walk), ("parse", t_parse), ("checks", t_checks), ("fixes", t_fix)]),
    };
    // Snippets show the source as parsed (before any fixes were written).
    let mut sources = diag::Sources::default();
    for (p, s) in &project.styles {
        sources.add(p, s.as_str());
    }
    for m in &project.markups {
        sources.add(&m.path, m.src.as_str());
    }
    Ok(finish(cli, &findings, &states, &info, &notes, &sources))
}

fn fix_note(cli: &Cli, loc: &str, desc: &str, restaged: bool) -> String {
    let re = if restaged { " (re-staged)" } else { "" };
    if cli.agent {
        format!("FIXED {loc} | {desc}{re}")
    } else {
        format!("{} {} {desc}{}", "fixed".green().bold(), loc.dimmed(), re.dimmed())
    }
}

/// Print the report and compute the exit code.
fn finish(
    cli: &Cli,
    findings: &[Finding],
    states: &[State],
    info: &RunInfo,
    notes: &[String],
    sources: &diag::Sources,
) -> ExitCode {
    let t = report::tally(findings, states);
    let failed = t.errors > 0 || (cli.strict && t.warnings > 0);
    if !(findings.is_empty() && cli.quiet) {
        for n in notes {
            println!("{n}");
        }
        let out = if cli.agent {
            report::agent(findings, states, info, cli.brief)
        } else {
            let view = if cli.brief {
                report::View::Brief
            } else if cli.table {
                report::View::Table
            } else {
                report::View::Boxes
            };
            report::human(findings, states, info, view, sources)
        };
        print!("{out}");
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

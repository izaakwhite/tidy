mod baseline;
mod check_name;
mod checks;
mod class_value;
mod cli;
mod config;
mod css;
mod diag;
mod fix;
mod git;
mod markup;
mod report;
mod suppress;
mod tailwind;
mod theme;
mod update;
mod walk;

use checks::{Finding, Options, Project, Selection};
use clap::{ArgMatches, CommandFactory, FromArgMatches};
use cli::Cli;
use colored::Colorize;
use fix::Safety;
use report::{RunInfo, State};
use std::collections::{BTreeMap, HashSet};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;
use suppress::Suppressions;
use walk::{Kind, key, key_within};

fn main() -> ExitCode {
    let matches = Cli::command().get_matches();
    let mut cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    match run(&mut cli, &matches) {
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

fn in_scope(scope: &Option<Scope>, p: &Path) -> bool {
    scope.as_ref().is_none_or(|s| s.contains(p))
}

fn run(cli: &mut Cli, matches: &ArgMatches) -> Result<ExitCode, String> {
    setup_color(cli);
    if cli.update {
        update::run(cli.dry)?;
        return Ok(ExitCode::SUCCESS);
    }
    let started = Instant::now();
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let config = config::discover(&cwd)?;
    if let Some(config) = &config {
        config.apply(cli, matches);
    }
    let repo_root = config::repo_root(&cwd);
    let home = config.as_ref().map(|c| c.dir.clone()).or_else(|| repo_root.clone()).unwrap_or_else(|| cwd.clone());
    let fingerprint_root = repo_root.unwrap_or_else(|| home.clone());
    let baseline_file = home.join(baseline::FILE_NAME);
    let known = if cli.baseline { None } else { baseline::load(&baseline_file)? };
    let excluder = config.as_ref().map(config::Config::excluder).transpose()?;
    let disabled = config.map(|c| c.disable).unwrap_or_default();
    if cli.baseline {
        cli.paths = vec![home.clone()];
    }
    let cli = &*cli;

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

    let t = Instant::now();
    let mut files = walk::walk(&index_roots, &cli.exclude)?;
    if let Some(excluder) = &excluder {
        files.retain(|(path, _)| !excluder.excludes(path));
    }
    let t_walk = t.elapsed();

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

    let t = Instant::now();
    let opts = Options {
        threshold: cli.threshold,
        min_decls: cli.min_decls.max(1),
        tw_prefix: cli.tw_prefix.clone().unwrap_or_default(),
        single_use: cli.single_use,
    };
    project.suppressions = Suppressions::collect(&project);
    let reported = |f: &Finding| f.locations.iter().any(|l| in_scope(&scope, &l.file));
    let (ignored, mut findings): (Vec<Finding>, Vec<Finding>) =
        checks::run(&project, &opts, &Selection::from_cli(cli).disabling(disabled))
            .into_iter()
            .partition(|f| project.suppressions.covers(f));
    let ignored = ignored.iter().filter(|f| reported(f)).count();
    if cli.baseline {
        findings.retain(reported);
        baseline::write(&baseline_file, &findings, &project, &fingerprint_root)?;
        if !cli.quiet {
            println!("wrote {} findings to {}", findings.len(), walk::rel(&baseline_file));
        }
        return Ok(ExitCode::SUCCESS);
    }
    let mut baselined = 0;
    if let Some(known) = &known {
        let (old, new) = known.split(findings, &project, &fingerprint_root);
        baselined = old.iter().filter(|f| reported(f)).count();
        findings = new;
    }
    findings.retain(reported);
    let t_checks = t.elapsed();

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
        ignored,
        baselined,
        dry: cli.dry,
        unsafe_fixes: cli.unsafe_fixes,
        restaged: restaged_files,
        elapsed: started.elapsed(),
        phases: cli
            .timings
            .then(|| vec![("walk", t_walk), ("parse", t_parse), ("checks", t_checks), ("fixes", t_fix)]),
    };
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

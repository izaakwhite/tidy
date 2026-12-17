use clap::Parser;
use clap::builder::PossibleValuesParser;
use std::path::PathBuf;

pub const MOVE_SUBS: &[&str] = &["inline", "style-block"];
pub const USE_SUBS: &[&str] = &["exact", "partial"];
pub const DUP_SUBS: &[&str] = &["classes", "selectors", "blocks", "props", "partial"];

const AFTER_HELP: &str = "\
\x1b[1mCATEGORIES\x1b[0m (bare flag = every subcategory; no category flag = run everything)
  -d, --duplicate[=classes,selectors,blocks,props,partial]
        classes    same class token repeated in one class attribute     (fixable)
        selectors  same selector (+ @media context) defined more than once
        blocks     different selectors with identical declarations -> combine them
        props      same property twice in one rule (redundant / overridden)
        partial    rules sharing >= 3 declarations above --threshold
  -u, --use[=exact,partial]
        exact      inline style identical to an existing .class            (fixable)
        partial    inline style contains / closely resembles a .class
  -m, --move[=inline,style-block]
        inline       inline style with no matching class -> move to a stylesheet
        style-block  <style> block in .html/.php/.erb/.hbs/.twig -> move to a stylesheet

\x1b[1mEXAMPLES\x1b[0m
  tidy                          scan the current directory, apply safe fixes
  tidy --dry                    report only, change nothing
  tidy -d src                   only duplicate checks, on ./src
  tidy -d=props,blocks --dry    only two duplicate subcategories
  tidy -u=exact -m src/pages    'should use' exact matches + all 'should move'
  tidy --threshold 0.6 -d=partial
  tidy --exclude '*.min.css' --exclude 'vendor/**'
  tidy --staged                 pre-commit: report only findings touching staged files
  tidy --staged --fix           ...and write safe fixes (then re-stage with git add)
  tidy --brief --dry            counts only: the summary box, no per-finding tables
  tidy --agent --dry            one plain line per finding with a concrete fix, for AI agents
  tidy --agent --brief          SUMMARY line + `count category/sub=N` lines

\x1b[1mAGENT FORMAT\x1b[0m (--agent: no colour, no tables, sorted by file then line)
  <ERROR|WARN> <category>/<sub> <path:line>[,<path:line>...] | <what is wrong> | fix: <action>
  ...
  SUMMARY errors=N warnings=N files=N fixable=N applied=N time_ms=T
  (or, when clean: SUMMARY clean files=N time_ms=T; --timings adds a `timing walk=..ms ...` line)

\x1b[1mEXIT CODES\x1b[0m
  0  clean (or warnings only)     1  errors found (or any finding with --strict)
  2  usage / IO error

tidy checks CSS reusability only - pair it with your own linter/formatter.";

/// tidy - find duplicated / excessive CSS and inline styles that should reuse classes.
#[derive(Parser, Debug)]
#[command(name = "tidy", version, about, after_help = AFTER_HELP)]
pub struct Cli {
    /// Files or directories to scan. Given files limit what is *reported*;
    /// the whole repository is still indexed for cross-file matches.
    #[arg(value_name = "PATH", default_value = ".")]
    pub paths: Vec<PathBuf>,

    /// Report only; never rewrite files
    #[arg(long)]
    pub dry: bool,

    /// "Should move" checks [subs: inline, style-block]
    #[arg(
        short = 'm', long = "move", value_name = "SUBS",
        num_args = 0..=1, require_equals = true, value_delimiter = ',',
        default_missing_value = "all",
        value_parser = PossibleValuesParser::new(["all", "inline", "style-block"]),
        hide_possible_values = true,
    )]
    pub move_: Option<Vec<String>>,

    /// "Should use" checks [subs: exact, partial]
    #[arg(
        short = 'u', long = "use", value_name = "SUBS",
        num_args = 0..=1, require_equals = true, value_delimiter = ',',
        default_missing_value = "all",
        value_parser = PossibleValuesParser::new(["all", "exact", "partial"]),
        hide_possible_values = true,
    )]
    pub use_: Option<Vec<String>>,

    /// Duplicate styling checks [subs: classes, selectors, blocks, props, partial]
    #[arg(
        short = 'd', long = "duplicate", value_name = "SUBS",
        num_args = 0..=1, require_equals = true, value_delimiter = ',',
        default_missing_value = "all",
        value_parser = PossibleValuesParser::new(["all", "classes", "selectors", "blocks", "props", "partial"]),
        hide_possible_values = true,
    )]
    pub dup: Option<Vec<String>>,

    /// Similarity (0-1, Jaccard) required for partial matches
    #[arg(long, value_name = "0-1", default_value_t = 0.75, value_parser = parse_threshold)]
    pub threshold: f64,

    /// Minimum declarations for duplicate blocks / partial matches
    #[arg(long = "min-decls", value_name = "N", default_value_t = 2)]
    pub min_decls: usize,

    /// Glob to exclude (gitignore syntax, repeatable)
    #[arg(long, value_name = "GLOB")]
    pub exclude: Vec<String>,

    /// Only report findings that touch files staged in git (pre-commit mode).
    /// Implies no writes unless --fix is given.
    #[arg(long)]
    pub staged: bool,

    /// With --staged: write safe fixes anyway (re-stage them afterwards)
    #[arg(long)]
    pub fix: bool,

    /// Exit 1 on warnings too, not just errors
    #[arg(long)]
    pub strict: bool,

    /// Print nothing when there are no findings
    #[arg(short = 'q', long)]
    pub quiet: bool,

    /// Skip the per-finding tables; print only the summary box
    #[arg(long)]
    pub brief: bool,

    /// Plain one-line-per-finding output for LLMs / coding agents (implies --no-color)
    #[arg(long)]
    pub agent: bool,

    /// Break the elapsed time down by phase (walk, parse, checks, fixes, report)
    #[arg(long)]
    pub timings: bool,

    /// Disable colours (NO_COLOR is honoured as well)
    #[arg(long = "no-color")]
    pub no_color: bool,
}

fn parse_threshold(s: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("`{s}` is not a number"))?;
    if (0.0..=1.0).contains(&v) {
        Ok(v)
    } else {
        Err("threshold must be between 0 and 1".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subcategory_flags() {
        let c = Cli::try_parse_from(["tidy", "-d", "src"]).unwrap();
        assert_eq!(c.dup, Some(vec!["all".to_string()]));
        assert_eq!(c.paths, vec![PathBuf::from("src")]);
        let c = Cli::try_parse_from(["tidy", "-d=props,blocks", "-u", "--dry"]).unwrap();
        assert_eq!(c.dup.unwrap(), vec!["props", "blocks"]);
        assert!(c.use_.is_some() && c.move_.is_none() && c.dry);
        assert_eq!(c.paths, vec![PathBuf::from(".")]);
        assert!(Cli::try_parse_from(["tidy", "-d=nope"]).is_err());
        assert!(Cli::try_parse_from(["tidy", "--threshold", "2"]).is_err());
    }

    #[test]
    fn brief_flag() {
        let c = Cli::try_parse_from(["tidy", "--brief", "-q", "src"]).unwrap();
        assert!(c.brief && c.quiet && !c.dry);
        assert!(!Cli::try_parse_from(["tidy"]).unwrap().brief);
    }
}

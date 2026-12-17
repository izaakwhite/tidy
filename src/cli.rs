use clap::Parser;
use clap::builder::PossibleValuesParser;
use std::path::PathBuf;

pub const MOVE_SUBS: &[&str] = &["inline", "style-block", "important"];
pub const USE_SUBS: &[&str] = &["exact", "partial"];
pub const DUP_SUBS: &[&str] = &["classes", "selectors", "blocks", "props", "partial", "conflict"];

const AFTER_HELP: &str = "\
\x1b[1mCATEGORIES\x1b[0m (bare flag = every subcategory; no category flag = run everything)
  -d, --duplicate[=classes,selectors,blocks,props,partial,conflict]
        classes    same class token repeated in one class attribute     (safe fix)
        selectors  same selector (+ @media context) defined more than once
        blocks     different selectors with identical declarations -> combine them
        props      same property twice in one rule (redundant / overridden)
                   identical duplicates: safe fix (the earlier copy is removed)
        partial    rules sharing >= 3 declarations above --threshold
        conflict   classes on one element that set the same thing: Tailwind
                   utilities of one family (p-2 p-4), or stylesheet classes
                   setting one property differently (modifiers exempt)
  -u, --use[=exact,partial]
        exact      inline style identical to an existing .class    (suggested fix)
        partial    inline style contains / closely resembles a .class
  -m, --move[=inline,style-block,important]
        inline       inline style with no matching class -> move to a stylesheet
        style-block  <style> block in .html/.php/.erb/.hbs/.twig -> move to a stylesheet
        important    stylesheet !important fighting an inline style on the same
                     element (or inline !important vs a class): keep it in one place

\x1b[1mFIXES\x1b[0m
  Safe fixes cannot change rendering and are applied on every run, --staged
  included; -n/--dry is the only way to write nothing. Suggested (unsafe) fixes,
  such as swapping an inline style for a class, are applied only with -U.
  With --staged, fixed files are re-staged; partially staged files are skipped.

\x1b[1mEXAMPLES\x1b[0m
  tidy                          scan the current directory, apply safe fixes
  tidy -n                       report only, change nothing (--dry)
  tidy -d src                   only duplicate checks, on ./src
  tidy -nd=props,blocks         only two duplicate subcategories, report only
  tidy -u=exact -m src/pages    'should use' exact matches + all 'should move'
  tidy -mud -n                  all three categories (same as no category flag)
  tidy -r 0.6 -d=partial        lower the similarity threshold
  tidy -e '*.min.css' -e 'vendor/**'
  tidy -sq                      pre-commit: findings touching staged files, safe
                                fixes applied and re-staged, silent when clean
  tidy -U                       also apply suggested (unsafe) fixes
  tidy -nt                      compact tables instead of one box per finding
  tidy -nb                      counts only: the summary box, no per-finding boxes
  tidy -na                      one plain line per finding with a concrete fix, for AI agents
  tidy -ab                      SUMMARY line + `count category/sub=N` lines
  tidy --update                 update tidy to the latest GitHub release (-n: only check)

\x1b[1mAGENT FORMAT\x1b[0m (-a/--agent: no colour, no tables, sorted by file then line)
  <ERROR|WARN> <category>/<sub> <path:line>[,<path:line>...] | <what is wrong> | fix: <action>
  ...
  SUMMARY errors=N warnings=N files=N fixable=N suggested=N applied=N time_ms=T
  (or, when clean: SUMMARY clean files=N time_ms=T; --timings adds a `timing walk=..ms ...` line)

\x1b[1mEXIT CODES\x1b[0m
  0  clean (or warnings only, or every error was fixed)
  1  errors remain (or any finding with --strict)
  2  usage / IO / network error

tidy checks CSS reusability only - pair it with your own linter/formatter.";

/// tidy - find duplicated / excessive CSS and inline styles that should reuse classes.
#[derive(Parser, Debug)]
#[command(name = "tidy", version, about, after_help = AFTER_HELP)]
pub struct Cli {
    /// Files or directories to scan. Given files limit what is *reported*;
    /// the whole repository is still indexed for cross-file matches.
    #[arg(value_name = "PATH", default_value = ".")]
    pub paths: Vec<PathBuf>,

    /// Report only; never rewrite files (with --update: only check)
    #[arg(short = 'n', long)]
    pub dry: bool,

    /// "Should move" checks [subs: inline, style-block, important]
    #[arg(
        short = 'm', long = "move", value_name = "SUBS",
        num_args = 0..=1, require_equals = true, value_delimiter = ',',
        default_missing_value = "all",
        value_parser = PossibleValuesParser::new(["all", "inline", "style-block", "important"]),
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

    /// Duplicate styling checks [subs: classes, selectors, blocks, props, partial, conflict]
    #[arg(
        short = 'd', long = "duplicate", value_name = "SUBS",
        num_args = 0..=1, require_equals = true, value_delimiter = ',',
        default_missing_value = "all",
        value_parser = PossibleValuesParser::new(["all", "classes", "selectors", "blocks", "props", "partial", "conflict"]),
        hide_possible_values = true,
    )]
    pub dup: Option<Vec<String>>,

    /// Similarity ratio (0-1, Jaccard) required for partial matches
    #[arg(short = 'r', long, value_name = "0-1", default_value_t = 0.75, value_parser = parse_threshold)]
    pub threshold: f64,

    /// Minimum declarations for duplicate blocks / partial matches
    #[arg(short = 'k', long = "min-decls", value_name = "N", default_value_t = 2)]
    pub min_decls: usize,

    /// MUI theme spacing unit in px: sx `p: 2` means 2 x PX
    #[arg(long = "sx-spacing", value_name = "PX", default_value_t = crate::markup::DEFAULT_SX_SPACING, value_parser = parse_sx_spacing)]
    pub sx_spacing: f64,
    #[arg(
        long = "tw-prefix",
        value_name = "P",
        help = "Tailwind class prefix for duplicate/conflict (`tw-`, or `tw:` for v4)"
    )]
    pub tw_prefix: Option<String>,

    /// Glob to exclude (gitignore syntax, repeatable)
    #[arg(short = 'e', long, value_name = "GLOB")]
    pub exclude: Vec<String>,

    /// Pre-commit mode: only report findings that touch files staged in git;
    /// safe fixes are applied and the fixed files re-staged
    #[arg(short = 's', long)]
    pub staged: bool,

    /// Accepted for compatibility; --staged now applies safe fixes by itself
    #[arg(long, hide = true)]
    pub fix: bool,

    /// Also apply suggested fixes that may change rendering (use/exact)
    #[arg(short = 'U', long = "unsafe-fixes")]
    pub unsafe_fixes: bool,

    /// Exit 1 on warnings too, not just errors
    #[arg(short = 'S', long)]
    pub strict: bool,

    /// Print nothing when there are no findings
    #[arg(short = 'q', long)]
    pub quiet: bool,

    /// Skip the per-finding boxes; print only the summary box
    #[arg(short = 'b', long)]
    pub brief: bool,

    /// Compact table per section instead of one box per finding
    #[arg(short = 't', long)]
    pub table: bool,

    /// Plain one-line-per-finding output for LLMs / coding agents (implies --no-color)
    #[arg(short = 'a', long)]
    pub agent: bool,

    /// Break the elapsed time down by phase (walk, parse, checks, fixes, report)
    #[arg(short = 'T', long)]
    pub timings: bool,

    /// Disable colours (NO_COLOR is honoured as well)
    #[arg(short = 'C', long = "no-color")]
    pub no_color: bool,

    /// Update tidy to the latest GitHub release (with -n/--dry: only check)
    #[arg(long)]
    pub update: bool,
}

fn parse_threshold(s: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("`{s}` is not a number"))?;
    if (0.0..=1.0).contains(&v) {
        Ok(v)
    } else {
        Err("threshold must be between 0 and 1".into())
    }
}

fn parse_sx_spacing(s: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("`{s}` is not a number"))?;
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err("sx spacing must be a positive number of px".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    fn parse(args: &[&str]) -> Cli {
        let mut v = vec!["tidy"];
        v.extend_from_slice(args);
        Cli::try_parse_from(v).unwrap_or_else(|e| panic!("{args:?}: {e}"))
    }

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

    #[test]
    fn short_flags_combine() {
        let c = parse(&["-nq"]);
        assert!(c.dry && c.quiet);
        let c = parse(&["-sq"]);
        assert!(c.staged && c.quiet && !c.dry);
        let c = parse(&["-nab"]);
        assert!(c.dry && c.agent && c.brief);
        let c = parse(&["-STtUC"]);
        assert!(c.strict && c.timings && c.table && c.unsafe_fixes && c.no_color);
        let c = parse(&["-r", "0.5", "-k", "3", "-e", "a/**", "-e", "*.min.css"]);
        assert_eq!((c.threshold, c.min_decls), (0.5, 3));
        assert_eq!(c.exclude, vec!["a/**", "*.min.css"]);
        let all = Some(vec!["all".to_string()]);
        // Category shorts are separate flags when combined, never a value.
        let c = parse(&["-mud"]);
        assert!(c.move_ == all && c.use_ == all && c.dup == all);
        let c = parse(&["-nd"]);
        assert!(c.dry && c.dup == all);
        let c = parse(&["-dn", "src"]);
        assert!(c.dry && c.dup == all && c.paths == vec![PathBuf::from("src")]);
        let c = parse(&["-nd=props"]);
        assert!(c.dry && c.dup == Some(vec!["props".to_string()]));
        let v = Cli::try_parse_from(["tidy", "-V"]).unwrap_err();
        assert_eq!(v.kind(), clap::error::ErrorKind::DisplayVersion);
    }

    #[test]
    fn help_lists_every_short() {
        let help = Cli::command().render_help().to_string();
        for (s, l) in [
            ("-n", "--dry"),
            ("-m", "--move"),
            ("-u", "--use"),
            ("-d", "--duplicate"),
            ("-r", "--threshold"),
            ("-k", "--min-decls"),
            ("-e", "--exclude"),
            ("-s", "--staged"),
            ("-U", "--unsafe-fixes"),
            ("-S", "--strict"),
            ("-q", "--quiet"),
            ("-b", "--brief"),
            ("-t", "--table"),
            ("-a", "--agent"),
            ("-T", "--timings"),
            ("-C", "--no-color"),
            ("-h", "--help"),
            ("-V", "--version"),
        ] {
            assert!(help.contains(&format!("{s}, {l}")), "help is missing `{s}, {l}`:\n{help}");
        }
        assert!(help.contains("--update") && !help.contains("--fix "));
    }

    #[test]
    fn sx_spacing_flag() {
        assert_eq!(parse(&[]).sx_spacing, 8.0);
        assert_eq!(parse(&["--sx-spacing", "4"]).sx_spacing, 4.0);
        assert_eq!(parse(&["--sx-spacing=10"]).sx_spacing, 10.0);
        assert!(Cli::try_parse_from(["tidy", "--sx-spacing", "0"]).is_err());
        assert!(Cli::try_parse_from(["tidy", "--sx-spacing", "x"]).is_err());
    }
}

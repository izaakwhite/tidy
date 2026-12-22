use crate::check_name::CheckName;
use crate::cli::Cli;
use clap::ArgMatches;
use clap::parser::ValueSource;
use ignore::overrides::{Override, OverrideBuilder};
use std::path::{Component, Path, PathBuf};
use toml::Value;

pub const FILE_NAME: &str = "tidy.toml";

#[derive(Debug, Default)]
pub struct Config {
    pub dir: PathBuf,
    file: PathBuf,
    exclude: Vec<String>,
    threshold: Option<f64>,
    min_decls: Option<usize>,
    sx_spacing: Option<f64>,
    tw_prefix: Option<String>,
    strict: bool,
    unsafe_fixes: bool,
    pub disable: Vec<CheckName>,
}

pub struct Excluder {
    dir: PathBuf,
    globs: Override,
}

pub fn repo_root(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors().find(|d| d.join(".git").exists()).map(Path::to_path_buf)
}

pub fn discover(cwd: &Path) -> Result<Option<Config>, String> {
    for dir in cwd.ancestors() {
        let file = dir.join(FILE_NAME);
        if file.is_file() {
            let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            return Config::parse(&file, &text).map(Some);
        }
        if dir.join(".git").exists() {
            break;
        }
    }
    Ok(None)
}

fn string(v: &Value) -> Result<String, String> {
    v.as_str().map(str::to_string).ok_or_else(|| "expected a string".into())
}

fn strings(v: &Value) -> Result<Vec<String>, String> {
    let items = v.as_array().ok_or("expected a list of strings")?;
    items.iter().map(string).collect()
}

fn boolean(v: &Value) -> Result<bool, String> {
    v.as_bool().ok_or_else(|| "expected true or false".into())
}

fn number(v: &Value) -> Result<f64, String> {
    v.as_float()
        .or_else(|| v.as_integer().map(|i| i as f64))
        .ok_or_else(|| "expected a number".into())
}

fn threshold(v: &Value) -> Result<f64, String> {
    let n = number(v)?;
    if (0.0..=1.0).contains(&n) { Ok(n) } else { Err("must be between 0 and 1".into()) }
}

fn sx_spacing(v: &Value) -> Result<f64, String> {
    let n = number(v)?;
    if n.is_finite() && n > 0.0 { Ok(n) } else { Err("must be a positive number of px".into()) }
}

fn min_decls(v: &Value) -> Result<usize, String> {
    let n = v.as_integer().ok_or("expected a whole number")?;
    usize::try_from(n).map_err(|_| "must be 0 or more".into())
}

fn checks(v: &Value) -> Result<Vec<CheckName>, String> {
    strings(v)?
        .iter()
        .map(|s| CheckName::parse(s).ok_or_else(|| format!("unknown check `{s}`")))
        .collect()
}

fn explicit(matches: &ArgMatches, id: &str) -> bool {
    matches.value_source(id) == Some(ValueSource::CommandLine)
}

impl Config {
    fn parse(file: &Path, text: &str) -> Result<Config, String> {
        let shown = crate::walk::rel(file);
        let table: toml::Table = text.parse().map_err(|e| format!("{shown}: {e}"))?;
        let mut config = Config {
            dir: file.parent().unwrap_or(Path::new(".")).to_path_buf(),
            file: file.to_path_buf(),
            ..Default::default()
        };
        for (key, value) in &table {
            config.set(key, value).map_err(|e| format!("{shown}: {key}: {e}"))?;
        }
        Ok(config)
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        match key {
            "exclude" => self.exclude = strings(value)?,
            "threshold" => self.threshold = Some(threshold(value)?),
            "min-decls" => self.min_decls = Some(min_decls(value)?),
            "sx-spacing" => self.sx_spacing = Some(sx_spacing(value)?),
            "tw-prefix" => self.tw_prefix = Some(string(value)?),
            "strict" => self.strict = boolean(value)?,
            "unsafe-fixes" => self.unsafe_fixes = boolean(value)?,
            "disable" => self.disable = checks(value)?,
            _ => return Err("unknown key".into()),
        }
        Ok(())
    }

    pub fn apply(&self, cli: &mut Cli, matches: &ArgMatches) {
        if let Some(v) = self.threshold.filter(|_| !explicit(matches, "threshold")) {
            cli.threshold = v;
        }
        if let Some(v) = self.min_decls.filter(|_| !explicit(matches, "min_decls")) {
            cli.min_decls = v;
        }
        if let Some(v) = self.sx_spacing.filter(|_| !explicit(matches, "sx_spacing")) {
            cli.sx_spacing = v;
        }
        if cli.tw_prefix.is_none() {
            cli.tw_prefix.clone_from(&self.tw_prefix);
        }
        cli.strict |= self.strict;
        cli.unsafe_fixes |= self.unsafe_fixes;
    }

    pub fn excluder(&self) -> Result<Excluder, String> {
        let dir = canonical(&self.dir);
        let error = |e: ignore::Error| format!("{}: exclude: {e}", crate::walk::rel(&self.file));
        let mut builder = OverrideBuilder::new(&dir);
        for glob in &self.exclude {
            builder.add(&format!("!{glob}")).map_err(error)?;
        }
        let globs = builder.build().map_err(error)?;
        Ok(Excluder { dir, globs })
    }
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| crate::walk::absolute(p))
}

impl Excluder {
    pub fn excludes(&self, path: &Path) -> bool {
        let real = canonical(path);
        let Ok(rel) = real.strip_prefix(&self.dir) else { return false };
        let parts: Vec<Component> = rel.components().collect();
        let mut prefix = PathBuf::new();
        parts.iter().enumerate().any(|(i, part)| {
            prefix.push(part);
            self.globs.matched(&prefix, i + 1 < parts.len()).is_ignore()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config, String> {
        Config::parse(Path::new("tidy.toml"), text)
    }

    #[test]
    fn reads_every_key() {
        let c = parse(
            "exclude=['v/**']\nthreshold=1\nmin-decls=3\nsx-spacing=4\ntw-prefix='tw-'\nstrict=true\nunsafe-fixes=true\ndisable=['move','duplicate/partial']",
        )
        .unwrap();
        assert_eq!((c.threshold, c.min_decls, c.sx_spacing), (Some(1.0), Some(3), Some(4.0)));
        assert_eq!(c.tw_prefix.as_deref(), Some("tw-"));
        assert!(c.strict && c.unsafe_fixes && c.disable.len() == 2);
        assert_eq!(c.exclude, vec!["v/**"]);
    }

    #[test]
    fn errors_name_the_file_and_key() {
        for (text, key) in [
            ("nope = 1", "nope"),
            ("threshold = 2", "threshold"),
            ("min-decls = -1", "min-decls"),
            ("sx-spacing = 0", "sx-spacing"),
            ("strict = 'yes'", "strict"),
            ("exclude = 'a'", "exclude"),
            ("disable = ['move/nope']", "disable"),
        ] {
            let e = parse(text).unwrap_err();
            assert!(e.starts_with(&format!("tidy.toml: {key}: ")), "{e}");
        }
        assert!(parse("= broken").unwrap_err().starts_with("tidy.toml: "));
    }
}

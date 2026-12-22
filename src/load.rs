use crate::checks::Project;
use crate::css::{self, Rule};
use crate::markup::{self, Markup};
use crate::walk::{self, Kind};
use crate::generated;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Options {
    pub sx_spacing: f64,
    pub include_generated: bool,
}

enum Loaded {
    Generated,
    Unreadable(std::io::Error),
    Style(Vec<Rule>, String),
    Markup(Box<Markup>),
}

pub fn load(files: &[(PathBuf, Kind)], options: &Options) -> (Project, usize) {
    let mut project = Project::default();
    let mut skipped = 0;
    for ((path, _), loaded) in files.iter().zip(read_in_parallel(files, options)) {
        match loaded {
            Loaded::Generated => skipped += 1,
            Loaded::Unreadable(e) => eprintln!("tidy: warning: skipping {}: {e}", walk::rel(path)),
            Loaded::Style(rules, src) => {
                project.rules.extend(rules);
                project.styles.insert(path.clone(), src);
            }
            Loaded::Markup(m) => {
                for b in &m.blocks {
                    project.rules.extend(b.rules.iter().cloned());
                }
                project.markups.push(*m);
            }
        }
    }
    (project, skipped)
}

fn read_in_parallel(files: &[(PathBuf, Kind)], options: &Options) -> Vec<Loaded> {
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).min(files.len());
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some((path, kind)) = files.get(index) else { return done };
            done.push((index, read_one(path, *kind, options)));
        }
    };
    let mut all: Vec<(usize, Loaded)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers).map(|_| s.spawn(work)).collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .collect()
    });
    all.sort_by_key(|(index, _)| *index);
    all.into_iter().map(|(_, loaded)| loaded).collect()
}

fn read_one(path: &Path, kind: Kind, options: &Options) -> Loaded {
    let skip_generated = !options.include_generated;
    if skip_generated && generated::has_minified_name(path) {
        return Loaded::Generated;
    }
    let src = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => return Loaded::Unreadable(e),
    };
    if skip_generated && generated::has_minified_content(path, &src) {
        return Loaded::Generated;
    }
    match kind {
        Kind::Style(syntax) => Loaded::Style(css::parse(&src, path, 1, syntax), src),
        Kind::Markup(mk) => Loaded::Markup(Box::new(markup::extract_with(path, src, mk, options.sx_spacing))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::Syntax;

    #[test]
    fn parallel_loading_keeps_file_order() {
        let dir = std::env::temp_dir().join(format!("tidy-load-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<(PathBuf, Kind)> = (0..200)
            .map(|i| {
                let path = dir.join(format!("f{i:03}.css"));
                std::fs::write(&path, format!(".c{i} {{ a: 1 }}\n")).unwrap();
                (path, Kind::Style(Syntax::from_ext("css").unwrap()))
            })
            .collect();
        let (project, skipped) = load(&files, &Options { sx_spacing: 8.0, include_generated: false });
        let selectors: Vec<&str> = project.rules.iter().map(|r| r.selector.as_str()).collect();
        let expected: Vec<String> = (0..200).map(|i| format!(".c{i}")).collect();
        assert_eq!(selectors, expected);
        assert_eq!(skipped, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

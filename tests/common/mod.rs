use std::path::PathBuf;
use std::process::Command;

pub struct Repo(PathBuf);

pub fn repo(name: &str, files: &[(&str, &str)]) -> Repo {
    let dir = std::env::temp_dir().join(format!("tidy-it-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let repo = Repo(dir);
    for (file, src) in files {
        repo.write(file, src);
    }
    repo.git(&["init", "-q"]);
    repo.git(&["config", "user.email", "t@example.com"]);
    repo.git(&["config", "user.name", "t"]);
    repo.git(&["config", "core.autocrlf", "false"]);
    repo.git(&["add", "."]);
    repo
}

#[allow(dead_code)]
impl Repo {
    pub fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }

    pub fn write(&self, file: &str, src: &str) {
        let path = self.path(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, src).unwrap();
    }

    pub fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.path(file)).unwrap()
    }

    pub fn git(&self, args: &[&str]) {
        self.git_in(".", args);
    }

    pub fn git_in(&self, dir: &str, args: &[&str]) {
        let out = Command::new("git").arg("-C").arg(self.path(dir)).args(args).output().expect("git runs");
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    pub fn tidy(&self, args: &[&str]) -> (i32, String, String) {
        self.tidy_in(".", args)
    }

    pub fn tidy_in(&self, dir: &str, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_tidy")).current_dir(self.path(dir)).args(args).output().unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

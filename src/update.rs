//! `--update`: replace the running binary with the latest GitHub release.
//!
//! This is the only code path that touches the network, and it does so through
//! the system's own tools (`curl`, else PowerShell on Windows or `wget`
//! elsewhere), so tidy itself carries no HTTP or TLS stack. Archives are
//! checked against the release's `.sha256` file before anything is replaced.

use colored::Colorize;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;

const REPO_URL: &str = "https://github.com/izaakwhite/tidy";
const LATEST_URL: &str = "https://github.com/izaakwhite/tidy/releases/latest";
const RELEASES_URL: &str = "https://github.com/izaakwhite/tidy/releases";
/// Target triple this binary was built for (set by `build.rs`).
pub const TARGET: &str = env!("TIDY_TARGET");
const CURRENT: &str = env!("CARGO_PKG_VERSION");

// ------------------------------------------------------------------ pure helpers

static VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(0|[1-9]\d{0,8})\.(0|[1-9]\d{0,8})\.(0|[1-9]\d{0,8})$").unwrap());

/// `(major, minor, patch)` of a strict `X.Y.Z` version (no `v`, no suffix).
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let c = VERSION.captures(v)?;
    Some((c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?))
}

/// Whether `latest` is newer than `current`.
pub fn is_newer(current: &str, latest: &str) -> bool {
    matches!((parse_version(current), parse_version(latest)), (Some(c), Some(l)) if l > c)
}

/// The version from the URL `/releases/latest` redirects to
/// (`…/releases/tag/v1.2.3`), validated strictly so it is safe to put in a
/// path or URL.
pub fn version_from_url(url: &str) -> Option<String> {
    let tag = url.trim().strip_prefix(RELEASES_URL)?.strip_prefix("/tag/")?;
    let v = tag.strip_prefix('v')?;
    parse_version(v).map(|_| v.to_string())
}

/// Release archive name, as the release workflow packages it:
/// `tidy-v0.2.0-x86_64-pc-windows-msvc.zip`.
pub fn asset_name(version: &str, target: &str) -> String {
    let ext = if target.contains("windows") { "zip" } else { "tar.gz" };
    format!("tidy-v{version}-{target}.{ext}")
}

/// The expected digest for `name` from a `sha256sum` / `shasum -a 256` file
/// (`<hex>  <name>`, or `<hex> *<name>` in binary mode). A lone hash on one
/// line is accepted too.
pub fn parse_sha256(text: &str, name: &str) -> Option<String> {
    let is_hex = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let mut lone = None;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), file) = (parts.next(), parts.next()) else { continue };
        if !is_hex(hash) {
            continue;
        }
        match file {
            Some(f) => {
                let f = f.trim_start_matches('*');
                let base = f.rsplit(['/', '\\']).next().unwrap_or(f);
                if base == name {
                    return Some(hash.to_ascii_lowercase());
                }
            }
            None => lone = Some(hash.to_ascii_lowercase()),
        }
    }
    lone
}

/// Whether `exe` was installed by npm / yarn / pnpm.
pub fn npm_installed(exe: &Path) -> bool {
    // Split on both separators: a Windows-style path must be recognised on any OS
    // (and Path::components only splits on '/' off Windows).
    exe.to_string_lossy()
        .split(['/', '\\'])
        .any(|c| c.eq_ignore_ascii_case("node_modules"))
}

/// Whether `exe` lives in cargo's bin directory (installed with `cargo install`).
pub fn cargo_installed(exe: &Path, cargo_home: Option<&Path>, home: Option<&Path>) -> bool {
    let dirs = [cargo_home.map(|c| c.join("bin")), home.map(|h| h.join(".cargo").join("bin"))];
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let Some(parent) = exe.parent().map(canon) else { return false };
    dirs.iter().flatten().any(|d| canon(d) == parent)
}

// ------------------------------------------------------------------ tools

/// A program on `PATH`, honouring the Windows executable suffix.
fn find_program(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&path).map(|d| d.join(&file)).find(|p| p.is_file())
}

#[derive(Debug)]
enum Fetcher {
    Curl(PathBuf),
    PowerShell(PathBuf),
    Wget(PathBuf),
}

fn fetcher() -> Result<Fetcher, String> {
    if let Some(p) = find_program("curl") {
        return Ok(Fetcher::Curl(p));
    }
    if cfg!(windows) {
        if let Some(p) = find_program("powershell").or_else(|| find_program("pwsh")) {
            return Ok(Fetcher::PowerShell(p));
        }
    } else if let Some(p) = find_program("wget") {
        return Ok(Fetcher::Wget(p));
    }
    let tools = if cfg!(windows) { "curl or PowerShell" } else { "curl or wget" };
    Err(format!(
        "update failed: {tools} is needed to download releases; download tidy-v<version>-{TARGET} manually from {RELEASES_URL}"
    ))
}

fn run_tool(mut cmd: Command, what: &str) -> Result<String, String> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("update failed: could not run {program}: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let err = err.trim();
        return Err(format!(
            "update failed: {what}{} (check your network connection, or download from {RELEASES_URL})",
            if err.is_empty() { String::new() } else { format!(": {err}") }
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

const CURL_SAFE: &[&str] = &["--proto", "=https", "--tlsv1.2", "--retry", "2", "--connect-timeout", "15"];

/// PowerShell reads its inputs from environment variables, so nothing is
/// interpolated into the script text.
const PS_PRELUDE: &str = "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; \
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; ";

fn powershell(p: &Path, script: &str) -> Command {
    let mut cmd = Command::new(p);
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", &format!("{PS_PRELUDE}{script}")]);
    cmd
}

impl Fetcher {
    /// The URL `/releases/latest` redirects to.
    fn latest_url(&self) -> Result<String, String> {
        let what = "could not look up the latest release";
        match self {
            Fetcher::Curl(p) => {
                let mut cmd = Command::new(p);
                let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
                cmd.args(["-fsSLI", "-o", null, "-w", "%{url_effective}", "--max-time", "30"])
                    .args(CURL_SAFE)
                    .arg(LATEST_URL);
                run_tool(cmd, what)
            }
            Fetcher::PowerShell(p) => {
                let mut cmd = powershell(
                    p,
                    "$r = Invoke-WebRequest -UseBasicParsing -Method Head -Uri $env:TIDY_URL; \
                     if ($r.BaseResponse.ResponseUri) { $r.BaseResponse.ResponseUri.AbsoluteUri } \
                     else { $r.BaseResponse.RequestMessage.RequestUri.AbsoluteUri }",
                );
                cmd.env("TIDY_URL", LATEST_URL);
                run_tool(cmd, what)
            }
            Fetcher::Wget(p) => {
                // wget prints the response headers (with each redirect's
                // Location) on stderr; the last tag URL is the answer.
                let out = Command::new(p)
                    .args(["-S", "--spider", "--max-redirect=5", "-T", "30", LATEST_URL])
                    .stdin(Stdio::null())
                    .output()
                    .map_err(|e| format!("update failed: could not run wget: {e}"))?;
                let text = String::from_utf8_lossy(&out.stderr);
                text.lines()
                    .filter_map(|l| {
                        let l = l.trim();
                        l.strip_prefix("Location:").or_else(|| l.strip_prefix("location:"))
                    })
                    .map(|l| l.trim().to_string())
                    .rfind(|l| l.contains("/releases/tag/"))
                    .ok_or_else(|| format!("update failed: {what} (check your network connection)"))
            }
        }
    }

    /// Download `url` to `dest`.
    fn download(&self, url: &str, dest: &Path, progress: bool) -> Result<(), String> {
        let what = format!("could not download {url}");
        let cmd = match self {
            Fetcher::Curl(p) => {
                let mut cmd = Command::new(p);
                cmd.args([if progress { "-fSL#" } else { "-fsSL" }, "--max-time", "300"])
                    .args(CURL_SAFE)
                    .arg("-o")
                    .arg(dest)
                    .arg(url);
                if progress {
                    cmd.stderr(Stdio::inherit());
                }
                cmd
            }
            Fetcher::PowerShell(p) => {
                let mut cmd =
                    powershell(p, "Invoke-WebRequest -UseBasicParsing -Uri $env:TIDY_URL -OutFile $env:TIDY_OUT");
                cmd.env("TIDY_URL", url).env("TIDY_OUT", dest);
                cmd
            }
            Fetcher::Wget(p) => {
                let mut cmd = Command::new(p);
                cmd.args(["-q", "-T", "60", "-O"]).arg(dest).arg(url);
                cmd
            }
        };
        run_tool(cmd, &what).map(|_| ())
    }
}

// ------------------------------------------------------------------ update

/// A temporary directory removed on drop, also when the update fails.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let dir = std::env::temp_dir().join(format!("tidy-update-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| format!("update failed: creating {}: {e}", dir.display()))?;
        Ok(TempDir(dir))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sha256_hex(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("update failed: reading {}: {e}", path.display()))?;
    Ok(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

/// Check for (and unless `check_only`, install) the latest release.
pub fn run(check_only: bool) -> Result<(), String> {
    let exe = std::env::current_exe().ok();
    if exe.as_deref().is_some_and(npm_installed) {
        println!(
            "tidy v{CURRENT} was installed via npm, update with: npm i -D @izaakwhite/tidy@latest (or the yarn/pnpm equivalent)"
        );
        return Ok(());
    }
    let fetch = fetcher()?;
    let url = fetch.latest_url()?;
    let latest = version_from_url(&url)
        .ok_or_else(|| format!("update failed: unexpected release URL `{}`; see {RELEASES_URL}", url.trim()))?;
    println!("current version: v{CURRENT}");
    println!("latest version:  v{latest}");
    if !is_newer(CURRENT, &latest) {
        println!("{}", "tidy is already up to date".green().bold());
        return Ok(());
    }
    if check_only {
        println!("{}", format!("update available: v{CURRENT} → v{latest} (run tidy --update)").yellow().bold());
        return Ok(());
    }
    if let Some(exe) = &exe {
        let cargo_home = std::env::var_os("CARGO_HOME").map(PathBuf::from);
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
        if cargo_installed(exe, cargo_home.as_deref(), home.as_deref()) {
            println!("{}", format!("note: installed with cargo; `cargo install --git {REPO_URL}` also works").dimmed());
        }
    }

    // On Windows prefer the bundled bsdtar (reads zip) over e.g. Git's GNU tar.
    let system_tar = std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32").join("tar.exe"))
        .filter(|p| cfg!(windows) && p.is_file());
    let tar = system_tar.or_else(|| find_program("tar")).ok_or_else(|| {
        format!("update failed: `tar` is needed to unpack the release; download it manually from {RELEASES_URL}")
    })?;
    let tmp = TempDir::new()?;
    let name = asset_name(&latest, TARGET);
    let base = format!("{RELEASES_URL}/download/v{latest}/{name}");
    let archive = tmp.0.join(&name);
    let sums = tmp.0.join(format!("{name}.sha256"));
    fetch.download(&format!("{base}.sha256"), &sums, false)?;
    fetch.download(&base, &archive, std::io::stderr().is_terminal())?;

    let sums_text = std::fs::read_to_string(&sums).map_err(|e| format!("update failed: reading checksum: {e}"))?;
    let expected = parse_sha256(&sums_text, &name).ok_or("update failed: the release's .sha256 file has no checksum")?;
    let actual = sha256_hex(&archive)?;
    if actual != expected {
        return Err(format!(
            "update failed: checksum mismatch for {name} (expected {expected}, got {actual}); nothing was changed"
        ));
    }

    let out = Command::new(&tar)
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&tmp.0)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("update failed: could not run tar: {e}"))?;
    if !out.status.success() {
        return Err(format!("update failed: unpacking {name}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let bin = tmp.0.join(format!("tidy-v{latest}-{TARGET}")).join(format!("tidy{}", std::env::consts::EXE_SUFFIX));
    if !bin.is_file() {
        return Err(format!("update failed: {name} does not contain {}", bin.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("update failed: chmod {}: {e}", bin.display()))?;
    }
    self_replace::self_replace(&bin).map_err(|e| format!("update failed: replacing the running binary: {e}"))?;
    println!("{}", format!("updated v{CURRENT} → v{latest}").green().bold());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_from_redirect_url() {
        let ok = |u: &str| version_from_url(u);
        assert_eq!(ok("https://github.com/izaakwhite/tidy/releases/tag/v0.2.0"), Some("0.2.0".into()));
        assert_eq!(ok("https://github.com/izaakwhite/tidy/releases/tag/v10.20.30\r\n"), Some("10.20.30".into()));
        for bad in [
            "https://github.com/izaakwhite/tidy/releases/tag/v1.2.3;rm -rf ~",
            "https://github.com/izaakwhite/tidy/releases/tag/v1.2.3/../../x",
            "https://github.com/izaakwhite/tidy/releases/tag/v1.2.3 && echo",
            "https://github.com/izaakwhite/tidy/releases/tag/1.2.3",
            "https://github.com/izaakwhite/tidy/releases/tag/v1.2",
            "https://github.com/izaakwhite/tidy/releases/tag/v1.2.3-rc1",
            "https://github.com/izaakwhite/tidy/releases/tag/v01.2.3",
            "https://github.com/izaakwhite/tidy/releases",
            "https://github.com/izaakwhite/tidy/releases/latest",
            "https://evil.example/izaakwhite/tidy/releases/tag/v1.2.3",
            "",
        ] {
            assert_eq!(ok(bad), None, "{bad}");
        }
    }

    #[test]
    fn version_comparison() {
        assert!(is_newer("0.1.0", "0.2.0"));
        assert!(is_newer("0.2.0", "0.10.0"));
        assert!(is_newer("0.9.9", "1.0.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.3.0", "0.2.0"));
        assert!(!is_newer("0.2.0", "junk"));
    }

    #[test]
    fn asset_names_follow_the_release_workflow() {
        assert_eq!(asset_name("0.2.0", "x86_64-pc-windows-msvc"), "tidy-v0.2.0-x86_64-pc-windows-msvc.zip");
        assert_eq!(asset_name("0.2.0", "x86_64-unknown-linux-gnu"), "tidy-v0.2.0-x86_64-unknown-linux-gnu.tar.gz");
        assert_eq!(asset_name("0.2.0", "x86_64-unknown-linux-musl"), "tidy-v0.2.0-x86_64-unknown-linux-musl.tar.gz");
        assert!(!TARGET.is_empty() && TARGET.contains('-'), "build.rs sets the target: {TARGET}");
    }

    #[test]
    fn sha256_files() {
        let h = "a".repeat(64);
        let name = "tidy-v0.2.0-x86_64-unknown-linux-gnu.tar.gz";
        // sha256sum and `shasum -a 256` output, text and binary mode.
        assert_eq!(parse_sha256(&format!("{h}  {name}\n"), name), Some(h.clone()));
        assert_eq!(parse_sha256(&format!("{h} *{name}\n"), name), Some(h.clone()));
        assert_eq!(parse_sha256(&format!("{}  dist/{name}", h.to_uppercase()), name), Some(h.clone()));
        let other = "b".repeat(64);
        assert_eq!(parse_sha256(&format!("{other}  other.zip\n{h}  {name}\n"), name), Some(h.clone()));
        assert_eq!(parse_sha256(&format!("{h}\n"), name), Some(h.clone()));
        assert_eq!(parse_sha256(&format!("{other}  other.zip\n"), name), None);
        assert_eq!(parse_sha256("not a hash  x\n", name), None);
    }

    #[test]
    fn install_method_detection() {
        assert!(npm_installed(Path::new("/p/node_modules/@izaakwhite/tidy-linux-x64/bin/tidy")));
        assert!(npm_installed(Path::new(r"C:\p\node_modules\@izaakwhite\tidy-win32-x64\bin\tidy.exe")));
        assert!(!npm_installed(Path::new("/usr/local/bin/tidy")));
        assert!(!npm_installed(Path::new("/opt/not_node_modules/tidy")));
        let home = std::env::temp_dir().join(format!("tidy-home-{}", std::process::id()));
        let bin = home.join(".cargo").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("tidy");
        assert!(cargo_installed(&exe, None, Some(&home)));
        assert!(cargo_installed(&exe, Some(&home.join(".cargo")), None));
        assert!(!cargo_installed(&home.join("tidy"), None, Some(&home)));
        let _ = std::fs::remove_dir_all(&home);
    }
}

//! Updates from the GitHub releases, as in Twin Panel and JustizBeleg: look for one, check it, swap the program file and
//! start the new one. Any older version is put back the same way.

use crate::text::t;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(not(windows))]
use std::process::Stdio;
use std::time::Duration;

/// `https://github.com/<owner>/<repo>`
pub const REPO: &str = env!("CARGO_PKG_REPOSITORY");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Which program this is: the window, or the one for the terminal. Each updates the other with it.
const ME: &str = env!("CARGO_BIN_NAME");
const OTHER: &str = if ME.len() == "platzwart".len() { "platzwart-cli" } else { "platzwart" };
/// The program looks by itself every six hours at most.
const PAUSE: i64 = 6 * 60 * 60;

/// How this program got here.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// a file of the person, which the program replaces itself
    Own,
    Deb,
    Rpm,
}

impl Kind {
    fn of(exe: &Path) -> Kind {
        // where the packages for Linux put the program
        if cfg!(windows) || exe != Path::new("/usr/bin").join(ME) {
            return Kind::Own;
        }
        // Debian can have `rpm` too, but there it knows of no package
        match Command::new("rpm").arg("-qf").arg(exe).output() {
            Ok(o) if o.status.success() => Kind::Rpm,
            _ => Kind::Deb,
        }
    }

    /// The published file with this program in it.
    fn file(self, program: &str) -> &'static str {
        match self {
            Kind::Own if cfg!(windows) && program == "platzwart" => "Platzwart.exe",
            Kind::Own if cfg!(windows) => "platzwart-cli.exe",
            Kind::Own => "Platzwart-Linux-x86_64.tar.gz",
            Kind::Deb => "Platzwart-Linux-amd64.deb",
            Kind::Rpm => "Platzwart-Linux-x86_64.rpm",
        }
    }
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// "sha256:…", which GitHub works out when a file is uploaded
    digest: Option<String>,
}

/// A version that can be installed here.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub date: String,
    /// what is new in it
    pub notes: String,
}

impl Answer {
    fn version(&self) -> String {
        self.tag_name.trim_start_matches('v').into()
    }

    fn file(&self, kind: Kind, program: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == kind.file(program))
    }

    fn release(&self, kind: Kind) -> Option<Release> {
        self.file(kind, ME)?;
        let date = chrono::DateTime::parse_from_rfc3339(&self.published_at);
        Some(Release {
            version: self.version(),
            date: date.map(|d| d.format("%d.%m.%Y").to_string()).unwrap_or_default(),
            notes: written(self.body.as_deref().unwrap_or_default()),
        })
    }
}

/// The part of a release text a person wrote; the list of changes GitHub adds below it is for developers.
fn written(body: &str) -> String {
    let own = |l: &&str| !l.starts_with("## What's Changed") && !l.starts_with("**Full Changelog**");
    body.lines().map(str::trim_end).take_while(own).collect::<Vec<_>>().join("\n").trim().to_string()
}

pub fn due(last: i64, now: i64) -> bool {
    // a last look in the future means the clock was wrong once
    !(0..PAUSE).contains(&(now - last))
}

pub fn newer(version: &str, than: &str) -> bool {
    let parts = |v: &str| -> Option<Vec<u32>> {
        let t: Vec<u32> = v.trim_start_matches('v').split('.').map(|t| t.parse().ok()).collect::<Option<_>>()?;
        (t.len() == 3).then_some(t)
    };
    matches!((parts(version), parts(than)), (Some(a), Some(b)) if a > b)
}

fn get(url: &str, minutes: u64) -> Result<Vec<u8>, String> {
    use ureq::tls::{RootCerts, TlsConfig};
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(minutes * 60)))
        .user_agent(concat!("Platzwart/", env!("CARGO_PKG_VERSION")))
        // the system's certificates, or it fails behind virus scanners that read HTTPS
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into();
    let mut answer = agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(404) => {
            t("Es ist noch keine Version veröffentlicht.", "No version has been published yet.").to_string()
        }
        ureq::Error::StatusCode(403 | 429) => t(
            "GitHub nimmt gerade keine Anfragen an. Bitte später noch einmal versuchen.",
            "GitHub takes no requests at the moment. Please try again later.",
        )
        .into(),
        e => {
            let text = t(
                "Keine Verbindung zu GitHub. Ist der Computer mit dem Internet verbunden?",
                "No connection to GitHub. Is the computer connected to the internet?",
            );
            format!("{text} ({e})")
        }
    })?;
    let data = answer.body_mut().with_config().limit(200 << 20).read_to_vec();
    data.map_err(|e| format!("{} {e}", t("Der Download wurde unterbrochen:", "The download broke off:")))
}

fn github<T: serde::de::DeserializeOwned>(what: &str) -> Result<T, String> {
    let url = format!("{}/{what}", REPO.replace("https://github.com/", "https://api.github.com/repos/"));
    serde_json::from_slice(&get(&url, 1)?)
        .map_err(|e| format!("{} {e}", t("Unerwartete Antwort von GitHub:", "Unexpected answer from GitHub:")))
}

/// The newer version, when there is one.
pub fn look() -> Result<Option<String>, String> {
    let r: Answer = github("releases/latest")?;
    Ok(newer(&r.tag_name, VERSION).then(|| r.version()))
}

/// All versions, the newest first.
pub fn versions() -> Result<Vec<Release>, String> {
    let all: Vec<Answer> = github("releases?per_page=100")?;
    let kind = std::env::current_exe().map_or(Kind::Own, |e| Kind::of(&e));
    Ok(all.iter().filter_map(|a| a.release(kind)).collect())
}

fn with_ending(p: &Path, ending: &str) -> PathBuf {
    let mut n = p.as_os_str().to_owned();
    n.push(ending);
    n.into()
}

fn sum_ok(data: &[u8], digest: Option<&str>) -> bool {
    let is: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
    digest.and_then(|d| d.strip_prefix("sha256:")).is_some_and(|want| want.eq_ignore_ascii_case(&is))
}

/// The other program, when it lies beside this one.
fn beside(exe: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { Kind::Own.file(OTHER) } else { OTHER };
    Some(exe.with_file_name(name)).filter(|p| p.is_file())
}

fn load(file: &Asset) -> Result<Vec<u8>, String> {
    let data = get(&file.browser_download_url, 15)?;
    if sum_ok(&data, file.digest.as_deref()) {
        return Ok(data);
    }
    Err(t(
        "Die geladene Datei ist beschädigt. Es wurde nichts verändert.",
        "The file loaded is damaged. Nothing was changed.",
    )
    .into())
}

/// Loads the version, checks it and puts it in the place of this program, and of the other one if that lies beside it.
/// Returns the file to start.
pub fn install(version: &str) -> Result<PathBuf, String> {
    // asked before the swap: Linux names a replaced program "… (deleted)"
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let kind = Kind::of(&exe);
    let r: Answer = github(&format!("releases/tags/v{version}"))?;
    let file = r.file(kind, ME).ok_or_else(|| {
        format!("Version {version} {}", t("enthält keine Datei für dieses System.", "has no file for this system."))
    })?;
    let data = load(file)?;
    let done = if kind == Kind::Own {
        // versions before 0.3.0 have none for the terminal
        let other = beside(&exe).zip(r.file(kind, OTHER));
        let other = match other {
            // under Linux both are in one archive
            Some((path, same)) if same.name == file.name => Some((path, data.clone())),
            Some((path, file)) => Some((path, load(file)?)),
            None => None,
        };
        replace_both(&exe, &data, other)
    } else {
        install_package(kind, &data)
    };
    done.map_err(|e| {
        format!(
            "{} {e}\n{}",
            t("Das Programm lässt sich nicht austauschen:", "The program cannot be replaced:"),
            exe.display()
        )
    })?;
    Ok(exe)
}

/// A package belongs to the system: its package manager installs it once the person gave the password.
#[cfg(not(windows))]
fn install_package(kind: Kind, data: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let line: &[&str] = match kind {
        // newer ones take only signed packages; this one is not, but its sum was compared with the one from GitHub
        Kind::Rpm => &["rpm", "-U", "--oldpackage", "--replacepkgs", "--nosignature"],
        _ => &["apt-get", "install", "-y", "--allow-downgrades"],
    };
    // only this person may put something in there, and it must not exist yet
    let dir = std::env::temp_dir().join(format!("platzwart-update-{}", std::process::id()));
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let file = dir.join(kind.file(ME));
    // a terminal can ask for the password itself, also where there is no desktop
    let mut command = match ME {
        "platzwart" => Command::new("pkexec"),
        _ if crate::sys::is_admin() => Command::new("env"),
        _ => Command::new("sudo"),
    };
    command.args(line).arg(&file);
    if ME != "platzwart" {
        command.stdin(Stdio::inherit()).stdout(Stdio::inherit());
    }
    let out = std::fs::write(&file, data).and_then(|()| command.output());
    let _ = std::fs::remove_dir_all(&dir);
    let out = out?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    Err(std::io::Error::other(text.trim().lines().last().unwrap_or(line[0]).to_string()))
}

#[cfg(windows)]
fn install_package(_: Kind, _: &[u8]) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Writes the program that `data` holds.
#[cfg(windows)]
fn unpack(to: &Path, data: &[u8], _: &str) -> std::io::Result<()> {
    if !data.starts_with(b"MZ") {
        return Err(std::io::Error::other("not a Windows program"));
    }
    std::fs::write(to, data)
}

#[cfg(not(windows))]
fn unpack(to: &Path, data: &[u8], program: &str) -> std::io::Result<()> {
    let archive = with_ending(to, ".tar.gz");
    std::fs::write(&archive, data)?;
    let out = Command::new("tar").arg("-xzOf").arg(&archive).arg(format!("bin/{program}")).output();
    let _ = std::fs::remove_file(&archive);
    let out = out?;
    if !out.status.success() || !out.stdout.starts_with(b"\x7fELF") {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "no program in the archive"));
    }
    std::fs::write(to, out.stdout)
}

/// Either both programs are new afterwards or none is.
fn replace_both(exe: &Path, data: &[u8], other: Option<(PathBuf, Vec<u8>)>) -> std::io::Result<()> {
    if let Some(p) = beside(exe) {
        // one from an earlier update must not come back when this one fails
        let _ = std::fs::remove_file(with_ending(&p, ".alt"));
    }
    if let Some((path, data)) = &other {
        match replace(path, data, OTHER) {
            // an archive from before 0.3.0
            Err(e) if cfg!(not(windows)) && e.kind() == std::io::ErrorKind::InvalidData => {}
            r => r?,
        }
    }
    replace(exe, data, ME).inspect_err(|_| {
        if let Some((path, _)) = &other {
            let _ = put_back(path);
        }
    })
}

fn replace(exe: &Path, data: &[u8], program: &str) -> std::io::Result<()> {
    let (new, old) = (with_ending(exe, ".neu"), with_ending(exe, ".alt"));
    let done = unpack(&new, data, program).and_then(|()| {
        // the same rights as before; under Linux running it is one of them
        #[cfg(not(windows))]
        std::fs::set_permissions(&new, std::fs::metadata(exe)?.permissions())?;
        // Windows lets a running file be renamed, but not overwritten
        let _ = std::fs::remove_file(&old);
        std::fs::rename(exe, &old)?;
        std::fs::rename(&new, exe).inspect_err(|_| _ = std::fs::rename(&old, exe))
    });
    done.inspect_err(|_| _ = std::fs::remove_file(&new))
}

/// Starts the new version. Virus scanners often hold a fresh file for some seconds. If it does not start at all, the one
/// before comes back, or there would be no program left.
pub fn start(exe: &Path) -> Result<(), String> {
    start_with(exe, 15, Duration::from_secs(1)).map_err(|e| go_back(exe, &e))
}

/// Whether the version just installed runs in the terminal; what it replaced is then no longer needed.
#[allow(dead_code)] // the window starts it anew instead
pub fn check(exe: &Path) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..15 {
        match Command::new(exe).arg("--version").output() {
            Ok(o) if o.status.success() => {
                for p in [Some(exe.to_path_buf()), beside(exe)].into_iter().flatten() {
                    // Windows keeps the one that is running until the next start
                    let _ = std::fs::remove_file(with_ending(&p, ".alt"));
                }
                return Ok(());
            }
            Ok(o) => return Err(go_back(exe, &o.status.to_string())),
            Err(e) => last = e.to_string(),
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    Err(go_back(exe, &last))
}

/// Brings the version before back and says so.
fn go_back(exe: &Path, e: &str) -> String {
    if let Some(other) = beside(exe) {
        let _ = put_back(&other);
    }
    match put_back(exe) {
        Ok(()) => format!("{} ({e})", t("Die bisherige Version bleibt installiert.", "The version before stays.")),
        Err(b) => {
            format!("{} ({e}; {b})", t("Bitte das Programm neu herunterladen.", "Please download the program again."))
        }
    }
}

fn put_back(exe: &Path) -> std::io::Result<()> {
    let old = with_ending(exe, ".alt");
    // without the file before nothing is deleted; the scanner may have taken the new one away already
    std::fs::metadata(&old)?;
    let _ = std::fs::remove_file(exe);
    std::fs::rename(old, exe)
}

fn start_with(exe: &Path, tries: u32, pause: Duration) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..tries {
        match Command::new(exe).spawn() {
            Ok(mut child) => {
                // if it ends at once with an error, the old window stays open
                std::thread::sleep(pause * 3);
                return match child.try_wait() {
                    Ok(Some(end)) if !end.success() => Err(end.to_string()),
                    _ => Ok(()),
                };
            }
            Err(e) => last = e.to_string(),
        }
        std::thread::sleep(pause);
    }
    Err(last)
}

/// Removes the program file before; right after the new start it can still be held for a moment.
pub fn clean_up() {
    let Ok(old) = std::env::current_exe().map(|e| with_ending(&e, ".alt")) else { return };
    if old.exists() && std::fs::remove_file(&old).is_err() {
        std::thread::spawn(move || {
            for _ in 0..20 {
                if std::fs::remove_file(&old).is_ok() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("platzwart-{name}-{}", std::process::id()))
    }

    #[test]
    fn versions_and_pause() {
        assert!(newer("v1.10.0", "1.9.9") && newer("2.0.0", "1.9.9"));
        for old in ["v1.0.0", "1.0.1", "v1.0", "abc", "", "v2.0.0-beta.1"] {
            assert!(!newer(old, "1.0.1"), "{old}");
        }
        assert!(due(0, 1_800_000_000) && !due(1000, 1000 + PAUSE - 1) && due(1000, 1000 + PAUSE) && due(2000, 1000));
    }

    #[test]
    fn a_release_needs_the_program() {
        let of = |name: &str| {
            let v = serde_json::json!({ "tag_name": "v0.3.0", "published_at": "2027-01-02T10:00:00Z",
                "body": "## Neu\r\n- a\r\n\r\n## What's Changed\r\n* x", "assets": [{ "name": name, "browser_download_url": "https://x/y" }] });
            serde_json::from_value::<Answer>(v).unwrap().release(Kind::Own)
        };
        let want = Release { version: "0.3.0".into(), date: "02.01.2027".into(), notes: "## Neu\n- a".into() };
        assert_eq!((of(Kind::Own.file(ME)), of("Platzwart-Setup.exe")), (Some(want), None));
    }

    #[test]
    fn only_with_the_right_sum() {
        let want = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(sum_ok(b"abc", Some(want)));
        assert!(!sum_ok(b"abd", Some(want)) && !sum_ok(b"abc", None) && !sum_ok(b"abc", Some("sha256:")));
    }

    /// What is downloaded, and the program in it.
    #[cfg(windows)]
    fn published(_: &str) -> (Vec<u8>, &'static [u8]) {
        (b"MZ new".into(), b"MZ new")
    }

    #[cfg(not(windows))]
    fn published(name: &str) -> (Vec<u8>, &'static [u8]) {
        let dir = temp(name);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        for program in [ME, OTHER] {
            std::fs::write(dir.join("bin").join(program), b"\x7fELF new").unwrap();
        }
        let out = Command::new("tar").arg("-czC").arg(&dir).arg("bin").output().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        (out.stdout, b"\x7fELF new")
    }

    #[test]
    fn swapping_and_going_back() {
        let exe = temp("swap");
        std::fs::write(&exe, "old").unwrap();
        assert!(replace(&exe, b"<html>", ME).is_err());
        assert!(std::fs::read(&exe).unwrap() == b"old" && !with_ending(&exe, ".neu").exists());
        assert!(put_back(&exe).is_err() && exe.exists());
        let (download, program) = published("archive-swap");
        replace(&exe, &download, ME).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), program);
        put_back(&exe).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"old");
        std::fs::remove_file(&exe).unwrap();
    }

    #[test]
    fn both_programs_or_none() {
        let dir = temp("both");
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("mine");
        assert_eq!(beside(&exe), None);
        let other = dir.join(if cfg!(windows) { Kind::Own.file(OTHER) } else { OTHER });
        let old = || [&exe, &other].map(|p| std::fs::write(p, "old").unwrap());
        let now = || [&exe, &other].map(|p| std::fs::read(p).unwrap());
        old();
        assert_eq!(beside(&exe).as_ref(), Some(&other));
        let (download, program) = published("archive-both");
        replace_both(&exe, &download, Some((other.clone(), download.clone()))).unwrap();
        assert_eq!(now(), [program, program]);
        // the new one does not run: both are the old ones again
        go_back(&exe, "");
        assert_eq!(now(), [b"old", b"old"]);
        assert!(replace_both(&exe, b"<html>", Some((other.clone(), download.clone()))).is_err());
        assert_eq!(now(), [b"old", b"old"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_start_is_told() {
        assert!(start_with(Path::new("no-such-platzwart"), 2, Duration::ZERO).is_err());
        // starts, but ends at once with an error
        assert!(
            start_with(Path::new(if cfg!(windows) { "where.exe" } else { "false" }), 1, Duration::from_millis(300))
                .is_err()
        );
    }
}

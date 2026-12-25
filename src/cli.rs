//! Platzwart in the terminal: a short list that is printed once, or a view to walk through with the keys (`tui`).

#[allow(dead_code)]
mod clean;
mod dups;
#[cfg(windows)]
mod mft;
mod scan;
#[allow(dead_code)]
#[cfg_attr(windows, path = "sys_windows.rs")]
#[cfg_attr(not(windows), path = "sys_linux.rs")]
mod sys;
#[allow(dead_code)]
mod text;
#[allow(dead_code)]
mod tree;
mod tui;
#[allow(dead_code)]
mod update;
#[allow(dead_code)]
#[cfg_attr(windows, path = "walk_windows.rs")]
#[cfg_attr(not(windows), path = "walk_linux.rs")]
mod walk;

use crate::update::PROGRAM;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use text::{bytes, count, decimal, files, reason, t};
use tree::{DENIED, JUNCTION, Tree};

/// Which list is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Show {
    #[default]
    Folders,
    /// the largest files of all folders
    Files,
    /// files with the same content
    Dups,
}

#[derive(Debug, PartialEq)]
struct Args {
    path: Option<String>,
    list: bool,
    show: Show,
    most: usize,
}

#[derive(Debug, PartialEq)]
enum Asked {
    Run(Args),
    Update,
    Help,
    Version,
}

/// `only_list`: there is no terminal to show the view in.
fn parse(args: impl IntoIterator<Item = String>, only_list: bool) -> Result<Asked, String> {
    let mut out = Args { path: None, list: only_list, show: Show::Folders, most: 20 };
    let mut args = args.into_iter().peekable();
    if args.next_if(|a| a == "update").is_some() {
        // a folder of this name is `./update`
        return args.next().map_or(Ok(Asked::Update), |a| Err(format!("{} {a}", t("Unbekannt:", "Unknown:"))));
    }
    while let Some(a) = args.next() {
        match &*a {
            "-h" | "--help" => return Ok(Asked::Help),
            "-V" | "--version" => return Ok(Asked::Version),
            "-l" | "--list" => out.list = true,
            "-f" | "--files" => out.show = Show::Files,
            "-d" | "--duplicates" => out.show = Show::Dups,
            "-lf" | "-fl" => (out.list, out.show) = (true, Show::Files),
            "-ld" | "-dl" => (out.list, out.show) = (true, Show::Dups),
            "-n" => {
                let n = args.next().and_then(|n| n.parse().ok()).filter(|&n| n > 0);
                out.most = n.ok_or(t("Nach -n fehlt eine Zahl.", "-n needs a number."))?;
            }
            _ if a.starts_with('-') => return Err(format!("{} {a}", t("Unbekannt:", "Unknown:"))),
            _ if out.path.is_some() => {
                return Err(t("Nur ein Laufwerk oder Ordner auf einmal.", "Only one drive or folder at a time.").into());
            }
            _ => out.path = Some(a),
        }
    }
    if out.list && out.path.is_none() && out.show != Show::Folders {
        return Err(t(
            "Für eine Liste mit -f oder -d fehlt das Laufwerk oder der Ordner.",
            "A list with -f or -d needs a drive or folder.",
        )
        .into());
    }
    Ok(Asked::Run(out))
}

fn help() -> &'static str {
    t(
        "Zeigt, welche Dateien und Ordner am meisten Platz belegen.

Aufruf: platzwart-cli [Optionen] [Laufwerk oder Ordner]
        platzwart-cli update     die neueste Version installieren

  -l, --list        nur eine kurze Liste ausgeben, ohne Bedienung
  -f, --files       die größten Dateien statt der Ordner
  -d, --duplicates  Dateien mit gleichem Inhalt, ab 1 MB (im Fenster einstellbar)
  -n ZAHL           so viele Zeilen in der Liste (sonst 20)
  -h, --help        diese Hilfe
  -V, --version     Version

Ohne Laufwerk oder Ordner erscheinen die Laufwerke zur Auswahl.
Eine Liste mit -f oder -d braucht eins davon.
Wird die Ausgabe umgeleitet, kommt immer die Liste.
Die Taste ? zeigt in der Ansicht alle Tasten und schaltet die Suche nach Updates ab,\nPLATZWART_NO_UPDATE_CHECK=1 ebenso.",
        "Shows which files and folders take up the most space.

Usage: platzwart-cli [options] [drive or folder]
       platzwart-cli update     install the newest version

  -l, --list        only print a short list
  -f, --files       the largest files instead of the folders
  -d, --duplicates  files with the same content, from 1 MB (can be set in the window)
  -n NUMBER         so many lines in the list (otherwise 20)
  -h, --help        this help
  -V, --version     version

Without a drive or folder you choose from the drives.
A list with -f or -d needs one of them.
When the output is redirected, it is always the list.
In the view the key ? shows all keys and switches off looking for updates,\nso does PLATZWART_NO_UPDATE_CHECK=1.",
    )
}

/// Names may hold anything, also what a terminal takes as a command or what turns the direction of writing.
fn harmless(name: &str) -> String {
    let bad = |c: char| c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    name.chars().map(|c| if bad(c) { '\u{FFFD}' } else { c }).collect()
}

/// The filled and the empty part of a bar.
fn bar(part: f64, width: usize) -> (String, String) {
    let eighths = (part.clamp(0.0, 1.0) * width as f64 * 8.0).round() as usize;
    let mut full = "█".repeat(eighths / 8);
    full += ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"][eighths % 8];
    (full, "░".repeat(width - eighths.div_ceil(8)))
}

fn part(n: u64, of: u64) -> f64 {
    n as f64 / of.max(1) as f64
}

fn percent(part: f64) -> String {
    format!("{} %", decimal(part * 100.0, 1))
}

/// The name as it stands in a list: folders end with the sign for it.
fn entry_name(tree: &Tree, id: u32) -> String {
    let n = tree.node(id);
    let mut s = harmless(&tree.name(id));
    if n.is_dir() && !s.ends_with(std::path::MAIN_SEPARATOR) {
        s.push(std::path::MAIN_SEPARATOR);
    }
    if n.is(JUNCTION) {
        s += " →";
    }
    if n.is(DENIED) {
        s += t(" (kein Zugriff)", " (no access)");
    }
    s
}

/// Where an entry lies, seen from the root.
fn folder_of(tree: &Tree, id: u32) -> String {
    let path = tree.path_of(id);
    let inside = path.strip_prefix(&tree.path).unwrap_or(&path).parent().unwrap_or(Path::new(""));
    harmless(&inside.display().to_string())
}

/// The largest files whose names fit, how many fit in all, and what these take up.
fn largest(tree: &Tree, query: &str, most: usize) -> (Vec<u32>, usize, u64) {
    let q = text::Query::new(query);
    let mut ids: Vec<u32> = tree.files().filter(|&i| q.fits(tree.name_bytes(i))).collect();
    let (found, alloc) = (ids.len(), ids.par_iter().map(|&i| tree.node(i).alloc).sum());
    let key = |&i: &u32| (Reverse((tree.node(i).alloc, tree.node(i).size)), i);
    if found > most {
        ids.select_nth_unstable_by_key(most, key);
        ids.truncate(most);
    }
    ids.par_sort_unstable_by_key(key);
    (ids, found, alloc)
}

/// "620.000 Dateien · 930,0 GB · 2,2 s"
fn summary(tree: &Tree, id: u32, took: Duration) -> String {
    let n = tree.node(id);
    format!("{} · {} · {} s", files(n.files as u64), bytes(n.alloc), decimal(took.as_secs_f64(), 1))
}

/// "120.000 Dateien · 88,1 GB"
fn so_far(p: &scan::Progress) -> String {
    format!("{} · {}", files(p.files.load(Relaxed) as u64), bytes(p.bytes.load(Relaxed)))
}

fn is_set(variable: &str) -> bool {
    std::env::var_os(variable).is_some_and(|v| !v.is_empty())
}

/// When was looked for a newer version and which one was found.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Looked {
    last: i64,
    found: String,
}

/// Knows of a newer version, without anyone having to wait for it at the start.
#[derive(Default)]
struct News {
    found: Option<String>,
    rx: Option<mpsc::Receiver<Option<String>>>,
}

impl News {
    fn look(window: &Settings) -> News {
        // with `sudo` the file would belong to the administrator, in the folder of the person
        if window.no_update_look || update::is_off_by_variable() || is_set("SUDO_USER") {
            return News::default();
        }
        let file = sys::settings_dir().join("cli.json");
        let old: Looked = read_json(&file);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
        let rx = rust_bausteine::update::is_due(old.last, now).then(|| {
            let (tx, rx) = mpsc::channel();
            let found = old.found.clone();
            std::thread::spawn(move || {
                let write = |found| {
                    let _ = std::fs::create_dir_all(sys::settings_dir());
                    let _ = serde_json::to_vec(&Looked { last: now, found }).map(|b| std::fs::write(&file, b));
                };
                // before the look: without the internet it must not hold up every start
                write(found);
                if let Ok(v) = look() {
                    write(v.clone().unwrap_or_default());
                    let _ = tx.send(v);
                }
            });
            rx
        });
        News { found: Some(old.found).filter(|v| rust_bausteine::update::is_newer(v, PROGRAM.version)), rx }
    }

    /// Takes in the answer, if it comes in this time.
    fn wait(&mut self, time: Duration) {
        match self.rx.as_ref().map(|rx| rx.recv_timeout(time)) {
            Some(Ok(v)) => (self.found, self.rx) = (v, None),
            Some(Err(mpsc::RecvTimeoutError::Disconnected)) => self.rx = None,
            _ => {}
        }
    }

    fn tell(&self) {
        if let Some(v) = &self.found {
            let text = t("ist da. Installieren mit:", "is out. Install it with:");
            eprintln!("\nPlatzwart {v} {text} platzwart-cli update");
        }
    }
}

/// What the terminal takes over from the settings of the window.
#[derive(Deserialize)]
#[serde(default)]
struct Settings {
    language: String,
    no_update_look: bool,
    /// smaller files are left out of the search for duplicates
    dup_least: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { language: String::new(), no_update_look: false, dup_least: 1 << 20 }
    }
}

fn settings_file() -> std::path::PathBuf {
    sys::settings_dir().join("settings.json")
}

/// Switches looking for updates on or off, for the window too. All its other settings stay as they are.
fn save_no_update_look(file: &Path, off: bool) -> Result<(), String> {
    use rust_bausteine::settings::{Problem, load, save};
    let mut all: serde_json::Map<String, serde_json::Value> = match load(file) {
        Ok(found) => found.unwrap_or_default(),
        // that one was put aside
        Err(Problem::Damaged { .. }) => Default::default(),
        Err(e) => return Err(e.to_string()),
    };
    all.insert("no_update_look".into(), off.into());
    save(file, &all).map_err(|e| e.to_string())
}

fn read_json<T: serde::de::DeserializeOwned + Default>(file: &Path) -> T {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The newer version, when there is one.
fn look() -> Result<Option<String>, String> {
    Ok(rust_bausteine::update::find_newer_version(&PROGRAM)?.map(|found| found.0))
}

/// What is new, for the terminal: without the signs for headings, bold and code.
fn plain(notes: &str) -> String {
    let mut out = String::new();
    for line in notes.lines() {
        let heading = line.starts_with('#');
        out += if heading { "\n" } else { "" };
        let line = if heading { line.trim_start_matches(['#', ' ']) } else { line };
        out += &harmless(&line.replace("**", "").replace('`', ""));
        out.push('\n');
    }
    out
}

fn install_newest() -> Result<(), String> {
    let Some((v, notes)) = rust_bausteine::update::find_newer_version(&PROGRAM)? else {
        println!("Version {} {}", PROGRAM.version, t("ist die neueste.", "is the newest one."));
        return Ok(());
    };
    println!("{}", plain(&notes));
    println!("{} {v} …", t("Lädt und installiert Version", "Loads and installs version"));
    rust_bausteine::update::install(&PROGRAM, &v)?;
    println!("{} {v}.", t("Fertig, Platzwart ist jetzt Version", "Done, Platzwart is now version"));
    Ok(())
}

/// Where the list goes. Without colours it is plain text for other programs, also without bars.
struct Out<W> {
    to: W,
    colors: bool,
    bars: bool,
}

impl<W: Write> Out<W> {
    fn paint(&self, code: &str, s: &str) -> String {
        if self.colors && !s.is_empty() { format!("\x1b[{code}m{s}\x1b[0m") } else { s.into() }
    }

    /// Amount, share, bar and what it is; the name comes last, so that however long it is nothing slips.
    fn row(&mut self, amount: &str, part: f64, bar_color: &str, name: &str, more: &str) -> io::Result<()> {
        let bars = if self.bars {
            let (full, rest) = bar(part, 20);
            format!("{}{}  ", self.paint(bar_color, &full), self.paint("2", &rest))
        } else {
            String::new()
        };
        let more = if more.is_empty() { String::new() } else { format!("  {}", self.paint("2", more)) };
        writeln!(self.to, "{amount:>10}  {:>7}  {bars}{name}{more}", percent(part))
    }

    fn drives(&mut self, all: &[scan::Drive]) -> io::Result<()> {
        for d in all {
            let used = d.total.saturating_sub(d.free);
            let part = part(used, d.total);
            let more = format!("{} {}  {}", bytes(d.free), t("frei", "free"), harmless(&d.label));
            let name = self.paint("1", &harmless(&d.path));
            self.row(&bytes(used), part, if part > 0.9 { "31" } else { "36" }, &name, more.trim_end())?;
        }
        Ok(())
    }

    fn tree(&mut self, tree: &Tree, took: Duration, by_file: bool, most: usize) -> io::Result<()> {
        let root = tree.node(tree.root);
        let (head, sum) = (self.paint("1", &harmless(&tree.path)), summary(tree, tree.root, took));
        writeln!(self.to, "{head}  {}\n", self.paint("2", &sum))?;
        let (ids, all) = if by_file {
            let (ids, found, _) = largest(tree, "", most);
            (ids, found)
        } else {
            let kids = tree.kids(tree.root);
            (kids[..kids.len().min(most)].to_vec(), kids.len())
        };
        for &i in &ids {
            let n = tree.node(i);
            let name = entry_name(tree, i);
            let name = if n.is_dir() { self.paint("1;34", &name) } else { name };
            let folder = if by_file { folder_of(tree, i) } else { String::new() };
            self.row(&bytes(n.alloc), part(n.alloc, root.alloc), "36", &name, &folder)?;
        }
        if all > ids.len() {
            let rest = root.alloc.saturating_sub(ids.iter().map(|&i| tree.node(i).alloc).sum());
            let more = format!("{} {}", count((all - ids.len()) as u64), t("weitere", "more"));
            self.row(&bytes(rest), part(rest, root.alloc), "2", &self.paint("2", &more), "")?;
        }
        self.to.flush()
    }

    /// Groups of the same files, each with what deleting all but one would bring.
    fn dups(&mut self, tree: &Tree, took: Duration, groups: &[dups::Group], most: usize) -> io::Result<()> {
        let (head, sum) = (self.paint("1", &harmless(&tree.path)), summary(tree, tree.root, took));
        writeln!(self.to, "{head}  {}\n", self.paint("2", &sum))?;
        if groups.is_empty() {
            writeln!(self.to, "{}", t("Keine Duplikate gefunden.", "No duplicates found."))?;
        }
        let whole = tree.node(tree.root).alloc;
        for g in &groups[..groups.len().min(most)] {
            let name = self.paint("1", &format!("{} × {}", g.ids.len(), bytes(g.size)));
            self.row(&bytes(g.spare()), part(g.spare(), whole), "36", &name, t("zu viel", "to spare"))?;
            for &i in &g.ids {
                writeln!(self.to, "{:12}{}", "", harmless(&tree.path_of(i).display().to_string()))?;
            }
        }
        if groups.len() > most {
            let rest = groups[most..].iter().map(|g| g.spare()).sum();
            let more = format!("{} {}", count((groups.len() - most) as u64), t("weitere", "more"));
            self.row(&bytes(rest), part(rest, whole), "2", &self.paint("2", &more), "")?;
        }
        self.to.flush()
    }
}

/// What the list leaves out. `least`: smaller files were not compared.
fn left_out(tree: &Tree, least: Option<u64>) -> Vec<String> {
    let denied = tree.nodes.iter().filter(|n| n.is(DENIED)).count();
    let denied = (denied > 0).then(|| {
        let folders = if denied == 1 { t("Ordner", "folder") } else { t("Ordner", "folders") };
        let missing = t(
            "nicht lesbar. Was darin liegt, fehlt in den Summen.",
            "could not be read. The sums are without what is in there.",
        );
        format!("{} {folders} {missing}", count(denied as u64))
    });
    let small = least.filter(|&least| least > 1).map(|least| {
        let (smaller, not) =
            (t("Dateien unter", "Files smaller than"), t("wurden nicht verglichen.", "were not compared."));
        format!("{smaller} {} {not}", bytes(least))
    });
    small.into_iter().chain(denied).collect()
}

/// Waits for what runs in the background and meanwhile shows on the error output, which nobody redirects by chance, how far it is.
fn wait<T>(rx: &mpsc::Receiver<T>, so_far: impl Fn() -> String) -> Result<T, String> {
    let show = io::stderr().is_terminal();
    let mut shown = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Err(mpsc::RecvTimeoutError::Timeout) if show => {
                eprint!("\r\x1b[K{}", so_far());
                shown = true;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            end => {
                if shown {
                    eprint!("\r\x1b[K");
                }
                return end.map_err(|e| e.to_string());
            }
        }
    }
}

/// "1,2 GB von 8,0 GB"
fn compared(p: &dups::Progress) -> String {
    format!("{} {} {}", bytes(p.read.load(Relaxed)), t("von", "of"), bytes(p.total.load(Relaxed)))
}

fn list(args: Args, window: &Settings) -> Result<(), String> {
    // Windows must be told that colours will come
    #[cfg(windows)]
    let ansi = ratatui::crossterm::ansi_support::supports_ansi();
    #[cfg(not(windows))]
    let ansi = std::env::var_os("TERM").is_some_and(|t| t != "dumb");
    let bars = io::stdout().is_terminal();
    let colors = bars && ansi && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
    let mut out = Out { to: io::BufWriter::new(io::stdout().lock()), colors, bars };
    let done = match args.path {
        // the last list has all that answered
        None => out.drives(&scan::drives(&[], || {}).iter().last().unwrap_or_default()).and_then(|()| out.to.flush()),
        Some(path) => {
            let s = scan::start(path, None, || {});
            let (read, took) = wait(&s.rx, || so_far(&s.p))?;
            let tree = Arc::new(read.map_err(|e| format!("{}: {e}", harmless(&s.path)))?.0);
            let done = if args.show == Show::Dups {
                let d = dups::start(tree.clone(), window.dup_least, || {});
                out.dups(&tree, took, &wait(&d.rx, || compared(&d.p))?, args.most)
            } else {
                out.tree(&tree, took, args.show == Show::Files, args.most)
            };
            if done.is_ok() {
                // not among what other programs read
                let least = (args.show == Show::Dups).then_some(window.dup_least);
                left_out(&tree, least).iter().for_each(|line| eprintln!("{line}"));
            }
            // millions of entries need not be put away one by one when the program ends anyway
            std::mem::forget(tree);
            done
        }
    };
    match done {
        // `| head` has read enough
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        r => r.map_err(|e| e.to_string()),
    }
}

fn run(mut args: Args, window: &Settings) -> Result<(), String> {
    if let Some(p) = &mut args.path {
        *p = sys::tidy(p);
        if p.is_empty() {
            return Err(t("Der Pfad ist leer.", "The path is empty.").into());
        }
        let no = match Path::new(p).metadata() {
            Ok(m) if m.is_dir() => None,
            Ok(_) => Some(io::ErrorKind::NotADirectory.into()),
            Err(e) => Some(e),
        };
        if let Some(e) = no {
            return Err(format!("{}: {}", harmless(p), reason(&e)));
        }
    }
    let person = io::stdout().is_terminal() && io::stderr().is_terminal();
    let mut news = if person { News::look(window) } else { News::default() };
    if args.list {
        list(args, window)?;
        // the list is there already, and this happens every six hours at most
        news.wait(Duration::from_secs(2));
    } else {
        let install;
        (news, install) = tui::run(args.path, args.show, news, window).map_err(|e| e.to_string())?;
        if install {
            return install_newest();
        }
    }
    news.tell();
    Ok(())
}

fn main() {
    #[cfg(windows)]
    sys::only_system_libraries();
    let window: Settings = read_json(&settings_file());
    text::set_german(match &*window.language {
        "de" => true,
        "en" => false,
        _ => sys::german(),
    });
    let only_list = !io::stdout().is_terminal() || !io::stdin().is_terminal();
    let asked = parse(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into()), only_list);
    // an update asks the new version for this; until it has answered, the one before is still needed
    if asked != Ok(Asked::Version) {
        rust_bausteine::update::clean_up(&PROGRAM);
    }
    let (code, text) = match asked {
        Ok(Asked::Help) => (0, help().into()),
        Ok(Asked::Version) => (0, concat!("platzwart-cli ", env!("CARGO_PKG_VERSION")).into()),
        Ok(Asked::Run(args)) => run(args, &window).map_or_else(|e| (1, e), |()| (0, String::new())),
        Ok(Asked::Update) => install_newest().map_or_else(|e| (1, e), |()| (0, String::new())),
        Err(e) => (2, format!("{e}\n\n{}", help())),
    };
    match code {
        0 if text.is_empty() => {}
        0 => _ = writeln!(io::stdout(), "{text}"),
        _ => eprintln!("{text}"),
    }
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::tests::{TOP, sample};

    #[test]
    fn arguments() {
        let ask = |s: &str| parse(s.split_whitespace().map(str::to_string), false);
        let args = |path: Option<&str>, list, show, most| {
            Ok(Asked::Run(Args { path: path.map(str::to_string), list, show, most }))
        };
        assert_eq!(ask(""), args(None, false, Show::Folders, 20));
        assert_eq!(ask("-l D: --files -n 5"), args(Some("D:"), true, Show::Files, 5));
        assert_eq!(ask("-lf x"), args(Some("x"), true, Show::Files, 20));
        assert_eq!(
            (ask("-ld x"), ask("-d x")),
            (args(Some("x"), true, Show::Dups, 20), args(Some("x"), false, Show::Dups, 20))
        );
        // in the view the drive is chosen first
        assert_eq!((ask("-d"), ask("-l")), (args(None, false, Show::Dups, 20), args(None, true, Show::Folders, 20)));
        assert_eq!((ask("x --help"), ask("-V")), (Ok(Asked::Help), Ok(Asked::Version)));
        assert_eq!(
            (ask("update"), ask("./update -l")),
            (Ok(Asked::Update), args(Some("./update"), true, Show::Folders, 20))
        );
        let piped = |s: &str| parse(s.split_whitespace().map(str::to_string), true);
        assert_eq!((piped(""), piped("-d x")), (ask("-l"), ask("-ld x")));
        assert!(piped("-d").is_err() && piped("-f -n 3").is_err());
        for wrong in ["update x", "-n", "-n 0", "-n x", "--weg", "a b", "-lf", "-ld", "-d -l"] {
            assert!(ask(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn what_is_new_as_plain_text() {
        let notes = "## Neu in 2\n- **A:** `b`\n  - c\x1b[2J\n## Neu in 1\n- d\n";
        assert_eq!(plain(notes), "\nNeu in 2\n- A: b\n  - c\u{FFFD}[2J\n\nNeu in 1\n- d\n");
    }

    #[test]
    fn bars_and_names() {
        let whole = |p| {
            let (a, b) = bar(p, 4);
            a + &b
        };
        assert_eq!([whole(0.0), whole(0.5), whole(1.0), whole(7.0)], ["░░░░", "██░░", "████", "████"]);
        assert_eq!((whole(0.03125), whole(f64::NAN).chars().count()), ("▏░░░".into(), 4));
        assert_eq!(harmless("a\x1b[2J\nü\u{202E}"), "a\u{FFFD}[2J\u{FFFD}ü\u{FFFD}");
    }

    #[test]
    fn the_list() {
        let show = |by_file, most, on| {
            let mut o = Out { to: Vec::new(), colors: on, bars: on };
            o.tree(&sample(), Duration::from_millis(1234), by_file, most).unwrap();
            String::from_utf8(o.to).unwrap()
        };
        let sign = std::path::MAIN_SEPARATOR;
        let head = format!("{TOP}  3 Dateien · 35 B · 1,2 s\n\n");
        assert_eq!(show(false, 9, false), format!("{head}      20 B   57,1 %  b.bin\n      15 B   42,9 %  a{sign}\n"));
        let rest = "      20 B   57,1 %  b.bin\n      15 B   42,9 %  2 weitere\n";
        assert_eq!(show(true, 1, false), format!("{head}{rest}"));
        assert!(show(true, 9, true).contains(&format!("y.txt  \x1b[2ma{sign}sub\x1b[0m")));
    }

    #[test]
    fn what_the_list_leaves_out_is_said() {
        let mut t = sample();
        assert!(left_out(&t, None).is_empty() && left_out(&t, Some(1)).is_empty());
        assert_eq!(left_out(&t, Some(1 << 20)), ["Dateien unter 1,0 MB wurden nicht verglichen."]);
        t.nodes[1].flags |= DENIED;
        t.nodes[4].flags |= DENIED;
        assert_eq!(left_out(&t, None), ["2 Ordner nicht lesbar. Was darin liegt, fehlt in den Summen."]);
    }

    #[test]
    fn largest_files() {
        let t = sample();
        let names = |q: &str, most| {
            let (ids, found, alloc) = largest(&t, q, most);
            (ids.iter().map(|&i| t.name(i).into_owned()).collect::<Vec<_>>().join(" "), found, alloc)
        };
        assert_eq!(names("", 2), ("b.bin x.TXT".into(), 3, 35));
        assert_eq!(names("*.txt", 9), ("x.TXT y.txt".into(), 2, 15));
        assert_eq!(names("fehlt", 9), (String::new(), 0, 0));
    }
}

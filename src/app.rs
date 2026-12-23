//! The state of the program and everything that happens when something is clicked. How it looks is in `view`.

use crate::look::{self, bytes, count, t};
use crate::scan::{self, Drive, Progress, Way};
use crate::sys;
use crate::tree::{DIR, GONE, NONE, Tree};
use crate::treemap::{self, FREE, Map};
use crate::{clean, dups, update};
use eframe::egui::{self, Color32, Key, Modifiers};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

pub const NAME: &str = "Platzwart";
/// More rows than anyone scrolls through; the search finds the others.
pub const MOST_ROWS: usize = 100_000;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    /// "", "de" or "en"
    pub language: String,
    /// "", "dark" or "light"
    pub theme: String,
    pub types: bool,
    pub map: bool,
    pub names: bool,
    pub free: bool,
    /// ask Windows for administrator rights before reading a whole NTFS drive
    pub ask_admin: bool,
    pub ask_bin: bool,
    pub no_update_look: bool,
    pub update_last: i64,
    pub update_found: String,
    pub dup_least: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: String::new(),
            theme: String::new(),
            types: true,
            map: true,
            names: true,
            free: false,
            ask_admin: true,
            ask_bin: true,
            no_update_look: false,
            update_last: 0,
            update_found: String::new(),
            dup_least: 1 << 20,
        }
    }
}

fn settings_file() -> PathBuf {
    sys::settings_dir().join(if cfg!(windows) { NAME } else { "platzwart" }).join("settings.json")
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Folders,
    Files,
    Dups,
}

/// What a click asks for. Collected while drawing, done afterwards.
pub enum Act {
    Scan(String),
    PickFolder,
    Rescan,
    RescanFolder(u32),
    Stop,
    Home,
    Admin,
    Pick(u32, Modifiers),
    /// select it and show it in the tree
    Reveal(u32),
    Toggle(u32),
    Open,
    Show,
    CopyPath,
    Properties,
    Delete {
        for_good: bool,
    },
    Zoom(u32),
    ZoomOut,
    Only(Option<u32>),
    FilesOf(Option<u32>),
    Search,
    Export,
    FindDups,
    StopDups,
    StopDelete,
    MarkSpare,
    LookForUpdate,
    Versions,
    Install(String),
    Dialog(Dialog),
    Exit,
}

pub enum Dialog {
    Delete { list: Vec<u32>, stays: Vec<(String, &'static str)>, for_good: bool },
    Text { title: String, lines: Vec<String>, bad: bool },
    About,
    Update(String, News),
    Versions(Vec<update::Release>),
    Installing,
}

/// What the versions after this one brought.
pub enum News {
    Unasked,
    Loading(mpsc::Receiver<Result<Vec<update::Release>, String>>),
    There(Vec<update::Release>),
    None(String),
}

impl From<Result<Vec<update::Release>, String>> for News {
    fn from(answer: Result<Vec<update::Release>, String>) -> News {
        let all = match answer {
            Ok(all) => all,
            Err(e) => return News::None(e),
        };
        let all: Vec<_> =
            all.into_iter().filter(|r| update::newer(&r.version, update::VERSION) && !r.notes.is_empty()).collect();
        if all.is_empty() {
            return News::None(
                t("Zu dieser Version gibt es keine Beschreibung.", "This version has no description.").into(),
            );
        }
        News::There(all)
    }
}

enum Net {
    Looked { asked: bool, found: Result<Option<String>, String> },
    Versions(Result<Vec<update::Release>, String>),
    Installed(Result<PathBuf, String>),
    Started(Result<(), String>),
}

type Scanned = (Result<(Tree, Way), String>, Duration);

pub struct Scan {
    pub path: String,
    pub p: Arc<Progress>,
    pub since: Instant,
    rx: mpsc::Receiver<Scanned>,
    /// only this folder of the tree is read again
    into: Option<u32>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Sort {
    pub by: usize,
    pub up: bool,
}

/// The list of all files, or of those that match.
#[derive(Default)]
pub struct Files {
    pub query: String,
    pub only: Option<u32>,
    pub ids: Vec<u32>,
    pub found: usize,
    pub alloc: u64,
    pub sort: Sort,
    pub focus: bool,
    rx: Option<mpsc::Receiver<(Vec<u32>, usize, u64)>>,
    stale: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Sort { by: 3, up: false }
    }
}

#[derive(Default)]
pub struct Tiles {
    pub root: u32,
    pub map: Map,
    pub tex: Option<egui::TextureHandle>,
    pub stale: bool,
}

pub struct Shot {
    pub file: PathBuf,
    pub frames: u32,
    /// the picture is to show the question before deleting
    pub delete: bool,
    pub done: Arc<std::sync::atomic::AtomicU8>,
}

pub struct App {
    pub set: Settings,
    pub drives: Vec<Drive>,
    drives_rx: Option<mpsc::Receiver<Vec<Drive>>>,
    pub admin: bool,
    pub tree: Option<Arc<Tree>>,
    pub way: Way,
    pub took: Duration,
    /// total and free bytes of the drive
    pub space: Option<(u64, u64)>,
    pub scan: Option<Scan>,
    pub tab: Tab,
    pub sel: BTreeSet<u32>,
    pub cur: u32,
    anchor: u32,
    pub open: HashSet<u32>,
    pub rows: Vec<(u32, u16)>,
    pub rows_stale: bool,
    pub scroll_to_cur: bool,
    pub sort: Sort,
    pub files: Files,
    pub tiles: Tiles,
    pub only: Option<u32>,
    /// for each type its colour, and the types in the order of what they take up
    pub colors: Vec<Color32>,
    pub types: Vec<u32>,
    pub dups: Option<dups::Job>,
    pub groups: Option<Vec<dups::Group>>,
    pub job: Option<clean::Job>,
    pub dialog: Option<Dialog>,
    /// a dialog that has just appeared takes the keyboard
    pub fresh_dialog: bool,
    net: Option<mpsc::Receiver<Net>>,
    pub net_busy: bool,
    pub note: String,
    export: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    pub acts: Vec<Act>,
    pub icon: egui::TextureHandle,
    pub shot: Option<Shot>,
    pub widths: std::collections::HashMap<&'static str, Vec<f32>>,
}

/// Runs `work` in a thread of its own and wakes the window when it is done.
fn background<T: Send + 'static>(ctx: &egui::Context, work: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let ((tx, rx), ctx) = (mpsc::channel(), ctx.clone());
    std::thread::spawn(move || {
        let _ = tx.send(work());
        ctx.request_repaint();
    });
    rx
}

pub fn icon_image() -> egui::ColorImage {
    let png =
        image::load_from_memory(include_bytes!("../packaging/icon.png")).map(|i| i.to_rgba8()).unwrap_or_default();
    egui::ColorImage::from_rgba_unmultiplied([png.width() as usize, png.height() as usize], &png)
}

impl App {
    pub fn new(ctx: &egui::Context, path: Option<String>, shot: Option<PathBuf>, show: Option<String>) -> App {
        let set: Settings = match &shot {
            // pictures look the same everywhere
            Some(_) => Settings { no_update_look: true, ask_admin: false, ..Default::default() },
            None => {
                std::fs::read(settings_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
            }
        };
        let mut app = App {
            set,
            drives: Vec::new(),
            drives_rx: Some(background(ctx, sys::drives)),
            admin: sys::is_admin(),
            tree: None,
            way: Way::Folders,
            took: Duration::ZERO,
            space: None,
            scan: None,
            tab: Tab::Folders,
            sel: BTreeSet::new(),
            cur: NONE,
            anchor: NONE,
            open: HashSet::new(),
            rows: Vec::new(),
            rows_stale: true,
            scroll_to_cur: false,
            sort: Sort::default(),
            files: Files::default(),
            tiles: Tiles::default(),
            only: None,
            colors: Vec::new(),
            types: Vec::new(),
            dups: None,
            groups: None,
            job: None,
            dialog: None,
            fresh_dialog: false,
            net: None,
            net_busy: false,
            note: String::new(),
            export: None,
            acts: Vec::new(),
            icon: ctx.load_texture("icon", icon_image(), Default::default()),
            shot: shot.map(|file| Shot {
                file,
                frames: 0,
                delete: show.as_deref() == Some("delete"),
                done: Default::default(),
            }),
            widths: Default::default(),
        };
        app.apply(ctx);
        if !update::newer(&app.set.update_found, update::VERSION) {
            app.set.update_found.clear();
        }
        if !app.set.no_update_look && update::due(app.set.update_last, chrono::Utc::now().timestamp()) {
            app.look_for_update(ctx, false);
        }
        if let Some(p) = path {
            app.begin(ctx, p);
        }
        match show.as_deref() {
            Some("about") => app.dialog(Dialog::About),
            Some("update") => {
                let r = |v: &str, notes: &str| update::Release {
                    version: v.into(),
                    date: String::new(),
                    notes: notes.into(),
                };
                app.dialog(Dialog::Update(
                    "9.9.9".into(),
                    News::There(vec![r("9.9.9", "- **Suche:** findet jetzt auch Ordner\n- Behebt kleine Fehler")]),
                ));
                app.set.update_found = "9.9.9".into();
            }
            Some("files") => app.tab = Tab::Files,
            Some("dups") => app.tab = Tab::Dups,
            Some("light") => {
                app.set.theme = "light".into();
                app.apply(ctx);
            }
            _ => {}
        }
        app
    }

    /// Language and colours as in the settings.
    pub fn apply(&mut self, ctx: &egui::Context) {
        look::set_german(match &*self.set.language {
            "de" => true,
            "en" => false,
            _ => sys::german(),
        });
        ctx.set_theme(match &*self.set.theme {
            "dark" => egui::ThemePreference::Dark,
            "light" => egui::ThemePreference::Light,
            _ => egui::ThemePreference::System,
        });
        self.tiles.stale = true;
    }

    pub fn save(&self) {
        if self.shot.is_some() {
            return;
        }
        let file = settings_file();
        let _ = std::fs::create_dir_all(file.parent().unwrap_or(&file));
        // by way of a second file, so that there is never half of one
        let new = file.with_extension("neu");
        if serde_json::to_vec_pretty(&self.set).is_ok_and(|b| std::fs::write(&new, b).is_ok()) {
            let _ = std::fs::rename(new, file);
        }
    }

    pub fn dialog(&mut self, d: Dialog) {
        self.dialog = Some(d);
        self.fresh_dialog = true;
    }

    pub fn tell(&mut self, title: &str, text: impl Into<String>, bad: bool) {
        self.dialog(Dialog::Text {
            title: title.into(),
            lines: text.into().lines().map(str::to_string).collect(),
            bad,
        });
    }

    /// Whether the program works on something the person should not disturb.
    pub fn busy(&self) -> bool {
        self.scan.is_some() || self.job.is_some()
    }

    // ---- reading

    fn drive_of(&self, path: &str) -> Option<Drive> {
        let same = |d: &&Drive| d.path == path;
        self.drives.iter().find(same).cloned().or_else(|| sys::drives().iter().find(same).cloned())
    }

    fn begin(&mut self, ctx: &egui::Context, path: String) {
        let path = sys::tidy(&path);
        let ask = sys::CAN_ELEVATE && !self.admin && self.set.ask_admin && scan::is_drive(&path);
        let table = ask && self.drive_of(&path).is_some_and(|d| d.has_table());
        if table && sys::start_as_admin(Some(&path)) {
            return ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.start_scan(ctx, path, None);
    }

    fn start_scan(&mut self, ctx: &egui::Context, path: String, into: Option<u32>) {
        self.stop_scan();
        let p = Arc::new(Progress::default());
        let (q, from, table) = (p.clone(), path.clone(), self.admin && into.is_none());
        let rx = background(ctx, move || {
            let since = Instant::now();
            let r = scan::scan(&from, table, &q);
            (r, since.elapsed())
        });
        self.note.clear();
        self.scan = Some(Scan { path, p, since: Instant::now(), rx, into });
    }

    fn stop_scan(&mut self) {
        if let Some(s) = self.scan.take() {
            s.p.stop.store(true, Relaxed);
        }
    }

    fn stop_dups(&mut self) {
        if let Some(d) = self.dups.take() {
            d.p.stop.store(true, Relaxed);
        }
    }

    fn forget(&mut self) {
        self.stop_dups();
        (self.tree, self.groups, self.space) = (None, None, None);
        self.sel.clear();
        self.open.clear();
        self.rows.clear();
        (self.cur, self.anchor, self.only) = (NONE, NONE, None);
        self.files = Files { sort: self.files.sort, stale: true, ..Default::default() };
        self.tiles = Tiles::default();
    }

    fn scanned(&mut self, ctx: &egui::Context, s: Scan, (r, took): Scanned) {
        match (r, s.into) {
            (Err(e), _) => {
                let title = format!("{} {}", s.path, t("lässt sich nicht lesen", "cannot be read"));
                self.tell(&title, e, true);
            }
            (Ok((new, _)), Some(id)) => {
                if let Some(tree) = &mut self.tree
                    && !tree.node(id).is(GONE)
                {
                    Arc::make_mut(tree).replace(id, new);
                    self.changed(ctx);
                }
            }
            (Ok((new, way)), None) => {
                self.forget();
                self.open.insert(new.root);
                self.space = sys::space(&s.path);
                (self.cur, self.anchor, self.tiles.root) = (new.root, new.root, new.root);
                self.sel.insert(new.root);
                (self.way, self.took) = (way, took);
                self.tree = Some(Arc::new(new));
                self.changed(ctx);
                if self.shot.as_ref().is_some_and(|s| s.delete) {
                    let kids =
                        self.tree.as_ref().map_or(Vec::new(), |t| t.kids(t.root)[..].iter().take(3).copied().collect());
                    self.sel = kids.into_iter().collect();
                    self.ask_delete(ctx, true);
                }
            }
        }
    }

    /// The tree is a different one now: everything made from it is made again.
    fn changed(&mut self, ctx: &egui::Context) {
        let Some(tree) = &self.tree else { return };
        self.sel.retain(|&i| !tree.node(i).is(GONE));
        if self.cur != NONE && tree.node(self.cur).is(GONE) {
            self.cur = NONE;
        }
        if tree.node(self.tiles.root).is(GONE) {
            self.tiles.root = tree.root;
        }
        if let Some(g) = &mut self.groups {
            for g in g.iter_mut() {
                g.ids.retain(|&i| !tree.node(i).is(GONE));
            }
            g.retain(|g| g.ids.len() > 1);
        }
        let mut order: Vec<u32> = (0..tree.exts.len() as u32).filter(|&e| tree.exts[e as usize].files > 0).collect();
        order.sort_by_key(|&e| std::cmp::Reverse((tree.exts[e as usize].alloc, tree.exts[e as usize].files)));
        let last = look::TYPES[look::TYPES.len() - 1];
        self.colors = vec![last; tree.exts.len()];
        // files without an ending say nothing: they stay grey
        let named = order.iter().filter(|&&e| !tree.exts[e as usize].name.is_empty());
        for (&e, &c) in named.zip(&look::TYPES[..look::TYPES.len() - 1]) {
            self.colors[e as usize] = c;
        }
        self.types = order;
        (self.rows_stale, self.files.stale, self.tiles.stale) = (true, true, true);
        self.space = sys::space(&tree.path).or(self.space);
        self.drives_rx = Some(background(ctx, sys::drives));
    }

    // ---- lists

    /// The rows of the tree: every open folder followed by what is in it.
    pub fn make_rows(&mut self) {
        let Some(tree) = &self.tree else { return };
        if !std::mem::take(&mut self.rows_stale) {
            return;
        }
        self.rows.clear();
        let mut stack = vec![(tree.root, 0u16)];
        while let Some((id, deep)) = stack.pop() {
            self.rows.push((id, deep));
            if self.open.contains(&id) {
                let mut kids = tree.kids(id).to_vec();
                // they come sorted by what they take up
                if self.sort != Sort::default() {
                    sort_ids(tree, &mut kids, self.sort);
                }
                stack.extend(kids.iter().rev().map(|&k| (k, deep + 1)));
            }
        }
    }

    pub fn make_files(&mut self, ctx: &egui::Context) {
        if let Some(r) = self.files.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.files.rx = None;
            // after a deletion the list may still name what is gone
            if !self.files.stale {
                (self.files.ids, self.files.found, self.files.alloc) = r;
            }
        }
        let Some(tree) = self.tree.clone() else { return };
        if self.tab != Tab::Files || self.files.rx.is_some() || !std::mem::take(&mut self.files.stale) {
            return;
        }
        let (query, only, sort) = (self.files.query.clone(), self.files.only, self.files.sort);
        self.files.rx = Some(background(ctx, move || {
            let q = Query::new(&query);
            let mut ids: Vec<u32> = tree
                .files()
                .filter(|&i| only.is_none_or(|e| tree.node(i).ext == e) && q.fits(tree.name_bytes(i)))
                .collect();
            let (found, alloc) = (ids.len(), ids.par_iter().map(|&i| tree.node(i).alloc).sum());
            if found > MOST_ROWS {
                ids.select_nth_unstable_by(MOST_ROWS, |&a, &b| compare(&tree, a, b, sort));
                ids.truncate(MOST_ROWS);
            }
            sort_ids(&tree, &mut ids, sort);
            (ids, found, alloc)
        }));
    }

    pub fn files_changed(&mut self) {
        self.files.stale = true;
    }

    // ---- choosing

    /// The rows of the list in front, for choosing from one to another with Shift.
    fn shown(&self) -> Vec<u32> {
        match self.tab {
            Tab::Folders => self.rows.iter().map(|r| r.0).collect(),
            Tab::Files => self.files.ids.clone(),
            Tab::Dups => self.groups.iter().flatten().flat_map(|g| g.ids.iter().copied()).collect(),
        }
    }

    fn pick(&mut self, id: u32, m: Modifiers) {
        if m.shift && self.anchor != NONE {
            let rows = self.shown();
            let at = |i| rows.iter().position(|&r| r == i);
            if let (Some(a), Some(b)) = (at(self.anchor), at(id)) {
                if !m.command {
                    self.sel.clear();
                }
                self.sel.extend(&rows[a.min(b)..=a.max(b)]);
                self.cur = id;
                return;
            }
        }
        if m.command {
            if !self.sel.remove(&id) {
                self.sel.insert(id);
            }
        } else {
            self.sel.clear();
            self.sel.insert(id);
        }
        (self.cur, self.anchor) = (id, id);
    }

    fn reveal(&mut self, id: u32) {
        let Some(tree) = &self.tree else { return };
        for a in tree.above(id) {
            self.rows_stale |= self.open.insert(a);
        }
        self.pick(id, Modifiers::NONE);
        self.scroll_to_cur = true;
    }

    /// The chosen entries without those that lie in another chosen one.
    pub fn chosen(&self) -> Vec<u32> {
        let Some(tree) = &self.tree else { return Vec::new() };
        self.sel.iter().copied().filter(|&i| !tree.up(i).skip(1).any(|a| self.sel.contains(&a))).collect()
    }

    fn cur_path(&self) -> Option<PathBuf> {
        self.tree.as_ref().filter(|_| self.cur != NONE).map(|t| t.path_of(self.cur))
    }

    // ---- deleting

    fn ask_delete(&mut self, ctx: &egui::Context, for_good: bool) {
        let Some(tree) = self.tree.clone() else { return };
        if self.busy() {
            return;
        }
        let (mut list, mut stays) = (Vec::new(), Vec::new());
        for i in self.chosen() {
            match clean::protected(&tree, i) {
                Some(why) => stays.push((tree.path_of(i).display().to_string(), why)),
                None => list.push(i),
            }
        }
        if list.is_empty() {
            if let Some((path, why)) = stays.into_iter().next() {
                self.tell(t("Bleibt besser stehen", "Better left alone"), format!("{path}\n{why}"), false);
            }
            return;
        }
        if for_good || self.set.ask_bin || !stays.is_empty() {
            list.sort_by_key(|&i| std::cmp::Reverse(tree.node(i).alloc));
            self.dialog(Dialog::Delete { list, stays, for_good });
        } else {
            self.delete(ctx, list, false);
        }
    }

    pub fn delete(&mut self, ctx: &egui::Context, list: Vec<u32>, for_good: bool) {
        let Some(tree) = &self.tree else { return };
        let list = list.into_iter().map(|i| (i, tree.path_of(i))).collect();
        let ctx = ctx.clone();
        self.job = Some(clean::start(list, for_good, move || ctx.request_repaint()));
    }

    fn deleted(&mut self, ctx: &egui::Context, done: Vec<clean::Done>, for_good: bool) {
        let Some(tree) = &mut self.tree else { return };
        let tree = Arc::make_mut(tree);
        // the row that moves up takes the place of the deleted one
        let ids: HashSet<u32> = done.iter().map(|d| d.id).collect();
        let below = self.rows.iter().map(|r| r.0).skip_while(|&i| i != self.cur);
        let next = below.into_iter().find(|&i| !tree.up(i).any(|a| ids.contains(&a)));
        let (mut gone, mut freed, mut bad, mut again) = (Vec::new(), 0, Vec::new(), None);
        for d in done {
            if d.gone {
                freed += tree.node(d.id).alloc;
                gone.push(d.id);
            } else {
                bad.push(format!("{}: {}", d.path.display(), d.error.unwrap_or_default()));
                if tree.node(d.id).is_dir() {
                    again = Some((d.id, d.path));
                }
            }
        }
        tree.remove(&gone);
        self.sel.clear();
        self.changed(ctx);
        if let Some(i) = next.filter(|_| self.tab == Tab::Folders) {
            self.pick(i, Modifiers::NONE);
        }
        if !gone.is_empty() {
            self.note = freed_note(gone.len() as u64, freed, for_good);
        }
        // some of the folder may be gone all the same
        if let Some((id, path)) = again {
            self.start_scan(ctx, path.display().to_string(), Some(id));
        }
        if !bad.is_empty() {
            if sys::CAN_ELEVATE && !self.admin {
                bad.push(
                    t(
                        "Mit Administratorrechten klappt es vielleicht: Datei → Als Administrator neu starten.",
                        "It may work with administrator rights: File → Restart as administrator.",
                    )
                    .into(),
                );
            }
            self.dialog(Dialog::Text {
                title: t("Nicht alles ließ sich löschen", "Not everything could be deleted").into(),
                lines: bad,
                bad: true,
            });
        }
    }

    // ---- updates

    fn on_net(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Net + Send + 'static) {
        if !self.net_busy {
            self.net = Some(background(ctx, work));
            self.net_busy = true;
        }
    }

    fn look_for_update(&mut self, ctx: &egui::Context, asked: bool) {
        self.on_net(ctx, move || Net::Looked { asked, found: update::look() });
    }

    fn net_answer(&mut self, ctx: &egui::Context) {
        let Some(m) = self.net.as_ref().and_then(|n| n.try_recv().ok()) else { return };
        (self.net, self.net_busy) = (None, false);
        match m {
            Net::Looked { asked, found: Ok(v) } => {
                self.set.update_last = chrono::Utc::now().timestamp();
                self.set.update_found = v.clone().unwrap_or_default();
                self.save();
                match v {
                    _ if !asked => {}
                    Some(v) => self.dialog(Dialog::Update(v, News::Unasked)),
                    None => self.tell(
                        t("Alles aktuell", "Up to date"),
                        format!("Version {} {}", update::VERSION, t("ist die neueste.", "is the newest one.")),
                        false,
                    ),
                }
            }
            // without the internet the start must not begin with an error
            Net::Looked { asked: false, .. } => {}
            Net::Looked { found: Err(e), .. } => {
                self.tell(t("Die Suche nach Updates hat nicht geklappt", "Looking for updates did not work"), e, true)
            }
            Net::Versions(Ok(v)) if v.is_empty() => self.tell(
                t("Andere Version installieren", "Install another version"),
                t("Es ist noch keine Version veröffentlicht.", "No version has been published yet."),
                false,
            ),
            Net::Versions(Ok(v)) => self.dialog(Dialog::Versions(v)),
            Net::Versions(Err(e)) => {
                self.tell(t("Die Versionen ließen sich nicht laden", "The versions could not be loaded"), e, true)
            }
            Net::Installed(Err(e)) => {
                self.tell(t("Die Installation hat nicht geklappt", "The installation did not work"), e, true)
            }
            Net::Installed(Ok(exe)) => {
                self.save();
                self.on_net(ctx, move || Net::Started(update::start(&exe)));
            }
            Net::Started(Ok(())) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Net::Started(Err(e)) => self.tell(
                t("Die neue Version ließ sich nicht starten", "The new version could not be started"),
                e,
                true,
            ),
        }
    }

    // ---- each frame

    /// Takes in what threads have finished.
    pub fn collect(&mut self, ctx: &egui::Context) {
        if let Some(d) = self.drives_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            (self.drives, self.drives_rx) = (d, None);
        }
        if let Some(r) = self.scan.as_ref().and_then(|s| s.rx.try_recv().ok())
            && let Some(s) = self.scan.take()
        {
            self.scanned(ctx, s, r);
        }
        if let Some(done) = self.job.as_ref().and_then(|j| j.rx.try_recv().ok())
            && let Some(j) = self.job.take()
        {
            self.deleted(ctx, done, j.for_good);
        }
        if let Some(g) = self.dups.as_ref().and_then(|d| d.rx.try_recv().ok()) {
            (self.dups, self.groups) = (None, Some(g));
            // something may have been deleted while the search ran
            self.changed(ctx);
        }
        if let Some(r) = self.export.as_ref().and_then(|e| e.try_recv().ok()) {
            self.export = None;
            match r {
                Ok(p) => self.note = format!("{} {}", t("Gespeichert:", "Saved:"), p.display()),
                Err(e) => self.tell(t("Die Datei ließ sich nicht speichern", "The file could not be saved"), e, true),
            }
        }
        self.net_answer(ctx);
        self.load_news(ctx);
        if self.busy() || self.dups.is_some() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }

    /// Fetches what is new as soon as the window about an update is open.
    fn load_news(&mut self, ctx: &egui::Context) {
        let Some(Dialog::Update(_, news)) = self.dialog.as_mut().filter(|_| self.shot.is_none()) else { return };
        match news {
            News::Unasked => *news = News::Loading(background(ctx, update::versions)),
            News::Loading(rx) => {
                if let Ok(answer) = rx.try_recv() {
                    *news = News::from(answer);
                }
            }
            News::There(_) | News::None(_) => {}
        }
    }

    pub fn keys(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() || self.tree.is_none() || self.scan.is_some() {
            return;
        }
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Modifiers::COMMAND, Key::F) {
            self.acts.push(Act::Search);
        }
        if hit(Modifiers::NONE, Key::F5) {
            self.acts.push(Act::Rescan);
        }
        if ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) {
            return;
        }
        if hit(Modifiers::SHIFT, Key::Delete) {
            self.acts.push(Act::Delete { for_good: true });
        } else if hit(Modifiers::NONE, Key::Delete) {
            self.acts.push(Act::Delete { for_good: false });
        }
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            self.acts.push(Act::CopyPath);
        }
        if hit(Modifiers::ALT, Key::Enter) {
            self.acts.push(Act::Properties);
        } else if hit(Modifiers::NONE, Key::Enter) {
            self.enter();
        }
        if hit(Modifiers::NONE, Key::Backspace) {
            self.acts.push(Act::ZoomOut);
        }
        self.move_by_keys(ctx);
    }

    fn enter(&mut self) {
        let Some(tree) = self.tree.as_ref().filter(|_| self.cur != NONE) else { return };
        let dir = tree.node(self.cur).is_dir() && self.tab == Tab::Folders;
        self.acts.push(if dir { Act::Toggle(self.cur) } else { Act::Show });
    }

    fn move_by_keys(&mut self, ctx: &egui::Context) {
        let mut step = 0i64;
        for (k, by) in [
            (Key::ArrowDown, 1),
            (Key::ArrowUp, -1),
            (Key::PageDown, 20),
            (Key::PageUp, -20),
            (Key::Home, -(1 << 40)),
            (Key::End, 1 << 40),
        ] {
            step += by
                * ctx.input_mut(|i| {
                    i.count_and_consume_key(Modifiers::NONE, k) + i.count_and_consume_key(Modifiers::SHIFT, k)
                }) as i64;
        }
        let shift = ctx.input(|i| i.modifiers.shift);
        if step != 0 {
            let rows = self.shown();
            if !rows.is_empty() {
                let at = rows
                    .iter()
                    .position(|&r| r == self.cur)
                    .map_or(0, |a| (a as i64 + step).clamp(0, rows.len() as i64 - 1));
                self.pick(rows[at as usize], if shift { Modifiers::SHIFT } else { Modifiers::NONE });
                self.scroll_to_cur = true;
            }
        }
        if self.tab != Tab::Folders {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowRight)) {
            self.go_in();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowLeft)) {
            self.go_out();
        }
    }

    /// Opens the folder; when it is open already, goes to the first entry in it.
    fn go_in(&mut self) {
        let Some(tree) = self.tree.clone().filter(|t| self.cur != NONE && t.node(self.cur).is_dir()) else { return };
        if self.open.insert(self.cur) {
            self.rows_stale = true;
        } else if let Some(&k) = tree.kids(self.cur).first() {
            self.pick(k, Modifiers::NONE);
            self.scroll_to_cur = true;
        }
    }

    /// Closes the folder; when it is closed already, goes to the one it lies in.
    fn go_out(&mut self) {
        let Some(tree) = self.tree.clone().filter(|_| self.cur != NONE) else { return };
        let parent = tree.node(self.cur).parent;
        if self.open.remove(&self.cur) {
            self.rows_stale = true;
        } else if parent != NONE {
            self.pick(parent, Modifiers::NONE);
            self.scroll_to_cur = true;
        }
    }

    pub fn act(&mut self, ctx: &egui::Context) {
        for a in std::mem::take(&mut self.acts) {
            self.one(ctx, a);
        }
    }

    fn one(&mut self, ctx: &egui::Context, a: Act) {
        match a {
            // what is being deleted belongs to this tree, and a new start would break it off in the middle
            Act::Scan(_) | Act::PickFolder | Act::Home | Act::Admin if self.job.is_some() => {}
            Act::Scan(p) => self.begin(ctx, p),
            Act::PickFolder => {
                if let Some(p) =
                    rfd::FileDialog::new().set_title(t("Ordner auswählen", "Choose a folder")).pick_folder()
                {
                    self.begin(ctx, p.display().to_string());
                }
            }
            Act::Rescan => self.rescan(ctx, self.tree.as_ref().map_or(NONE, |t| t.root)),
            Act::RescanFolder(id) => self.rescan(ctx, id),
            Act::Stop => self.stop_scan(),
            Act::Home => {
                self.stop_scan();
                self.forget();
                self.drives_rx = Some(background(ctx, sys::drives));
            }
            Act::Admin => self.restart_as_admin(ctx),
            Act::Pick(id, m) => self.pick(id, m),
            Act::Reveal(id) => {
                self.tab = Tab::Folders;
                self.reveal(id);
            }
            Act::Toggle(id) => {
                if !self.open.remove(&id) {
                    self.open.insert(id);
                }
                self.rows_stale = true;
            }
            Act::Open => self.in_explorer(sys::open),
            Act::Show => self.in_explorer(sys::show),
            Act::CopyPath => self.copy_path(ctx),
            Act::Properties => {
                if let Some(p) = self.cur_path() {
                    sys::properties(&p);
                }
            }
            Act::Delete { for_good } => self.ask_delete(ctx, for_good),
            Act::Zoom(id) => self.zoom(|t| if t.node(id).is_dir() { id } else { t.node(id).parent }),
            Act::ZoomOut => {
                let now = self.tiles.root;
                self.zoom(|t| t.node(now).parent);
            }
            Act::Only(e) => (self.only, self.tiles.stale) = (e, true),
            Act::FilesOf(e) => {
                (self.files.only, self.files.stale, self.tab) = (e, true, Tab::Files);
            }
            Act::Search => (self.tab, self.files.focus) = (Tab::Files, true),
            Act::Export => self.export_csv(ctx),
            Act::FindDups => self.find_dups(ctx),
            Act::StopDups => self.stop_dups(),
            Act::StopDelete => {
                if let Some(j) = &self.job {
                    j.stop.store(true, Relaxed);
                }
            }
            Act::MarkSpare => self.mark_spare(),
            Act::LookForUpdate => self.look_for_update(ctx, true),
            Act::Versions => self.on_net(ctx, || Net::Versions(update::versions())),
            Act::Install(v) => self.install(ctx, v),
            Act::Dialog(d) => self.dialog(d),
            Act::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    /// Reads a folder of the tree again, or everything when it is the root.
    fn rescan(&mut self, ctx: &egui::Context, id: u32) {
        let Some(tree) = self.tree.as_ref().filter(|_| !self.busy()) else { return };
        if id == tree.root {
            return self.begin(ctx, tree.path.clone());
        }
        let path = tree.path_of(id).display().to_string();
        self.start_scan(ctx, path, Some(id));
    }

    fn restart_as_admin(&self, ctx: &egui::Context) {
        let path = self.scan.as_ref().map(|s| &s.path).or(self.tree.as_ref().map(|t| &t.path));
        if sys::start_as_admin(path.map(String::as_str)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn in_explorer(&mut self, act: impl Fn(&std::path::Path) -> std::io::Result<()>) {
        if let Some(Err(e)) = self.cur_path().map(|p| act(&p)) {
            self.tell(t("Das ließ sich nicht öffnen", "This could not be opened"), e.to_string(), true);
        }
    }

    fn copy_path(&mut self, ctx: &egui::Context) {
        let Some(tree) = self.tree.as_ref().filter(|_| !self.sel.is_empty()) else { return };
        let all: Vec<_> = self.sel.iter().map(|&i| tree.path_of(i).display().to_string()).collect();
        ctx.copy_text(all.join("\r\n"));
        self.note = t("Pfad kopiert.", "Path copied.").into();
    }

    fn zoom(&mut self, to: impl Fn(&Tree) -> u32) {
        if let Some(id) = self.tree.as_ref().map(|t| to(t)).filter(|&id| id != NONE) {
            (self.tiles.root, self.tiles.stale) = (id, true);
        }
    }

    fn find_dups(&mut self, ctx: &egui::Context) {
        let Some(tree) = &self.tree else { return };
        let ctx = ctx.clone();
        self.dups = Some(dups::start(tree.clone(), self.set.dup_least, move || ctx.request_repaint()));
        self.groups = None;
        self.save();
    }

    fn install(&mut self, ctx: &egui::Context, version: String) {
        if self.busy() || self.net_busy {
            let text = t(
                "Im Hintergrund wird noch gearbeitet. Bitte danach noch einmal versuchen.",
                "Work is still going on in the background. Please try again after it.",
            );
            return self.tell("Update", text, false);
        }
        self.on_net(ctx, move || Net::Installed(update::install(&version)));
        self.dialog(Dialog::Installing);
    }

    /// Of each group all but the newest file.
    fn mark_spare(&mut self) {
        let (Some(tree), Some(groups)) = (&self.tree, &self.groups) else { return };
        self.sel.clear();
        for g in groups {
            let keep = g.ids.iter().copied().max_by_key(|&i| (tree.node(i).mtime, std::cmp::Reverse(i)));
            self.sel.extend(g.ids.iter().filter(|&&i| Some(i) != keep));
        }
        self.cur = self.sel.first().copied().unwrap_or(NONE);
        self.anchor = self.cur;
    }

    fn export_csv(&mut self, ctx: &egui::Context) {
        let Some(tree) = self.tree.clone().filter(|_| self.export.is_none()) else { return };
        let Some(file) = rfd::FileDialog::new().set_file_name("Platzwart.csv").add_filter("CSV", &["csv"]).save_file()
        else {
            return;
        };
        self.note = t("Die Liste wird gespeichert …", "Saving the list …").into();
        self.export = Some(background(ctx, move || {
            let out = std::fs::File::create(&file).map_err(|e| e.to_string())?;
            write_csv(&tree, std::io::BufWriter::with_capacity(1 << 20, out)).map_err(|e| e.to_string())?;
            Ok(file)
        }));
    }

    /// The picture of the tiles for this many pixels.
    pub fn make_map(&mut self, ctx: &egui::Context, w: usize, h: usize, scale: f32, dark: bool) {
        let Some(tree) = &self.tree else { return };
        // while a border is being dragged, the old picture is stretched
        let moving = self.tiles.tex.is_some() && ctx.input(|i| i.pointer.primary_down());
        if !(self.tiles.stale || self.tiles.map.size != [w, h] && !moving) {
            return;
        }
        let free = self
            .space
            .filter(|_| self.set.free && self.tiles.root == tree.root && scan::is_drive(&tree.path))
            .map_or(0, |s| s.1);
        let (back, frame) = if dark {
            (Color32::from_gray(20), Color32::from_rgb(52, 55, 62))
        } else {
            (Color32::from_gray(236), Color32::from_rgb(206, 211, 219))
        };
        let look = treemap::Look {
            colors: &self.colors,
            only: self.only,
            head: if self.set.names { (16.0 * scale).round() } else { 0.0 },
            back,
            frame,
            free,
        };
        let mut map = treemap::draw(tree, self.tiles.root, w, h, &look);
        let image = egui::ColorImage::new([w, h], std::mem::take(&mut map.pixels));
        match &mut self.tiles.tex {
            Some(t) => t.set(image, egui::TextureOptions::NEAREST),
            none => *none = Some(ctx.load_texture("tiles", image, egui::TextureOptions::NEAREST)),
        }
        (self.tiles.map, self.tiles.stale) = (map, false);
    }

    pub fn label_of(&self, tree: &Tree, id: u32) -> String {
        if id == FREE {
            return format!("{}\n{}", t("Freier Speicher", "Free space"), bytes(self.space.map_or(0, |s| s.1)));
        }
        let n = tree.node(id);
        let mut s = format!("{}\n{}", tree.path_of(id).display(), bytes(n.alloc));
        if n.is(DIR) {
            s += &format!(" · {}", look::files(n.files as u64));
        }
        s
    }
}

fn freed_note(n: u64, freed: u64, for_good: bool) -> String {
    let what = if for_good {
        t("gelöscht", "deleted")
    } else {
        t(
            "im Papierkorb. Der Platz wird frei, sobald er geleert ist",
            "in the recycle bin. The space is free once you empty it",
        )
    };
    let many = if n == 1 { String::new() } else { format!(" ({})", count(n)) };
    format!("{}{many} {what}.", bytes(freed))
}

fn write_csv(tree: &Tree, mut out: impl std::io::Write) -> std::io::Result<()> {
    // Excel takes the semicolon in German and needs the mark at the start for umlauts
    let sep = t(";", ",");
    let head = t("Pfad;Größe;Belegt;Geändert;Dateien;Ordner", "Path;Size;Allocated;Modified;Files;Folders");
    writeln!(out, "\u{FEFF}{}", head.replace(';', sep))?;
    let mut stack = vec![tree.root];
    while let Some(i) = stack.pop() {
        let n = tree.node(i);
        let path = tree.path_of(i).display().to_string().replace('"', "\"\"");
        let sign = std::path::MAIN_SEPARATOR_STR;
        let end = if n.is_dir() && !path.ends_with(sign) { sign } else { "" };
        writeln!(
            out,
            "\"{path}{end}\"{sep}{}{sep}{}{sep}{}{sep}{}{sep}{}",
            n.size,
            n.alloc,
            look::date(n.mtime),
            n.files,
            n.dirs
        )?;
        stack.extend(tree.kids(i).iter().rev());
    }
    out.flush()
}

fn low(name: &[u8]) -> impl Iterator<Item = u8> + '_ {
    name.iter().map(|b| b.to_ascii_lowercase())
}

fn compare(tree: &Tree, a: u32, b: u32, s: Sort) -> std::cmp::Ordering {
    let (x, y) = (tree.node(a), tree.node(b));
    let o = match s.by {
        0 => low(tree.name_bytes(a)).cmp(low(tree.name_bytes(b))),
        2 => x.size.cmp(&y.size),
        4 => (x.files, x.dirs).cmp(&(y.files, y.dirs)),
        5 => x.dirs.cmp(&y.dirs),
        6 => x.mtime.cmp(&y.mtime),
        _ => x.alloc.cmp(&y.alloc),
    };
    let o = if s.up { o } else { o.reverse() };
    // otherwise rows would change places when the list is made again
    o.then_with(|| y.size.cmp(&x.size)).then(a.cmp(&b))
}

fn sort_ids(tree: &Tree, ids: &mut [u32], s: Sort) {
    ids.par_sort_unstable_by(|&a, &b| compare(tree, a, b, s));
}

/// Words that must all be in the name, or a pattern with `*` and `?` for the whole name.
struct Query {
    words: Vec<String>,
}

impl Query {
    fn new(q: &str) -> Query {
        Query { words: q.to_lowercase().split_whitespace().map(str::to_string).collect() }
    }

    fn fits(&self, name: &[u8]) -> bool {
        if self.words.is_empty() {
            return true;
        }
        let name = if name.is_ascii() {
            name.to_ascii_lowercase()
        } else {
            String::from_utf8_lossy(name).to_lowercase().into_bytes()
        };
        self.words.iter().all(|w| {
            let w = w.as_bytes();
            if w.contains(&b'*') || w.contains(&b'?') { like(&name, w) } else { name.windows(w.len()).any(|n| n == w) }
        })
    }
}

fn like(name: &[u8], pattern: &[u8]) -> bool {
    let (mut n, mut p, mut star) = (0, 0, None);
    while n < name.len() {
        match pattern.get(p) {
            Some(b'*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(&c) if c == b'?' || c == name[n] => (n, p) = (n + 1, p + 1),
            _ => match &mut star {
                // the star takes one more
                Some((at, from)) => {
                    *from += 1;
                    (p, n) = (*at + 1, *from);
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|&c| c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search() {
        let fits = |q: &str, n: &str| Query::new(q).fits(n.as_bytes());
        for (q, n) in [
            ("", "a"),
            ("urlaub 2026", "Bilder 2026 Urlaub.zip"),
            ("*.MP4", "film.mp4"),
            ("ü", "MÜLL"),
            ("a?c*", "abcdef"),
            ("*a*b", "xaab"),
            ("*", ""),
        ] {
            assert!(fits(q, n), "{q} {n}");
        }
        for (q, n) in [("urlaub 2025", "Urlaub 2026"), ("*.mp4", "film.mp4.txt"), ("a?c", "ac"), ("zu lang", "z")] {
            assert!(!fits(q, n), "{q} {n}");
        }
    }

    #[test]
    fn list_as_csv() {
        look::set_german(true);
        let mut out = Vec::new();
        write_csv(&crate::tree::tests::sample(), &mut out).unwrap();
        let s = String::from_utf8(out).unwrap();
        let lines: Vec<_> = s.lines().collect();
        assert_eq!(lines.len(), 7);
        let top = crate::tree::tests::TOP;
        assert_eq!(lines[1], format!("\"{top}\";35;35;01.01.1970;3;2"));
        assert_eq!(lines[2], format!("\"{top}b.bin\";20;20;01.01.1970;0;0"));
    }

    /// The whole way through the window without a screen: read, choose, delete, search, find duplicates.
    #[test]
    fn a_session() {
        let dir = std::env::temp_dir().join(format!("platzwart_session_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("weg/tief")).unwrap();
        for (f, n) in
            [("weg/a.bin", 90_000), ("weg/tief/b.bin", 50_000), ("bleibt.txt", 70_000), ("gleich.txt", 70_000)]
        {
            std::fs::write(dir.join(f), vec![7; n]).unwrap();
        }
        let ctx = egui::Context::default();
        look::set_up(&ctx);
        let mut app = App::new(&ctx, Some(dir.display().to_string()), Some("unused.png".into()), None);
        app.set.dup_least = 1;
        // a picture is not wanted here, only that nothing is saved
        let frame = |app: &mut App, events: Vec<egui::Event>| {
            let raw = egui::RawInput {
                events,
                focused: true,
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))),
                ..Default::default()
            };
            app.shot.as_mut().unwrap().frames = 0;
            // nothing is drawn, and egui wants to be told that its textures are not needed
            ctx.run_ui(raw, |ui| app.frame(ui)).textures_delta.clear();
        };
        let until = |app: &mut App, done: &dyn Fn(&App) -> bool| {
            let since = Instant::now();
            while !done(app) {
                assert!(since.elapsed().as_secs() < 20);
                std::thread::sleep(Duration::from_millis(5));
                frame(app, vec![]);
            }
        };
        let key = |key, modifiers| {
            vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]
        };
        until(&mut app, &|a| a.tree.is_some());
        frame(&mut app, vec![]);
        assert_eq!(app.rows.len(), 4);
        // the largest is the folder, right below the first row
        frame(&mut app, key(Key::ArrowDown, Modifiers::NONE));
        assert_eq!(app.tree.as_ref().unwrap().name(app.cur), "weg");
        frame(&mut app, key(Key::ArrowRight, Modifiers::NONE));
        frame(&mut app, vec![]);
        assert_eq!(app.rows.len(), 6);
        // the menu of the map stays while the mouse goes into it
        let at = egui::pos2(300.0, 700.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(&mut app, vec![egui::Event::PointerMoved(at)]);
        frame(&mut app, vec![button(true)]);
        frame(&mut app, vec![button(false)]);
        for by in 1..5 {
            frame(&mut app, vec![egui::Event::PointerMoved(at + egui::vec2(8.0, 8.0) * by as f32)]);
            assert!(egui::Popup::is_any_open(&ctx), "{by}");
        }
        frame(&mut app, key(Key::Escape, Modifiers::NONE));
        frame(&mut app, vec![egui::Event::PointerGone]);
        let weg = app.tree.as_ref().unwrap().kids(0)[0];
        app.acts.push(Act::Pick(weg, Modifiers::NONE));
        frame(&mut app, vec![]);
        frame(&mut app, key(Key::Delete, Modifiers::SHIFT));
        assert!(matches!(&app.dialog, Some(Dialog::Delete { list, for_good: true, .. }) if list.len() == 1));
        frame(&mut app, vec![]);
        // Enter on the fresh dialog means no
        frame(&mut app, key(Key::Enter, Modifiers::NONE));
        assert!(app.dialog.is_none() && app.job.is_none() && dir.join("weg").exists());
        let list = app.chosen();
        app.delete(&ctx, list, true);
        until(&mut app, &|a| a.job.is_none());
        assert!(!dir.join("weg").exists() && dir.join("bleibt.txt").exists());
        frame(&mut app, vec![]);
        assert_eq!((app.rows.len(), app.tree.as_ref().unwrap().node(0).files), (3, 2));
        app.acts.push(Act::Search);
        app.files.query = "bleibt".into();
        until(&mut app, &|a| a.files.found == 1);
        app.tab = Tab::Dups;
        app.acts.push(Act::FindDups);
        until(&mut app, &|a| a.groups.as_ref().is_some_and(|g| g.len() == 1));
        app.acts.push(Act::MarkSpare);
        frame(&mut app, vec![]);
        assert_eq!(app.sel.len(), 1);
        // while something is being deleted, its tree stays
        let (tx, rx) = mpsc::channel();
        app.job = Some(clean::Job { rx, at: Default::default(), stop: Default::default(), count: 1, for_good: true });
        app.acts.extend([Act::Home, Act::Scan(dir.display().to_string()), Act::StopDelete]);
        frame(&mut app, vec![]);
        assert!(app.tree.is_some() && app.scan.is_none() && app.job.as_ref().unwrap().stop.load(Relaxed));
        tx.send(Vec::new()).unwrap();
        until(&mut app, &|a| a.job.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

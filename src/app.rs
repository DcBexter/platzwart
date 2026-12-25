//! The state of the program and everything that happens when something is clicked. How it looks is in `view`.

use crate::look::{self, Query, bytes, freed_note, t};
use crate::scan::{self, Drive, Way};
use crate::settings::{self, Settings};
use crate::sys;
use crate::text::reason;
use crate::tree::{DENIED, DIR, GONE, JUNCTION, NONE, Taken, Tree};
use crate::treemap::{self, FREE, Map};
use crate::{clean, dups, update};
use eframe::egui::{self, Color32, Key, Modifiers};
use rayon::prelude::*;
use rust_bausteine::settings::{Problem, save};
use rust_bausteine::update::Event;
use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, mpsc};
use std::time::Duration;

pub const NAME: &str = "Platzwart";
/// More rows than anyone scrolls through; the search finds the others.
pub const MOST_ROWS: usize = 100_000;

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
    SortDups(Sort),
    /// select it and show it in the tree
    Reveal(u32),
    Toggle(u32),
    /// the keyboard has come to this row of a list
    Reach(u32),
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
    /// in this folder
    FindDups(u32),
    StopDups,
    StopDelete,
    /// bring back what went to the recycle bin last
    Undo,
    Mark(dups::Mark),
    LookForUpdate,
    Versions,
    WhatsNew,
    NewVersion,
    About,
    Exit,
}

pub enum Dialog {
    Delete(Question),
    Text { title: String, lines: Vec<String>, bad: bool },
}

/// What is asked before deleting.
#[derive(Default)]
pub struct Question {
    pub list: Vec<u32>,
    pub stays: Vec<(String, &'static str)>,
    /// of so many groups of duplicates no file would be left
    pub lost: usize,
    pub for_good: bool,
    /// not to ask again for the recycle bin; counts only with a yes
    pub never: bool,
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
    pub stale: bool,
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

/// What went to the recycle bin at one time.
struct Binned {
    entries: Vec<(u32, PathBuf)>,
    taken: Taken,
    /// everything was read again since, so the numbers mean nothing any more
    old: bool,
}

/// For each entry why it did not come back, if so.
type Restored = Vec<Result<(), String>>;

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
    drives_rx: mpsc::Receiver<Vec<Drive>>,
    pub admin: bool,
    pub tree: Option<Arc<Tree>>,
    pub way: Way,
    pub took: Duration,
    /// total and free bytes of the drive
    pub space: Option<(u64, u64)>,
    space_rx: Option<mpsc::Receiver<Option<(u64, u64)>>>,
    /// folders the system did not let us look into
    pub denied: usize,
    pub scan: Option<scan::Job>,
    /// folders of the tree that are read again after this scan
    again: Vec<u32>,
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
    /// the folder to look for duplicates in: the one chosen last among the folders
    pub dups_in: u32,
    /// the folder in which those that are shown were found
    pub dups_of: u32,
    pub dups_sort: Sort,
    /// the folders to choose from, while the menu for it is open
    pub spare: Option<Vec<dups::Spare>>,
    pub job: Option<clean::Job>,
    /// the last one at the end
    binned: Vec<Binned>,
    /// what is being brought back
    back: Option<(mpsc::Receiver<Restored>, Binned)>,
    pub dialog: Option<Dialog>,
    /// the dialog has taken the keyboard from a row of the list, and gives it back
    pub from_row: bool,
    pub update: rust_bausteine::update::Updater,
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

fn load_drives(ctx: &egui::Context, known: &[Drive]) -> mpsc::Receiver<Vec<Drive>> {
    let ctx = ctx.clone();
    scan::drives(known, move || ctx.request_repaint())
}

pub fn icon_image() -> egui::ColorImage {
    let png =
        image::load_from_memory(include_bytes!("../packaging/icon.png")).map(|i| i.to_rgba8()).unwrap_or_default();
    egui::ColorImage::from_rgba_unmultiplied([png.width() as usize, png.height() as usize], &png)
}

fn why_not_loaded(problem: &Problem) -> String {
    match problem {
        Problem::Damaged { kept } => format!(
            "{}\n{}",
            t("Sie waren beschädigt. Die alte Datei liegt jetzt hier:", "They were damaged. The old file is now here:"),
            kept.display()
        ),
        Problem::Unreadable(e) => format!(
            "{}\n{e}",
            t(
                "Bis zum nächsten Start gelten die Standardwerte, Änderungen werden nicht gespeichert.",
                "The defaults apply until the next start, changes are not saved."
            )
        ),
    }
}

impl App {
    pub fn new(ctx: &egui::Context, path: Option<String>, shot: Option<PathBuf>, show: Option<String>) -> App {
        let (set, problem, saved) = match &shot {
            // pictures look the same everywhere
            Some(_) => (Settings { no_update_look: true, ask_admin: false, ..Default::default() }, None, Ok(())),
            None => settings::open(&settings::file()),
        };
        let mut app = App {
            set,
            drives: Vec::new(),
            drives_rx: load_drives(ctx, &[]),
            admin: sys::is_admin(),
            tree: None,
            way: Way::Folders,
            took: Duration::ZERO,
            space: None,
            space_rx: None,
            denied: 0,
            scan: None,
            again: Vec::new(),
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
            dups_in: 0,
            dups_of: 0,
            dups_sort: Sort::default(),
            spare: None,
            job: None,
            binned: Vec::new(),
            back: None,
            dialog: None,
            from_row: false,
            update: rust_bausteine::update::Updater::new(update::WINDOW),
            note: String::new(),
            export: None,
            acts: Vec::new(),
            icon: ctx.load_texture("icon", icon_image(), Default::default()),
            shot: shot.map(|file| Shot {
                file,
                frames: 0,
                delete: show.iter().any(|show| show.contains("delete")),
                done: Default::default(),
            }),
            widths: Default::default(),
        };
        app.apply(ctx);
        if let Some(problem) = problem {
            let mut text = why_not_loaded(&problem);
            if app.set.no_update_look {
                text += t("\nDie Suche nach Updates ist aus.", "\nLooking for updates is off.");
            }
            if let Err(e) = saved {
                text += t(
                    "\nDas ließ sich nicht speichern und gilt nur bis zum nächsten Start:\n",
                    "\nThis could not be saved and only holds until the next start:\n",
                );
                text += &reason(&e);
            }
            app.tell(t("Einstellungen nicht geladen", "Settings not loaded"), text, true);
        }
        app.set.update.off = app.set.no_update_look;
        app.update.start(ctx, &update::at_start(&app.set.update, update::is_off_by_variable()));
        if let Some(p) = path {
            app.begin(ctx, p);
        }
        // several at once: `light,about`
        for show in show.iter().flat_map(|show| show.split(',')) {
            app.show(ctx, show);
        }
        app
    }

    /// One of the things `--show` names, for pictures.
    fn show(&mut self, ctx: &egui::Context, what: &str) {
        match what {
            "about" => self.update.open_about(),
            "update" => {
                self.set.update.found = "9.9.9".into();
                self.set.update.notes =
                    "## Neu in 9.9.9\n- **Suche:** findet jetzt auch Ordner\n- Behebt kleine Fehler".into();
                self.update.open_newer();
            }
            "files" => self.tab = Tab::Files,
            "dups" => self.tab = Tab::Dups,
            "dark" => {
                self.set.theme = "dark".into();
                self.apply(ctx);
            }
            "light" => {
                self.set.theme = "light".into();
                self.apply(ctx);
            }
            _ => {}
        }
    }

    /// Language and colours as in the settings.
    pub fn apply(&mut self, ctx: &egui::Context) {
        look::set_german(self.set.is_german());
        ctx.set_theme(match &*self.set.theme {
            "dark" => egui::ThemePreference::Dark,
            "light" => egui::ThemePreference::Light,
            _ => egui::ThemePreference::System,
        });
        self.tiles.stale = true;
    }

    pub fn save(&mut self) {
        if self.shot.is_some() {
            return;
        }
        if let Err(e) = save(&settings::file(), &self.set) {
            self.note = format!("{}: {e}", t("Einstellungen nicht gespeichert", "Settings not saved"));
        }
    }

    pub fn dialog(&mut self, d: Dialog) {
        self.dialog = Some(d);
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
        self.scan.is_some() || self.changes_files()
    }

    /// Whether something is being deleted or brought back. It belongs to this tree, which must stay until then.
    pub fn changes_files(&self) -> bool {
        self.job.is_some() || self.back.is_some()
    }

    pub fn brings_back(&self) -> bool {
        self.back.is_some()
    }

    pub fn can_undo(&self) -> bool {
        !self.busy() && !self.binned.is_empty()
    }

    // ---- reading

    fn drive_of(&self, path: &str) -> Option<Drive> {
        let same = |d: &&Drive| d.path == path;
        self.drives.iter().find(same).cloned().or_else(|| sys::near_drives().iter().find(same).cloned())
    }

    fn begin(&mut self, ctx: &egui::Context, path: String) {
        // where it leads is left to the thread that reads: a drive may not answer
        let path = sys::plain(&path);
        let ask = sys::CAN_ELEVATE && !self.admin && self.set.ask_admin && scan::is_drive(&path);
        let ask = ask && self.drive_of(&path).is_some_and(|d| d.wants_admin());
        if ask && sys::start_as_admin(Some(&path)) {
            return ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.note.clear();
        self.start_scan(ctx, path, None);
    }

    /// Reads these folders of the tree again, one after the other.
    fn read_again(&mut self, ctx: &egui::Context, mut ids: Vec<u32>) {
        let (Some(tree), Some(id)) = (&self.tree, ids.pop()) else { return };
        self.start_scan(ctx, tree.path_of(id).display().to_string(), Some(id));
        self.again = ids;
    }

    fn start_scan(&mut self, ctx: &egui::Context, path: String, into: Option<u32>) {
        self.stop_scan();
        let ctx = ctx.clone();
        self.scan = Some(scan::start(path, into, move || ctx.request_repaint()));
    }

    fn stop_scan(&mut self) {
        self.again.clear();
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
        for b in &mut self.binned {
            (b.old, b.taken) = (true, Taken::default());
        }
        (self.tree, self.space, self.space_rx) = (None, None, None);
        self.sel.clear();
        self.open.clear();
        self.rows.clear();
        (self.cur, self.anchor, self.only) = (NONE, NONE, None);
        self.files = Files { sort: self.files.sort, stale: true, ..Default::default() };
        self.tiles = Tiles::default();
    }

    fn scanned(&mut self, ctx: &egui::Context, s: scan::Job, (r, took): scan::Read) {
        match (r, s.into) {
            // that a folder could not be deleted says more than that it cannot be read either
            (Err(_), Some(_)) if self.dialog.is_some() => {}
            (Err(e), _) => {
                let title = format!("{} {}", s.path, t("lässt sich nicht lesen", "cannot be read"));
                self.tell(&title, e, true);
            }
            (Ok((new, _)), Some(id)) => {
                if let Some(tree) = &mut self.tree
                    && !tree.node(id).is(GONE)
                {
                    if let Err(why) = Arc::make_mut(tree).replace(id, new) {
                        self.note = why.into();
                    }
                    self.changed(ctx);
                }
            }
            (Ok((new, way)), None) => {
                self.forget();
                self.open.insert(new.root);
                (self.cur, self.anchor, self.tiles.root) = (new.root, new.root, new.root);
                (self.dups_in, self.dups_of) = (new.root, new.root);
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
        let again = std::mem::take(&mut self.again);
        self.read_again(ctx, again);
    }

    /// The tree is a different one now: everything made from it is made again.
    fn changed(&mut self, ctx: &egui::Context) {
        self.keep_dups_sorted();
        let Some(tree) = &self.tree else { return };
        self.sel.retain(|&i| !tree.node(i).is(GONE));
        if self.cur != NONE && tree.node(self.cur).is(GONE) {
            self.cur = NONE;
        }
        if tree.node(self.tiles.root).is(GONE) {
            self.tiles.root = tree.root;
        }
        if tree.node(self.dups_in).is(GONE) {
            self.dups_in = tree.root;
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
        self.denied = tree.nodes.par_iter().filter(|n| n.is(DENIED) && !n.is(GONE)).count();
        (self.rows_stale, self.files.stale, self.tiles.stale) = (true, true, true);
        // a network drive may be gone by now
        let path = tree.path.clone();
        self.space_rx = Some(background(ctx, move || sys::space(&path)));
        self.drives_rx = load_drives(ctx, &self.drives);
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
                self.stay_on_row(ctx);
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

    /// New groups come sorted by what they bring.
    fn keep_dups_sorted(&mut self) {
        if self.dups_sort != Sort::default() {
            self.sort_dups();
        }
    }

    /// Sorts the files of each group, and the groups by their first file. By what they take up, a group counts with
    /// what deleting all but one would bring.
    fn sort_dups(&mut self) {
        let (s, Some(tree)) = (self.dups_sort, &mut self.tree) else { return };
        let tree = Arc::make_mut(tree);
        let Some(mut groups) = tree.groups.take() else { return };
        if s.by == Sort::default().by {
            groups.iter_mut().for_each(|g| g.ids.sort_unstable());
            dups::in_order(&mut groups);
            if s.up {
                groups.reverse();
            }
        } else {
            groups.iter_mut().for_each(|g| g.ids.sort_unstable_by(|&a, &b| compare(tree, a, b, s)));
            groups.par_sort_unstable_by(|a, b| compare(tree, a.ids[0], b.ids[0], s));
        }
        tree.groups = Some(groups);
    }

    // ---- choosing

    /// The rows of the list in front, for choosing from one to another with Shift.
    fn shown(&self) -> Vec<u32> {
        match self.tab {
            Tab::Folders => self.rows.iter().map(|r| r.0).collect(),
            Tab::Files => self.files.ids.clone(),
            Tab::Dups => {
                let groups = self.tree.iter().flat_map(|t| &t.groups).flatten();
                groups.flat_map(|g| g.ids.iter().copied()).collect()
            }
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
                return self.aim();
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
        self.aim();
    }

    /// Duplicates are looked for in the folder that is chosen among the folders, otherwise everywhere. What is chosen in
    /// the other lists changes nothing about that.
    fn aim(&mut self) {
        if let Some(tree) = self.tree.as_ref().filter(|_| self.tab == Tab::Folders) {
            let one = self.sel.first().filter(|&&i| self.sel.len() == 1 && tree.can_go_in(i));
            self.dups_in = one.copied().unwrap_or(tree.root);
        }
    }

    fn reveal(&mut self, id: u32) {
        let Some(tree) = &self.tree else { return };
        for a in tree.above(id) {
            self.rows_stale |= self.open.insert(a);
        }
        self.pick(id, Modifiers::NONE);
        self.scroll_to_cur = true;
    }

    /// What is no longer in the list is not chosen any more, and the row nearest to it is the current one.
    fn leave_rows(&mut self, before: &[u32]) {
        let shown: HashSet<u32> = self.shown().into_iter().collect();
        for i in before.iter().filter(|i| !shown.contains(i)) {
            self.sel.remove(i);
        }
        if let Some(at) = before.iter().position(|&i| i == self.cur) {
            let (above, below) = before.split_at(at);
            let near = below.iter().chain(above.iter().rev()).copied().find(|i| shown.contains(i)).unwrap_or(NONE);
            if near != self.cur {
                (self.cur, self.anchor) = (near, near);
            }
        }
    }

    /// When the keyboard is on a row, it goes to the current one, wherever that is by now.
    pub fn stay_on_row(&mut self, ctx: &egui::Context) {
        self.scroll_to_cur |= crate::view::on_row(ctx);
    }

    /// The chosen entries without those that lie in another chosen one.
    pub fn chosen(&self) -> Vec<u32> {
        let Some(tree) = &self.tree else { return Vec::new() };
        // asked for in each frame, and mostly there are only files, however many
        let dirs: BTreeSet<u32> = self.sel.iter().copied().filter(|&i| tree.node(i).is_dir()).collect();
        let inside = |i| !dirs.is_empty() && tree.up(i).skip(1).any(|a| dirs.contains(&a));
        self.sel.iter().copied().filter(|&i| !inside(i)).collect()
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
        let (list, stays) = clean::may_go(&tree, &self.chosen());
        if list.is_empty() {
            if let Some((path, why)) = stays.into_iter().next() {
                self.tell(t("Bleibt besser stehen", "Better left alone"), format!("{path}\n{why}"), false);
            }
            return;
        }
        let lost = tree.lost(&list);
        if for_good || self.set.ask_bin || !stays.is_empty() || lost > 0 {
            self.dialog(Dialog::Delete(Question { list, stays, lost, for_good, never: !self.set.ask_bin }));
        } else {
            self.delete(ctx, list, false);
        }
    }

    pub fn delete(&mut self, ctx: &egui::Context, list: Vec<u32>, for_good: bool) {
        let Some(tree) = &self.tree else { return };
        let ctx = ctx.clone();
        self.job = Some(clean::start(tree, &list, for_good, move || ctx.request_repaint()));
    }

    fn deleted(&mut self, ctx: &egui::Context, done: Vec<clean::Done>, for_good: bool) {
        let mut rows = self.shown();
        let below = rows.split_off(rows.iter().position(|&i| i == self.cur).unwrap_or(rows.len()));
        let Some(tree) = &mut self.tree else { return };
        let tree = Arc::make_mut(tree);
        let ids: HashSet<u32> = done.iter().map(|d| d.id).collect();
        let stays = |i: &u32| !tree.up(*i).any(|a| ids.contains(&a));
        let (below, above): (Vec<u32>, Vec<u32>) =
            (below.into_iter().filter(stays).collect(), rows.into_iter().rev().filter(stays).collect());
        let (mut gone, mut freed, mut bad, mut again) = (Vec::new(), 0, Vec::new(), Vec::new());
        let entries: Vec<_> = done.iter().filter(|d| d.gone).map(|d| (d.id, d.path.clone())).collect();
        let denied = done.iter().any(|d| d.denied);
        for d in done {
            if d.gone {
                freed += tree.node(d.id).alloc;
                gone.push(d.id);
            } else {
                bad.push(format!("{}: {}", d.path.display(), d.error.unwrap_or_default()));
                again.extend(Some(d.id).filter(|&id| !d.whole && tree.node(id).is_dir()));
            }
        }
        if !for_good && !gone.is_empty() {
            self.binned.push(Binned { entries, taken: tree.taken(&gone), old: false });
        }
        if gone.contains(&tree.root) {
            // nothing is left to show
            self.one(ctx, Act::Home);
            return self.tell(t("Fertig", "Done"), freed_note(1, freed, for_good), false);
        }
        tree.remove(&gone);
        self.sel.clear();
        self.changed(ctx);
        // the row that moves up takes the place of the deleted one
        if self.tab == Tab::Folders {
            if let Some(&i) = below.first() {
                self.pick(i, Modifiers::NONE);
            }
        } else if self.cur == NONE {
            // in the other lists only the keyboard goes there, and nothing is chosen that nobody chose
            let shown: HashSet<u32> = self.shown().into_iter().collect();
            self.cur = below.into_iter().chain(above).find(|i| shown.contains(i)).unwrap_or(NONE);
            self.anchor = self.cur;
        }
        self.stay_on_row(ctx);
        if !gone.is_empty() {
            self.note = freed_note(gone.len() as u64, freed, for_good);
        }
        // some of these folders may be empty by now
        self.read_again(ctx, again);
        if !bad.is_empty() {
            if sys::CAN_ELEVATE && !self.admin && denied {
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

    fn undo(&mut self, ctx: &egui::Context) {
        if self.tree.is_none() || !self.can_undo() {
            return;
        }
        let Some(last) = self.binned.pop() else { return };
        let paths: Vec<PathBuf> = last.entries.iter().map(|e| e.1.clone()).collect();
        self.note.clear();
        self.back = Some((background(ctx, move || clean::restore(&paths)), last));
    }

    fn restored(&mut self, ctx: &egui::Context, last: Binned, done: Restored) {
        let Some(tree) = &mut self.tree else { return };
        let (mut back, mut bad) = (Vec::new(), Vec::new());
        for ((id, path), r) in last.entries.into_iter().zip(done) {
            match r {
                Ok(()) => back.push((id, path)),
                Err(why) => bad.push(format!("{}: {why}", path.display())),
            }
        }
        let ids: HashSet<u32> = back.iter().map(|b| b.0).collect();
        let again = if !last.old {
            Arc::make_mut(tree).bring_back(&last.taken, &ids)
        } else if back.iter().any(|b| b.1.starts_with(&tree.path)) {
            vec![tree.root]
        } else {
            Vec::new()
        };
        self.changed(ctx);
        if !last.old {
            self.choose_again(&ids);
        }
        if let Some((_, path)) = back.first() {
            self.note = if back.len() == 1 {
                let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
                format!("{} {}", name, t("ist wieder da.", "is back."))
            } else {
                format!("{} {}", look::count(back.len() as u64), t("Einträge sind wieder da.", "entries are back."))
            };
        }
        self.read_again(ctx, again);
        if !bad.is_empty() {
            let title = t("Nicht alles ließ sich zurückholen", "Not everything could be brought back").into();
            self.dialog(Dialog::Text { title, lines: bad, bad: true });
        }
    }

    /// Chooses what came back, so that one sees where it is.
    fn choose_again(&mut self, ids: &HashSet<u32>) {
        let Some(tree) = &self.tree else { return };
        self.sel = ids.iter().copied().filter(|&i| !tree.node(i).is(GONE)).collect();
        for a in self.sel.iter().flat_map(|&i| tree.above(i)) {
            self.open.insert(a);
        }
        self.rows_stale = true;
        self.cur = self.sel.first().copied().unwrap_or(self.cur);
        (self.anchor, self.scroll_to_cur) = (self.cur, true);
        self.aim();
    }

    // ---- updates

    /// The windows for updates and about the program, in front of everything else.
    pub fn update_window(&mut self, ctx: &egui::Context) {
        match self.update.show(ctx, self.icon.id(), &mut self.set.update) {
            Some(Event::Save) => {
                self.set.no_update_look = self.set.update.off;
                self.save();
            }
            Some(Event::Install(_)) if self.busy() => {
                let text = t(
                    "Im Hintergrund wird noch gearbeitet. Bitte danach noch einmal versuchen.",
                    "Work is still going on in the background. Please try again after it.",
                );
                self.tell("Update", text, false);
            }
            Some(Event::Install(version)) => {
                self.save();
                self.update.install(ctx, version);
            }
            None => {}
        }
    }

    // ---- each frame

    /// Takes in what threads have finished.
    pub fn collect(&mut self, ctx: &egui::Context) {
        if let Some(d) = self.drives_rx.try_iter().last() {
            self.drives = d;
        }
        if let Some(now) = self.space_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            let before = self.space;
            (self.space, self.space_rx) = (now.or(before), None);
            self.tiles.stale |= self.set.free && self.space != before;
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
        if let Some(done) = self.back.as_ref().and_then(|b| b.0.try_recv().ok())
            && let Some((_, last)) = self.back.take()
        {
            self.restored(ctx, last, done);
        }
        if let Some((g, within)) = self.dups.as_ref().and_then(|d| Some((d.rx.try_recv().ok()?, d.within))) {
            (self.dups, self.dups_of) = (None, within);
            let before = self.shown();
            if let Some(tree) = &mut self.tree {
                Arc::make_mut(tree).found(g);
            }
            self.keep_dups_sorted();
            if self.tab == Tab::Dups {
                self.leave_rows(&before);
            }
            self.stay_on_row(ctx);
        }
        if let Some(r) = self.export.as_ref().and_then(|e| e.try_recv().ok()) {
            self.export = None;
            match r {
                Ok(p) => self.note = format!("{} {}", t("Gespeichert:", "Saved:"), p.display()),
                Err(e) => self.tell(t("Die Datei ließ sich nicht speichern", "The file could not be saved"), e, true),
            }
        }
        if self.busy() || self.dups.is_some() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }

    pub fn keys(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() || self.update.is_open() || self.tree.is_none() || self.scan.is_some() {
            return;
        }
        if hit(ctx, Modifiers::COMMAND, Key::F) {
            self.acts.push(Act::Search);
        }
        if hit(ctx, Modifiers::NONE, Key::F5) {
            self.acts.push(Act::Rescan);
        }
        self.list_keys(ctx);
    }

    /// The keys for what is chosen, unless a button or a menu has the keyboard.
    fn list_keys(&mut self, ctx: &egui::Context) {
        let focus = ctx.memory(|m| m.focused());
        let on_row = crate::view::on_row(ctx);
        if focus.is_some() && !on_row || egui::Popup::is_any_open(ctx) {
            return;
        }
        let arrows = [Key::ArrowDown, Key::ArrowUp, Key::ArrowLeft, Key::ArrowRight];
        if on_row && ctx.input(|i| arrows.iter().any(|&k| i.key_pressed(k))) {
            // they move the choice, and the keyboard goes along with it
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        if hit(ctx, Modifiers::SHIFT, Key::Delete) {
            self.acts.push(Act::Delete { for_good: true });
        } else if hit(ctx, Modifiers::NONE, Key::Delete) {
            self.acts.push(Act::Delete { for_good: false });
        }
        if hit(ctx, Modifiers::COMMAND, Key::Z) {
            self.acts.push(Act::Undo);
        }
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            self.acts.push(Act::CopyPath);
        }
        if hit(ctx, Modifiers::ALT, Key::Enter) {
            self.acts.push(Act::Properties);
        } else if hit(ctx, Modifiers::NONE, Key::Enter) {
            self.enter();
        }
        if hit(ctx, Modifiers::NONE, Key::Backspace) {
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
        if hit(ctx, Modifiers::NONE, Key::ArrowRight) {
            self.go_in();
        }
        if hit(ctx, Modifiers::NONE, Key::ArrowLeft) {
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
            Act::Scan(_) | Act::PickFolder | Act::Home | Act::Admin if self.changes_files() => {}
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
                self.drives_rx = load_drives(ctx, &self.drives);
            }
            Act::Admin => self.restart_as_admin(ctx),
            Act::Pick(id, m) => self.pick(id, m),
            Act::SortDups(s) => {
                self.dups_sort = s;
                self.sort_dups();
                self.stay_on_row(ctx);
            }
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
            // what is chosen must be what the keyboard is on
            Act::Reach(_) if self.shown().contains(&self.cur) => self.scroll_to_cur = true,
            Act::Reach(id) => self.pick(id, Modifiers::NONE),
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
            Act::FindDups(id) => {
                (self.tab, self.dups_in) = (Tab::Dups, id);
                self.find_dups(ctx);
            }
            Act::StopDups => self.stop_dups(),
            Act::StopDelete => {
                if let Some(j) = &self.job {
                    j.stop.store(true, Relaxed);
                }
            }
            Act::Undo => self.undo(ctx),
            Act::Mark(how) => self.mark(how),
            Act::LookForUpdate => self.update.look(ctx),
            Act::Versions => self.update.list_versions(ctx),
            Act::WhatsNew => self.update.whats_new(ctx),
            Act::NewVersion => self.update.open_newer(),
            Act::About => self.update.open_about(),
            Act::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    /// Reads a folder of the tree again, or everything when it is the root.
    fn rescan(&mut self, ctx: &egui::Context, id: u32) {
        let Some(tree) = self.tree.as_ref().filter(|_| !self.busy()) else { return };
        if id == tree.root {
            return self.begin(ctx, tree.path.clone());
        }
        // what lies behind a junction would count twice
        if tree.node(id).is(JUNCTION) {
            return;
        }
        self.note.clear();
        self.read_again(ctx, vec![id]);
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
        self.stop_dups();
        let Some(tree) = &self.tree else { return };
        let ctx = ctx.clone();
        self.dups = Some(dups::start(tree.clone(), self.dups_in, self.set.dup_least, move || ctx.request_repaint()));
        self.save();
    }

    /// Of each group of duplicates these files.
    fn mark(&mut self, how: dups::Mark) {
        let Some(tree) = &self.tree else { return };
        self.sel.clear();
        for g in tree.groups.iter().flatten() {
            self.sel.extend(g.marked(tree, how));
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
            // look: the map
            (Color32::from_gray(20), Color32::from_rgb(52, 55, 62))
        } else {
            // look: the map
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

fn hit(ctx: &egui::Context, m: Modifiers, k: Key) -> bool {
    ctx.input_mut(|i| i.consume_key(m, k))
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

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Ordner ─ eins, and zwei beside it with the same content. There is no such folder, as the program is told to delete.
    fn with_copies(ctx: &egui::Context) -> App {
        use crate::tree::{Node, Part, tests::w};
        rust_bausteine::look::set_up(ctx, rust_bausteine::look::Density::Normal);
        let mut app = App::new(ctx, None, Some("x".into()), None);
        let mut part = Part::default();
        part.nodes.push(Node { flags: DIR, ..Default::default() });
        part.add(&w("Ordner"), Node { flags: DIR, ..Default::default() });
        part.add(&w("eins"), Node { size: 5, alloc: 5, parent: 1, ..Default::default() });
        part.add(&w("zwei"), Node { size: 5, alloc: 5, ..Default::default() });
        let nowhere = std::env::temp_dir().join(format!("platzwart-keine-kopien-{}", std::process::id()));
        let mut tree = Tree::build(part, 0, nowhere.display().to_string());
        tree.groups = Some(vec![dups::Group { size: 5, ids: vec![2, 3] }]);
        app.tree = Some(Arc::new(tree));
        app.set.ask_bin = false;
        app
    }

    fn id(app: &App, name: &str) -> u32 {
        let tree = app.tree.as_ref().unwrap();
        (0..tree.nodes.len() as u32).find(|&i| !tree.node(i).is(GONE) && tree.name(i) == name).unwrap()
    }

    fn settle(app: &mut App, ctx: &egui::Context) {
        while app.busy() || app.dups.is_some() {
            std::thread::sleep(Duration::from_millis(1));
            app.collect(ctx);
        }
    }

    fn search(app: &mut App, ctx: &egui::Context, least: u64) {
        app.set.dup_least = least;
        app.one(ctx, Act::FindDups(0));
    }

    fn read(app: &mut App, ctx: &egui::Context, folder: &str) {
        app.one(ctx, Act::RescanFolder(id(app, folder)));
    }

    fn delete(app: &mut App, ctx: &egui::Context, names: &[&str]) {
        app.delete(ctx, names.iter().map(|name| id(app, name)).collect(), true);
    }

    /// Whatever happened since files alike were found, as long as this is the same tree: the last ones do not go without a
    /// question, in no list, and after a yes they do.
    #[test]
    fn the_last_copy_is_never_forgotten() {
        type Step = fn(&mut App, &egui::Context);
        // a step that is not the last may end or not before the next one begins
        let steps: [(&str, &[Step]); 13] = [
            ("nothing", &[]),
            ("a search runs", &[|app, ctx| search(app, ctx, 1)]),
            ("a search is stopped", &[|app, ctx| search(app, ctx, 1), |app, ctx| app.one(ctx, Act::StopDups)]),
            ("a search ends", &[|app, ctx| search(app, ctx, 1), settle]),
            ("a search for larger files ends", &[|app, ctx| search(app, ctx, 1 << 20), settle]),
            ("a folder is read again", &[|app, ctx| read(app, ctx, "eins"), settle]),
            (
                "one after the other is",
                &[|app, ctx| read(app, ctx, "eins"), settle, |app, ctx| read(app, ctx, "zwei"), settle],
            ),
            (
                "read again during a search",
                &[|app, ctx| search(app, ctx, 1), |app, ctx| read(app, ctx, "eins"), settle],
            ),
            (
                "a copy goes during a search",
                &[|app, ctx| search(app, ctx, 1), |app, ctx| delete(app, ctx, &["a"]), settle],
            ),
            (
                "one after the other goes",
                &[|app, ctx| delete(app, ctx, &["a"]), settle, |app, ctx| delete(app, ctx, &["c"]), settle],
            ),
            ("a folder and a file go", &[|app, ctx| delete(app, ctx, &["eins", "c"]), settle]),
            (
                "deleting is stopped",
                &[|app, ctx| delete(app, ctx, &["a", "c"]), |app, ctx| app.one(ctx, Act::StopDelete), settle],
            ),
            (
                "a folder went only in part",
                &[
                    |app, ctx| {
                        let (id, error) = (id(app, "eins"), Some("x".into()));
                        let path = app.tree.as_ref().unwrap().path_of(id);
                        let part = clean::Done { id, path, error, whole: false, denied: false, gone: false };
                        app.deleted(ctx, vec![part], true);
                    },
                    settle,
                ],
            ),
        ];
        let ctx = egui::Context::default();
        let dir = std::env::temp_dir().join(format!("platzwart-letzte-{}", std::process::id()));
        for (what, steps) in steps {
            let _ = std::fs::remove_dir_all(&dir);
            for (folder, file) in [("eins", "a"), ("zwei", "b"), (".", "c")] {
                std::fs::create_dir_all(dir.join(folder)).unwrap();
                std::fs::write(dir.join(folder).join(file), "gleich").unwrap();
            }
            let mut app = with_copies(&ctx);
            app.tree = Some(Arc::new(scan::scan(dir.to_str().unwrap(), false, &Default::default()).unwrap().0));
            search(&mut app, &ctx, 1);
            settle(&mut app, &ctx);
            for step in steps {
                step(&mut app, &ctx);
            }
            let left = |app: &App| -> Vec<u32> {
                let tree = app.tree.as_ref().unwrap();
                (0..tree.nodes.len() as u32).filter(|&i| !tree.node(i).is(GONE | DIR)).collect()
            };
            let files = left(&app);
            assert!(!files.is_empty(), "{what}");
            let tree = app.tree.clone().unwrap();
            let folders = files.iter().map(|&i| if tree.name(i) == "c" { i } else { tree.node(i).parent });
            for (tab, sel) in [Tab::Folders, Tab::Files, Tab::Dups].into_iter().flat_map(|tab| {
                [files.clone(), folders.clone().collect(), files.iter().copied().chain(folders.clone()).collect()]
                    .map(|sel| (tab, sel))
            }) {
                (app.tab, app.sel, app.dialog) = (tab, sel.into_iter().collect(), None);
                app.one(&ctx, Act::Delete { for_good: false });
                let asks = matches!(&app.dialog, Some(Dialog::Delete(q)) if q.lost == 1);
                assert!(asks && app.job.is_none(), "{what}: {tab:?} {:?}", app.sel);
            }
            let Some(Dialog::Delete(q)) = app.dialog.take() else { unreachable!() };
            app.delete(&ctx, q.list, true);
            settle(&mut app, &ctx);
            assert!(left(&app).is_empty() && !dir.join("c").exists() && !dir.join("zwei").exists(), "{what}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// From the recycle bin into the list of the duplicates, the last deletion first, whatever was read in between.
    #[test]
    fn what_went_to_the_bin_can_be_brought_back() {
        let ctx = egui::Context::default();
        let dir = std::env::temp_dir().join(format!("platzwart-zurueck-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (folder, file) in [("eins", "a.txt"), ("zwei", "b.txt"), (".", "c.txt")] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            std::fs::write(dir.join(folder).join(file), "gleich").unwrap();
        }
        let mut app = with_copies(&ctx);
        app.tree = Some(Arc::new(scan::scan(dir.to_str().unwrap(), false, &Default::default()).unwrap().0));
        app.tab = Tab::Dups;
        search(&mut app, &ctx, 1);
        settle(&mut app, &ctx);
        let state = |app: &App| {
            let tree = app.tree.as_ref().unwrap();
            (format!("{:?}", tree.groups), tree.node(0).files, tree.node(0).alloc, tree.node(0).dirs)
        };
        let recycle = |app: &mut App, name: &str| {
            app.delete(&ctx, vec![id(app, name)], false);
            settle(app, &ctx);
            assert!(app.dialog.is_none() && app.can_undo(), "{name}");
        };
        let undo = |app: &mut App| {
            app.one(&ctx, Act::Undo);
            settle(app, &ctx);
            assert!(app.dialog.is_none(), "{}", app.note);
        };
        let whole = state(&app);
        assert!(!app.can_undo());
        // a file, then the folder of another
        recycle(&mut app, "a.txt");
        let one = state(&app);
        recycle(&mut app, "zwei");
        assert!(app.tree.as_ref().unwrap().groups.as_ref().unwrap().is_empty());
        undo(&mut app);
        assert!(state(&app) == one && dir.join("zwei").join("b.txt").exists());
        undo(&mut app);
        assert!(state(&app) == whole && dir.join("eins").join("a.txt").exists() && !app.can_undo());
        assert_eq!((app.sel.clone(), &*app.note), ([id(&app, "a.txt")].into(), "a.txt ist wieder da."));
        // the folder was read again, then everything
        recycle(&mut app, "a.txt");
        read(&mut app, &ctx, "eins");
        settle(&mut app, &ctx);
        undo(&mut app);
        assert_eq!(state(&app).1, 3);
        recycle(&mut app, "c.txt");
        app.one(&ctx, Act::Rescan);
        settle(&mut app, &ctx);
        assert_eq!(state(&app).1, 2);
        undo(&mut app);
        assert!(state(&app).1 == 3 && dir.join("c.txt").exists());
        // for good is for good, and what is not in the recycle bin any more is said
        delete(&mut app, &ctx, &["c.txt"]);
        settle(&mut app, &ctx);
        assert!(!app.can_undo());
        let gone = (id(&app, "b.txt"), dir.join("nie da gewesen"));
        app.binned.push(Binned { entries: vec![gone], taken: Taken::default(), old: false });
        app.one(&ctx, Act::Undo);
        settle(&mut app, &ctx);
        assert!(
            matches!(&app.dialog, Some(Dialog::Text { lines, bad: true, .. }) if lines[0].contains("nicht mehr im Papierkorb"))
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_comes_too_late_or_finds_no_room() {
        let ctx = egui::Context::default();
        let mut app = with_copies(&ctx);
        let mut part = crate::tree::Part::default();
        part.nodes.push(crate::tree::Node { flags: DIR, ..Default::default() });
        part.names.resize(1 << 20, 0);
        app.tree = Some(Arc::new(Tree::build(part, 0, "x".into())));
        let job = scan::start("gibt es nicht".into(), Some(0), || {});
        app.scanned(&ctx, job, (Ok((crate::tree::tests::sample(), Way::Folders)), Duration::ZERO));
        assert!(app.note.contains("Kein Platz mehr") && app.tree.as_ref().unwrap().nodes.len() == 1);
        // how full the drive before was
        let (tx, rx) = mpsc::channel();
        app.space_rx = Some(rx);
        app.one(&ctx, Act::Home);
        let _ = tx.send(Some((2, 1)));
        app.collect(&ctx);
        assert!(app.space.is_none());
    }

    /// Only then Windows can be asked for rights, and with a quote in the path never.
    #[cfg(windows)]
    #[test]
    fn a_drive_is_known_however_it_is_written() {
        let ctx = egui::Context::default();
        let mut app = with_copies(&ctx);
        for path in ["q:", "q:/", "Q:\"", " \"Q:\\\" "] {
            app.one(&ctx, Act::Scan(path.into()));
            assert_eq!(app.scan.as_ref().unwrap().path, "Q:\\", "{path}");
        }
        app.one(&ctx, Act::Scan("\"D:/a b\"".into()));
        assert_eq!(app.scan.as_ref().unwrap().path, "D:\\a b");
        // with more rights the program starts in another folder
        app.one(&ctx, Act::Scan("gibt es nicht".into()));
        let whole = std::env::current_dir().unwrap().join("gibt es nicht");
        assert_eq!(app.scan.as_ref().unwrap().path, whole.display().to_string());
        app.stop_scan();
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
        rust_bausteine::look::set_up(&ctx, rust_bausteine::look::Density::Normal);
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
            let since = std::time::Instant::now();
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
        assert_eq!((app.rows.len(), app.denied), (4, 0));
        until(&mut app, &|a| a.space.is_some());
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
        // what lies in a chosen folder goes with it and does not count twice
        app.sel = app.rows.iter().map(|r| r.0).filter(|&i| i != 0).collect();
        assert!(app.sel.len() == 5 && app.chosen().len() == 3 && app.chosen().contains(&weg));
        app.acts.push(Act::Pick(weg, Modifiers::NONE));
        frame(&mut app, vec![]);
        frame(&mut app, key(Key::Delete, Modifiers::SHIFT));
        let asks = |app: &App| matches!(&app.dialog, Some(Dialog::Delete(q)) if q.for_good && q.list.len() == 1);
        assert!(asks(&app));
        // a folder that cannot be read again does not take the question away
        let failed = scan::start("gibt es nicht".into(), Some(weg), || {});
        app.scanned(&ctx, failed, (Err("x".into()), Duration::ZERO));
        assert!(asks(&app));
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
        app.acts.push(Act::FindDups(0));
        until(&mut app, &|a| a.tree.as_ref().unwrap().groups.as_ref().is_some_and(|g| g.len() == 1));
        app.acts.push(Act::Mark(dups::Mark::ButNewest));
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
        // of several folders something is left: each of them is read again, the others stay as they are
        for name in ["halb", "auch", "offen"] {
            std::fs::create_dir_all(dir.join(name).join("tief")).unwrap();
        }
        app.acts.push(Act::Rescan);
        until(&mut app, &|a| a.scan.is_none() && a.tree.as_ref().unwrap().node(0).dirs == 6);
        let find = |app: &App, name: &str| {
            let tree = app.tree.as_ref().unwrap();
            tree.kids(0).iter().copied().find(|&k| tree.name(k) == name).unwrap()
        };
        let [half, too, open] = ["halb", "auch", "offen"].map(|name| find(&app, name));
        app.open.insert(open);
        let left = |id, name: &str, denied| {
            let (path, error) = (dir.join(name), Some("x".into()));
            clean::Done { id, path, error, whole: false, denied, gone: false }
        };
        for name in ["halb", "auch"] {
            std::fs::remove_dir(dir.join(name).join("tief")).unwrap();
        }
        let lines = |app: &App| match &app.dialog {
            Some(Dialog::Text { lines, bad: true, .. }) => lines.len(),
            _ => 0,
        };
        app.admin = false;
        app.deleted(&ctx, vec![left(half, "halb", false), left(too, "auch", false)], true);
        assert_eq!(lines(&app), 2);
        app.note = "frei".into();
        until(&mut app, &|a| a.scan.is_none());
        let tree = app.tree.clone().unwrap();
        assert_eq!([half, too, open].map(|id| tree.node(id).dirs), [0, 0, 1]);
        assert!(tree.node(0).dirs == 4 && app.note == "frei" && app.open.contains(&open) && find(&app, "auch") == too);
        // rights are only worth a word where they are missing
        app.deleted(&ctx, vec![left(half, "halb", true)], true);
        assert_eq!(lines(&app), 1 + sys::CAN_ELEVATE as usize);
        until(&mut app, &|a| a.scan.is_none());
        // nothing of it was deleted, so there is nothing to read again
        app.deleted(&ctx, vec![clean::Done { whole: true, ..left(half, "halb", false) }], false);
        assert!(lines(&app) == 1 && app.scan.is_none());
        app.dialog = None;
        // the folder that was read itself
        app.delete(&ctx, vec![0], true);
        until(&mut app, &|a| a.job.is_none());
        assert!(!dir.exists() && app.tree.is_none() && matches!(app.dialog, Some(Dialog::Text { bad: false, .. })));
    }
}

//! The view for the terminal: choose a drive, walk through its folders, search, put things into the recycle bin.
//! It uses the sixteen colours of the terminal, so that it fits light and dark ones.

use super::{News, Show, bar, compared, entry_name, folder_of, harmless, largest, part};
use super::{save_no_update_look, so_far, summary};
use crate::scan::{self, Drive};
use crate::settings::{self, Settings};
use crate::text::{bytes, count, date, decimal, files, freed_note, percent, t};
use crate::tree::{DENIED, GONE, NONE, Tree};
use crate::update::{self, TERMINAL};
use crate::{clean, dups, is_set, sys};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Cell, Clear, Padding, Paragraph, Row, Table, Wrap};
use ratatui::{DefaultTerminal, Frame};
use std::collections::HashSet;
use std::io;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// More rows than anyone scrolls through; the search finds the others.
const MOST_ROWS: usize = 10_000;
/// A name keeps at least so many columns before what stands beside it comes in.
const NAME: u16 = 30;
/// How often is looked whether something in the background is done.
const TICK: Duration = Duration::from_millis(30);

/// What is to be deleted once the person says yes.
struct Ask {
    ids: Vec<u32>,
    for_good: bool,
    /// how many of those chosen the system or the programs need
    stay: usize,
    /// all that must be known before a yes stood on the screen
    seen: bool,
    /// of so many groups of duplicates no file would be left
    lost: usize,
}

/// The screen with the keys and about the program.
#[derive(Default)]
struct About {
    licence: bool,
    /// the first line on the screen
    top: u16,
}

#[derive(Default)]
struct Tui {
    drives: Vec<Drive>,
    drives_rx: Option<mpsc::Receiver<Vec<Drive>>>,
    scan: Option<scan::Job>,
    tree: Option<Arc<Tree>>,
    took: Duration,
    /// total and free bytes of the drive
    space: Option<(u64, u64)>,
    space_rx: Option<mpsc::Receiver<Option<(u64, u64)>>>,
    /// the folder that is shown
    dir: u32,
    show: Show,
    query: String,
    typing: bool,
    rows: Vec<u32>,
    /// how many files fit the search and what they take up
    found: (usize, u64),
    at: usize,
    /// the first row on the screen, and how many fit
    top: usize,
    high: usize,
    /// what happened, and perhaps on a second line the path it is about
    note: String,
    bad: bool,
    /// the search for files with the same content
    search: Option<dups::Job>,
    /// for each row its group
    group_of: Vec<usize>,
    /// the duplicates to be deleted together
    marked: HashSet<u32>,
    dup_least: u64,
    ask: Option<Ask>,
    job: Option<clean::Job>,
    about: Option<About>,
    no_update_look: bool,
    /// a look for a newer version the person asked for
    looking: Option<mpsc::Receiver<Result<Option<String>, String>>>,
    install: bool,
    quit: bool,
    news: News,
    /// what was there before must be drawn anew
    stale: bool,
}

/// Gives back what became known about a newer version, and whether it is to be installed.
pub fn run(path: Option<String>, show: Show, news: News, window: &Settings) -> io::Result<(News, bool)> {
    let mut term = ratatui::try_init()?;
    let mut tui = Tui::new(path, show);
    (tui.news, tui.no_update_look, tui.dup_least) = (news, window.no_update_look, window.dup_least);
    if let Err(e) = settings::read(&settings::file()).1 {
        tui.warn(super::not_loaded(&settings::file(), &e, window.no_update_look));
    }
    let done = tui.go(&mut term);
    ratatui::restore();
    done
}

impl Tui {
    fn new(path: Option<String>, show: Show) -> Tui {
        let mut s = Tui { show, ..Default::default() };
        s.load_drives();
        s.scan = path.map(|p| scan::start(p, None, || {}));
        s
    }

    fn go(mut self, term: &mut DefaultTerminal) -> io::Result<(News, bool)> {
        loop {
            if std::mem::take(&mut self.stale) {
                term.clear()?;
            }
            term.draw(|f| self.draw(f))?;
            if self.quit && self.job.is_none() {
                // millions of entries need not be put away one by one when the program ends anyway
                let end = (std::mem::take(&mut self.news), self.install);
                std::mem::forget(self);
                return Ok(end);
            }
            let reads =
                self.scan.is_some() || self.drives_rx.is_some() || self.space_rx.is_some() || self.search.is_some();
            let busy = reads || self.job.is_some() || self.news.rx.is_some() || self.looking.is_some();
            if event::poll(if busy { TICK } else { Duration::from_secs(3600) })?
                && let Event::Key(k) = event::read()?
                && k.kind != KeyEventKind::Release
            {
                self.key(k);
            }
            self.collect();
        }
    }

    fn load_drives(&mut self) {
        self.drives_rx = Some(scan::drives(&self.drives, || {}));
    }

    /// How full the drive is. It is asked in a thread of its own: one on the network may not answer.
    fn load_space(&mut self) {
        let Some(path) = self.tree.as_ref().map(|t| t.path.clone()).filter(|p| scan::is_drive(p)) else { return };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(sys::space(&path)));
        self.space_rx = Some(rx);
    }

    /// The same drive stays chosen, wherever it stands now.
    fn set_drives(&mut self, new: Vec<Drive>) {
        let old = std::mem::replace(&mut self.drives, new);
        if self.tree.is_none() {
            let same = old.get(self.at).and_then(|o| self.drives.iter().position(|d| d.path == o.path));
            self.at = same.unwrap_or(self.at).min(self.drives.len().saturating_sub(1));
        }
    }

    // ---- what the background brings

    fn collect(&mut self) {
        self.news.wait(Duration::ZERO);
        match self.drives_rx.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(d)) => self.set_drives(d),
            Some(Err(mpsc::TryRecvError::Disconnected)) => self.drives_rx = None,
            _ => {}
        }
        if let Some(space) = self.space_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            (self.space, self.space_rx) = (space, None);
        }
        if let Some(r) = self.scan.as_ref().and_then(|s| s.rx.try_recv().ok())
            && let Some(s) = self.scan.take()
        {
            self.scanned(s, r);
        }
        if let Some(done) = self.job.as_ref().and_then(|j| j.rx.try_recv().ok())
            && let Some(j) = self.job.take()
        {
            self.deleted(done, j.for_good);
        }
        if let Some(g) = self.search.as_ref().and_then(|d| d.rx.try_recv().ok()) {
            self.search = None;
            if let Some(tree) = &mut self.tree {
                Arc::make_mut(tree).found(g);
            }
            self.changed();
        }
        if let Some(found) = self.looking.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.looking = None;
            match found {
                Ok(v) => {
                    if v.is_none() {
                        self.note =
                            format!("Version {} {}", TERMINAL.version, t("ist die neueste.", "is the newest one."));
                    }
                    self.news.found = v;
                }
                Err(e) => self.warn(e),
            }
        }
    }

    fn scanned(&mut self, s: scan::Job, (r, took): scan::Read) {
        // the scan may have written about a file table it could not read
        self.stale = true;
        match (r, s.into, &mut self.tree) {
            (Err(e), ..) => self.warn(format!("{e}\n{}", s.path)),
            (Ok((new, _)), Some(id), Some(tree)) => {
                let done = Arc::make_mut(tree).replace(id, new);
                let searched = tree.groups.is_some() || self.search.is_some();
                self.marked.clear();
                self.changed();
                if let Err(why) = done {
                    self.warn(why);
                } else if searched && self.note.is_empty() {
                    self.note = t(
                        "Neue Duplikate hier findet erst eine neue Suche: u, dann r.",
                        "New duplicates in here take a new search: u, then r.",
                    )
                    .into();
                }
            }
            (Ok((new, _)), ..) => {
                (self.space, self.space_rx) = (None, None);
                (self.dir, self.took, self.at, self.top) = (new.root, took, 0, 0);
                self.tree = Some(Arc::new(new));
                self.load_space();
                self.stop_search();
                self.marked.clear();
                self.changed();
                if self.show == Show::Dups {
                    self.find_dups();
                }
                let locked = self.drives.iter().any(|d| d.path == s.path && d.wants_admin());
                if locked && !sys::is_admin() && self.note.is_empty() {
                    self.note = t(
                        "In einem Terminal mit Administratorrechten werden auch gesperrte Ordner gelesen.",
                        "In a terminal with administrator rights, locked folders are read too.",
                    )
                    .into();
                }
            }
        }
    }

    fn deleted(&mut self, done: Vec<clean::Done>, for_good: bool) {
        let Some(tree) = &mut self.tree else { return };
        let tree = Arc::make_mut(tree);
        let (mut gone, mut freed, mut bad, mut again) = (Vec::new(), 0, Vec::new(), None);
        for d in done {
            if d.gone {
                freed += tree.node(d.id).alloc;
                gone.push(d.id);
                continue;
            }
            if !d.whole && tree.node(d.id).is_dir() {
                // only files can be deleted together, of folders there is just this one
                again = Some(d.id);
            }
            bad.push(format!("{}\n{}", d.error.unwrap_or_default(), d.path.display()));
        }
        tree.remove(&gone);
        self.scan = again.map(|id| scan::start(tree.path_of(id).display().to_string(), Some(id), || {}));
        self.marked.clear();
        self.load_space();
        self.changed();
        if !gone.is_empty() {
            self.note = freed_note(gone.len() as u64, freed, for_good);
        }
        if let Some(first) = bad.first() {
            let more = if bad.len() > 1 { format!("  (+{})", bad.len() - 1) } else { String::new() };
            self.warn(format!("{first}{more}"));
        }
    }

    // ---- lists

    /// Makes the rows again from the tree.
    fn changed(&mut self) {
        let Some(tree) = &self.tree else { return };
        while tree.node(self.dir).is(GONE) && tree.node(self.dir).parent != NONE {
            self.dir = tree.node(self.dir).parent;
        }
        match self.show {
            Show::Folders => self.rows = tree.kids(self.dir).to_vec(),
            Show::Files => {
                let (ids, found, alloc) = largest(tree, &self.query, MOST_ROWS);
                (self.rows, self.found) = (ids, (found, alloc));
            }
            Show::Dups => {
                let all =
                    tree.groups.iter().flatten().enumerate().flat_map(|(at, g)| g.ids.iter().map(move |&i| (i, at)));
                (self.rows, self.group_of) = all.take(MOST_ROWS).unzip();
            }
        }
        self.at = self.at.min(self.rows.len().saturating_sub(1));
    }

    /// Shows a folder with one of its entries chosen.
    fn enter(&mut self, dir: u32, chosen: Option<u32>) {
        (self.dir, self.show, self.typing, self.top) = (dir, Show::Folders, false, 0);
        self.query.clear();
        self.changed();
        self.at = chosen.and_then(|c| self.rows.iter().position(|&r| r == c)).unwrap_or(0);
    }

    fn search(&mut self, typing: bool) {
        (self.show, self.typing, self.at, self.top) = (Show::Files, typing, 0, 0);
        self.changed();
    }

    /// Shows the duplicates, and looks for them if that has not happened yet.
    fn show_dups(&mut self) {
        (self.show, self.typing, self.at, self.top) = (Show::Dups, false, 0, 0);
        if self.search.is_none() && self.tree.as_ref().is_some_and(|t| t.groups.is_none()) {
            self.find_dups();
        }
        self.changed();
    }

    fn find_dups(&mut self) {
        let Some(tree) = &self.tree else { return };
        self.search = Some(dups::start(tree.clone(), tree.root, self.dup_least, || {}));
    }

    fn stop_search(&mut self) {
        if let Some(d) = self.search.take() {
            d.p.stop.store(true, Relaxed);
        }
    }

    fn mark(&mut self) {
        let Some(&id) = self.rows.get(self.at) else { return };
        if !self.marked.remove(&id) {
            self.marked.insert(id);
        }
        self.at = (self.at + 1).min(self.rows.len() - 1);
    }

    /// Marks all but the newest file of each group, or nothing if something is marked.
    fn mark_spare(&mut self) {
        let Some(tree) = &self.tree else { return };
        if self.marked.is_empty() {
            self.marked = tree.groups.iter().flatten().flat_map(|g| g.all_but_newest(tree)).collect();
        } else {
            self.marked.clear();
        }
    }

    fn len(&self) -> usize {
        if self.tree.is_some() { self.rows.len() } else { self.drives.len() }
    }

    fn warn(&mut self, text: impl Into<String>) {
        (self.note, self.bad) = (text.into(), true);
    }

    // ---- keys

    fn key(&mut self, k: KeyEvent) {
        if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            self.quit = true;
            return;
        }
        self.note.clear();
        self.bad = false;
        if let Some(ask) = self.ask.take() {
            return self.answer(ask, k);
        }
        if self.about.is_some() {
            return self.key_about(k);
        }
        if let Some(s) = &self.scan {
            if matches!(k.code, KeyCode::Esc | KeyCode::Char('q')) {
                s.p.stop.store(true, Relaxed);
                self.scan = None;
            }
            return;
        }
        if self.typing && self.type_in(k) {
            return;
        }
        if let Some(j) = self.job.as_ref().filter(|_| k.code == KeyCode::Esc) {
            return j.stop.store(true, Relaxed);
        }
        self.key_list(k);
    }

    /// Any key but a yes is a no.
    fn answer(&mut self, ask: Ask, k: KeyEvent) {
        // what cannot be undone wants more than the key that opens folders
        let yes = matches!(k.code, KeyCode::Char('j' | 'y')) || k.code == KeyCode::Enter && !ask.for_good;
        if !yes {
            return;
        }
        // a search may have ended since: then what it says comes first, and is asked for again
        let lost = self.tree.as_ref().map_or(0, |t| t.lost(&ask.ids));
        if ask.seen && lost <= ask.lost {
            self.delete(ask);
        } else {
            // it is still there once the terminal is larger
            self.ask = Some(Ask { lost, ..ask });
        }
    }

    fn key_list(&mut self, k: KeyEvent) {
        let dups = self.show == Show::Dups && self.tree.is_some();
        let page = self.high.max(1);
        let last = self.len().saturating_sub(1);
        match k.code {
            KeyCode::Up => self.at = self.at.saturating_sub(1),
            KeyCode::Down => self.at = (self.at + 1).min(last),
            KeyCode::PageUp => self.at = self.at.saturating_sub(page),
            KeyCode::PageDown => self.at = (self.at + page).min(last),
            KeyCode::Home => self.at = 0,
            KeyCode::End => self.at = last,
            KeyCode::Enter | KeyCode::Right => self.open(),
            KeyCode::Left | KeyCode::Backspace | KeyCode::Esc => self.back(k.code == KeyCode::Esc),
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('/') if self.tree.is_some() => self.search(true),
            KeyCode::Char('f') | KeyCode::Tab if self.tree.is_some() => {
                if self.show == Show::Files {
                    self.enter(self.dir, None)
                } else {
                    self.search(false)
                }
            }
            KeyCode::Char('u') if dups => self.enter(self.dir, None),
            KeyCode::Char('u') if self.tree.is_some() => self.show_dups(),
            KeyCode::Char(' ') if dups => self.mark(),
            KeyCode::Char('a') if dups => self.mark_spare(),
            KeyCode::Char('D') => self.ask_delete(true),
            KeyCode::Char('d') => self.ask_delete(false),
            KeyCode::Delete => self.ask_delete(k.modifiers.contains(KeyModifiers::SHIFT)),
            KeyCode::Char('r') => self.read_again(),
            KeyCode::Char('?') | KeyCode::F(1) => self.about = Some(About::default()),
            _ => {}
        }
    }

    fn key_about(&mut self, k: KeyEvent) {
        let Some(about) = &mut self.about else { return };
        match k.code {
            KeyCode::Up => about.top = about.top.saturating_sub(1),
            KeyCode::Down => about.top += 1,
            KeyCode::PageUp => about.top = about.top.saturating_sub(self.high as u16),
            KeyCode::PageDown => about.top += self.high as u16,
            KeyCode::Home => about.top = 0,
            KeyCode::Char('l') => *about = About { licence: !about.licence, top: 0 },
            KeyCode::Char('a' | ' ') => self.switch_look(&settings::file()),
            KeyCode::Char('s') if self.looking.is_none() => {
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || tx.send(super::look()));
                self.looking = Some(rx);
            }
            KeyCode::Char('i') if self.news.found.is_some() => (self.install, self.quit) = (true, true),
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Esc | KeyCode::Left | KeyCode::Backspace | KeyCode::Enter | KeyCode::Char('?') | KeyCode::F(1) => {
                if about.licence {
                    *about = About::default();
                } else {
                    self.about = None;
                }
            }
            _ => {}
        }
    }

    fn switch_look(&mut self, file: &std::path::Path) {
        if is_set("SUDO_USER") {
            // the file would belong to the administrator, in the folder of the person
            return self.warn(t("Mit sudo lässt sich das nicht ändern.", "This cannot be changed with sudo."));
        }
        match save_no_update_look(file, !self.no_update_look) {
            Ok(()) => self.no_update_look = !self.no_update_look,
            Err(e) => self.warn(format!("{}: {e}", t("Einstellungen nicht gespeichert", "Settings not saved"))),
        }
    }

    /// Whether the key belonged to the search words.
    fn type_in(&mut self, k: KeyEvent) -> bool {
        match k.code {
            KeyCode::Char(c) => self.query.push(c),
            KeyCode::Backspace => _ = self.query.pop(),
            KeyCode::Enter => {
                self.typing = false;
                return true;
            }
            _ => {
                self.typing = false;
                return false;
            }
        }
        self.search(true);
        true
    }

    fn open(&mut self) {
        let Some(tree) = &self.tree else {
            if let Some(d) = self.drives.get(self.at) {
                self.scan = Some(scan::start(d.path.clone(), None, || {}));
            }
            return;
        };
        let Some(&id) = self.rows.get(self.at) else { return };
        if tree.node(id).is_dir() {
            self.enter(id, None);
        } else if self.show != Show::Folders {
            // where it lies
            self.enter(tree.node(id).parent, Some(id));
        }
    }

    fn back(&mut self, escape: bool) {
        let Some(tree) = &self.tree else {
            self.quit = escape;
            return;
        };
        if self.show != Show::Folders {
            if self.show == Show::Dups {
                self.stop_search();
            }
            self.enter(self.dir, None);
        } else if self.dir != tree.root {
            self.enter(tree.node(self.dir).parent, Some(self.dir));
        } else if self.job.is_none() {
            let from = tree.path.clone();
            self.stop_search();
            self.tree = None;
            self.marked.clear();
            (self.at, self.top) = (self.drives.iter().position(|d| d.path == from).unwrap_or(0), 0);
            self.load_drives();
        }
    }

    fn read_again(&mut self) {
        let Some(tree) = &self.tree else { return self.load_drives() };
        if self.job.is_none() {
            // duplicates lie in all folders
            let dir = if self.show == Show::Dups { tree.root } else { self.dir };
            let into = Some(dir).filter(|&d| d != tree.root);
            let path = tree.path_of(dir).display().to_string();
            self.scan = Some(scan::start(path, into, || {}));
        }
    }

    fn ask_delete(&mut self, for_good: bool) {
        let (Some(tree), None) = (&self.tree, &self.job) else { return };
        let ids: Vec<u32> = if self.show == Show::Dups && !self.marked.is_empty() {
            self.marked.iter().copied().collect()
        } else {
            self.rows.get(self.at).copied().into_iter().collect()
        };
        let (ids, stay) = clean::may_go(tree, &ids);
        if !ids.is_empty() {
            self.ask = Some(Ask { lost: tree.lost(&ids), ids, stay: stay.len(), for_good, seen: false });
        } else if let Some((_, why)) = stay.first() {
            self.warn(*why);
        }
    }

    fn delete(&mut self, ask: Ask) {
        let Some(tree) = &self.tree else { return };
        self.job = Some(clean::start(tree, &ask.ids, ask.for_good, || {}));
    }

    // ---- drawing

    fn draw(&mut self, f: &mut Frame) {
        // what stands on the right gives way when both do not fit
        let room = f.area().width.saturating_sub(2) as usize;
        let beside = |left: &Line, right: String| {
            let right = Line::from(right).right_aligned();
            if left.width() + right.width() <= room { right } else { Line::default() }
        };
        let (head, foot) = (self.head(room), self.foot(room));
        let (sum, place) = (beside(&head, self.sum()), beside(&foot, self.place()));
        let frame = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().dim())
            .padding(Padding::horizontal(1))
            .title(head)
            .title(sum)
            .title_bottom(foot)
            .title_bottom(place);
        let inner = frame.inner(f.area());
        f.render_widget(frame, f.area());
        if let Some(s) = self.scan.as_ref().filter(|s| s.into.is_none()) {
            return progress(f, inner, s, &self.drives);
        }
        if let Some(about) = &mut self.about {
            self.high = inner.height as usize;
            // words that move to the next row can make it a little more
            let width = inner.width.max(1) as usize;
            let looking = self.looking.is_some();
            let lines = about_lines(about.licence, self.no_update_look, looking, &self.news, &self.note, width);
            let rows: usize = lines.iter().map(|l| l.width().div_ceil(width).max(1)).sum();
            about.top = about.top.min((rows + 1).saturating_sub(self.high) as u16);
            let text = Paragraph::new(lines).wrap(Wrap { trim: false });
            return f.render_widget(text.scroll((about.top, 0)), inner);
        }
        let [info, body] = Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(inner);
        f.render_widget(Paragraph::new(self.info(info.width as usize)).wrap(Wrap { trim: false }), info);
        self.high = body.height as usize;
        // the chosen row must be seen
        self.top = self.top.min(self.at).max((self.at + 1).saturating_sub(self.high.max(1)));
        let shown = self.top..(self.top + self.high).min(self.len());
        match &self.tree {
            Some(tree) if self.show == Show::Dups => self.dup_rows(f, body, tree, shown),
            Some(tree) => self.entries(f, body, tree, shown),
            None => self.drive_rows(f, body, shown),
        }
        if let (Some(tree), Some(mut ask)) = (&self.tree, self.ask.take()) {
            ask.seen = question(f, tree, &ask);
            self.ask = Some(ask);
        }
    }

    fn head(&self, room: usize) -> Line<'static> {
        let path = self.tree.as_ref().map(|t| harmless(&t.path_of(self.dir).display().to_string()));
        let mut l = Line::from(vec![" ".into(), "Platzwart".cyan().bold().not_dim(), " ".into()]);
        if let Some(v) = &self.news.found {
            l.push_span(format!("Update {v} ").yellow().bold().not_dim());
        }
        if let Some(p) =
            path.filter(|_| self.show == Show::Folders && self.scan.as_ref().is_none_or(|s| s.into.is_some()))
        {
            let p = end_of(p, room.saturating_sub(l.width() + 1));
            l.push_span(format!("{p} ").bold().not_dim());
        }
        l
    }

    fn sum(&self) -> String {
        match &self.tree {
            Some(tree) if self.scan.is_none() => format!(" {} ", summary(tree, tree.root, self.took)),
            _ => String::new(),
        }
    }

    /// Which row of how many.
    fn place(&self) -> String {
        if self.len() == 0 || self.about.is_some() {
            String::new()
        } else {
            format!(" {}/{} ", count(self.at as u64 + 1), count(self.len() as u64))
        }
    }

    /// The keys. What people need least, with the highest number, gives way first when not all fit.
    fn foot(&self, room: usize) -> Line<'static> {
        let list = |show, name| if self.show == show { t("Ordner", "folders") } else { name };
        let (bin, good) = (t("Papierkorb", "recycle bin"), t("löschen", "delete"));
        let mut keys: Vec<(&str, &str, u8)> = if self.ask.is_some() {
            vec![]
        } else if self.scan.is_some() {
            vec![("Esc", t("abbrechen", "stop"), 0)]
        } else if self.about.is_some() {
            let install = self.news.found.is_some().then_some(("i", t("installieren", "install"), 0));
            let mut keys = vec![
                ("↑↓", t("blättern", "scroll"), 1),
                ("a", t("Suche an/aus", "look on/off"), 2),
                ("s", t("jetzt suchen", "look now"), 3),
                ("l", t("Lizenztext", "licence text"), 4),
                ("Esc", t("zurück", "back"), 0),
            ];
            keys.splice(3..3, install);
            keys
        } else if self.typing {
            vec![("Enter", t("fertig", "done"), 0), ("*?", t("Platzhalter", "wildcards"), 0)]
        } else if self.tree.is_none() {
            vec![
                ("↑↓", t("wählen", "choose"), 0),
                ("Enter", t("einlesen", "read"), 0),
                ("?", t("Hilfe", "help"), 0),
                ("q", t("Ende", "quit"), 0),
            ]
        } else {
            let mut keys = vec![
                ("↑↓←→", t("bewegen", "move"), 9),
                ("/", t("suchen", "search"), 3),
                ("f", list(Show::Files, t("Dateien", "files")), 2),
                ("u", list(Show::Dups, t("Duplikate", "duplicates")), 2),
                ("r", t("neu", "again"), 8),
                (t("Entf", "Del"), bin, 0),
                (t("⇧Entf", "⇧Del"), good, 5),
                ("?", t("Hilfe", "help"), 0),
                ("q", t("Ende", "quit"), 0),
            ];
            if self.show == Show::Dups {
                let marks = [
                    (t("Leer", "Space"), t("markieren", "mark"), 1),
                    ("a", t("alle bis auf die neueste", "all but the newest"), 1),
                ];
                keys.splice(1..3, marks);
            }
            keys
        };
        let width = |keys: &[(&str, &str, u8)]| {
            keys.iter().map(|k| k.0.chars().count() + k.1.chars().count() + 3).sum::<usize>()
        };
        while width(&keys) > room
            && let Some(least) = keys.iter().map(|k| k.2).max().filter(|&k| k > 0)
        {
            keys.retain(|k| k.2 != least);
        }
        let mut l = Line::default();
        for (key, what, _) in keys {
            l.push_span(format!(" {key}").cyan().not_dim());
            l.push_span(format!(" {what} ").not_dim());
        }
        l
    }

    /// Above the list: a message, the search, or how full the drive is.
    fn info(&self, width: usize) -> Text<'static> {
        if let Some(j) = &self.job {
            return job_info(j).into();
        }
        if let Some(s) = &self.scan {
            return format!("{} {}", t("Wird neu eingelesen:", "Reading again:"), so_far(&s.p)).yellow().into();
        }
        if !self.note.is_empty() {
            let (what, path) = self.note.split_once('\n').unwrap_or((&self.note, ""));
            let note = Text::from_iter([harmless(what), end_of(harmless(path), width)]);
            return if self.bad { note.red() } else { note.green() };
        }
        if self.tree.is_none() {
            return t("Welches Laufwerk?", "Which drive?").bold().into();
        }
        if self.show == Show::Dups {
            return self.info_dups(width).into();
        }
        if self.show == Show::Files {
            return self.info_files().into();
        }
        let Some((total, free)) = self.space else { return Text::default() };
        let used = part(total.saturating_sub(free), total);
        let text = format!("  {} {} {}", bytes(free), t("frei von", "free of"), bytes(total));
        let mut l = Line::from(bar_spans(used, width.saturating_sub(text.chars().count()).min(60), full_color(used)));
        l.push_span(text.dim());
        l.into()
    }

    fn info_files(&self) -> Line<'static> {
        let what = if self.query.is_empty() && !self.typing {
            t("Größte Dateien", "Largest files").bold()
        } else {
            format!("/{}", self.query).bold()
        };
        let cursor = if self.typing { "▏" } else { "" };
        let found = format!("   {} · {}", files(self.found.0 as u64), bytes(self.found.1));
        Line::from(vec![what, cursor.cyan(), found.dim()])
    }

    fn info_dups(&self, width: usize) -> Line<'static> {
        if let Some(d) = &self.search {
            let done = part(d.p.read.load(Relaxed), d.p.total.load(Relaxed)).min(1.0);
            let text = format!("  {}  Esc {}", compared(&d.p), t("bricht ab", "stops"));
            let mut l = Line::from(bar_spans(done, width.saturating_sub(text.chars().count()).min(40), Color::Cyan));
            l.push_span(text.dim());
            return l;
        }
        if let Some(tree) = self.tree.as_ref().filter(|_| !self.marked.is_empty()) {
            let sum = self.marked.iter().map(|&i| tree.node(i).alloc).sum();
            let marked = count(self.marked.len() as u64);
            return format!("{marked} {} · {}", t("markiert", "marked"), bytes(sum)).yellow().bold().into();
        }
        let spare = self.tree.iter().flat_map(|t| &t.groups).flatten().map(|g| g.spare()).sum();
        let text = format!("   {} {}", bytes(spare), t("lassen sich sparen", "can be saved"));
        let least = format!("   {} {}", t("Dateien ab", "files from"), bytes(self.dup_least));
        Line::from(vec![t("Gleicher Inhalt", "Same content").bold(), text.into(), least.dim()])
    }

    /// Files that are the same stand together, held by a bracket.
    fn dup_rows(&self, f: &mut Frame, area: Rect, tree: &Tree, shown: std::ops::Range<usize>) {
        if self.rows.is_empty() {
            let text = if self.search.is_some() { "…" } else { t("Keine Duplikate gefunden", "No duplicates found") };
            return f.render_widget(text.dim(), area);
        }
        let group = |i: usize| self.group_of.get(i);
        let mut room = area.width.saturating_sub(18);
        let (many, day) = (fits(&mut room, NAME, 6), fits(&mut room, NAME, 11));
        let rows = shown.map(|i| {
            let id = self.rows[i];
            let n = tree.node(id);
            let (first, last) = (i == 0 || group(i - 1) != group(i), group(i + 1) != group(i));
            let bracket = if first {
                "┌"
            } else if last {
                "└"
            } else {
                "│"
            };
            let same = group(i).filter(|_| first).and_then(|&g| tree.groups.as_ref()?.get(g));
            let marked = self.marked.contains(&id);
            let name = start_of(harmless(&tree.name(id)), room as usize);
            let name = if marked { name.yellow() } else { name.into() };
            let cells = [
                Some(mark(i == self.at)),
                Some(bracket.dim().into()),
                Some(if marked { "[x]".yellow() } else { "[ ]".dim() }.into()),
                Some(with_folder(name, tree, id, room as usize).into()),
                many.then(|| right(same.map_or(String::new(), |g| format!("{} ×", g.ids.len())))),
                Some(right(bytes(n.size))),
                day.then(|| right(date(n.mtime)).dim()),
            ];
            Row::new(cells.into_iter().flatten()).style(chosen(i == self.at))
        });
        let widths = [Some(1), Some(1), Some(3), Some(room), many.then_some(5), Some(9), day.then_some(10)];
        f.render_widget(Table::new(rows, widths.into_iter().flatten()), area);
    }

    fn entries(&self, f: &mut Frame, area: Rect, tree: &Tree, shown: std::ops::Range<usize>) {
        let by_file = self.show == Show::Files;
        if self.rows.is_empty() {
            let text = if by_file { t("Nichts gefunden", "Nothing found") } else { t("Leer", "Empty") };
            return f.render_widget(text.dim(), area);
        }
        let whole = tree.node(if by_file { tree.root } else { self.dir }).alloc;
        let mut room = area.width.saturating_sub(12);
        let (shares, bars) = (fits(&mut room, 24, 8), fits(&mut room, NAME, 11));
        // the long bars come last, only when there is also room for the number of files
        let wide = fits(&mut room, NAME + 19, 14);
        let below = !by_file && fits(&mut room, NAME, 19);
        let bar_width = if wide { 24 } else { 10 };
        let rows = shown.map(|i| {
            let id = self.rows[i];
            let n = tree.node(id);
            let share = part(n.alloc, whole);
            let cells = [
                Some(mark(i == self.at)),
                Some(entry_line(tree, id, by_file, room as usize).into()),
                below.then(|| right(if n.is_dir() { files(n.files as u64) } else { String::new() }).dim()),
                Some(right(bytes(n.alloc))),
                bars.then(|| Line::from(bar_spans(share, bar_width, Color::Cyan)).into()),
                shares.then(|| right(percent(share))),
            ];
            Row::new(cells.into_iter().flatten()).style(chosen(i == self.at))
        });
        let bar_width = bars.then_some(bar_width as u16);
        let widths = [Some(1), Some(room), below.then_some(18), Some(9), bar_width, shares.then_some(7)];
        f.render_widget(Table::new(rows, widths.into_iter().flatten()), area);
    }

    fn drive_rows(&self, f: &mut Frame, area: Rect, shown: std::ops::Range<usize>) {
        if self.drives.is_empty() {
            return f.render_widget("…".dim(), area);
        }
        let mut room = area.width.saturating_sub(17);
        // paths and names of drives are short
        let (shares, bars) = (fits(&mut room, 10, 8), fits(&mut room, 20, 25));
        let rows = shown.map(|i| {
            let d = &self.drives[i];
            let used = part(d.total.saturating_sub(d.free), d.total);
            let path = start_of(harmless(&d.path), room as usize);
            let label = start_of(harmless(&d.label), (room as usize).saturating_sub(columns(&path) + 2));
            let name = vec![path.bold(), format!("  {label}").dim()];
            let cells = [
                Some(mark(i == self.at)),
                Some(Line::from(name).into()),
                bars.then(|| Line::from(bar_spans(used, 24, full_color(used))).into()),
                shares.then(|| right(percent(used))),
                Some(right(format!("{} {}", bytes(d.free), t("frei", "free"))).dim()),
            ];
            Row::new(cells.into_iter().flatten()).style(chosen(i == self.at))
        });
        let widths = [Some(1), Some(room), bars.then_some(24), shares.then_some(7), Some(14)];
        f.render_widget(Table::new(rows, widths.into_iter().flatten()), area);
    }
}

/// The line while files go to the recycle bin or are deleted for good.
fn job_info(j: &clean::Job) -> Line<'static> {
    let what = if j.for_good {
        t("Wird gelöscht …", "Being deleted …")
    } else {
        t("Kommt in den Papierkorb …", "Goes into the recycle bin …")
    };
    let how_far = format!("  {}/{}  Esc {}", j.at.load(Relaxed), j.count, t("bricht ab", "stops"));
    Line::from(vec![what.yellow(), if j.count > 1 { how_far.dim() } else { "".into() }])
}

/// Takes the room for one more column, with the gap beside it, if at least so much is left for the name.
fn fits(room: &mut u16, least: u16, column: u16) -> bool {
    let yes = *room >= least + column;
    if yes {
        *room -= column;
    }
    yes
}

/// The name of an entry: yellow when denied, blue for a folder, and in the files list the folder it lies in.
fn entry_line(tree: &Tree, id: u32, by_file: bool, room: usize) -> Line<'static> {
    let n = tree.node(id);
    let name = start_of(entry_name(tree, id), room);
    let name = if n.is(DENIED) {
        name.yellow()
    } else if n.is_dir() {
        name.blue().bold()
    } else {
        name.into()
    };
    if by_file { with_folder(name, tree, id, room) } else { name.into() }
}

/// Beside the name the folder it lies in, if more than a sign or two of it can be seen.
fn with_folder(name: Span<'static>, tree: &Tree, id: u32, room: usize) -> Line<'static> {
    let left = room.saturating_sub(name.width() + 2);
    let folder = if left < 5 { String::new() } else { format!("  {}", end_of(folder_of(tree, id), left)) };
    Line::from(vec![name, folder.dim()])
}

fn mark(on: bool) -> Cell<'static> {
    if on { "▸".cyan().bold().into() } else { "".into() }
}

fn chosen(on: bool) -> Style {
    if on { Style::new().bold() } else { Style::new() }
}

fn right(s: String) -> Cell<'static> {
    Line::from(s).right_aligned().into()
}

/// A drive that is nearly full is red.
fn full_color(used: f64) -> Color {
    if used > 0.9 { Color::Red } else { Color::Cyan }
}

fn bar_spans(part: f64, width: usize, color: Color) -> Vec<Span<'static>> {
    let (full, rest) = bar(part, width);
    vec![full.fg(color), rest.dim()]
}

fn progress(f: &mut Frame, area: Rect, s: &scan::Job, drives: &[Drive]) {
    // only the file table knows how much is still to come; otherwise what is used says it
    let table = s.p.done.load(Relaxed) as f64 / 1000.0;
    let used = drives.iter().find(|d| d.path == s.path).map_or(0, |d| d.total.saturating_sub(d.free));
    let done = if table > 0.0 || used == 0 { table } else { part(s.p.bytes.load(Relaxed), used) };
    let mut lines = vec![
        Line::from(harmless(&s.path).bold()),
        Line::default(),
        Line::from(format!("{} · {} s", so_far(&s.p), decimal(s.since.elapsed().as_secs_f64(), 1))),
    ];
    if done > 0.0 {
        let width = (area.width as usize).min(48);
        lines.splice(2..2, [Line::from(bar_spans(done, width, Color::Cyan)), Line::default()]);
    }
    let high = (lines.len() as u16).min(area.height);
    let middle = Rect { y: area.y + (area.height - high) / 2, height: high, ..area };
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), middle);
}

/// All keys of the lists, side by side where there is room.
fn key_lines(width: usize) -> Vec<Line<'static>> {
    let left = [
        (t("↑↓ Bild↑↓", "↑↓ PgUp/Dn"), t("bewegen, auch Pos1 Ende", "move, also Home End")),
        ("Enter →", t("öffnen", "open")),
        ("← Esc", t("zurück", "back")),
        ("f Tab", t("größte Dateien", "largest files")),
        ("/", t("suchen", "search")),
        ("r", t("Ordner neu einlesen, oben alles", "read folder again; at top, all")),
    ];
    let right = [
        ("u", t("Duplikate", "duplicates")),
        (t("Leer", "Space"), t("Duplikat markieren", "mark a duplicate")),
        ("a", t("alle bis auf die neueste", "all but the newest")),
        (t("Entf d", "Del d"), t("in den Papierkorb", "into the recycle bin")),
        (t("⇧Entf D", "⇧Del D"), t("endgültig löschen", "delete for good")),
        ("q", t("Ende", "quit")),
    ];
    let one = |(key, what): (&str, &str), to, end| [format!("{key:<to$}").cyan(), format!("{what:<end$}").into()];
    // what a terminal with 80 columns has within its frame
    if width < 76 {
        return left.into_iter().chain(right).map(|k| Line::from_iter(one(k, 11, 0))).collect();
    }
    let both = left.into_iter().zip(right);
    both.map(|(l, r)| Line::from_iter(one(l, 11, 32).into_iter().chain(one(r, 9, 0)))).collect()
}

fn about_lines(licence: bool, off: bool, looking: bool, news: &News, note: &str, width: usize) -> Vec<Line<'static>> {
    if licence {
        return TERMINAL.licence.lines().map(|l| Line::from(l.to_string())).collect();
    }
    let (repo, version) = (TERMINAL.repo, TERMINAL.version);
    let say = TERMINAL.translate;
    let field = |what: &'static str, text: String| Line::from(vec![format!("{:<16}", say(what)).dim(), text.into()]);
    let state = if looking {
        Line::from(format!("{} …", say("Looking for updates")).yellow())
    } else if !note.is_empty() {
        harmless(&note.replace('\n', "  ")).into()
    } else if let Some(v) = &news.found {
        Line::from(say("Version {} is here").replace("{}", v).yellow().bold())
    } else {
        Line::default()
    };
    let by_variable = t(" (PLATZWART_NO_UPDATE_CHECK ist gesetzt)", " (PLATZWART_NO_UPDATE_CHECK is set)");
    let by_variable = if update::is_off_by_variable() { by_variable } else { "" };
    let look = Line::from(vec![
        if off { "[ ] ".into() } else { "[x] ".cyan() },
        say("Look for updates at start (every 6 hours at most)").into(),
        by_variable.dim(),
    ]);
    // what the keys change stands before the list of them, so that it is seen in a low terminal too
    let mut lines =
        vec![Line::from(vec![TERMINAL.name.cyan().bold(), format!("  Version {version}").into()]), look, state];
    lines.extend(key_lines(width));
    lines.extend([
        Line::default(),
        say(TERMINAL.about).into(),
        field("Made by", "DcBexter".into()),
        field("Source code", repo.into()),
        field("Report a bug", format!("{repo}/issues")),
        field("Libraries", format!("{repo}/releases/download/v{version}/{}", TERMINAL.licences)),
        field("Licence", "MIT, Open Source".into()),
        Line::default(),
        say("Everyone may use, change and pass on the program free of charge. There is no warranty.").into(),
    ]);
    lines
}

/// How many columns a text takes up; signs from East Asia take two.
fn columns(s: &str) -> usize {
    Span::raw(s).width()
}

/// As many of the characters as fit, with room left for the sign that some are missing.
fn that_fit(chars: impl Iterator<Item = char>, most: usize) -> String {
    let mut room = most.saturating_sub(1);
    chars
        .map_while(|c| {
            room = room.checked_sub(columns(c.encode_utf8(&mut [0; 4])))?;
            Some(c)
        })
        .collect()
}

/// Of a long path the end says more than the beginning.
fn end_of(path: String, most: usize) -> String {
    if columns(&path) <= most {
        return path;
    }
    let end = that_fit(path.chars().rev(), most);
    format!("…{}", end.chars().rev().collect::<String>())
}

fn start_of(name: String, most: usize) -> String {
    if columns(&name) <= most { name } else { format!("{}…", that_fit(name.chars(), most)) }
}

/// Breaks a line of one colour between its words. A word too long for a row stays whole.
fn folded(line: &Line, width: usize) -> Vec<Line<'static>> {
    let style = line.spans.first().map_or(line.style, |s| line.style.patch(s.style));
    let mut rows: Vec<String> = Vec::new();
    for word in line.to_string().split_whitespace() {
        match rows.last_mut() {
            Some(row) if columns(row) + 1 + columns(word) <= width => *row += &format!(" {word}"),
            _ => rows.push(word.into()),
        }
    }
    rows.into_iter().map(|row| Line::styled(row, style)).collect()
}

/// What must be known before a yes, apart from the names.
fn warnings(tree: &Tree, ask: &Ask) -> Vec<Line<'static>> {
    let (mut size, mut n) = (0, 0);
    for &i in &ask.ids {
        let x = tree.node(i);
        (size, n) = (size + x.alloc, n + if x.is_dir() { x.files as u64 } else { 1 });
    }
    let mut text: Vec<Line> = Vec::new();
    text.push(format!("{} · {}", bytes(size), files(n)).into());
    if ask.stay > 0 {
        let stay = t("Bleiben stehen, weil das System sie braucht:", "Stay because the system needs them:");
        text.push(Line::from(format!("{stay} {}", ask.stay).yellow()));
    }
    if ask.lost > 0 {
        let none = t("Gruppen, von denen keine Datei übrig bleibt:", "Groups of which no file is left:");
        text.push(Line::from(format!("{none} {}", ask.lost).red().bold()));
    }
    if ask.for_good {
        text.push(t("Das lässt sich nicht rückgängig machen.", "This cannot be undone.").red().into());
    } else {
        text.push(t("Umschalt+Entf löscht endgültig.", "Shift+Del deletes for good.").dim().into());
    }
    text
}

/// Each name with its folder below, as many as there are rows for; if need be the first name alone. None if not even that fits.
fn names(tree: &Tree, ids: &[u32], wide: usize, room: usize) -> Option<Vec<Line<'static>>> {
    let more = |shown: usize| usize::from(ids.len() > shown);
    if room < 1 + more(1) {
        return None;
    }
    // with an empty row before the keys
    let pairs = (1..=ids.len().min(3)).rev().find(|&n| 2 * n + more(n) < room);
    let mut names = Vec::new();
    for &i in &ids[..pairs.unwrap_or(1)] {
        names.push(Line::from(start_of(entry_name(tree, i), wide).bold()));
        if pairs.is_some() {
            let folder = harmless(&tree.path_of(tree.node(i).parent).display().to_string());
            names.push(Line::from(end_of(folder, wide)).dim());
        }
    }
    let rest = ids.len() - pairs.unwrap_or(1);
    if rest > 0 {
        names.push(format!("… {} {}", t("und weitere:", "and more:"), count(rest as u64)).into());
    }
    Some(names)
}

/// Says whether all that must be known before a yes is on the screen. Of the names, only as many are shown as there is room for.
fn question(f: &mut Frame, tree: &Tree, ask: &Ask) -> bool {
    let yes = if ask.for_good { t("j", "y") } else { "Enter" };
    let keys = Line::from(vec![yes.cyan(), t(" ja   ", " yes   ").into(), "Esc".cyan(), t(" nein", " no").into()]);
    let title = if ask.for_good {
        t(" Endgültig löschen? ", " Delete for good? ")
    } else {
        t(" In den Papierkorb? ", " Into the recycle bin? ")
    };

    let all = f.area();
    let width = all.width.min(70);
    // without the frame, and beside the text a column on each side
    let (wide, high) = (width.saturating_sub(4) as usize, all.height.saturating_sub(2) as usize);
    let mut text: Vec<Line> = warnings(tree, ask).iter().flat_map(|line| folded(line, wide)).chain([keys]).collect();
    let room = high.saturating_sub(text.len());
    let fits = text.iter().all(|line| line.width() <= wide) && columns(title) + 2 <= width as usize;
    let Some(names) = names(tree, &ask.ids, wide, room).filter(|_| fits) else {
        let small = t(
            "Das Terminal ist zu klein für die Löschfrage. Bitte vergrößern. Esc bricht ab.",
            "The terminal is too small to ask about deleting. Please make it larger. Esc cancels.",
        );
        f.render_widget(Clear, all);
        f.render_widget(Paragraph::new(small.red().bold()).wrap(Wrap { trim: true }), all);
        return false;
    };
    if names.len() < room {
        text.insert(text.len() - 1, Line::default());
    }
    text.splice(0..0, names);

    let edge = if text.len() + 2 <= high { 1 } else { 0 };
    let height = (text.len() + 2 * edge + 2) as u16;
    let area = Rect { x: (all.width - width) / 2, y: (all.height - height) / 2, width, height };
    let frame = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().red())
        .padding(Padding::symmetric(1, edge as u16))
        .title(title.bold());
    f.render_widget(Clear, area);
    f.render_widget(Paragraph::new(text).block(frame), area);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn picture_of(s: &mut Tui, width: u16, height: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
        term.draw(|f| s.draw(f)).unwrap();
        term.backend().to_string()
    }

    fn picture(s: &mut Tui) -> String {
        picture_of(s, 100, 20)
    }

    /// As in the program, everything is drawn before the next key.
    fn press(s: &mut Tui, keys: &[KeyCode]) {
        for &k in keys {
            picture(s);
            s.key(k.into());
        }
    }

    fn settle(s: &mut Tui) {
        while s.scan.is_some() || s.job.is_some() || s.search.is_some() {
            std::thread::sleep(Duration::from_millis(5));
            s.collect();
        }
    }

    /// The whole way through without a terminal: read, walk, search, delete, go back to the drives.
    #[test]
    fn a_session() {
        let name = format!("platzwart-tui-{}", std::process::id());
        let dir = std::env::temp_dir().join(&name);
        std::fs::create_dir_all(dir.join("bilder").join("tief")).unwrap();
        std::fs::write(dir.join("bilder").join("tief").join("urlaub.jpg"), vec![1; 90_000]).unwrap();
        std::fs::write(dir.join("notiz.txt"), vec![1; 9_000]).unwrap();
        // beside the path there must be room for the sum
        let picture = |s: &mut Tui| picture_of(s, 100 + dir.as_os_str().len() as u16, 20);
        let mut s = Tui::new(Some(sys::tidy(dir.to_str().unwrap())), Show::Folders);
        assert!(picture(&mut s).contains("abbrechen"));
        settle(&mut s);
        let p = picture(&mut s);
        assert!(
            p.contains("▸ bilder") && p.contains("notiz.txt") && p.contains("2 Dateien") && p.contains("1/2"),
            "{p}"
        );

        // down into the folder and back out, where it is still the chosen one
        press(&mut s, &[KeyCode::Enter, KeyCode::Right]);
        assert!(picture(&mut s).contains("▸ urlaub.jpg"));
        press(&mut s, &[KeyCode::Left]);
        assert!(picture(&mut s).contains("▸ tief"));

        // a letter that is a command elsewhere belongs to the search
        press(&mut s, &[KeyCode::Char('/'), KeyCode::Char('q'), KeyCode::Backspace, KeyCode::Char('n')]);
        press(&mut s, &[KeyCode::Char('o')]);
        let p = picture(&mut s);
        assert!(!s.quit && p.contains("/no") && p.contains("▸ notiz.txt") && !p.contains("urlaub"), "{p}");
        press(&mut s, &[KeyCode::Enter, KeyCode::Enter]);
        assert!(s.show == Show::Folders && s.at == 1);

        // only a clear yes deletes
        press(&mut s, &[KeyCode::Delete]);
        assert!(picture(&mut s).contains("In den Papierkorb?"));
        press(&mut s, &[KeyCode::Down]);
        assert!(s.job.is_none() && s.ask.is_none());
        press(&mut s, &[KeyCode::Delete, KeyCode::Enter]);
        settle(&mut s);
        let p = picture(&mut s);
        assert!(!dir.join("notiz.txt").exists() && p.contains("im Papierkorb") && p.contains("1/1"), "{p}");

        // reading a folder again finds what is new
        press(&mut s, &[KeyCode::Enter]);
        std::fs::write(dir.join("bilder").join("neu.bin"), vec![1; 200_000]).unwrap();
        press(&mut s, &[KeyCode::Char('r')]);
        settle(&mut s);
        assert!(picture(&mut s).contains("▸ neu.bin"));

        press(&mut s, &[KeyCode::Left, KeyCode::Left]);
        assert!(s.tree.is_none() && picture(&mut s).contains("Welches Laufwerk?"));
        press(&mut s, &[KeyCode::Esc]);
        assert!(s.quit);

        let mine = trash::os_limited::list().unwrap().into_iter();
        trash::os_limited::purge_all(mine.filter(|i| i.original_parent.ends_with(&name))).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fits_into_any_window() {
        let mut s = Tui { tree: Some(Arc::new(crate::tree::tests::sample())), ..Default::default() };
        s.changed();
        s.ask = Some(Ask { ids: vec![1, 2, 3, 4], for_good: true, stay: 1, seen: false, lost: 0 });
        for (w, h) in [(1, 1), (3, 2), (12, 4), (40, 8), (300, 90)] {
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            term.draw(|f| s.draw(f)).unwrap();
            let scan = scan::start(".".into(), None, || {});
            s.scan = Some(scan);
            term.draw(|f| s.draw(f)).unwrap();
            s.scan.take().unwrap().p.stop.store(true, Relaxed);
            s.about = Some(About { licence: w == 12, top: 500 });
            term.draw(|f| s.draw(f)).unwrap();
            s.about = None;
        }
    }

    /// What the program said at the start is still there after the first drive was read.
    #[test]
    fn a_hint_takes_the_place_of_no_message() {
        let dir = std::env::temp_dir().join(format!("platzwart-tui-hinweis-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for said in ["", "Einstellungen nicht geladen"] {
            let path = sys::tidy(dir.to_str().unwrap());
            let mut s = Tui::new(Some(path.clone()), Show::Folders);
            // a folder in the place of a whole drive
            s.drives_rx = None;
            s.drives =
                vec![Drive { path, label: String::new(), system: "NTFS".into(), total: 9, free: 1, local: true }];
            s.note = said.into();
            settle(&mut s);
            let hint = said.is_empty() && cfg!(windows) && !sys::is_admin();
            assert!(if hint { s.note.contains("Administratorrechten") } else { s.note == said }, "{said}: {}", s.note);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn duplicates_and_deleting_for_good() {
        let dir = std::env::temp_dir().join(format!("platzwart-tui-dups-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("alt")).unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(90_000);
        for (name, what) in [("alt/a.jpg", 1), ("neu.jpg", 1), ("alt/b.jpg", 1), ("x.bin", 2), ("y.bin", 2), ("z", 3)] {
            std::fs::write(dir.join(name), vec![what; 9_000 * what as usize]).unwrap();
            if name.starts_with("alt") {
                std::fs::File::options().write(true).open(dir.join(name)).unwrap().set_modified(old).unwrap();
            }
        }
        let mut s = Tui::new(Some(sys::tidy(dir.to_str().unwrap())), Show::Dups);
        settle(&mut s);
        let p = picture(&mut s);
        assert!(p.contains("3 ×") && p.contains("2 ×") && p.contains("1/5") && !p.contains(" z "), "{p}");

        // all copies of a file: that is said, and Enter is not enough
        while s.rows.get(s.at).is_some_and(|_| s.marked.len() < 5) {
            press(&mut s, &[KeyCode::Char(' ')]);
        }
        press(&mut s, &[KeyCode::Char('D')]);
        let p = picture(&mut s);
        assert!(p.contains("Endgültig löschen?") && p.contains("keine Datei übrig bleibt: 2"), "{p}");
        press(&mut s, &[KeyCode::Enter]);
        assert!(s.job.is_none() && s.ask.is_none() && s.marked.len() == 5);

        // the newest of each stays
        press(&mut s, &[KeyCode::Char('a'), KeyCode::Char('a')]);
        assert!(s.marked.len() == 3 && picture(&mut s).contains("3 markiert"));
        s.key(KeyEvent::new(KeyCode::Delete, KeyModifiers::SHIFT));
        assert!(!picture(&mut s).contains("übrig bleibt"));
        press(&mut s, &[KeyCode::Char('j')]);
        settle(&mut s);
        let p = picture(&mut s);
        assert!(p.contains("(3) gelöscht") && p.contains("Keine Duplikate"), "{p}");
        let there = |name: &str| dir.join(name).exists();
        assert!(there("neu.jpg") && there("z") && !there("alt/a.jpg") && !there("alt/b.jpg"));
        assert!(there("x.bin") != there("y.bin"));

        // reading again looks again, and back leads to the folders
        std::fs::copy(dir.join("neu.jpg"), dir.join("kopie.jpg")).unwrap();
        press(&mut s, &[KeyCode::Char('r')]);
        settle(&mut s);
        assert!(picture(&mut s).contains("kopie.jpg") && s.rows.len() == 2);
        press(&mut s, &[KeyCode::Esc]);
        assert!(s.show == Show::Folders && picture(&mut s).contains("alt"));

        // what is new in a single folder has not been compared yet, and that is said
        press(&mut s, &[KeyCode::End, KeyCode::Enter, KeyCode::Char('r')]);
        settle(&mut s);
        assert!(s.dir != 0 && picture(&mut s).contains("Neue Duplikate"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Whatever happened since files alike were found, as long as this is the same tree: the last ones do not go without a
    /// warning, and after a yes they do.
    #[test]
    fn the_last_copy_is_never_forgotten() {
        fn id(s: &Tui, name: &str) -> u32 {
            let tree = s.tree.as_ref().unwrap();
            (0..tree.nodes.len() as u32).find(|&i| !tree.node(i).is(GONE) && tree.name(i) == name).unwrap()
        }
        /// Goes there in the folders.
        fn on(s: &mut Tui, name: &str) {
            let id = id(s, name);
            s.enter(s.tree.as_ref().unwrap().node(id).parent, Some(id));
        }
        /// Reads the folder again.
        fn read(s: &mut Tui, name: &str) {
            on(s, name);
            press(s, &[KeyCode::Enter, KeyCode::Char('r')]);
        }
        fn delete(s: &mut Tui, name: &str) {
            on(s, name);
            press(s, &[KeyCode::Char('D'), KeyCode::Char('j')]);
        }
        fn search(s: &mut Tui, least: u64) {
            (s.dup_least, s.show) = (least, Show::Dups);
            s.find_dups();
        }
        type Step = fn(&mut Tui);
        let steps: [(&str, &[Step]); 12] = [
            ("nothing", &[]),
            ("a search is stopped", &[|s| search(s, 1), |s| press(s, &[KeyCode::Esc])]),
            ("a search ends", &[|s| search(s, 1), settle]),
            ("a search for larger files ends", &[|s| search(s, 1 << 20), settle]),
            ("a folder is read again", &[|s| read(s, "eins"), settle]),
            ("all of them are", &[|s| read(s, "alle"), settle]),
            ("reading is stopped", &[|s| read(s, "alle"), |s| press(s, &[KeyCode::Esc]), settle]),
            ("read again during a search", &[|s| search(s, 1), |s| read(s, "alle"), settle]),
            ("a copy goes during a search", &[|s| search(s, 1), |s| delete(s, "a"), settle]),
            ("one after the other goes", &[|s| delete(s, "a"), settle, |s| delete(s, "c"), settle]),
            ("a folder goes", &[|s| delete(s, "eins"), settle]),
            (
                "deleting is stopped",
                &[
                    |s| {
                        s.show_dups();
                        s.marked = ["a", "c"].map(|name| id(s, name)).into();
                        press(s, &[KeyCode::Char('D'), KeyCode::Char('j'), KeyCode::Esc]);
                    },
                    settle,
                ],
            ),
        ];
        let dir = std::env::temp_dir().join(format!("platzwart-tui-letzte-{}", std::process::id()));
        for (what, steps) in steps {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("alle/eins")).unwrap();
            for name in ["alle/eins/a", "alle/b", "alle/c"] {
                std::fs::write(dir.join(name), "gleich").unwrap();
            }
            let mut s = Tui::new(Some(sys::tidy(dir.to_str().unwrap())), Show::Folders);
            settle(&mut s);
            search(&mut s, 1);
            settle(&mut s);
            for step in steps {
                step(&mut s);
            }
            for key in [KeyCode::Char('d'), KeyCode::Char('D')] {
                on(&mut s, "alle");
                press(&mut s, &[key]);
                let p = picture(&mut s);
                assert!(p.contains("keine Datei übrig bleibt: 1"), "{what}\n{p}");
                press(&mut s, &[KeyCode::Esc]);
            }
            delete(&mut s, "alle");
            settle(&mut s);
            assert!(!dir.join("alle").exists(), "{what}: {}", s.note);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The first yes did not know what the search found behind the question.
    #[test]
    fn a_search_ends_behind_the_question() {
        let mut s = Tui { tree: Some(Arc::new(crate::tree::tests::sample())), ..Default::default() };
        s.changed();
        // there is no such folder
        Arc::make_mut(s.tree.as_mut().unwrap()).path = crate::tree::tests::on_top("platzwart gibt es hier nicht");
        press(&mut s, &[KeyCode::End, KeyCode::Char('D')]);
        Arc::make_mut(s.tree.as_mut().unwrap()).found(vec![dups::Group { size: 5, ids: vec![3, 5] }]);
        press(&mut s, &[KeyCode::Char('j')]);
        assert!(s.job.is_none() && picture(&mut s).contains("keine Datei übrig bleibt: 1"));
        press(&mut s, &[KeyCode::Char('j')]);
        assert!(s.job.is_some());
    }

    /// What cannot be read must not be answered with yes.
    #[test]
    fn the_question_is_seen_as_a_whole_or_nothing_goes() {
        let dir = std::env::temp_dir().join(format!("platzwart-tui-frage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let long = format!("e {}.bin", "langer Name ".repeat(8));
        let names = ["a.bin", "b.bin", "c.bin", "d.bin", &long];
        for (i, name) in names.iter().enumerate() {
            std::fs::write(dir.join(name), vec![i as u8 / 3; 9_000]).unwrap();
        }
        let mut s = Tui::new(Some(sys::tidy(dir.to_str().unwrap())), Show::Dups);
        settle(&mut s);
        press(&mut s, &[KeyCode::Char(' '); 5]);
        press(&mut s, &[KeyCode::Char('D')]);
        s.ask.as_mut().unwrap().stay = 1;
        // the sentences without the frame and without what lies behind, however they are broken into rows
        let asked = |s: &mut Tui, width: u16, height: u16| {
            let p = picture_of(s, width, height);
            let inside = |l: &str| -> String {
                let (left, wide) = (width.saturating_sub(70) as usize / 2 + 3, width.min(70) as usize - 4);
                l.chars().skip(left).take(wide).chain([' ']).collect()
            };
            (p.lines().map(inside).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "), p)
        };
        for (width, height) in [(80, 12), (80, 14), (40, 12), (72, 10), (100, 30)] {
            let (text, p) = asked(&mut s, width, height);
            for part in [
                " weitere: ",
                "KB · 5 Dateien",
                "Bleiben stehen, weil das System sie braucht: 1",
                "Gruppen, von denen keine Datei übrig bleibt: 2",
                "Das lässt sich nicht rückgängig machen.",
                "j ja Esc nein",
            ] {
                assert!(text.contains(part), "{part}\n{p}");
            }
        }

        // too small for that: yes does nothing, but once there is room it can be said
        for (width, height) in [(80, 7), (40, 9), (12, 24), (1, 1)] {
            let p = picture_of(&mut s, width, height);
            assert!(width < 40 || p.contains("zu klein") && p.contains("Esc"), "{p}");
            s.key(KeyCode::Char('j').into());
            assert!(s.job.is_none() && s.ask.is_some(), "{p}");
        }
        assert!(names.iter().all(|name| dir.join(name).exists()));
        picture_of(&mut s, 80, 12);
        s.key(KeyCode::Char('j').into());
        settle(&mut s);
        assert!(!names.iter().any(|name| dir.join(name).exists()), "{}", s.note);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Someone moved the folder and left a link in its place: once it is read again, deleting works.
    #[test]
    fn a_folder_that_became_a_link() {
        let dir = std::env::temp_dir().join(format!("platzwart-tui-umzug-{}", std::process::id()));
        let (was, now) = (dir.join("vorher"), dir.join("nachher"));
        std::fs::create_dir_all(&was).unwrap();
        std::fs::write(was.join("weg.bin"), vec![1; 9_000]).unwrap();
        let mut s = Tui::new(Some(sys::tidy(was.to_str().unwrap())), Show::Folders);
        settle(&mut s);
        std::fs::rename(&was, &now).unwrap();
        clean::tests::link(&was, &now);
        let delete = [KeyCode::Char('D'), KeyCode::Char('j')];
        press(&mut s, &delete);
        settle(&mut s);
        assert!(s.note.contains("woandershin") && now.join("weg.bin").exists());
        press(&mut s, &[KeyCode::Char('r')]);
        // where it leads is left to the thread that reads, for a drive may not answer
        assert_eq!(s.scan.as_ref().unwrap().path, s.tree.as_ref().unwrap().path);
        settle(&mut s);
        assert_eq!(s.tree.as_ref().unwrap().path, sys::tidy(now.to_str().unwrap()));
        press(&mut s, &delete);
        settle(&mut s);
        assert!(!now.join("weg.bin").exists(), "{}", s.note);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn about_and_the_switch_for_updates() {
        let dir = std::env::temp_dir().join(format!("platzwart-tui-about-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        std::fs::write(&file, r#"{"language":"de","no_update_look":false,"dup_least":7,"spaeter":[1]}"#).unwrap();
        let mut s = Tui::default();
        press(&mut s, &[KeyCode::Char('?')]);
        let p = picture(&mut s);
        for text in [TERMINAL.version, "[x] Beim Start nach Updates suchen", "DcBexter", "/issues", "MIT, Open Source"]
        {
            assert!(p.contains(text), "{text}\n{p}");
        }
        s.switch_look(&file);
        assert!(picture(&mut s).contains("[ ] Beim Start"));
        // what else is set there stays, also what this version does not know
        let all: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(all, serde_json::json!({"language":"de","no_update_look":true,"dup_least":7,"spaeter":[1]}));

        press(&mut s, &[KeyCode::Char('l')]);
        assert!(picture(&mut s).contains("MIT License"));
        // nothing to install yet
        press(&mut s, &[KeyCode::Char('i'), KeyCode::Esc]);
        assert!(!s.install && picture(&mut s).contains("[ ] Beim Start"));
        s.news.found = Some("99.0.0".into());
        assert!(picture(&mut s).contains("Version 99.0.0 ist da"));
        press(&mut s, &[KeyCode::Char('i')]);
        assert!(s.install && s.quit);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_same_drive_stays_chosen() {
        let list = |paths: &str| -> Vec<Drive> {
            let one = |p: &str| Drive {
                path: p.into(),
                label: String::new(),
                system: String::new(),
                total: 2,
                free: 1,
                local: true,
            };
            paths.split_whitespace().map(one).collect()
        };
        let mut s = Tui { drives: list("C D F"), at: 2, ..Default::default() };
        for (new, at) in [("C D E F Z", 3), ("C F", 1), ("C", 0), ("", 0), ("C D", 0)] {
            s.set_drives(list(new));
            assert_eq!(s.at, at, "{new}");
        }
        assert!(picture(&mut s).contains("1/2"));
    }

    #[test]
    fn long_paths_show_their_end() {
        assert_eq!((end_of("abc".into(), 3), end_of("abcd".into(), 3)), ("abc".into(), "…cd".into()));
    }

    #[test]
    fn names_have_room_in_a_narrow_terminal() {
        use crate::tree::{DIR, Node, Part, tests::w};
        let folder = "Ein Ordner mit langem Namen";
        let mut p = Part::default();
        p.add(&w("."), Node { parent: NONE, flags: DIR, ..Default::default() });
        p.add(&w(folder), Node { parent: 0, flags: DIR, ..Default::default() });
        p.add(&w(&"日本 lang ".repeat(9)), Node { parent: 1, size: 9, alloc: 9, ..Default::default() });
        let path = crate::tree::tests::on_top(&"noch ein Ordner/".repeat(6)) + "Urlaub";
        let mut s = Tui { tree: Some(Arc::new(Tree::build(p, 0, path))), ..Default::default() };
        s.changed();
        for (width, more) in [(40, "9 B"), (50, "100,0 %"), (80, "██████████ "), (100, "1 Datei ")]
        {
            s.enter(0, None);
            let p = picture_of(&mut s, width, 12);
            let first = p.lines().next().unwrap();
            assert!(width < 80 || p.contains(folder), "{p}");
            assert!(p.contains("Ein Ordner mit langem") && p.contains(more), "{p}");
            // the end of the path says where one is
            assert!(first.contains(" …") && first.contains("Urlaub "), "{p}");
            s.enter(1, None);
            assert!(picture_of(&mut s, width, 12).contains("…  "), "{}", picture_of(&mut s, width, 12));
            s.search(false);
            assert!(picture_of(&mut s, width, 12).contains("… "), "{}", picture_of(&mut s, width, 12));
        }
        let drive = Drive {
            path: "Q:\\".into(),
            label: "Sicherung".into(),
            system: String::new(),
            total: 2,
            free: 1,
            local: true,
        };
        let mut s = Tui { drives: vec![drive], ..Default::default() };
        for width in [40, 50, 80] {
            let p = picture_of(&mut s, width, 12);
            let label = if width == 40 { "Q:\\  Siche… " } else { "Q:\\  Sicherung " };
            assert!(p.contains(label) && p.contains("50,0 %"), "{p}");
        }
    }

    #[test]
    fn why_it_failed_is_seen_with_any_path() {
        let deep = std::path::Path::new(&"ein Ordner mit langem Namen/".repeat(9)).join("Rechnung.pdf");
        let why = "Hier geht es nicht in den Papierkorb. Endgültig löschen: Umschalt+Entf.";
        let left = |id, whole| {
            let (path, error) = (deep.clone(), Some(why.into()));
            clean::Done { id, path, error, whole, denied: false, gone: false }
        };
        let mut s = Tui { tree: Some(Arc::new(crate::tree::tests::sample())), ..Default::default() };
        let narrow = |s: &mut Tui| {
            let mut term = Terminal::new(TestBackend::new(80, 12)).unwrap();
            term.draw(|f| s.draw(f)).unwrap();
            term.backend().to_string()
        };
        // of a folder that is still whole there is nothing to read again
        s.deleted(vec![left(1, true), left(1, true)], false);
        let p = narrow(&mut s);
        assert!(p.contains(why) && p.contains("Rechnung.pdf  (+1)") && s.scan.is_none(), "{p}");
        s.deleted(vec![left(1, false)], false);
        assert!(s.scan.take().is_some());
        let job = scan::start(deep.to_str().unwrap().into(), None, || {});
        s.scanned(job, (Err("Der Zugriff ist gesperrt.".into()), Duration::ZERO));
        let p = narrow(&mut s);
        assert!(p.contains("Der Zugriff ist gesperrt.") && p.contains("Rechnung.pdf"), "{p}");
    }

    #[test]
    fn all_keys_can_be_looked_up() {
        let mut s = Tui { tree: Some(Arc::new(crate::tree::tests::sample())), ..Default::default() };
        s.changed();
        for show in [Show::Folders, Show::Files, Show::Dups] {
            s.show = show;
            assert!([40, 60, 80].iter().all(|&width| picture_of(&mut s, width, 12).contains("? Hilfe")));
        }
        s.key(KeyCode::Char('?').into());
        let words = [
            "größte Dateien",
            "Duplikate",
            "suchen",
            "Ordner neu einlesen",
            "markieren",
            "bis auf die neueste",
            "Papierkorb",
            "endgültig löschen",
        ];
        let p = picture_of(&mut s, 80, 12);
        assert!(words.iter().all(|w| p.contains(w)) && p.contains("↑↓ blättern"), "{p}");
        // the longest ones beside each other
        assert!(p.contains(" Ordner neu einlesen, oben alles ") && p.contains(" alle bis auf die neueste "), "{p}");
        crate::text::ENGLISH.set(true);
        let p = picture_of(&mut s, 80, 12);
        crate::text::ENGLISH.set(false);
        assert!(
            ["read folder again; at top, all ", "move, also Home End ", " quit "].iter().all(|w| p.contains(w)),
            "{p}"
        );
        // in a narrow one below each other
        let first = picture_of(&mut s, 40, 12);
        s.key(KeyCode::PageDown.into());
        let both = first + &picture_of(&mut s, 40, 12);
        assert!(words.iter().all(|w| both.contains(w)), "{both}");
    }

    #[test]
    fn keys_give_way_in_a_narrow_window() {
        let s = Tui { tree: Some(Arc::new(crate::tree::tests::sample())), ..Default::default() };
        let foot = |room| s.foot(room);
        assert!(foot(200).to_string().contains("bewegen") && foot(200).to_string().contains("⇧Entf"));
        let narrow = foot(78);
        assert!(
            narrow.width() <= 78
                && ["Duplikate", "Hilfe", "Papierkorb", "Ende"].iter().all(|k| narrow.to_string().contains(k))
        );
    }
}

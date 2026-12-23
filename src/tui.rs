//! The view for the terminal: choose a drive, walk through its folders, search, put things into the recycle bin.
//! It uses the sixteen colours of the terminal, so that it fits light and dark ones.

use crate::scan::{self, Drive};
use crate::text::{bytes, count, decimal, files, freed_note, t};
use crate::tree::{DENIED, GONE, NONE, Tree};
use crate::{News, Read, Scan, bar, clean, entry_name, folder_of, harmless, largest, part, percent, summary, sys};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Cell, Clear, Padding, Paragraph, Row, Table};
use ratatui::{DefaultTerminal, Frame};
use std::io;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc;
use std::time::Duration;

/// More rows than anyone scrolls through; the search finds the others.
const MOST_ROWS: usize = 10_000;
/// How often is looked whether something in the background is done.
const TICK: Duration = Duration::from_millis(30);

#[derive(Default)]
struct Tui {
    drives: Vec<Drive>,
    drives_rx: Option<mpsc::Receiver<Vec<Drive>>>,
    scan: Option<Scan>,
    tree: Option<Tree>,
    took: Duration,
    /// total and free bytes of the drive
    space: Option<(u64, u64)>,
    /// the folder that is shown
    dir: u32,
    /// the largest files of all folders instead
    by_file: bool,
    query: String,
    typing: bool,
    rows: Vec<u32>,
    /// how many files fit the search and what they take up
    found: (usize, u64),
    at: usize,
    /// the first row on the screen, and how many fit
    top: usize,
    high: usize,
    note: String,
    bad: bool,
    ask: Option<u32>,
    job: Option<clean::Job>,
    quit: bool,
    news: News,
    /// what was there before must be drawn anew
    stale: bool,
}

/// Gives back what became known about a newer version.
pub fn run(path: Option<String>, by_file: bool, news: News) -> io::Result<News> {
    let mut term = ratatui::try_init()?;
    let mut tui = Tui::new(path, by_file);
    tui.news = news;
    let done = tui.go(&mut term);
    ratatui::restore();
    done
}

impl Tui {
    fn new(path: Option<String>, by_file: bool) -> Tui {
        let mut s = Tui { by_file, ..Default::default() };
        s.load_drives();
        s.scan = path.map(|p| Scan::start(p, None));
        s
    }

    fn go(mut self, term: &mut DefaultTerminal) -> io::Result<News> {
        loop {
            if std::mem::take(&mut self.stale) {
                term.clear()?;
            }
            term.draw(|f| self.draw(f))?;
            if self.quit && self.job.is_none() {
                // millions of entries need not be put away one by one when the program ends anyway
                let news = std::mem::take(&mut self.news);
                std::mem::forget(self);
                return Ok(news);
            }
            let busy = self.scan.is_some() || self.job.is_some() || self.drives_rx.is_some() || self.news.rx.is_some();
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
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(sys::drives()));
        self.drives_rx = Some(rx);
    }

    // ---- what the background brings

    fn collect(&mut self) {
        self.news.wait(Duration::ZERO);
        if let Some(d) = self.drives_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            (self.drives, self.drives_rx) = (d, None);
        }
        if let Some(r) = self.scan.as_ref().and_then(|s| s.rx.try_recv().ok())
            && let Some(s) = self.scan.take()
        {
            self.scanned(s, r);
        }
        if let Some(done) = self.job.as_ref().and_then(|j| j.rx.try_recv().ok()) {
            self.job = None;
            self.deleted(done);
        }
    }

    fn scanned(&mut self, s: Scan, (r, took): Read) {
        // the scan may have written about a file table it could not read
        self.stale = true;
        match (r, s.into, &mut self.tree) {
            (Err(e), ..) => self.warn(format!("{}: {e}", s.path)),
            (Ok((new, _)), Some(id), Some(tree)) => {
                tree.replace(id, new);
                self.changed();
            }
            (Ok((new, way)), ..) => {
                self.space = sys::space(&s.path).filter(|_| scan::is_drive(&s.path));
                (self.dir, self.took, self.at, self.top) = (new.root, took, 0, 0);
                self.tree = Some(new);
                self.changed();
                let table = self.drives.iter().any(|d| d.path == s.path && d.has_table());
                if table && way == scan::Way::Folders && !sys::is_admin() {
                    self.note = t(
                        "Noch schneller geht es in einem Terminal mit Administratorrechten.",
                        "It is even faster in a terminal with administrator rights.",
                    )
                    .into();
                }
            }
        }
    }

    fn deleted(&mut self, done: Vec<clean::Done>) {
        let Some(tree) = &mut self.tree else { return };
        for d in done {
            if d.gone {
                let freed = tree.node(d.id).alloc;
                tree.remove(&[d.id]);
                self.note = freed_note(1, freed, false);
                continue;
            }
            // some of the folder may be gone all the same
            if tree.node(d.id).is_dir() {
                self.scan = Some(Scan::start(d.path.display().to_string(), Some(d.id)));
            }
            self.note = format!("{}: {}", d.path.display(), d.error.unwrap_or_default());
            self.bad = true;
        }
        self.space = self.space.and(sys::space(&tree.path));
        self.changed();
    }

    // ---- lists

    /// Makes the rows again from the tree.
    fn changed(&mut self) {
        let Some(tree) = &self.tree else { return };
        while tree.node(self.dir).is(GONE) && tree.node(self.dir).parent != NONE {
            self.dir = tree.node(self.dir).parent;
        }
        if self.by_file {
            let (ids, found, alloc) = largest(tree, &self.query, MOST_ROWS);
            (self.rows, self.found) = (ids, (found, alloc));
        } else {
            self.rows = tree.kids(self.dir).to_vec();
        }
        self.at = self.at.min(self.rows.len().saturating_sub(1));
    }

    /// Shows a folder with one of its entries chosen.
    fn enter(&mut self, dir: u32, chosen: Option<u32>) {
        (self.dir, self.by_file, self.typing, self.top) = (dir, false, false, 0);
        self.query.clear();
        self.changed();
        self.at = chosen.and_then(|c| self.rows.iter().position(|&r| r == c)).unwrap_or(0);
    }

    fn search(&mut self, typing: bool) {
        (self.by_file, self.typing, self.at, self.top) = (true, typing, 0, 0);
        self.changed();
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
        if let Some(id) = self.ask.take() {
            if matches!(k.code, KeyCode::Enter | KeyCode::Char('j' | 'y')) {
                self.delete(id);
            }
            return;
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
                if self.by_file {
                    self.enter(self.dir, None)
                } else {
                    self.search(false)
                }
            }
            KeyCode::Char('d') | KeyCode::Delete => self.ask_delete(),
            KeyCode::Char('r') => self.read_again(),
            _ => {}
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
                self.scan = Some(Scan::start(d.path.clone(), None));
            }
            return;
        };
        let Some(&id) = self.rows.get(self.at) else { return };
        if tree.node(id).is_dir() {
            self.enter(id, None);
        } else if self.by_file {
            // where it lies
            self.enter(tree.node(id).parent, Some(id));
        }
    }

    fn back(&mut self, escape: bool) {
        let Some(tree) = &self.tree else {
            self.quit = escape;
            return;
        };
        if self.by_file {
            self.enter(self.dir, None);
        } else if self.dir != tree.root {
            self.enter(tree.node(self.dir).parent, Some(self.dir));
        } else if self.job.is_none() {
            let from = tree.path.clone();
            self.tree = None;
            (self.at, self.top) = (self.drives.iter().position(|d| d.path == from).unwrap_or(0), 0);
            self.load_drives();
        }
    }

    fn read_again(&mut self) {
        let Some(tree) = &self.tree else { return self.load_drives() };
        if self.job.is_none() {
            let into = Some(self.dir).filter(|&d| d != tree.root);
            self.scan = Some(Scan::start(tree.path_of(self.dir).display().to_string(), into));
        }
    }

    fn ask_delete(&mut self) {
        let (Some(tree), Some(&id), None) = (&self.tree, self.rows.get(self.at), &self.job) else { return };
        match clean::protected(tree, id) {
            Some(why) => self.warn(why),
            None => self.ask = Some(id),
        }
    }

    fn delete(&mut self, id: u32) {
        let Some(tree) = &self.tree else { return };
        self.job = Some(clean::start(vec![(id, tree.path_of(id))], false, || {}));
    }

    // ---- drawing

    fn draw(&mut self, f: &mut Frame) {
        // what stands on the right gives way when both do not fit
        let room = f.area().width.saturating_sub(2) as usize;
        let beside = |left: &Line, right: String| {
            let right = Line::from(right).right_aligned();
            if left.width() + right.width() <= room { right } else { Line::default() }
        };
        let (head, foot) = (self.head(), self.foot());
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
            return progress(f, inner, s);
        }
        let [info, body] = Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(inner);
        f.render_widget(self.info(info.width as usize), info);
        self.high = body.height as usize;
        // the chosen row must be seen
        self.top = self.top.min(self.at).max((self.at + 1).saturating_sub(self.high.max(1)));
        let shown = self.top..(self.top + self.high).min(self.len());
        match &self.tree {
            Some(tree) => self.entries(f, body, tree, shown),
            None => self.drive_rows(f, body, shown),
        }
        if let (Some(tree), Some(id)) = (&self.tree, self.ask) {
            question(f, tree, id);
        }
    }

    fn head(&self) -> Line<'static> {
        let path = self.tree.as_ref().map(|t| harmless(&t.path_of(self.dir).display().to_string()));
        let mut l = Line::from(vec![" ".into(), "Platzwart".cyan().bold().not_dim(), " ".into()]);
        if let Some(v) = &self.news.found {
            l.push_span(format!("Update {v} ").yellow().bold().not_dim());
        }
        if let Some(p) = path.filter(|_| !self.by_file && self.scan.as_ref().is_none_or(|s| s.into.is_some())) {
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
        if self.len() == 0 {
            String::new()
        } else {
            format!(" {}/{} ", count(self.at as u64 + 1), count(self.len() as u64))
        }
    }

    fn foot(&self) -> Line<'static> {
        let keys: &[(&str, &str)] = if self.ask.is_some() {
            &[]
        } else if self.scan.is_some() {
            &[("Esc", t("abbrechen", "stop"))]
        } else if self.typing {
            &[("Enter", t("fertig", "done")), ("*?", t("Platzhalter", "wildcards"))]
        } else if self.tree.is_none() {
            &[("↑↓", t("wählen", "choose")), ("Enter", t("einlesen", "read")), ("q", t("Ende", "quit"))]
        } else {
            &[
                ("↑↓←→", t("bewegen", "move")),
                ("/", t("suchen", "search")),
                ("f", if self.by_file { t("Ordner", "folders") } else { t("Dateien", "files") }),
                ("r", t("neu", "again")),
                (t("Entf", "Del"), t("Papierkorb", "recycle bin")),
                ("q", t("Ende", "quit")),
            ]
        };
        let mut l = Line::default();
        for (key, what) in keys {
            l.push_span(format!(" {key}").cyan().not_dim());
            l.push_span(format!(" {what} ").not_dim());
        }
        l
    }

    /// The line above the list: a message, the search, or how full the drive is.
    fn info(&self, width: usize) -> Line<'static> {
        if self.job.is_some() {
            return t("Kommt in den Papierkorb …", "Goes into the recycle bin …").yellow().into();
        }
        if let Some(s) = &self.scan {
            return format!("{} {}", t("Wird neu eingelesen:", "Reading again:"), s.so_far()).yellow().into();
        }
        if !self.note.is_empty() {
            let note = harmless(&self.note);
            return if self.bad { note.red().into() } else { note.green().into() };
        }
        if self.tree.is_none() {
            return t("Welches Laufwerk?", "Which drive?").bold().into();
        }
        if self.by_file {
            let what = if self.query.is_empty() && !self.typing {
                t("Größte Dateien", "Largest files").bold()
            } else {
                format!("/{}", self.query).bold()
            };
            let cursor = if self.typing { "▏" } else { "" };
            let found = format!("   {} · {}", files(self.found.0 as u64), bytes(self.found.1));
            return Line::from(vec![what, cursor.cyan(), found.dim()]);
        }
        let Some((total, free)) = self.space else { return Line::default() };
        let used = part(total.saturating_sub(free), total);
        let text = format!("  {} {} {}", bytes(free), t("frei von", "free of"), bytes(total));
        let mut l = Line::from(bar_spans(used, width.saturating_sub(text.chars().count()).min(60), full_color(used)));
        l.push_span(text.dim());
        l
    }

    fn entries(&self, f: &mut Frame, area: Rect, tree: &Tree, shown: std::ops::Range<usize>) {
        if self.rows.is_empty() {
            let text = if self.by_file { t("Nichts gefunden", "Nothing found") } else { t("Leer", "Empty") };
            return f.render_widget(text.dim(), area);
        }
        let whole = tree.node(if self.by_file { tree.root } else { self.dir }).alloc;
        let wide = area.width >= 76;
        let bar_width = if wide { 24 } else { 10 };
        let rows = shown.map(|i| {
            let id = self.rows[i];
            let n = tree.node(id);
            let (name, share) = (entry_name(tree, id), part(n.alloc, whole));
            let name = if n.is(DENIED) {
                name.yellow()
            } else if n.is_dir() {
                name.blue().bold()
            } else {
                name.into()
            };
            let mut name = Line::from(name);
            if self.by_file {
                name.push_span(format!("  {}", folder_of(tree, id)).dim());
            }
            let below = if n.is_dir() { files(n.files as u64) } else { String::new() };
            Row::new([
                mark(i == self.at),
                Cell::from(name),
                right(below).dim(),
                right(bytes(n.alloc)),
                Line::from(bar_spans(share, bar_width, Color::Cyan)).into(),
                right(percent(share)),
            ])
            .style(chosen(i == self.at))
        });
        let below = if wide && !self.by_file { 18 } else { 0 };
        let widths = [
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(below),
            Constraint::Length(9),
            Constraint::Length(bar_width as u16),
            Constraint::Length(7),
        ];
        f.render_widget(Table::new(rows, widths), area);
    }

    fn drive_rows(&self, f: &mut Frame, area: Rect, shown: std::ops::Range<usize>) {
        if self.drives.is_empty() {
            return f.render_widget("…".dim(), area);
        }
        let rows = shown.map(|i| {
            let d = &self.drives[i];
            let used = part(d.total.saturating_sub(d.free), d.total);
            let name = vec![harmless(&d.path).bold(), format!("  {}", harmless(&d.label)).dim()];
            Row::new([
                mark(i == self.at),
                Line::from(name).into(),
                Line::from(bar_spans(used, 24, full_color(used))).into(),
                right(percent(used)),
                right(format!("{} {}", bytes(d.free), t("frei", "free"))).dim(),
            ])
            .style(chosen(i == self.at))
        });
        let widths = [
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(24),
            Constraint::Length(7),
            Constraint::Length(14),
        ];
        f.render_widget(Table::new(rows, widths), area);
    }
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

fn progress(f: &mut Frame, area: Rect, s: &Scan) {
    // only the file table knows how much is still to come; otherwise what is used says it
    let table = s.p.done.load(Relaxed) as f64 / 1000.0;
    let used = sys::space(&s.path).filter(|_| scan::is_drive(&s.path)).map_or(0, |(total, free)| total - free);
    let done = if table > 0.0 || used == 0 { table } else { part(s.p.bytes.load(Relaxed), used) };
    let mut lines = vec![
        Line::from(harmless(&s.path).bold()),
        Line::default(),
        Line::from(format!("{} · {} s", s.so_far(), decimal(s.since.elapsed().as_secs_f64(), 1))),
    ];
    if done > 0.0 {
        let width = (area.width as usize).min(48);
        lines.splice(2..2, [Line::from(bar_spans(done, width, Color::Cyan)), Line::default()]);
    }
    let high = (lines.len() as u16).min(area.height);
    let middle = Rect { y: area.y + (area.height - high) / 2, height: high, ..area };
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), middle);
}

fn question(f: &mut Frame, tree: &Tree, id: u32) {
    let n = tree.node(id);
    let mut size = bytes(n.alloc);
    if n.is_dir() {
        size += &format!(" · {}", files(n.files as u64));
    }
    let keys = vec!["Enter".cyan(), t(" ja   ", " yes   ").into(), "Esc".cyan(), t(" nein", " no").into()];
    let folder = tree.path_of(tree.node(id).parent).display().to_string();
    let text = vec![
        Line::from(entry_name(tree, id).bold()),
        Line::from(harmless(&folder).dim()),
        Line::from(size),
        Line::default(),
        Line::from(keys),
    ];
    let all = f.area();
    let (width, high) = (all.width.min(70), (text.len() as u16 + 4).min(all.height));
    let area = Rect { x: (all.width - width) / 2, y: (all.height - high) / 2, width, height: high };
    let frame = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().red())
        .padding(Padding::uniform(1))
        .title(t(" In den Papierkorb? ", " Into the recycle bin? ").bold());
    f.render_widget(Clear, area);
    f.render_widget(Paragraph::new(text).block(frame), area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn picture(s: &mut Tui) -> String {
        let mut term = Terminal::new(TestBackend::new(100, 20)).unwrap();
        term.draw(|f| s.draw(f)).unwrap();
        term.backend().to_string()
    }

    fn press(s: &mut Tui, keys: &[KeyCode]) {
        for &k in keys {
            s.key(k.into());
        }
    }

    fn settle(s: &mut Tui) {
        while s.scan.is_some() || s.job.is_some() {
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
        let mut s = Tui::new(Some(sys::tidy(dir.to_str().unwrap())), false);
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
        assert!(!s.by_file && s.at == 1);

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
        let mut s = Tui { tree: Some(crate::tree::tests::sample()), ..Default::default() };
        s.changed();
        s.ask = Some(1);
        for (w, h) in [(1, 1), (3, 2), (12, 4), (40, 8), (300, 90)] {
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            term.draw(|f| s.draw(f)).unwrap();
            let scan = Scan::start(".".into(), None);
            s.scan = Some(scan);
            term.draw(|f| s.draw(f)).unwrap();
            s.scan.take().unwrap().p.stop.store(true, Relaxed);
        }
    }
}

//! The view for the terminal: the lists of `rust_bausteine::space_terminal` and what the program does for them, with a
//! page about the program and its keys.

use super::{News, not_loaded, save_no_update_look};
use crate::settings::{self, Settings};
use crate::update::{self, TERMINAL};
use crate::{clean, is_set, sys};
use ratatui::backend::Backend;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Padding, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame, Terminal};
use rust_bausteine::space::Action;
use rust_bausteine::space::scan;
use rust_bausteine::space::text::{harmless, t};
use rust_bausteine::space_terminal::{Show, View};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, mpsc};
use std::time::Duration;
use std::{io, io::Write};

/// How often is looked whether something in the background is done.
const TICK: Duration = Duration::from_millis(30);

/// The screen with the keys and about the program.
#[derive(Default)]
struct About {
    licence: bool,
    /// the first line on the screen, and how many fit
    top: usize,
    high: usize,
}

struct Tui {
    view: View,
    /// a drive or folder is being typed
    typed: Option<String>,
    /// above the lists until the next key, and whether it is bad news
    note: String,
    bad: bool,
    job: Option<clean::Job>,
    about: Option<About>,
    no_update_look: bool,
    /// a look for a newer version the person asked for
    looking: Option<mpsc::Receiver<Result<Option<String>, String>>>,
    install: bool,
    quit: bool,
    news: News,
}

/// Gives back what became known about a newer version, and whether it is to be installed.
pub fn run(path: Option<PathBuf>, show: Show, news: News, window: &Settings) -> io::Result<(News, bool)> {
    let mut term = ratatui::try_init()?;
    let mut tui = Tui::new(path, show);
    (tui.news, tui.no_update_look, tui.view.dup_least) = (news, window.no_update_look, window.view.dup_least);
    if let Err(e) = settings::read(&settings::file()).1 {
        tui.warn(not_loaded(&settings::file(), &e, window.no_update_look));
    }
    let done = tui.go(&mut term);
    ratatui::restore();
    done
}

impl Tui {
    fn new(path: Option<PathBuf>, show: Show) -> Tui {
        let mut view = View::new(Arc::new(clean::stays), || {});
        view.own_help = true;
        if let Some(path) = path {
            view.session.read(&path);
        }
        view.show(show);
        Tui {
            view,
            typed: None,
            note: String::new(),
            bad: false,
            job: None,
            about: None,
            no_update_look: false,
            looking: None,
            install: false,
            quit: false,
            news: News::default(),
        }
    }

    fn go(mut self, term: &mut DefaultTerminal) -> io::Result<(News, bool)> {
        loop {
            let acted = self.show_now(term)?;
            if self.quit && self.job.is_none() {
                // millions of entries need not be put away one by one when the program ends anyway
                let end = (std::mem::take(&mut self.news), self.install);
                std::mem::forget(self);
                return Ok(end);
            }
            if acted {
                continue;
            }
            let tick = if self.is_waiting() { TICK } else { Duration::from_secs(3600) };
            if event::poll(tick)?
                && let Event::Key(k) = event::read()?
                && k.kind != KeyEventKind::Release
            {
                self.key(k);
            }
            self.collect();
        }
    }

    /// Draws, and does at once what the lists want then, `true` if there was anything: before duplicates go they look at the
    /// copies that stay, and what they saw counts for a second only. Whoever leaves does not want it any more.
    fn show_now<B: Backend>(&mut self, term: &mut Terminal<B>) -> Result<bool, B::Error> {
        term.draw(|f| self.draw(f))?;
        Ok(!self.quit && self.act_on_lists())
    }

    fn is_waiting(&self) -> bool {
        // behind the page about the program the lists are not drawn, and so take nothing in
        let lists = self.about.is_none() && self.view.is_waiting();
        lists || self.job.is_some() || self.news.rx.is_some() || self.looking.is_some()
    }

    /// What the background brings, except for the lists: they look for themselves when they are drawn.
    fn collect(&mut self) {
        self.news.wait(Duration::ZERO);
        if self.job.as_ref().is_some_and(|job| job.tell(&mut self.view.session, "")) {
            self.job = None;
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

    fn warn(&mut self, text: impl Into<String>) {
        (self.note, self.bad) = (text.into(), true);
    }

    // ---- keys

    fn key(&mut self, k: KeyEvent) {
        if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            self.quit = true;
            return;
        }
        (self.note, self.bad) = (String::new(), false);
        if self.about.is_some() {
            return self.key_about(k);
        }
        if self.typed.is_some() {
            return self.type_in(k.code);
        }
        if !self.view.key(k) {
            self.key_left(k.code);
        }
        self.act_on_lists();
    }

    /// What the lists want the program to do, and whether there was anything.
    fn act_on_lists(&mut self) -> bool {
        let actions = self.view.actions();
        let any = !actions.is_empty();
        actions.into_iter().for_each(|action| self.act(action));
        any
    }

    /// A key the lists have no use for.
    fn key_left(&mut self, code: KeyCode) {
        let reading = self.view.session.reading().is_some();
        match code {
            KeyCode::Char('q') if reading => self.view.session.stop(),
            _ if reading => {}
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            // the same as f
            KeyCode::Tab => _ = self.view.key(KeyCode::Char('f').into()),
            KeyCode::Char('?') | KeyCode::F(1) => self.about = Some(About::default()),
            _ => {}
        }
    }

    fn type_in(&mut self, code: KeyCode) {
        let Some(typed) = &mut self.typed else { return };
        match code {
            KeyCode::Char(c) => typed.push(c),
            KeyCode::Backspace => _ = typed.pop(),
            KeyCode::Esc => self.typed = None,
            KeyCode::Enter => {
                let typed = self.typed.take().unwrap_or_default();
                if !typed.trim().is_empty() {
                    self.view.session.read(&scan::tidy(&typed));
                }
            }
            _ => {}
        }
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Delete { paths, way } => self.job = clean::begin(&self.view.session, &paths, way, || {}),
            Action::StopDelete => {
                if let Some(job) = &self.job {
                    job.stop.store(true, Relaxed);
                }
            }
            Action::Open(path) => self.opened(sys::open(&path)),
            Action::Reveal(path) => self.opened(sys::show(&path)),
            Action::Copy(text) => self.copy(&text),
            Action::PickFolder => self.typed = Some(String::new()),
            // the view for the terminal does not offer these
            Action::Mark(_) | Action::Properties(_) | Action::Elevate(_) | Action::Save => {}
        }
    }

    fn opened(&mut self, r: io::Result<()>) {
        if let Err(e) = r {
            self.warn(format!("{}: {e}", t("Das ließ sich nicht öffnen", "This could not be opened")));
        }
    }

    /// The terminal puts it into the clipboard, also over SSH. Not every one does, and none says so.
    fn copy(&mut self, text: &str) {
        use base64::{Engine, prelude::BASE64_STANDARD};
        if !cfg!(test) {
            let mut out = io::stdout();
            let _ = write!(out, "\x1b]52;c;{}\x07", BASE64_STANDARD.encode(text)).and_then(|()| out.flush());
        }
        self.note = format!("{} {text}", t("Kopiert, wenn das Terminal es kann:", "Copied, if the terminal can:"));
    }

    fn key_about(&mut self, k: KeyEvent) {
        let Some(about) = &mut self.about else { return };
        match k.code {
            KeyCode::Up => about.top = about.top.saturating_sub(1),
            KeyCode::Down => about.top += 1,
            KeyCode::PageUp => about.top = about.top.saturating_sub(about.high),
            KeyCode::PageDown => about.top += about.high,
            KeyCode::Home => about.top = 0,
            KeyCode::Char('l') => *about = About { licence: !about.licence, ..Default::default() },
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

    fn switch_look(&mut self, file: &Path) {
        if is_set("SUDO_USER") {
            // the file would belong to the administrator, in the folder of the person
            return self.warn(t("Mit sudo lässt sich das nicht ändern.", "This cannot be changed with sudo."));
        }
        match save_no_update_look(file, !self.no_update_look) {
            Ok(()) => self.no_update_look = !self.no_update_look,
            Err(e) => self.warn(format!("{}: {e}", t("Einstellungen nicht gespeichert", "Settings not saved"))),
        }
    }

    // ---- drawing

    fn draw(&mut self, f: &mut Frame) {
        let mut head = Line::from(vec![" ".into(), "Platzwart".cyan().bold().not_dim(), " ".into()]);
        if let Some(v) = &self.news.found {
            head.push_span(format!("Update {v} ").yellow().bold().not_dim());
        }
        let mut frame = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().dim())
            .padding(Padding::horizontal(1))
            .title(head);
        let keys = self.keys(f.area().width.saturating_sub(2) as usize);
        frame = if self.about.is_some() { frame.title_bottom(keys) } else { frame.title_bottom(keys.right_aligned()) };
        let inner = frame.inner(f.area());
        f.render_widget(frame, f.area());
        if self.about.is_some() {
            return self.draw_about(f, inner);
        }
        let above = if let Some(typed) = &self.typed {
            let text = format!("{} {}_", t("Laufwerk oder Ordner:", "Drive or folder:"), harmless(typed));
            Line::from(text).cyan().bold()
        } else if self.bad {
            Line::from(harmless(&self.note)).red()
        } else {
            Line::from(harmless(&self.note)).green()
        };
        // no more than the lists can do without
        let rows = above.width().div_ceil(inner.width.max(1) as usize).min(3) as u16;
        let [top, body] = Layout::vertical([Constraint::Length(rows), Constraint::Min(0)]).areas(inner);
        f.render_widget(Paragraph::new(above).wrap(Wrap { trim: false }), top);
        self.view.draw(f, body);
    }

    /// What the keys do that the lists do not name. What people need least gives way first when not all fit.
    fn keys(&self, room: usize) -> Line<'static> {
        let session = &self.view.session;
        let quit = ("q", t("Ende", "quit"));
        let mut keys = if self.about.is_some() {
            let mut keys = vec![
                ("Esc", t("zurück", "back")),
                ("↑↓", t("blättern", "scroll")),
                ("a", t("Suche an/aus", "look on/off")),
                ("s", t("jetzt suchen", "look now")),
                ("l", t("Lizenztext", "licence text")),
            ];
            if self.news.found.is_some() {
                keys.insert(1, ("i", t("installieren", "install")));
            }
            keys
        } else if self.typed.is_some() {
            vec![("Enter", t("einlesen", "read")), ("Esc", t("abbrechen", "stop"))]
        } else if session.reading().is_some() || session.question().is_some() {
            vec![]
        } else if session.tree().is_none() {
            vec![("?", t("Hilfe", "help")), quit]
        } else {
            vec![quit]
        };
        let line = |keys: &[(&'static str, &'static str)]| {
            let spans =
                keys.iter().flat_map(|(key, what)| [format!(" {key}").cyan().not_dim(), format!(" {what} ").not_dim()]);
            Line::from_iter(spans)
        };
        while keys.len() > 1 && line(&keys).width() > room {
            keys.pop();
        }
        line(&keys)
    }

    fn draw_about(&mut self, f: &mut Frame, area: Rect) {
        let Some(about) = &mut self.about else { return };
        about.high = area.height as usize;
        // words that move to the next row can make it a little more
        let width = area.width.max(1) as usize;
        let lines =
            about_lines(about.licence, self.no_update_look, self.looking.is_some(), &self.news, &self.note, width);
        let rows: usize = lines.iter().map(|l| l.width().div_ceil(width).max(1)).sum();
        about.top = about.top.min((rows + 1).saturating_sub(about.high));
        let text = Paragraph::new(lines).wrap(Wrap { trim: false });
        f.render_widget(text.scroll((about.top as u16, 0)), area);
    }
}

/// All keys, in two columns where there is room for them.
fn key_lines(width: usize) -> Vec<Line<'static>> {
    // what the lists bring along, without the signs only other programs have
    let mut keys: Vec<_> = rust_bausteine::space_terminal::keys().into_iter().filter(|k| k.0 != "m").collect();
    keys.extend([
        (t("Bild↑↓ Pos1", "PgUp/Dn"), t("blättern, auch Ende", "scroll, also Home End")),
        ("Tab", t("wie f", "the same as f")),
        ("q", t("Ende", "quit")),
    ]);
    let one = |(key, what): (&str, &str), end| [format!("{key:<12}").cyan(), format!("{what:<end$}").into()];
    let widest = |keys: &[(&str, &str)]| keys.iter().map(|k| k.1.chars().count()).max().unwrap_or_default();
    let (left, right) = keys.split_at(keys.len().div_ceil(2));
    let end = widest(left) + 2;
    if width < 24 + end + widest(right) {
        return keys.iter().map(|&k| Line::from_iter(one(k, 0))).collect();
    }
    let right = right.iter().map(Some).chain([None]);
    let both = left.iter().zip(right);
    both.map(|(&l, r)| Line::from_iter(one(l, end).into_iter().chain(r.into_iter().flat_map(|&r| one(r, 0))))).collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use rust_bausteine::space::tree::Tree;
    use rust_bausteine::space::{Way, scan::Drive};

    fn picture_of(s: &mut Tui, width: u16, height: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
        s.show_now(&mut term).unwrap();
        term.backend().to_string()
    }

    fn picture(s: &mut Tui) -> String {
        picture_of(s, 100, 24)
    }

    /// As in the program, everything is drawn before the next key.
    fn press(s: &mut Tui, keys: &[KeyCode]) {
        for &k in keys {
            picture(s);
            s.key(k.into());
            // the question comes from another thread
            if s.job.is_none() && s.view.session.comparing().is_none() {
                settle(s);
            }
        }
    }

    fn settle(s: &mut Tui) {
        let since = std::time::Instant::now();
        picture(s);
        while s.is_waiting() {
            assert!(since.elapsed().as_secs() < 20);
            std::thread::sleep(Duration::from_millis(2));
            s.collect();
            picture(s);
        }
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("platzwart-tui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        scan::tidy(dir.to_str().unwrap())
    }

    fn tree(s: &Tui) -> &Tree {
        s.view.session.tree().unwrap()
    }

    /// The whole way through without a terminal: read, walk, search, delete, go back to the drives.
    #[test]
    fn a_session() {
        let dir = folder("sitzung");
        std::fs::create_dir_all(dir.join("bilder/tief")).unwrap();
        std::fs::write(dir.join("bilder/tief/urlaub.jpg"), vec![1; 90_000]).unwrap();
        std::fs::write(dir.join("notiz.txt"), vec![1; 9_000]).unwrap();
        let mut s = Tui::new(Some(dir.clone()), Show::Folders);
        settle(&mut s);
        let p = picture(&mut s);
        assert!(p.contains("▸ bilder") && p.contains("notiz.txt") && p.contains("Ende") && p.contains("1/2"), "{p}");
        press(&mut s, &[KeyCode::Enter, KeyCode::Right]);
        assert!(picture(&mut s).contains("▸ urlaub.jpg"));
        press(&mut s, &[KeyCode::Left, KeyCode::Left]);

        // a letter that is a command elsewhere belongs to the search
        press(&mut s, &[KeyCode::Char('/'), KeyCode::Char('q'), KeyCode::Backspace, KeyCode::Char('n')]);
        assert!(!s.quit && picture(&mut s).contains("/n"));
        press(&mut s, &[KeyCode::Char('o'), KeyCode::Enter, KeyCode::Enter]);
        assert!(picture(&mut s).contains("▸ notiz.txt"));
        press(&mut s, &[KeyCode::Tab]);
        assert!(picture(&mut s).contains("Größte Dateien"));
        press(&mut s, &[KeyCode::Tab, KeyCode::End, KeyCode::Char('c')]);
        assert!(picture(&mut s).contains("Kopiert, wenn das Terminal es kann:"));

        // only a clear yes deletes
        press(&mut s, &[KeyCode::Delete, KeyCode::Down]);
        assert!(s.job.is_none() && s.view.session.question().is_none());
        press(&mut s, &[KeyCode::End, KeyCode::Delete, KeyCode::Enter]);
        settle(&mut s);
        let p = picture(&mut s);
        assert!(!dir.join("notiz.txt").exists() && p.contains("im Papierkorb") && p.contains("1/1"), "{p}");

        // back to the drives, and to a folder that is typed
        press(&mut s, &[KeyCode::Esc]);
        assert!(s.view.session.tree().is_none() && picture(&mut s).contains("Welches Laufwerk?"));
        press(&mut s, &[KeyCode::Char('g')]);
        for c in dir.join("bilder").to_str().unwrap().chars() {
            s.key(KeyCode::Char(c).into());
        }
        assert!(!s.quit && picture_of(&mut s, 200, 20).contains("Laufwerk oder Ordner:"));
        press(&mut s, &[KeyCode::Enter]);
        assert_eq!(tree(&s).path, dir.join("bilder"));
        press(&mut s, &[KeyCode::Esc]);
        assert!(!s.quit);
        press(&mut s, &[KeyCode::Esc]);
        assert!(s.quit);

        let mine = trash::os_limited::list().unwrap().into_iter();
        trash::os_limited::purge_all(mine.filter(|i| i.original_parent.ends_with(dir.file_name().unwrap()))).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fits_into_any_window() {
        let dir = folder("fenster");
        std::fs::write(dir.join("a"), "a").unwrap();
        let mut s = Tui::new(Some(dir.clone()), Show::Folders);
        settle(&mut s);
        for (w, h) in [(1, 1), (3, 2), (12, 4), (40, 8), (300, 90)] {
            s.warn("Ein ziemlich langer Hinweis ".repeat(9));
            picture_of(&mut s, w, h);
            s.typed = Some("C:".into());
            picture_of(&mut s, w, h);
            s.typed = None;
            s.about = Some(About { licence: w == 12, top: 500, high: 0 });
            picture_of(&mut s, w, h);
            s.about = None;
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What the program said at the start is still there after the first drive was read, until the next key.
    #[test]
    fn a_hint_stays_until_a_key() {
        let dir = folder("hinweis");
        let mut s = Tui::new(Some(dir.clone()), Show::Folders);
        s.warn("Einstellungen nicht geladen");
        settle(&mut s);
        assert!(s.view.session.tree().is_some() && picture(&mut s).contains("Einstellungen nicht geladen"));
        press(&mut s, &[KeyCode::Down]);
        assert!(!picture(&mut s).contains("Einstellungen nicht geladen"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Of three files alike the last one does not go without a warning, whatever went before, and after a yes it does.
    #[test]
    fn the_last_copy_is_never_forgotten() {
        let dir = folder("letzte");
        for (what, before) in [("nothing", &[][..]), ("one after the other", &["a", "b"]), ("a folder", &["eins"])] {
            std::fs::create_dir_all(dir.join("alle/eins")).unwrap();
            for name in ["alle/eins/a", "alle/b", "alle/c"] {
                std::fs::write(dir.join(name), "gleich").unwrap();
            }
            let mut s = Tui::new(Some(dir.clone()), Show::Dups);
            s.view.dup_least = 1;
            settle(&mut s);
            assert_eq!(s.view.session.groups().unwrap()[0].ids.len(), 3);
            let delete = |s: &mut Tui, name: &str| {
                let t = tree(s);
                let id = (0..t.len() as u32).find(|&i| t.name(i) == name).unwrap();
                s.view.session.ask(vec![id], Way::ForGood);
                settle(s);
                let p = picture(s);
                press(s, &[KeyCode::Char('j')]);
                settle(s);
                p
            };
            for name in before {
                let p = delete(&mut s, name);
                assert!(!p.contains("keine Datei übrig bleibt"), "{what}\n{p}");
            }
            let p = delete(&mut s, "alle");
            assert!(p.contains("keine Datei übrig bleibt: 1"), "{what}\n{p}");
            assert!(!dir.join("alle").exists(), "{what}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Someone moved the folder and left a link in its place: once it is read again, deleting works.
    #[test]
    fn a_folder_that_became_a_link() {
        let dir = folder("umzug");
        let (was, now) = (dir.join("vorher"), dir.join("nachher"));
        std::fs::create_dir_all(&was).unwrap();
        std::fs::write(was.join("weg.bin"), vec![1; 9_000]).unwrap();
        let mut s = Tui::new(Some(was.clone()), Show::Folders);
        settle(&mut s);
        std::fs::rename(&was, &now).unwrap();
        clean::tests::link(&was, &now);
        let delete = [KeyCode::Char('D'), KeyCode::Char('j')];
        press(&mut s, &delete);
        settle(&mut s);
        let p = picture(&mut s);
        assert!(p.contains("woandershin") && now.join("weg.bin").exists(), "{p}");
        press(&mut s, &[KeyCode::Esc, KeyCode::Char('r')]);
        settle(&mut s);
        assert_eq!(tree(&s).path, now);
        press(&mut s, &delete);
        settle(&mut s);
        assert!(!now.join("weg.bin").exists(), "{}", picture(&mut s));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn about_and_the_switch_for_updates() {
        let dir = folder("about");
        let file = dir.join("settings.json");
        std::fs::write(&file, r#"{"language":"de","no_update_look":false,"dup_least":7,"spaeter":[1]}"#).unwrap();
        let mut s = Tui::new(None, Show::Folders);
        press(&mut s, &[KeyCode::Char('?')]);
        let p = picture_of(&mut s, 100, 40);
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
    fn all_keys_can_be_looked_up() {
        let dir = folder("tasten");
        std::fs::write(dir.join("a"), "a").unwrap();
        let mut s = Tui::new(Some(dir.clone()), Show::Folders);
        settle(&mut s);
        for show in [Show::Folders, Show::Files, Show::Dups] {
            s.view.show(show);
            settle(&mut s);
            for width in [40, 60, 80] {
                let p = picture_of(&mut s, width, 12);
                assert!(p.contains("? Hilfe") && p.contains("q Ende"), "{p}");
            }
        }
        press(&mut s, &[KeyCode::Char('?')]);
        let words = [
            "größte Dateien",
            "Duplikate",
            "suchen",
            "neu einlesen",
            "markieren",
            "bis auf die neueste",
            "Papierkorb",
            "endgültig löschen",
            "Pfad kopieren",
            "wie f",
        ];
        let wide = picture_of(&mut s, 110, 16);
        assert!(words.iter().all(|w| wide.contains(w)) && !wide.contains("zum Fund"), "{wide}");
        // in a narrow one below each other
        let first = picture_of(&mut s, 60, 16);
        s.key(KeyCode::PageDown.into());
        let both = first + &picture_of(&mut s, 60, 16);
        assert!(words.iter().all(|w| both.contains(w)) && both.contains("↑↓ blättern"), "{both}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// At the drives the program names its own keys, as the lists do not know them.
    #[test]
    fn the_drives() {
        let mut s = Tui::new(None, Show::Folders);
        let drive = |path: &str| Drive {
            path: path.into(),
            label: "Sicherung".into(),
            system: String::new(),
            total: 2,
            free: 1,
            local: true,
        };
        settle(&mut s);
        s.view.session.drives = vec![drive("Q"), drive("R")];
        let p = picture_of(&mut s, 80, 12);
        assert!(["Sicherung", "50,0 %", "1/2", "? Hilfe", "q Ende"].iter().all(|w| p.contains(w)), "{p}");
        press(&mut s, &[KeyCode::Char('q')]);
        assert!(s.quit);
    }
}

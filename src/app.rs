//! The window: the lists of `rust_bausteine::space_window` and what the program does for them. The menu is in `view`.

use crate::settings::{self, Settings};
use crate::{clean, sys, update};
use eframe::egui;
use rust_bausteine::settings::{Problem, save};
use rust_bausteine::space::text::{date, reason, t};
use rust_bausteine::space::tree::Tree;
use rust_bausteine::space::{Action, Offers, Way, scan};
use rust_bausteine::space_window::{Tab, View};
use rust_bausteine::update::Event;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, mpsc};
use std::time::Duration;

pub const NAME: &str = "Platzwart";

/// Something to be read, with a button to close it.
pub struct Message {
    pub title: String,
    pub text: String,
    pub bad: bool,
}

pub struct Shot {
    file: PathBuf,
    frames: u32,
    /// the picture is to show the question before deleting
    delete: bool,
    done: Arc<std::sync::atomic::AtomicU8>,
}

pub struct App {
    /// without what the person switches in `view`: that is taken over when it is saved
    pub set: Settings,
    pub view: View,
    job: Option<clean::Job>,
    pub message: Option<Message>,
    pub update: rust_bausteine::update::Updater,
    /// what was done, beside the menu
    pub note: String,
    export: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    icon: egui::TextureHandle,
    shot: Option<Shot>,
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.frame(ui);
    }
}

impl App {
    pub fn new(ctx: &egui::Context, path: Option<String>, shot: Option<PathBuf>, show: Option<String>) -> App {
        let (set, problem, saved) = match &shot {
            // pictures look the same everywhere
            Some(_) => (Settings { no_update_look: true, ask_admin: false, ..Default::default() }, None, Ok(())),
            None => settings::open(&settings::file()),
        };
        let mut view = View::new(ctx, Arc::new(clean::stays));
        view.settings = set.view.clone();
        view.session.restore = Some(Arc::new(clean::restore));
        let mut app = App {
            set,
            view,
            job: None,
            message: None,
            update: rust_bausteine::update::Updater::new(update::WINDOW),
            note: String::new(),
            export: None,
            icon: ctx.load_texture("icon", icon_image(), Default::default()),
            shot: shot.map(|file| Shot {
                file,
                frames: 0,
                delete: show.iter().any(|show| show.contains("delete")),
                done: Default::default(),
            }),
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
        if let Some(path) = path {
            app.begin(&path);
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
            "files" => self.view.tab = Tab::Files,
            "dups" => self.view.tab = Tab::Dups,
            "dark" | "light" => {
                self.set.theme = what.into();
                self.apply(ctx);
            }
            _ => {}
        }
    }

    /// Language, colours and rights as in the settings.
    pub fn apply(&mut self, ctx: &egui::Context) {
        crate::set_german(self.set.is_german());
        ctx.set_theme(match &*self.set.theme {
            "dark" => egui::ThemePreference::Dark,
            "light" => egui::ThemePreference::Light,
            _ => egui::ThemePreference::System,
        });
        let elevate_first = sys::CAN_ELEVATE && self.set.ask_admin;
        self.view.session.offers = Offers { properties: true, elevate: sys::CAN_ELEVATE, elevate_first };
    }

    pub fn save(&mut self) {
        self.set.view = self.view.settings.clone();
        if self.shot.is_some() {
            return;
        }
        if let Err(e) = save(&settings::file(), &self.set) {
            self.note = format!("{}: {e}", t("Einstellungen nicht gespeichert", "Settings not saved"));
        }
    }

    fn tell(&mut self, title: &str, text: impl Into<String>, bad: bool) {
        self.message = Some(Message { title: title.into(), text: text.into(), bad });
    }

    /// Whether something is being deleted or brought back. A new start would break it off in the middle.
    pub fn changes_files(&self) -> bool {
        self.view.session.deleting().is_some() || self.view.session.is_restoring()
    }

    // ---- reading

    /// Reads what was given at the start.
    fn begin(&mut self, path: &str) {
        // where it leads is left to the thread that reads: a drive may not answer
        let path = scan::plain(path);
        let session = &mut self.view.session;
        if session.offers.elevate_first && session.could_elevate() && scan::is_drive(&path) {
            // those at this computer come first, and only they may need rights
            session.drives = scan::drives(&[], || {}).recv().unwrap_or_default();
        }
        self.view.read(&path);
    }

    pub fn pick_folder(&mut self) {
        let ask = rfd::FileDialog::new().set_title(t("Ordner auswählen", "Choose a folder"));
        if let Some(folder) = ask.pick_folder() {
            self.view.read(&folder);
        }
    }

    /// Starts again with administrator rights and reads this. False when the person refused.
    pub fn restart_as_admin(&mut self, ctx: &egui::Context, path: Option<&Path>) -> bool {
        let done = !self.changes_files() && sys::start_as_admin(path);
        if done {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        done
    }

    /// What is being read, or else what is shown.
    pub fn path(&self) -> Option<PathBuf> {
        let reading = self.view.session.reading().filter(|(_, all)| *all).map(|(job, _)| job.path.clone());
        reading.or(self.view.session.tree().map(|t| t.path.clone()))
    }

    // ---- each frame

    pub fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.collect(&ctx);
        self.menu(ui);
        for action in self.view.show(ui) {
            self.act(&ctx, action);
        }
        self.show_message(&ctx);
        self.update_window(&ctx);
        self.picture(&ctx);
    }

    /// Takes in what threads have finished.
    fn collect(&mut self, ctx: &egui::Context) {
        let hint = t(
            "Mit Administratorrechten klappt es vielleicht: Datei → Als Administrator neu starten.",
            "It may work with administrator rights: File → Restart as administrator.",
        );
        let hint = if self.view.session.could_elevate() { hint } else { "" };
        if self.job.as_ref().is_some_and(|job| job.tell(&mut self.view.session, hint)) {
            self.job = None;
        }
        if let Some(r) = self.export.as_ref().and_then(|e| e.try_recv().ok()) {
            self.export = None;
            match r {
                Ok(p) => self.note = format!("{} {}", t("Gespeichert:", "Saved:"), p.display()),
                Err(e) => self.tell(t("Die Datei ließ sich nicht speichern", "The file could not be saved"), e, true),
            }
        }
        if self.export.is_some() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }

    /// Does what was asked for in the lists.
    fn act(&mut self, ctx: &egui::Context, action: Action) {
        self.note.clear();
        match action {
            Action::Delete { paths, way } => {
                let ctx = ctx.clone();
                self.job = clean::begin(&self.view.session, &paths, way, move || ctx.request_repaint());
            }
            Action::StopDelete => {
                if let Some(job) = &self.job {
                    job.stop.store(true, Relaxed);
                }
            }
            Action::Open(path) => self.opened(sys::open(&path)),
            Action::Reveal(path) => self.opened(sys::show(&path)),
            Action::Properties(path) => sys::properties(&path),
            Action::Copy(text) => ctx.copy_text(text),
            Action::PickFolder => self.pick_folder(),
            Action::Elevate(path) => {
                // whoever refuses gets to see what can be read without, unless that is there already
                if !self.restart_as_admin(ctx, Some(&path)) && self.path().is_none_or(|now| now != path) {
                    self.view.session.read(&path);
                }
            }
            Action::Save => self.save(),
            // there are no signs
            Action::Mark(_) => {}
        }
    }

    fn opened(&mut self, r: std::io::Result<()>) {
        if let Err(e) = r {
            self.tell(t("Das ließ sich nicht öffnen", "This could not be opened"), e.to_string(), true);
        }
    }

    /// The windows for updates and about the program, in front of everything else.
    fn update_window(&mut self, ctx: &egui::Context) {
        match self.update.show(ctx, self.icon.id(), &mut self.set.update) {
            Some(Event::Save) => {
                self.set.no_update_look = self.set.update.off;
                self.save();
            }
            Some(Event::Install(_)) if self.view.session.is_busy() => {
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

    pub fn export_csv(&mut self) {
        let Some(tree) = self.view.session.tree().cloned().filter(|_| self.export.is_none()) else { return };
        let Some(file) = rfd::FileDialog::new().set_file_name("Platzwart.csv").add_filter("CSV", &["csv"]).save_file()
        else {
            return;
        };
        self.note = t("Die Liste wird gespeichert …", "Saving the list …").into();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let write = || write_csv(&tree, std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&file)?));
            let done = write().map_err(|e| e.to_string());
            let _ = tx.send(done.map(|()| file));
        });
        self.export = Some(rx);
    }

    // ---- the picture for `--screenshot`

    fn picture(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.shot else { return };
        ctx.request_repaint();
        let session = &mut self.view.session;
        let compared = session.groups().is_some() || session.comparing().is_some();
        if self.view.tab == Tab::Dups && session.tree().is_some() && !compared {
            session.find_dups(self.view.settings.dup_least);
        }
        let idle = session.reading().is_none() && session.comparing().is_none();
        let mut ready = idle && !session.drives.is_empty();
        if let Some(tree) = session.tree().filter(|_| s.delete).cloned() {
            if !session.is_waiting() && session.question().is_none() {
                session.ask(tree.kids(tree.root).iter().take(3).copied().collect(), Way::ForGood);
            }
            ready &= session.question().is_some();
        }
        // a scan given on the command line comes first
        s.frames += (ready || s.frames < 100) as u32;
        if s.frames == 120 {
            s.frames += 1;
            let (file, done) = (s.file.clone(), s.done.clone());
            ctx.request_screenshot(move |img| {
                let kind = image::ExtendedColorType::Rgba8;
                let [w, h] = img.resolution();
                let ok = image::save_buffer(&file, img.as_raw(), w as u32, h as u32, kind).is_ok();
                done.store(if ok { 1 } else { 2 }, Relaxed);
            });
        }
        match s.done.load(Relaxed) {
            1 => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            2 => std::process::exit(1),
            _ => {}
        }
    }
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
        let (size, alloc, day) = (n.size, n.alloc, date(n.mtime));
        writeln!(out, "\"{path}{end}\"{sep}{size}{sep}{alloc}{sep}{day}{sep}{}{sep}{}", n.files, n.dirs)?;
        stack.extend(tree.kids(i).iter().rev());
    }
    out.flush()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, Pos2, Rect, vec2};
    use rust_bausteine::space::tree::{Builder, Kind};

    /// One picture, never shown.
    pub fn run(app: &mut App, ctx: &egui::Context, size: egui::Vec2, events: Vec<Event>) -> egui::FullOutput {
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        let raw = egui::RawInput { screen_rect, events, focused: true, ..Default::default() };
        app.shot.as_mut().unwrap().frames = 0;
        let mut out = ctx.run_ui(raw, |ui| app.frame(ui));
        out.textures_delta.clear();
        out
    }

    /// The program as for a picture, so that nothing is saved.
    pub fn app(ctx: &egui::Context, path: Option<&Path>) -> App {
        rust_bausteine::look::set_up(ctx, rust_bausteine::look::Density::Normal);
        App::new(ctx, path.map(|p| p.display().to_string()), Some("unused.png".into()), None)
    }

    #[test]
    fn list_as_csv() {
        let mut b = Builder::new("X:");
        let a = b.add(0, "a \"b\"", Kind::Folder, 0);
        b.add(a, "x.TXT", Kind::File(10), 1_700_000_000);
        b.add(0, "b.bin", Kind::File(20), 0);
        let mut out = Vec::new();
        write_csv(&b.build(), &mut out).unwrap();
        let (text, sign) = (String::from_utf8(out).unwrap(), std::path::MAIN_SEPARATOR);
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines[0], "\u{FEFF}Pfad;Größe;Belegt;Geändert;Dateien;Ordner");
        assert_eq!(lines[1], format!("\"X:{sign}\";30;30;{};2;1", date(1_700_000_000)));
        assert_eq!(lines[2], format!("\"X:{sign}b.bin\";20;20;;0;0"));
        assert!(lines.len() == 5 && lines[3].contains(&format!("a \"\"b\"\"{sign}\"")), "{text}");
    }

    /// The whole way through the window without a screen, with real files: read, delete, bring back.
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
        let mut app = app(&ctx, Some(&dir));
        let frame = |app: &mut App, events| drop(run(app, &ctx, vec2(1280.0, 800.0), events));
        let until = |app: &mut App, done: &dyn Fn(&App) -> bool| {
            let since = std::time::Instant::now();
            while !done(app) {
                // a full recycle bin takes seconds to look through
                assert!(since.elapsed().as_secs() < 60);
                std::thread::sleep(Duration::from_millis(5));
                frame(app, vec![]);
            }
            frame(app, vec![]);
        };
        let key =
            |key, modifiers| vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }];
        let idle = |app: &App| !app.view.session.is_waiting() && app.job.is_none();
        until(&mut app, &|a| a.view.session.tree().is_some() && idle(a));
        let files = |app: &App| app.view.session.tree().unwrap().node(0).files;
        assert_eq!(files(&app), 4);

        // the largest is the folder, right below the first row
        frame(&mut app, key(Key::ArrowDown, Modifiers::NONE));
        assert_eq!(app.view.chosen(), [app.path().unwrap().join("weg")]);
        frame(&mut app, key(Key::Delete, Modifiers::SHIFT));
        until(&mut app, &|a| a.view.session.question().is_some());
        // Enter on the fresh question means no
        frame(&mut app, key(Key::Enter, Modifiers::NONE));
        until(&mut app, &idle);
        assert!(app.view.session.question().is_none() && dir.join("weg").exists());

        // to the recycle bin and back
        app.view.settings.ask_bin = false;
        frame(&mut app, key(Key::Delete, Modifiers::NONE));
        until(&mut app, &|a| idle(a) && files(a) == 2);
        assert!(!dir.join("weg").exists() && app.message.is_none());
        frame(&mut app, key(Key::Z, Modifiers::COMMAND));
        until(&mut app, &|a| idle(a) && files(a) == 4);
        assert!(dir.join("weg/tief/b.bin").exists());

        let ask = |app: &mut App, names: &[&str]| {
            let tree = app.view.session.tree().unwrap().clone();
            let paths: Vec<PathBuf> = names.iter().map(|name| tree.path.join(name)).collect();
            app.view.session.ask(tree.find(&paths).into_iter().flatten().collect(), Way::ForGood);
            until(app, &|a| a.view.session.question().is_some());
            // duplicates have to wait until the copies that stay were looked at, then the view brings the action
            if let Some(action) = app.view.session.answer(true) {
                app.act(&ctx, action);
            }
        };
        // two alike, and the one that should stay changed since
        let root = app.view.session.tree().unwrap().root;
        app.view.session.find_dups_in(root, 1);
        until(&mut app, &idle);
        assert_eq!(app.view.session.groups().unwrap().len(), 1);
        std::fs::write(dir.join("bleibt.txt"), "anders").unwrap();
        ask(&mut app, &["gleich.txt"]);
        until(&mut app, &idle);
        assert!(files(&app) == 4 && dir.join("gleich.txt").exists());
        frame(&mut app, key(Key::Enter, Modifiers::NONE));

        // while something is being deleted, nothing else begins and the program does not start anew
        ask(&mut app, &["weg"]);
        assert!(app.changes_files() && !app.restart_as_admin(&ctx, None));
        until(&mut app, &idle);
        assert!(!dir.join("weg").exists() && files(&app) == 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

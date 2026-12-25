//! How the main window looks: menu, tool bar, the lists and the map of tiles.

use crate::app::{Act, App, MOST_ROWS, NAME, Sort, Tab};
use crate::dups::{Mark, Spare};
use crate::look::{
    BandButton, Pal, bold, bytes, context_menu, count, date, decimal, files, german, icon, icons, menu_bar,
    menu_button, menu_check, menu_radio, pal, percent, share_color, step, t, title,
};
use crate::scan::{Drive, Way};
use crate::settings::Settings;
use crate::sys;
use crate::tree::{DENIED, HIDDEN, JUNCTION, LINK, NONE, Tree};
use crate::treemap::FREE;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

const ROW: f32 = 24.0;
/// Width of all tools side by side, in the language that takes more.
const TOOLS: f32 = 960.0;
/// The same without those that are in the menu then.
const SOME_TOOLS: f32 = 800.0;
/// Width of the sign that opens a folder.
const ARROW: f32 = 18.0;

/// Title, width, whether it stands at the right. The first column takes what the others leave.
type Col = (&'static str, f32, bool);

/// What it says under the mouse, whether it can be used, what it does.
type Tool = (BandButton<'static>, &'static str, bool, Act);

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.frame(ui);
    }
}

fn bar_frame(ui: &Ui, x: f32, y: f32) -> egui::Frame {
    egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(egui::Margin::from(vec2(x, y)))
}

impl App {
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.collect(&ctx);
        self.keys(&ctx);
        self.act(&ctx);
        self.make_rows();
        self.make_files(&ctx);
        self.window(ui);
        crate::dialogs::show(self, &ctx);
        self.update_window(&ctx);
        self.act(&ctx);
        self.picture(&ctx);
    }

    fn window(&mut self, ui: &mut Ui) {
        // the menus bring the room at the left along
        let mut menu_frame = bar_frame(ui, step::S, step::XS);
        menu_frame.inner_margin.left = 0;
        egui::Panel::top("menu").frame(menu_frame).show_separator_line(false).show(ui, |ui| self.menu(ui));
        if self.tree.is_none() {
            return self.start_page(ui);
        }
        egui::Panel::top("tools").frame(bar_frame(ui, step::S, step::XS)).show(ui, |ui| self.tools(ui));
        egui::Panel::top("drive").frame(bar_frame(ui, step::L, step::S)).show(ui, |ui| self.summary(ui));
        egui::Panel::bottom("status").frame(bar_frame(ui, step::L, step::XS)).show(ui, |ui| self.status(ui));
        let Some(tree) = self.tree.clone() else { return };
        let high = ui.available_height();
        if self.set.map {
            let p = egui::Panel::bottom("map")
                .resizable(true)
                .default_size(high * 0.44)
                .size_range(90.0..=(high - 190.0).max(91.0));
            p.frame(bar_frame(ui, step::S, step::XS)).show(ui, |ui| self.map(ui, &tree));
        }
        if self.set.types {
            let p = egui::Panel::right("types").resizable(true).default_size(370.0).size_range(200.0..=560.0);
            p.frame(bar_frame(ui, step::S, step::XS)).show(ui, |ui| self.types(ui, &tree));
        }
        egui::CentralPanel::default().frame(bar_frame(ui, step::S, step::XS)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (tab, name) in [
                    (Tab::Folders, t("Ordner", "Folders")),
                    (Tab::Files, t("Dateien", "Files")),
                    (Tab::Dups, t("Duplikate", "Duplicates")),
                ] {
                    if tab_button(ui, name, self.tab == tab) {
                        self.tab = tab;
                    }
                }
                ui.add_space(step::M);
                let text = RichText::new(self.tab_hint(&tree)).small().color(pal(ui).weak);
                cut(ui, f32::INFINITY, |ui| ui.label(text));
            });
            match self.tab {
                Tab::Folders => self.folder_list(ui, &tree),
                Tab::Files => self.file_list(ui, &tree),
                Tab::Dups => self.dup_list(ui, &tree),
            }
        });
    }

    /// Which folders the list in front is about.
    fn tab_hint(&self, tree: &Tree) -> String {
        let within = self.dups_in != tree.root;
        match self.tab {
            Tab::Folders if within => {
                let name = quoted(tree, self.dups_in);
                format!("{} {name}", t("„Duplikate“ sucht jetzt nur in", "“Duplicates” now looks only in"))
            }
            Tab::Folders => t(
                "Ordner anklicken, um nur darin nach Duplikaten zu suchen",
                "Click a folder to look for duplicates only in there",
            )
            .into(),
            Tab::Files => t("Zeigt Dateien aus allen Ordnern", "Shows files from all folders").into(),
            Tab::Dups if within => {
                t("Anderer Ordner? Unter „Ordner“ anklicken", "Another folder? Click it under “Folders”").into()
            }
            Tab::Dups => {
                t("Nur ein Ordner? Erst unter „Ordner“ anklicken", "Just one folder? Click it under “Folders” first")
                    .into()
            }
        }
    }

    fn menu(&mut self, ui: &mut Ui) {
        menu_bar(ui, |ui| {
            let loaded = self.tree.is_some() && self.scan.is_none();
            let one = loaded && self.cur != NONE;
            let undo = self.tree.is_some() && self.can_undo();
            menu_button(ui, t("Datei", "File"), |ui| self.file_menu(ui, loaded));
            let acts = &mut self.acts;
            menu_button(ui, t("Bearbeiten", "Edit"), |ui| {
                item(ui, acts, undo, t("Rückgängig", "Undo"), t("Strg+Z", "Ctrl+Z"), || Act::Undo);
                ui.separator();
                entry_menu(ui, acts, one, None);
                ui.separator();
                item(ui, acts, loaded, t("Dateien suchen", "Search files"), t("Strg+F", "Ctrl+F"), || Act::Search);
            });
            let changed = menu_button(ui, t("Ansicht", "View"), |ui| view_menu(ui, &mut self.set)).inner == Some(true);
            menu_button(ui, t("Hilfe", "Help"), |ui| {
                item(ui, acts, true, t("Nach Updates suchen", "Look for updates"), "", || Act::LookForUpdate);
                item(ui, acts, true, t("Andere Version installieren …", "Install another version …"), "", || {
                    Act::Versions
                });
                item(ui, acts, true, t("Was ist neu?", "What is new?"), "", || Act::WhatsNew);
                ui.separator();
                item(ui, acts, true, &format!("{} {NAME}", t("Über", "About")), "", || Act::About);
            });
            if changed {
                self.apply(ui.ctx());
                self.save();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.menu_right(ui));
        });
    }

    fn file_menu(&mut self, ui: &mut Ui, loaded: bool) {
        let idle = !self.changes_files();
        let acts = &mut self.acts;
        for d in &self.drives {
            let name = format!("{} {}", t("Einlesen:", "Read:"), drive_name(d));
            item(ui, acts, idle, &name, "", || Act::Scan(d.path.clone()));
        }
        item(ui, acts, idle, t("Ordner einlesen …", "Read a folder …"), "", || Act::PickFolder);
        ui.separator();
        item(ui, acts, loaded, t("Neu einlesen", "Read again"), "F5", || Act::Rescan);
        item(ui, acts, loaded, t("Als CSV speichern …", "Save as CSV …"), "", || Act::Export);
        ui.separator();
        if sys::CAN_ELEVATE {
            let name = t("Als Administrator neu starten", "Restart as administrator");
            item(ui, acts, idle && !self.admin, name, "", || Act::Admin);
        }
        item(ui, acts, true, t("Beenden", "Exit"), "Alt+F4", || Act::Exit);
    }

    fn menu_right(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        if let Some(version) = self.update.newer(&self.set.update)
            && rust_bausteine::look::bar_button(ui, &format!("Update {version}")).clicked()
        {
            self.acts.push(Act::NewVersion);
        }
        if self.admin {
            ui.label(RichText::new("Administrator").small().color(p.weak));
            ui.label(RichText::new(icon::SHIELD).font(icons(13.0)).color(p.weak));
        }
    }

    // ---- start page and progress

    fn start_page(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            if self.scan.is_some() {
                return self.progress(ui);
            }
            let p = pal(ui);
            let wide = ui.available_width().min(760.0);
            // look: where the page begins, depending on the height of the window
            ui.add_space((ui.available_height() * 0.07).min(70.0));
            ui.vertical_centered(|ui| {
                ui.set_width(wide);
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        ui.image((self.icon.id(), vec2(48.0, 48.0)));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(title(t("Was braucht so viel Platz?", "What takes up so much space?"), 24.0));
                            ui.label(
                                RichText::new(t("Laufwerk oder Ordner wählen", "Choose a drive or a folder"))
                                    .color(p.weak),
                            );
                        });
                    });
                    ui.add_space(step::L);
                    let left = (ui.available_height() - 90.0).max(120.0);
                    egui::ScrollArea::vertical().max_height(left).show(ui, |ui| self.drive_cards(ui));
                    ui.add_space(step::S);
                    ui.horizontal(|ui| self.folder_choice(ui));
                });
            });
        });
    }

    fn drive_cards(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = step::XS;
        for d in &self.drives {
            if drive_card(ui, d) {
                self.acts.push(Act::Scan(d.path.clone()));
            }
        }
        if self.drives.is_empty() {
            ui.spinner();
        }
    }

    fn folder_choice(&mut self, ui: &mut Ui) {
        if rust_bausteine::look::button(ui, t("Ordner wählen …", "Choose a folder …")).clicked() {
            self.acts.push(Act::PickFolder);
        }
        if !self.admin && self.set.ask_admin && self.drives.iter().any(Drive::wants_admin) {
            let text = t(
                "Windows fragt gleich nach Administratorrechten. Damit werden auch gesperrte Ordner gelesen.",
                "Windows will ask for administrator rights. With them, locked folders are read too.",
            );
            ui.label(RichText::new(text).small().color(pal(ui).weak));
        }
    }

    fn progress(&mut self, ui: &mut Ui) {
        let Some(s) = &self.scan else { return };
        let p = pal(ui);
        let (n, d, b, done) =
            (s.p.files.load(Relaxed), s.p.dirs.load(Relaxed), s.p.bytes.load(Relaxed), s.p.done.load(Relaxed));
        // look: where the page begins, depending on the height of the window
        ui.add_space(ui.available_height() * 0.28);
        ui.vertical_centered(|ui| {
            ui.label(title(format!("{} {}", s.path, t("wird eingelesen", "is being read")), 22.0));
            ui.add_space(step::S);
            ui.label(
                RichText::new(format!("{} · {} {}", files(n as u64), count(d as u64), t("Ordner", "folders")))
                    .size(17.0),
            );
            ui.label(
                RichText::new(format!("{} · {} s", bytes(b), decimal(s.since.elapsed().as_secs_f64(), 1)))
                    .color(p.weak),
            );
            ui.add_space(step::L);
            if done > 0 {
                ui.add(egui::ProgressBar::new(done as f32 / 1000.0).desired_width(360.0).fill(p.accent));
            } else {
                ui.add(egui::Spinner::new().size(28.0).color(p.accent));
            }
            ui.add_space(step::L);
            if rust_bausteine::look::button(ui, t("Abbrechen", "Cancel")).clicked() {
                self.acts.push(Act::Stop);
            }
        });
    }

    // ---- bars

    fn tools(&mut self, ui: &mut Ui) {
        let mut groups = self.tool_groups(pal(ui)).into_iter();
        let acts = &mut self.acts;
        ui.horizontal_wrapped(|ui| {
            // a second row would leave a small window no room for the list
            let most = match ui.available_width() {
                w if w < SOME_TOOLS => 2,
                w if w < TOOLS => 3,
                _ => groups.len(),
            };
            ui.spacing_mut().item_spacing.x = step::XS;
            for (i, group) in groups.by_ref().take(most).enumerate() {
                if i > 0 {
                    ui.separator();
                }
                tools_of(ui, acts, group);
            }
            if groups.len() > 0 {
                ui.separator();
                // so that it fits at the least width a window can have
                ui.spacing_mut().button_padding.x = step::S;
                let more = t("Mehr", "More");
                let menu = menu_button(ui, format!("{more} {}", icon::CARET_DOWN), |ui| {
                    groups.for_each(|group| tools_of(ui, acts, group));
                });
                menu.response.accessible_name(more);
            }
        });
    }

    /// With a line between the groups.
    fn tool_groups(&self, p: &Pal) -> [Vec<Tool>; 5] {
        let free = !self.busy();
        let any = free && !self.sel.is_empty();
        let idle = !self.changes_files();
        let one = free && self.cur != NONE;
        let zoomed = self.tree.as_ref().is_some_and(|t| t.root != self.tiles.root);
        let explorer = if cfg!(windows) { "Explorer" } else { t("Ordner", "Folder") };
        let read = if self.scan.is_some() {
            (BandButton::new(icon::X, t("Abbrechen", "Cancel")), "", true, Act::Stop)
        } else {
            (BandButton::new(icon::ARROW_CLOCKWISE, t("Neu einlesen", "Read again")), "F5", free, Act::Rescan)
        };
        [
            vec![
                (
                    BandButton::new(icon::HOUSE, t("Laufwerke", "Drives")),
                    t("Anderes Laufwerk oder anderen Ordner wählen", "Choose another drive or folder"),
                    idle,
                    Act::Home,
                ),
                read,
            ],
            vec![
                (
                    BandButton::new(icon::TRASH, t("Papierkorb", "Recycle")),
                    t("Auswahl in den Papierkorb verschieben (Entf)", "Move the selection to the recycle bin (Del)"),
                    any,
                    Act::Delete { for_good: false },
                ),
                (
                    BandButton::new(icon::ARROW_COUNTER_CLOCKWISE, t("Rückgängig", "Undo")),
                    t(
                        "Zuletzt in den Papierkorb Verschobenes zurückholen (Strg+Z)",
                        "Bring back what went to the recycle bin last (Ctrl+Z)",
                    ),
                    self.can_undo(),
                    Act::Undo,
                ),
                (
                    BandButton::new(icon::ERASER, t("Löschen", "Delete")).color(p.danger),
                    t("Auswahl endgültig löschen (Umschalt+Entf)", "Delete the selection for good (Shift+Del)"),
                    any,
                    Act::Delete { for_good: true },
                ),
            ],
            vec![
                (BandButton::new(icon::ARROW_SQUARE_OUT, t("Öffnen", "Open")), "", one, Act::Open),
                (BandButton::new(icon::FOLDER_OPEN, explorer), show_name(), one, Act::Show),
                (
                    BandButton::new(icon::COPY, t("Pfad", "Path")),
                    t("Pfad kopieren (Strg+C)", "Copy the path (Ctrl+C)"),
                    one,
                    Act::CopyPath,
                ),
                (BandButton::new(icon::INFO, t("Eigenschaften", "Properties")), "Alt+Enter", one, Act::Properties),
            ],
            vec![
                (
                    BandButton::new(icon::MAGNIFYING_GLASS_PLUS, t("Vergrößern", "Zoom in")),
                    t("Nur den gewählten Ordner auf der Karte zeigen", "Show only the chosen folder on the map"),
                    one && self.set.map,
                    Act::Zoom(self.cur),
                ),
                (
                    BandButton::new(icon::MAGNIFYING_GLASS_MINUS, t("Verkleinern", "Zoom out")),
                    t("Eine Ebene höher (Rücktaste)", "One level up (Backspace)"),
                    zoomed && self.set.map,
                    Act::ZoomOut,
                ),
            ],
            vec![(
                BandButton::new(icon::MAGNIFYING_GLASS, t("Suchen", "Search")),
                t("Strg+F", "Ctrl+F"),
                true,
                Act::Search,
            )],
        ]
    }

    fn summary(&mut self, ui: &mut Ui) {
        let (Some(tree), p) = (self.tree.clone(), pal(ui)) else { return };
        let root = tree.node(tree.root);
        let whole = crate::scan::is_drive(&tree.path);
        let space = self.space.filter(|_| whole).map(|(total, free)| (total, free, total - free.min(total)));
        let figures = space.map_or_else(
            || format!("{} · {}", bytes(root.alloc), files(root.files as u64)),
            |(total, free, used)| space_text(total, free, used),
        );
        let sign = if whole { icon::HARD_DRIVE } else { icon::FOLDER };
        let unread = self.unread(root.alloc);
        let name = self.drives.iter().find(|d| whole && d.path == tree.path);
        let name = title(name.map_or(tree.path.clone(), drive_name), 15.0);
        let took = decimal(self.took.as_secs_f64(), 1);
        let took =
            format!("{} {} {took} s", count(root.files as u64 + root.dirs as u64), t("Einträge in", "entries in"));
        ui.horizontal(|ui| {
            ui.label(RichText::new(sign).font(icons(16.0)).color(p.accent));
            let gap = ui.spacing().item_spacing.x;
            let beside = |text: &str| width(ui, text) + gap;
            let mut rest = beside(&figures) + unread.as_deref().map_or(0.0, beside);
            let (bar, most) = if space.is_some() { (80.0 + gap, 0.4) } else { (0.0, 1.0) };
            // how long it took matters least: it is missing where the others need the room
            let least = width(ui, name.clone()).min(120.0) + gap + bar;
            let timed = ui.available_width() - rest - beside(&took) >= least;
            rest += if timed { beside(&took) } else { 0.0 };
            let room = ui.available_width() - rest - bar - gap;
            cut(ui, room.min(ui.available_width() * most), |ui| ui.label(name));
            if let Some((total, _, used)) = space {
                let left = ui.available_width();
                usage_bar(
                    ui,
                    vec2((left * 0.28).min(left - rest).clamp(80.0, 320.0), 10.0),
                    used as f32 / total.max(1) as f32,
                );
            }
            ui.label(figures);
            if let Some(text) = unread {
                self.unread_label(ui, text);
            }
            if timed {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(took).color(p.weak)).on_hover_text(way_text(self.way));
                });
            }
        });
    }

    /// Where administrator rights may help, a click asks for them.
    fn unread_label(&mut self, ui: &mut Ui, text: String) {
        let text = RichText::new(text).color(pal(ui).warn);
        let missing = t(
            "Was darin liegt, fehlt in der Summe. In der Liste tragen solche Ordner ein Schloss.",
            "What is in there is missing from the sum. Such folders have a lock in the list.",
        );
        let again = t("Als Administrator neu einlesen", "Read again as administrator");
        if !sys::CAN_ELEVATE || self.admin {
            ui.label(text).on_hover_text(missing);
        } else if ui.link(text).on_hover_text(format!("{again}\n{missing}")).clicked() {
            self.acts.push(Act::Admin);
        }
    }

    /// What the scan could not see; `found` is what it has seen of the drive.
    fn unread(&self, found: u64) -> Option<String> {
        let not = t("nicht lesbar", "not readable");
        let whole = self.tree.as_ref().is_some_and(|t| crate::scan::is_drive(&t.path));
        let lost = self.space.filter(|_| whole).map_or(0, |(total, free)| {
            let lost = total.saturating_sub(free).saturating_sub(found);
            if lost > total / 100 { lost } else { 0 }
        });
        if self.way == Way::Folders && !self.admin && lost > 0 {
            return Some(format!("{} {not}", bytes(lost)));
        }
        let folders = if self.denied == 1 { t("Ordner", "folder") } else { t("Ordner", "folders") };
        (self.denied > 0).then(|| format!("{} {folders} {not}", count(self.denied as u64)))
    }

    fn status(&mut self, ui: &mut Ui) {
        let (Some(tree), p) = (self.tree.clone(), pal(ui)) else { return };
        ui.horizontal(|ui| {
            if let Some(j) = &self.job {
                ui.spinner();
                let what = if j.for_good {
                    t("Wird gelöscht:", "Deleting:")
                } else {
                    t("In den Papierkorb:", "To the recycle bin:")
                };
                ui.label(format!("{what} {} {} {}", (j.at.load(Relaxed) + 1).min(j.count), t("von", "of"), j.count));
                if ui.add_enabled(!j.stop.load(Relaxed), egui::Button::new(t("Abbrechen", "Cancel")).small()).clicked()
                {
                    self.acts.push(Act::StopDelete);
                }
                return;
            }
            if self.brings_back() {
                ui.spinner();
                ui.label(t("Wird aus dem Papierkorb zurückgeholt …", "Being brought back from the recycle bin …"));
                return;
            }
            if let Some(s) = &self.scan {
                ui.spinner();
                let found = format!("… {}", files(s.p.files.load(Relaxed) as u64));
                let room = ui.available_width() - ui.spacing().item_spacing.x - width(ui, &found);
                cut(ui, room, |ui| ui.label(&s.path));
                ui.label(found);
                return;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(&self.note);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let text = match self.sel.len() {
                        0 => t("Nichts ausgewählt", "Nothing selected").to_string(),
                        1 => tree.path_of(self.sel.first().copied().unwrap_or(tree.root)).display().to_string(),
                        n => {
                            let sum = self.chosen().iter().map(|&i| tree.node(i).alloc).sum();
                            format!("{} {} · {}", count(n as u64), t("ausgewählt", "selected"), bytes(sum))
                        }
                    };
                    ui.add(egui::Label::new(RichText::new(text).color(p.weak)).truncate());
                });
            });
        });
    }

    // ---- lists

    fn folder_list(&mut self, ui: &mut Ui, tree: &Arc<Tree>) {
        let cols: [Col; 7] = [
            ("Name", 0.0, false),
            (t("Anteil", "Share"), 92.0, false),
            (t("Größe", "Size"), 82.0, true),
            (t("Belegt", "Allocated"), 82.0, true),
            (t("Dateien", "Files"), 78.0, true),
            (t("Ordner", "Folders"), 70.0, true),
            (t("Geändert", "Modified"), 86.0, true),
        ];
        let to =
            std::mem::take(&mut self.scroll_to_cur).then(|| self.rows.iter().position(|r| r.0 == self.cur)).flatten();
        let rows = std::mem::take(&mut self.rows);
        let (sel, cur, open, acts, colors) = (&self.sel, self.cur, &self.open, &mut self.acts, &self.colors);
        let widths = self.widths.entry("folders").or_default();
        let sort = table(
            ui,
            "folders",
            &cols,
            widths,
            Some(self.sort),
            rows.len(),
            to,
            Some(&|i| rows[i].0 == cur),
            |ui, i, cells, r| {
                let (id, deep) = rows[i];
                let (kids, dir) = (!tree.kids(id).is_empty(), tree.node(id).is_dir());
                if tree.node(id).is(DENIED) && r.hover_pos().is_some_and(|m| mark_place(cells[0]).contains(m)) {
                    r.clone().on_hover_text(t(
                        "Nicht lesbar: Was darin liegt, fehlt ganz oder teilweise in der Summe.",
                        "Not readable: all or some of what is in there is missing from the sum.",
                    ));
                }
                r.widget_info(|| {
                    let text = format!("{}, {}", spoken(tree, id), percent(share(tree, id)));
                    egui::WidgetInfo::selected(egui::Role::Row, true, sel.contains(&id), text)
                });
                if kids {
                    ui.ctx().accesskit_node_builder(r.id, |n| n.set_expanded(open.contains(&id)));
                }
                paint_row(ui, r, sel.contains(&id), id == cur);
                let x = cells[0].left() + 4.0 + deep as f32 * 16.0;
                let weak = weak(ui, sel.contains(&id));
                if kids {
                    paint_caret(ui, cells[0], x, open.contains(&id), weak);
                }
                folder_row(ui, tree, id, cells, x + ARROW, weak, colors);
                let on_arrow = kids && r.interact_pointer_pos().is_some_and(|m| (x..x + ARROW).contains(&m.x));
                if r.clicked() && on_arrow || r.double_clicked() && dir {
                    acts.push(Act::Toggle(id));
                } else {
                    acts.extend(row_act(ui, r, id, cur));
                }
                row_menu(r, acts, sel, id, tree.can_go_in(id));
            },
        );
        self.rows = rows;
        if let Some(s) = sort {
            (self.sort, self.rows_stale) = (s, true);
        }
    }

    fn file_list(&mut self, ui: &mut Ui, tree: &Arc<Tree>) {
        let p = pal(ui);
        ui.horizontal(|ui| {
            let hint =
                RichText::new(t("Name suchen, auch mit * und ?", "Search by name, * and ? work too")).color(p.weak);
            let r = ui.add(egui::TextEdit::singleline(&mut self.files.query).hint_text(hint).desired_width(280.0));
            if std::mem::take(&mut self.files.focus) {
                r.request_focus();
            }
            if r.changed() {
                self.files.stale = true;
            }
            if let Some(e) = self.files.only {
                let text = format!("{}  ✕", ext_name(tree, e));
                if ui.button(text).on_hover_text(t("Wieder alle Typen zeigen", "Show all types again")).clicked() {
                    self.files.only = None;
                    self.files.stale = true;
                }
            }
            let mut text = format!("{} · {}", files(self.files.found as u64), bytes(self.files.alloc));
            if self.files.found > MOST_ROWS {
                text +=
                    &format!(" · {} {}", t("gezeigt werden die ersten", "showing the first"), count(MOST_ROWS as u64));
            }
            ui.add(egui::Label::new(RichText::new(text).color(p.weak)).truncate());
        });
        let cols = file_cols();
        let ids = std::mem::take(&mut self.files.ids);
        let to = std::mem::take(&mut self.scroll_to_cur).then(|| ids.iter().position(|&i| i == self.cur)).flatten();
        let now = in_file_cols(self.files.sort);
        let (sel, cur, acts, colors) = (&self.sel, self.cur, &mut self.acts, &self.colors);
        let widths = self.widths.entry("files").or_default();
        let sort =
            table(ui, "files", &cols, widths, Some(now), ids.len(), to, Some(&|i| ids[i] == cur), |ui, i, cells, r| {
                file_row(ui, tree, ids[i], cells, r, sel, cur, colors, acts);
            });
        self.files.ids = ids;
        if let Some(s) = sort.and_then(from_file_cols) {
            self.files.sort = s;
            self.files.stale = true;
        }
    }

    fn dup_bar(&mut self, ui: &mut Ui, tree: &Tree) {
        let p = pal(ui);
        if let Some(d) = &self.dups {
            let (read, total) = (d.p.read.load(Relaxed), d.p.total.load(Relaxed));
            ui.add(egui::ProgressBar::new(read as f32 / total.max(1) as f32).desired_width(220.0).fill(p.accent));
            ui.label(format!("{}: {} {} {}", place(tree, d.within), bytes(read), t("von", "of"), bytes(total)));
            if rust_bausteine::look::button(ui, t("Abbrechen", "Cancel")).clicked() {
                self.acts.push(Act::StopDups);
            }
            return;
        }
        // with one button more there would be a third row, and in a small window none of the list
        let narrow = self.dups_in != tree.root && ui.available_width() < 480.0;
        let everywhere = if narrow { t("Alles", "All") } else { t("Alles durchsuchen", "Search everything") };
        let whole = format!("{} {}", t("Vergleicht alle Dateien in", "Compares all files in"), tree.path);
        if self.dups_in == tree.root {
            if rust_bausteine::look::main_button(ui, everywhere).on_hover_text(whole).clicked() {
                self.acts.push(Act::FindDups(tree.root));
            }
        } else {
            let name = quoted(tree, self.dups_in);
            let text = if german() { format!("Nur {name} durchsuchen") } else { format!("Search only {name}") };
            let tip = format!(
                "{}\n{}",
                tree.path_of(self.dups_in).display(),
                t(
                    "Vergleicht nur Dateien in diesem Ordner und seinen Unterordnern.",
                    "Compares only files in this folder and the folders in it.",
                )
            );
            if rust_bausteine::look::main_button(ui, &text).on_hover_text(tip).clicked() {
                self.acts.push(Act::FindDups(self.dups_in));
            }
            if rust_bausteine::look::button(ui, everywhere).on_hover_text(whole).clicked() {
                self.acts.push(Act::FindDups(tree.root));
            }
        }
        let name = |b: u64| format!("{} {}", t("ab", "from"), if b <= 1 { "1 B".into() } else { bytes(b) });
        let least = egui::ComboBox::from_id_salt("least").selected_text(name(self.set.dup_least)).show_ui(ui, |ui| {
            for b in [1, 100 << 10, 1 << 20, 10 << 20, 100 << 20] {
                ui.selectable_value(&mut self.set.dup_least, b, name(b));
            }
        });
        least.response.accessible_name(t("Größe der Dateien", "Size of the files"));
        if let Some(g) = tree.groups.as_ref().filter(|g| !g.is_empty()) {
            let (acts, spare) = (&mut self.acts, &mut self.spare);
            let name = t("Markieren", "Mark");
            let menu = menu_button(ui, format!("{name} {}", icon::CARET_DOWN), |ui| {
                // too much work for each picture when there are many
                mark_menu(ui, acts, tree, spare.get_or_insert_with(|| tree.spare_folders()));
            });
            if menu.inner.is_none() {
                self.spare = None;
            }
            menu.response.accessible_name(name);
            let spare = g.iter().map(|g| g.spare()).sum();
            // the copies, without the one file of each group that stays
            let many = files(g.iter().map(|g| g.ids.len() as u64 - 1).sum());
            let place = place(tree, self.dups_of);
            let text = format!("{place}: {many}, {} {}", bytes(spare), t("zu viel", "to spare"));
            // beside the button or cut, but not in a line of its own, and not when only its beginning would be left
            let room = ui.available_size_before_wrap().x;
            if room > 60.0 {
                cut(ui, room, |ui| ui.label(RichText::new(&text).color(p.weak))).on_hover_text(text);
            }
        }
    }

    fn dup_list(&mut self, ui: &mut Ui, tree: &Arc<Tree>) {
        let p = pal(ui);
        ui.horizontal_wrapped(|ui| self.dup_bar(ui, tree));
        let Some(groups) = &tree.groups else {
            ui.add_space(step::L);
            for text in [
                t(
                    "Findet Dateien mit gleichem Inhalt, auch wenn sie verschieden heißen.",
                    "Finds files with the same content, even under different names.",
                ),
                t(
                    "Durchsucht wird, was auf dem Knopf steht: alles oder nur der Ordner, der unter „Ordner“ angeklickt ist.",
                    "The button says what is searched: everything, or only the folder that is clicked under “Folders”.",
                ),
            ] {
                ui.label(RichText::new(text).color(p.weak));
            }
            return;
        };
        if groups.is_empty() {
            ui.add_space(step::L);
            let none = t("keine Duplikate gefunden.", "no duplicates found.");
            ui.label(format!("{}: {none}", place(tree, self.dups_of)));
            return;
        }
        // a line for each group, then its files
        let lines: Vec<Result<u32, usize>> = groups
            .iter()
            .enumerate()
            .flat_map(|(g, x)| std::iter::once(Err(g)).chain(x.ids.iter().map(|&i| Ok(i))))
            .take(MOST_ROWS)
            .collect();
        let cols = file_cols();
        let to =
            std::mem::take(&mut self.scroll_to_cur).then(|| lines.iter().position(|&l| l == Ok(self.cur))).flatten();
        let (sel, cur, acts, colors) = (&self.sel, self.cur, &mut self.acts, &self.colors);
        let widths = self.widths.entry("files").or_default();
        let now = in_file_cols(self.dups_sort);
        let sort = table(
            ui,
            "dups",
            &cols,
            widths,
            Some(now),
            lines.len(),
            to,
            Some(&|i| lines[i] == Ok(cur)),
            |ui, i, cells, r| match lines[i] {
                Ok(id) => file_row(ui, tree, id, cells, r, sel, cur, colors, acts),
                Err(g) => {
                    let g = &groups[g];
                    ui.painter().rect_filled(r.rect, 4.0, p.card);
                    let text = format!(
                        "{} × {} · {} {}",
                        g.ids.len(),
                        bytes(g.size),
                        bytes(g.spare()),
                        t("zu viel", "to spare")
                    );
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, true, &text));
                    ui.painter().text(
                        r.rect.left_center() + vec2(8.0, 0.0),
                        Align2::LEFT_CENTER,
                        text,
                        bold(13.0),
                        ui.visuals().text_color(),
                    );
                }
            },
        );
        self.acts.extend(sort.and_then(from_file_cols).map(Act::SortDups));
    }

    fn types(&mut self, ui: &mut Ui, tree: &Arc<Tree>) {
        let p = pal(ui);
        ui.horizontal(|ui| {
            ui.label(title(t("Dateitypen", "File types"), 14.0));
            if self.only.is_some() && ui.link(t("Alle zeigen", "Show all")).clicked() {
                self.acts.push(Act::Only(None));
            }
        });
        let cols: [Col; 4] = [
            (t("Typ", "Type"), 0.0, false),
            (t("Anteil", "Share"), 76.0, false),
            (t("Belegt", "Allocated"), 76.0, true),
            (t("Dateien", "Files"), 72.0, true),
        ];
        let all = tree.node(tree.root).alloc.max(1) as f64;
        let (types, colors, only, acts) = (&self.types, &self.colors, self.only, &mut self.acts);
        let widths = self.widths.entry("types").or_default();
        table(ui, "types", &cols, widths, None, types.len(), None, None, |ui, i, cells, r| {
            let id = types[i];
            let e = &tree.exts[id as usize];
            r.widget_info(|| {
                let (part, many) = (percent(e.alloc as f64 / all), files(e.files as u64));
                let text = format!("{}, {}, {part}, {many}", ext_name(tree, id), bytes(e.alloc));
                egui::WidgetInfo::selected(egui::Role::Row, true, only == Some(id), text)
            });
            paint_row(ui, r, only == Some(id), false);
            let c = cells[0];
            swatch(ui, pos2(c.left() + 13.0, c.center().y), colors[id as usize]);
            text(ui, c, c.left() + 26.0, &ext_name(tree, id), ui.visuals().text_color());
            if let Some(&c) = cells.get(1) {
                share_cell(ui, c, e.alloc as f64 / all, p);
            }
            for (c, s) in cells.iter().skip(2).zip([bytes(e.alloc), count(e.files as u64)]) {
                right(ui, *c, s, weak(ui, only == Some(id)));
            }
            if r.double_clicked() {
                acts.push(Act::FilesOf(Some(id)));
            } else if r.clicked() {
                acts.push(Act::Only(if only == Some(id) { None } else { Some(id) }));
            }
            context_menu(r, |ui| {
                item(ui, acts, true, t("Auf der Karte hervorheben", "Highlight on the map"), "", || {
                    Act::Only(Some(id))
                });
                item(ui, acts, true, t("Diese Dateien auflisten", "List these files"), "", || Act::FilesOf(Some(id)));
            });
        });
    }

    // ---- map

    /// The folders from the root to the one on the map, each to click.
    fn way(&mut self, ui: &mut Ui, tree: &Tree) {
        let p = pal(ui);
        ui.spacing_mut().item_spacing.x = step::XS;
        let mut way = tree.above(self.tiles.root);
        way.push(self.tiles.root);
        let last = way.len() - 1;
        let name = |i: usize| match tree.name(way[i]) {
            n if i == last => title(n, 13.0),
            n => RichText::new(n),
        };
        let sign = || RichText::new(icon::CARET_RIGHT).font(icons(8.0)).color(p.weak);
        let before = width(ui, sign()) + 2.0 * ui.spacing().item_spacing.x;
        // the folder on the map matters most: what does not fit is missing at the beginning
        let (mut first, mut room) = (last, ui.available_width() - before);
        let mut rest = room - width(ui, name(last));
        while first > 0 && rest > 60.0 {
            first -= 1;
            room = rest - before;
            rest = room - width(ui, name(first));
        }
        for (i, &id) in way.iter().enumerate().skip(first) {
            if i > 0 {
                ui.label(sign());
            }
            let room = if i == first { room } else { f32::INFINITY };
            if i == last {
                cut(ui, room, |ui| ui.label(name(i)));
            } else if cut(ui, room, |ui| ui.link(name(i))).clicked() {
                self.acts.push(Act::Zoom(id));
            }
        }
    }

    fn map(&mut self, ui: &mut Ui, tree: &Arc<Tree>) {
        ui.horizontal(|ui| self.way(ui, tree));
        // only for the mouse, everything on it is in the list too
        let (area, r) = ui.allocate_exact_size(ui.available_size().max(vec2(1.0, 1.0)), Sense::CLICK);
        r.widget_info(|| {
            let text = format!("{}: {}", t("Kachelkarte", "Tile map"), tree.name(self.tiles.root));
            egui::WidgetInfo::labeled(egui::Role::Image, true, text)
        });
        let scale = ui.ctx().pixels_per_point();
        let (w, h) = ((area.width() * scale).round() as usize, (area.height() * scale).round() as usize);
        self.make_map(ui.ctx(), w, h, scale, ui.visuals().dark_mode);
        let Some(tex) = &self.tiles.tex else { return };
        let map = &self.tiles.map;
        let (kx, ky) = (area.width() / map.size[0].max(1) as f32, area.height() / map.size[1].max(1) as f32);
        let place = |t: [i32; 4]| {
            Rect::from_min_max(
                area.min + vec2(t[0] as f32 * kx, t[1] as f32 * ky),
                area.min + vec2(t[2] as f32 * kx, t[3] as f32 * ky),
            )
        };
        let paint = ui.painter().with_clip_rect(area);
        paint.image(tex.id(), area, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        let color = ui.visuals().text_color();
        for &(id, tile) in &map.heads {
            let line = place(tile);
            let job = short(
                format!("{}  {}", tree.name(id), bytes(tree.node(id).alloc)),
                FontId::proportional(11.5),
                color,
                line.width() - 8.0,
            );
            let g = ui.fonts_mut(|f| f.layout_job(job));
            paint.galley(pos2(line.left() + 5.0, line.center().y - g.size().y / 2.0), g, color);
        }
        let under = r.hover_pos().and_then(|m| map.at((m.x - area.left()) / kx, (m.y - area.top()) / ky));
        // the chosen ones; of very many only some, each would be a frame of its own
        let chosen: HashSet<u32> = self.sel.iter().copied().take(500).filter(|&i| i != self.tiles.root).collect();
        for &(id, tile) in &map.tiles {
            if under == Some(id) {
                // look: on the colours of the map
                paint.rect_stroke(place(tile), 0.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
            } else if chosen.contains(&id) {
                let tile = place(tile).expand(0.5);
                // look: on the colours of the map
                paint.rect_stroke(tile, 0.0, Stroke::new(3.5, Color32::from_black_alpha(200)), StrokeKind::Inside);
                // look: on the colours of the map
                paint.rect_stroke(tile, 0.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
            }
        }
        self.map_clicks(ui, tree, r, under);
    }

    fn map_clicks(&mut self, ui: &Ui, tree: &Tree, mut r: Response, under: Option<u32>) {
        if let Some(id) = under {
            r = r.on_hover_text_at_pointer(self.label_of(tree, id));
        }
        if under == Some(FREE) {
            return;
        }
        if let Some(id) = under {
            let m = ui.input(|i| i.modifiers);
            if r.double_clicked() {
                self.acts.push(Act::Zoom(id));
            } else if r.clicked() {
                self.acts.push(if m.command { Act::Pick(id, m) } else { Act::Reveal(id) });
            } else if r.secondary_clicked() && !self.sel.contains(&id) {
                self.acts.push(Act::Reveal(id));
            }
        }
        // also while the mouse is over the menu itself and so over no tile, otherwise it would close at once
        let dir = Some(self.cur).filter(|&id| id != NONE && tree.can_go_in(id));
        context_menu(&r, |ui| entry_menu(ui, &mut self.acts, self.cur != NONE, dir));
    }

    // ---- the picture for `--screenshot`

    fn picture(&mut self, ctx: &egui::Context) {
        let ready = self.scan.is_none() && !self.drives.is_empty();
        let Some(s) = &mut self.shot else { return };
        ctx.request_repaint();
        // a scan given on the command line comes first
        s.frames += (ready || s.frames < 100) as u32;
        if s.frames == 120 {
            s.frames += 1;
            let (file, done) = (s.file.clone(), s.done.clone());
            ctx.request_screenshot(move |img| {
                let kind = image::ExtendedColorType::Rgba8;
                let ok = image::save_buffer(
                    &file,
                    img.as_raw(),
                    img.resolution()[0] as u32,
                    img.resolution()[1] as u32,
                    kind,
                )
                .is_ok();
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

// ---- pieces

fn show_name() -> &'static str {
    if cfg!(windows) {
        t("Im Explorer zeigen", "Show in Explorer")
    } else {
        t("Im Dateimanager zeigen", "Show in the file manager")
    }
}

fn space_text(total: u64, free: u64, used: u64) -> String {
    let (of, left) = (t("von", "of"), t("frei", "free"));
    format!("{} {of} {} · {} {left}", bytes(used), bytes(total), bytes(free))
}

fn way_text(way: Way) -> &'static str {
    match way {
        Way::Table => {
            t("Direkt aus der Dateitabelle des Laufwerks gelesen", "Read straight from the file table of the drive")
        }
        Way::Folders => t("Ordner für Ordner gelesen", "Read folder by folder"),
    }
}

/// True when something was changed.
fn view_menu(ui: &mut Ui, set: &mut Settings) -> bool {
    let mut changed = false;
    changed |= menu_check(ui, &mut set.types, t("Dateitypen", "File types"), "").changed();
    changed |= menu_check(ui, &mut set.map, t("Kachelkarte", "Tile map"), "").changed();
    changed |= menu_check(ui, &mut set.names, t("Ordnernamen auf der Karte", "Folder names on the map"), "").changed();
    changed |= menu_check(ui, &mut set.free, t("Freier Speicher auf der Karte", "Free space on the map"), "").changed();
    ui.separator();
    for (key, name) in [
        ("", t("Farben wie im System", "Colours of the system")),
        ("light", t("Hell", "Light")),
        ("dark", t("Dunkel", "Dark")),
    ] {
        if menu_radio(ui, set.theme == key, name, "").clicked() && set.theme != key {
            (set.theme, changed) = (key.into(), true);
        }
    }
    ui.separator();
    for (key, name) in
        [("", t("Sprache wie im System", "Language of the system")), ("de", "Deutsch"), ("en", "English")]
    {
        if menu_radio(ui, set.language == key, name, "").clicked() && set.language != key {
            (set.language, changed) = (key.into(), true);
        }
    }
    ui.separator();
    if sys::CAN_ELEVATE {
        let name =
            t("Für ganze Laufwerke Administratorrechte anfordern", "Ask for administrator rights for whole drives");
        changed |= menu_check(ui, &mut set.ask_admin, name, "").changed();
    }
    changed |=
        menu_check(ui, &mut set.ask_bin, t("Vor dem Papierkorb nachfragen", "Ask before using the recycle bin"), "")
            .changed();
    changed
}

fn drive_name(d: &Drive) -> String {
    // `C:` is what people know
    let letter = d.path.trim_end_matches('\\');
    if d.label.is_empty() { letter.into() } else { format!("{} ({letter})", d.label) }
}

fn ext_name(tree: &Tree, e: u32) -> String {
    let n = &tree.exts[e as usize].name;
    if n.is_empty() { t("(ohne Endung)", "(no ending)").into() } else { n.clone() }
}

/// How wide a text is when nothing of it is cut off.
pub fn width(ui: &Ui, text: impl Into<egui::WidgetText>) -> f32 {
    let whole = Some(egui::TextWrapMode::Extend);
    text.into().into_galley(ui, whole, f32::INFINITY, egui::TextStyle::Body).size().x
}

/// Text that ends with … where it would be wider than this.
fn cut(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let one = |ui: &mut Ui| {
        ui.set_max_width(width.min(ui.available_width()));
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        add(ui)
    };
    ui.scope(one).inner
}

fn usage_bar(ui: &mut Ui, size: egui::Vec2, part: f32) {
    let p = pal(ui);
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let round = size.y / 2.0;
    ui.painter().rect_filled(r, round, p.line);
    let full = Rect::from_min_size(r.min, vec2((r.width() * part.clamp(0.0, 1.0)).max(size.y), size.y));
    ui.painter().rect_filled(full, round, if part > 0.9 { p.danger } else { p.accent });
}

fn drive_card(ui: &mut Ui, d: &Drive) -> bool {
    let p = pal(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 64.0), Sense::click());
    let room = format!("{} {} {}", bytes(d.free), t("frei von", "free of"), bytes(d.total));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}, {room}", drive_name(d))));
    let edge = if r.hovered() || r.has_focus() { p.accent } else { p.line };
    ui.painter().rect(
        rect,
        8.0,
        if r.hovered() { p.hover } else { p.card },
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    ui.painter().text(
        pos2(rect.left() + 30.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon::HARD_DRIVE,
        icons(24.0),
        p.accent,
    );
    let mut inner = ui.new_child(
        egui::UiBuilder::new().max_rect(Rect::from_min_max(rect.min + vec2(58.0, 9.0), rect.max - vec2(16.0, 8.0))),
    );
    let used = d.total - d.free.min(d.total);
    inner.spacing_mut().item_spacing.y = step::XS;
    inner.horizontal(|ui| {
        ui.label(title(drive_name(d), 15.0));
        ui.label(RichText::new(&d.system).small().color(p.weak));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(room).color(p.weak));
        });
    });
    let wide = inner.available_width();
    usage_bar(&mut inner, vec2(wide, 8.0), used as f32 / d.total.max(1) as f32);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn tab_button(ui: &mut Ui, name: &str, on: bool) -> bool {
    let p = pal(ui);
    let color = if on { ui.visuals().text_color() } else { p.weak };
    let g = ui.painter().layout_no_wrap(name.into(), if on { bold(14.0) } else { FontId::proportional(14.0) }, color);
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 28.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, name));
    if r.hovered() {
        ui.painter().rect_filled(rect, 5.0, p.hover);
    }
    ring(ui, &r);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, color);
    if on {
        let line =
            Rect::from_min_max(pos2(rect.left() + 10.0, rect.bottom() - 3.0), pos2(rect.right() - 10.0, rect.bottom()));
        ui.painter().rect_filled(line, 1.5, p.accent);
    }
    r.clicked()
}

/// Large in the tool bar, entries in a menu.
fn tools_of(ui: &mut Ui, acts: &mut Vec<Act>, group: Vec<Tool>) {
    for (button, tip, on, act) in group {
        let mut r = ui.add_enabled(on, button);
        if !tip.is_empty() {
            r = r.on_hover_text(tip).on_disabled_hover_text(tip);
        }
        if r.clicked() {
            acts.push(act);
            if egui::containers::menu::is_in_menu(ui) {
                ui.close();
            }
        }
    }
}

fn item(ui: &mut Ui, acts: &mut Vec<Act>, on: bool, name: &str, key: &str, act: impl FnOnce() -> Act) {
    if ui.add_enabled(on, egui::Button::new(name).shortcut_text(key)).clicked() {
        acts.push(act());
        ui.close();
    }
}

/// A folder within a text, short enough for a button.
fn quoted(tree: &Tree, id: u32) -> String {
    let name = tree.name(id);
    let short = if name.chars().count() > 20 { name.chars().take(19).chain(['…']).collect() } else { name };
    format!("{}{short}{}", t("„", "“"), t("“", "”"))
}

/// Where duplicates are looked for.
fn place(tree: &Tree, id: u32) -> String {
    if id == tree.root { t("Überall", "Everywhere").into() } else { format!("In {}", quoted(tree, id)) }
}

/// Which duplicates to mark, to clean up with "Recycle" then.
fn mark_menu(ui: &mut Ui, acts: &mut Vec<Act>, tree: &Tree, folders: &[Spare]) {
    let newest = t("Alle bis auf die neueste", "All but the newest");
    item(ui, acts, true, newest, "", || Act::Mark(Mark::ButNewest));
    let oldest = t("Alle bis auf die älteste", "All but the oldest");
    item(ui, acts, true, oldest, "", || Act::Mark(Mark::ButOldest));
    if folders.is_empty() {
        return;
    }
    ui.separator();
    let head =
        t("In einem Ordner, wenn es anderswo eine Kopie gibt:", "In one folder, where there is a copy elsewhere:");
    ui.label(RichText::new(head).color(pal(ui).weak));
    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
        for s in folders.iter().take(50) {
            let path = tree.path_of(s.folder);
            let below = path.strip_prefix(&tree.path).unwrap_or(&path).display().to_string();
            let name = crate::dialogs::end_of(&below, |end| end.chars().count() <= 45);
            item(ui, acts, true, &name, &format!("{} · {}", files(s.files), bytes(s.size)), || {
                Act::Mark(Mark::In(s.folder))
            });
        }
    });
}

/// What can be done with the chosen entries; `dir` is the folder that was clicked.
fn entry_menu(ui: &mut Ui, acts: &mut Vec<Act>, on: bool, dir: Option<u32>) {
    item(ui, acts, on, t("In den Papierkorb", "Move to the recycle bin"), t("Entf", "Del"), || Act::Delete {
        for_good: false,
    });
    item(ui, acts, on, t("Endgültig löschen", "Delete for good"), t("Umschalt+Entf", "Shift+Del"), || Act::Delete {
        for_good: true,
    });
    ui.separator();
    item(ui, acts, on, t("Öffnen", "Open"), "", || Act::Open);
    item(ui, acts, on, show_name(), "", || Act::Show);
    item(ui, acts, on, t("Pfad kopieren", "Copy the path"), t("Strg+C", "Ctrl+C"), || Act::CopyPath);
    item(ui, acts, on, t("Eigenschaften", "Properties"), "Alt+Enter", || Act::Properties);
    if let Some(id) = dir {
        ui.separator();
        item(ui, acts, on, t("Auf der Karte vergrößern", "Zoom in on the map"), "", || Act::Zoom(id));
        let find = t("Duplikate in diesem Ordner suchen", "Find duplicates in this folder");
        item(ui, acts, on, find, "", || Act::FindDups(id));
        item(ui, acts, on, t("Diesen Ordner neu einlesen", "Read this folder again"), "", || Act::RescanFolder(id));
    }
}

/// What a click on the row asks for, or the keyboard when it arrives there.
fn row_act(ui: &Ui, r: &Response, id: u32, cur: u32) -> Option<Act> {
    if r.double_clicked() {
        Some(Act::Open)
    } else if r.clicked() {
        Some(Act::Pick(id, ui.input(|i| i.modifiers)))
    } else {
        (r.gained_focus() && id != cur).then_some(Act::Reach(id))
    }
}

fn row_menu(r: &Response, acts: &mut Vec<Act>, sel: &std::collections::BTreeSet<u32>, id: u32, dir: bool) {
    // a right click on something else chooses it first
    if r.secondary_clicked() && !sel.contains(&id) {
        acts.push(Act::Pick(id, egui::Modifiers::NONE));
    }
    context_menu(r, |ui| entry_menu(ui, acts, true, dir.then_some(id)));
}

/// Shows where the keyboard is.
fn ring(ui: &Ui, r: &Response) {
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect, 4.0, Stroke::new(1.5, pal(ui).accent), StrokeKind::Inside);
    }
}

fn row_key() -> egui::Id {
    egui::Id::unique("row with the keyboard")
}

/// The row of a list that had the keyboard last.
pub fn row_focus(ctx: &egui::Context) -> Option<egui::Id> {
    ctx.data(|d| d.get_temp(row_key()))
}

/// Whether a row of the list has the keyboard.
pub fn on_row(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.focused()).is_some_and(|f| row_focus(ctx) == Some(f))
}

fn paint_row(ui: &Ui, r: &Response, chosen: bool, current: bool) {
    let p = pal(ui);
    if chosen || r.hovered() {
        ui.painter().rect_filled(r.rect, 4.0, if chosen { p.selected } else { p.hover });
    }
    if current && chosen {
        ui.painter().rect_filled(
            Rect::from_min_size(r.rect.left_top() + vec2(0.0, 5.0), vec2(3.0, ROW - 10.0)),
            1.5,
            p.accent,
        );
    }
}

/// One line that ends with "…" when it does not fit.
fn short(text: String, font: FontId, color: Color32, width: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    job
}

fn text(ui: &Ui, cell: Rect, x: f32, s: &str, color: Color32) {
    let job = short(s.into(), FontId::proportional(13.5), color, cell.right() - x - 4.0);
    let g = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(pos2(x, cell.center().y - g.size().y / 2.0), g, color);
}

/// Weak text would be hard to read on a chosen row.
fn weak(ui: &Ui, chosen: bool) -> Color32 {
    if chosen { ui.visuals().text_color() } else { pal(ui).weak }
}

fn right(ui: &Ui, cell: Rect, s: String, weak: Color32) {
    let color = if s == "0 B" || s == "0" { weak } else { ui.visuals().text_color() };
    ui.painter().with_clip_rect(cell).text(
        cell.right_center() - vec2(6.0, 0.0),
        Align2::RIGHT_CENTER,
        s,
        FontId::proportional(13.0),
        color,
    );
}

fn swatch(ui: &Ui, at: Pos2, c: Color32) {
    ui.painter().rect_filled(Rect::from_center_size(at, vec2(11.0, 11.0)), 3.0, c);
}

/// A bar with the number on it.
fn share_cell(ui: &Ui, cell: Rect, part: f64, p: &Pal) {
    let r = cell.shrink2(vec2(5.0, 4.0));
    ui.painter().rect_filled(r, 3.0, p.line.gamma_multiply(0.7));
    let full = Rect::from_min_size(r.min, vec2(r.width() * part.clamp(0.0, 1.0) as f32, r.height()));
    ui.painter().rect_filled(full, CornerRadius::same(3), share_color(ui));
    ui.painter().text(
        r.right_center() - vec2(5.0, 0.0),
        Align2::RIGHT_CENTER,
        percent(part),
        FontId::proportional(12.0),
        ui.visuals().text_color(),
    );
}

/// Folders are yellow everywhere, on a light ground a darker one.
fn folder_color(ui: &Ui) -> Color32 {
    // look: one of the colours in the list, like those of the types
    if ui.visuals().dark_mode { Color32::from_rgb(232, 176, 60) } else { Color32::from_rgb(168, 110, 0) }
}

/// Where the lock or the link stands behind a name.
fn mark_place(cell: Rect) -> Rect {
    Rect::from_min_max(pos2(cell.right() - 20.0, cell.top()), cell.max)
}

fn name_cell(ui: &Ui, cell: Rect, at: Pos2, tree: &Tree, id: u32, colors: &[Color32], weak: Color32) {
    let n = tree.node(id);
    let clip = ui.painter().with_clip_rect(cell);
    if n.is_dir() {
        let sign = if n.parent == NONE && crate::scan::is_drive(&tree.path) { icon::HARD_DRIVE } else { icon::FOLDER };
        clip.text(at + vec2(8.0, 0.0), Align2::CENTER_CENTER, sign, icons(14.0), folder_color(ui));
    } else if cell.contains(at) {
        swatch(ui, at + vec2(8.0, 0.0), colors.get(n.ext as usize).copied().unwrap_or(pal(ui).weak));
    }
    let mut end = cell;
    let mark = if n.is(DENIED) {
        Some((icon::LOCK_SIMPLE, pal(ui).warn))
    } else if n.is(LINK) || n.is(JUNCTION) {
        Some((icon::LINK, weak))
    } else {
        None
    };
    if let Some((sign, c)) = mark {
        let place = mark_place(cell);
        end.max.x = place.left();
        clip.text(place.center() - vec2(2.0, 0.0), Align2::CENTER_CENTER, sign, icons(11.0), c);
    }
    let color = if n.is(HIDDEN) { weak } else { ui.visuals().text_color() };
    text(ui, end, at.x + 20.0, &tree.name(id), color);
}

/// The arrow of a folder with contents, pointing down while it is open.
fn paint_caret(ui: &Ui, cell: Rect, x: f32, open: bool, weak: Color32) {
    let sign = if open { icon::CARET_DOWN } else { icon::CARET_RIGHT };
    let at = pos2(x + ARROW / 2.0, cell.center().y);
    ui.painter().with_clip_rect(cell).text(at, Align2::CENTER_CENTER, sign, icons(9.0), weak);
}

/// How much of its folder an entry takes up, at most 1.
fn share(tree: &Tree, id: u32) -> f64 {
    let n = tree.node(id);
    let whole = if n.parent == NONE { n.alloc } else { tree.node(n.parent).alloc };
    if whole == 0 { 0.0 } else { n.alloc as f64 / whole as f64 }
}

/// A row for those who hear it: what the columns and the signs beside the name say.
fn spoken(tree: &Tree, id: u32) -> String {
    let n = tree.node(id);
    let mark = if n.is(DENIED) {
        t(", nicht lesbar", ", not readable")
    } else if n.is(LINK) || n.is(JUNCTION) {
        t(", Verknüpfung", ", link")
    } else {
        ""
    };
    format!("{}{mark}, {}", tree.name(id), bytes(n.alloc))
}

/// What stands in a row of the tree behind its arrow, which ends at `x`.
fn folder_row(ui: &Ui, tree: &Tree, id: u32, cells: &[Rect], x: f32, weak: Color32, colors: &[Color32]) {
    let n = tree.node(id);
    name_cell(ui, cells[0], pos2(x + 2.0, cells[0].center().y), tree, id, colors, weak);
    if let Some(&c) = cells.get(1) {
        share_cell(ui, c, share(tree, id), pal(ui));
    }
    let of_dir = |v: u32| if n.is_dir() { count(v as u64) } else { String::new() };
    for (c, s) in
        cells.iter().skip(2).zip([bytes(n.size), bytes(n.alloc), of_dir(n.files), of_dir(n.dirs), date(n.mtime)])
    {
        right(ui, *c, s, weak);
    }
}

/// Files and duplicates have the same columns, and a width that was dragged counts for both.
fn file_cols() -> [Col; 5] {
    [
        ("Name", 0.0, false),
        (t("Ordner", "Folder"), 300.0, false),
        (t("Größe", "Size"), 82.0, true),
        (t("Belegt", "Allocated"), 82.0, true),
        (t("Geändert", "Modified"), 86.0, true),
    ]
}

/// The columns of `file_cols` under the numbers `compare` knows. Nothing is sorted by folder.
const FILE_BY: [usize; 5] = [0, usize::MAX, 2, 3, 6];

fn in_file_cols(s: Sort) -> Sort {
    Sort { by: FILE_BY.iter().position(|&b| b == s.by).unwrap_or(3), up: s.up }
}

fn from_file_cols(s: Sort) -> Option<Sort> {
    Some(Sort { by: FILE_BY[s.by], up: s.up }).filter(|s| s.by != usize::MAX)
}

#[allow(clippy::too_many_arguments)]
fn file_row(
    ui: &mut Ui,
    tree: &Tree,
    id: u32,
    cells: &[Rect],
    r: &Response,
    sel: &std::collections::BTreeSet<u32>,
    cur: u32,
    colors: &[Color32],
    acts: &mut Vec<Act>,
) {
    let (n, weak) = (tree.node(id), weak(ui, sel.contains(&id)));
    let folder = || tree.path_of(n.parent).display().to_string();
    r.widget_info(|| {
        let text = format!("{}, {}", spoken(tree, id), folder());
        egui::WidgetInfo::selected(egui::Role::Row, true, sel.contains(&id), text)
    });
    paint_row(ui, r, sel.contains(&id), id == cur);
    name_cell(ui, cells[0], pos2(cells[0].left() + 6.0, r.rect.center().y), tree, id, colors, weak);
    if let Some(&c) = cells.get(1) {
        text(ui, c, c.left() + 6.0, &folder(), weak);
    }
    for (c, s) in cells.iter().skip(2).zip([bytes(n.size), bytes(n.alloc), date(n.mtime)]) {
        right(ui, *c, s, weak);
    }
    acts.extend(row_act(ui, r, id, cur));
    if r.secondary_clicked() && !sel.contains(&id) {
        acts.push(Act::Pick(id, egui::Modifiers::NONE));
    }
    context_menu(r, |ui| {
        entry_menu(ui, acts, true, None);
        ui.separator();
        item(ui, acts, true, t("Im Ordnerbaum zeigen", "Show in the folder tree"), "", || Act::Reveal(id));
    });
}

/// The title of a column with the sign for the order. True when it was clicked.
fn head_cell(ui: &Ui, id: &str, i: usize, c: Rect, col: &Col, sort: Option<Sort>) -> bool {
    let p = pal(ui);
    let r = ui.interact(
        c,
        ui.scope_id().with((id, "head", i)),
        if sort.is_some() { Sense::click() } else { Sense::hover() },
    );
    if sort.is_some() {
        let order = match sort.filter(|s| s.by == i) {
            Some(Sort { up: true, .. }) => t(", aufsteigend sortiert", ", sorted ascending"),
            Some(_) => t(", absteigend sortiert", ", sorted descending"),
            None => "",
        };
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}{order}", col.0)));
        if r.hovered() {
            ui.painter().rect_filled(c, 4.0, p.hover);
        }
        ring(ui, &r);
    }
    let paint = ui.painter().with_clip_rect(c);
    let (mut color, mut end) = (p.weak, 6.0);
    if let Some(s) = sort.filter(|s| s.by == i) {
        (color, end) = (ui.visuals().text_color(), 22.0);
        paint.text(
            c.right_center() - vec2(9.0, 0.0),
            Align2::CENTER_CENTER,
            if s.up { icon::CARET_UP } else { icon::CARET_DOWN },
            icons(8.0),
            p.accent,
        );
    }
    let (at, side) = if col.2 {
        (c.right_center() - vec2(end, 0.0), Align2::RIGHT_CENTER)
    } else {
        (c.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER)
    };
    paint.text(at, side, col.0, FontId::proportional(12.5), color);
    r.clicked()
}

/// The line at the left of a column; returns how far it is being dragged.
fn edge(ui: &Ui, id: &str, i: usize, c: Rect) -> Option<f32> {
    let p = pal(ui);
    let grip = Rect::from_center_size(c.left_center(), vec2(7.0, c.height()));
    // only for the mouse, Tab does not stop there
    let e = ui
        .interact(grip, ui.scope_id().with((id, "edge", i)), Sense::DRAG)
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let color = if e.hovered() || e.dragged() { p.accent } else { p.line };
    ui.painter().vline(c.left(), c.shrink2(vec2(0.0, 6.0)).y_range(), Stroke::new(1.0, color));
    e.dragged().then(|| e.drag_delta().x)
}

/// How many columns there is room for, and what is left for the first one. When that would be too little, columns are left
/// out from the right.
fn fitting(widths: &[f32], whole: f32) -> (usize, f32) {
    let least = (whole * 0.34).min(190.0);
    let left = |n: usize| whole - widths[1..n].iter().sum::<f32>();
    let shown = (1..=widths.len()).rev().find(|&n| n == 1 || left(n) >= least).unwrap_or(1);
    (shown, left(shown))
}

/// Where to scroll for this row, unless it is in sight already.
fn scroll_to(row: usize, now: f32, high: f32) -> Option<f32> {
    let y = row as f32 * ROW;
    (y < now || y + ROW > now + high).then_some((y - high * 0.4).max(0.0))
}

/// Row `i` for the mouse and the keyboard. In a list with a current row, Tab goes only to `stop`.
fn row_response(ui: &Ui, line: Rect, id: egui::Id, i: usize, stop: Option<usize>, take_focus: bool) -> Response {
    let sense = if stop.is_none_or(|s| s == i) { Sense::click() } else { Sense::CLICK };
    let r = ui.interact(line, id, sense);
    if take_focus {
        r.request_focus();
    }
    if stop.is_some() && r.has_focus() {
        ui.data_mut(|d| d.insert_temp(row_key(), r.id));
    }
    r
}

/// A list with a head to sort by. Draws only the rows in sight. Returns the new order after a click on the head.
/// With `cur`, which knows the current row, Tab stops only there and the arrow keys go on; without, Tab stops at each.
#[allow(clippy::too_many_arguments)]
fn table(
    ui: &mut Ui,
    id: &str,
    cols: &[Col],
    widths: &mut Vec<f32>,
    sort: Option<Sort>,
    rows: usize,
    to: Option<usize>,
    cur: Option<&dyn Fn(usize) -> bool>,
    mut row: impl FnMut(&mut Ui, usize, &[Rect], &Response),
) -> Option<Sort> {
    let p = pal(ui);
    if widths.len() != cols.len() {
        *widths = cols.iter().map(|c| c.1).collect();
    }
    let whole = ui.available_width() - 10.0;
    let (shown, first) = fitting(widths, whole);
    let left = ui.cursor().left();
    let cells = |y: egui::Rangef| -> Vec<Rect> {
        let mut x = left;
        (0..shown)
            .map(|i| {
                let w = if i == 0 { first } else { widths[i] };
                x += w;
                Rect::from_x_y_ranges(x - w..=x, y)
            })
            .collect()
    };
    let (head, _) = ui.allocate_exact_size(vec2(whole, 26.0), Sense::hover());
    let mut new = None;
    let mut drag = None;
    for (i, c) in cells(head.y_range()).into_iter().enumerate() {
        if head_cell(ui, id, i, c, &cols[i], sort) {
            // names from A, numbers from the largest
            new = Some(Sort { by: i, up: sort.filter(|s| s.by == i).map_or(i == 0, |s| !s.up) });
        }
        if i > 0 {
            drag = drag.or(edge(ui, id, i, c).map(|by| (i, by)));
        }
    }
    ui.painter().hline(head.x_range(), head.bottom(), Stroke::new(1.0, p.line));
    ui.spacing_mut().item_spacing.y = 0.0;
    let (high, key) = (ui.available_height(), egui::Id::unique(("scrolled", id)));
    let mut area = egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]);
    if let Some(y) = to.and_then(|at| scroll_to(at, ui.data(|d| d.get_temp(key)).unwrap_or(0.0), high)) {
        area = area.vertical_scroll_offset(y);
    }
    let follow = to.filter(|_| on_row(ui.ctx()));
    let seen = area.show_rows(ui, ROW, rows, |ui, range| {
        let stop = cur.map(|cur| range.clone().find(|&i| cur(i)).unwrap_or(range.start));
        for i in range {
            let (line, _) = ui.allocate_exact_size(vec2(whole, ROW), Sense::hover());
            let r = row_response(ui, line, ui.scope_id().with((id, i)), i, stop, follow == Some(i));
            row(ui, i, &cells(line.y_range()), &r);
            ring(ui, &r);
        }
    });
    ui.data_mut(|d| d.insert_temp(key, seen.state.clamped_offset().y));
    if let Some((i, by)) = drag {
        widths[i] = (widths[i] - by).clamp(44.0, 700.0);
    }
    new
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::scan::long_path;

    /// One picture, never shown.
    pub fn run(app: &mut App, ctx: &egui::Context, size: egui::Vec2, events: Vec<egui::Event>) -> egui::FullOutput {
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        let raw = egui::RawInput { screen_rect, events, focused: true, ..Default::default() };
        app.shot.as_mut().unwrap().frames = 0;
        let mut out = ctx.run_ui(raw, |ui| app.frame(ui));
        out.textures_delta.clear();
        out
    }

    /// The key goes down and up again.
    pub fn press(key: egui::Key, modifiers: egui::Modifiers) -> Vec<egui::Event> {
        [true, false]
            .map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers })
            .into()
    }

    fn tab_to_list(app: &mut App, ctx: &egui::Context, size: egui::Vec2) {
        for _ in 0..60 {
            if on_row(ctx) {
                return;
            }
            run(app, ctx, size, press(egui::Key::Tab, egui::Modifiers::NONE));
            run(app, ctx, size, Vec::new());
            run(app, ctx, size, Vec::new());
        }
        panic!("Tab does not reach the list");
    }

    /// All texts of one picture, each with where it ends.
    pub fn texts(app: &mut App, ctx: &egui::Context, size: egui::Vec2) -> Vec<(String, Pos2)> {
        let out = run(app, ctx, size, Vec::new());
        let text = |s: &egui::epaint::ClippedShape| match &s.shape {
            egui::Shape::Text(t) => {
                let shown = t.galley.rows.iter().flat_map(|r| r.glyphs.iter().map(|g| g.chr)).collect();
                Some((shown, t.visual_bounding_rect().max))
            }
            _ => None,
        };
        out.shapes.iter().filter_map(text).collect()
    }

    /// A window with a small tree: a folder with a file, a second copy of it, a locked folder, a junction.
    pub fn small(ctx: &egui::Context, path: &str) -> App {
        use crate::tree::{DIR, Node, Part, tests::w};
        rust_bausteine::look::set_up(ctx, rust_bausteine::look::Density::Normal);
        let mut app = App::new(ctx, None, Some("x".into()), None);
        let dir = Node { flags: DIR, ..Default::default() };
        let file = Node { size: 40 << 30, alloc: 40 << 30, ..Default::default() };
        let mut part = Part::default();
        part.nodes.push(dir);
        for (name, node) in [
            ("Ordner", dir),
            ("eins.bin", Node { parent: 1, ..file }),
            ("zwei.bin", file),
            ("gesperrt", Node { flags: DIR | DENIED, ..dir }),
            ("Verweis", Node { flags: DIR | JUNCTION, ..dir }),
        ] {
            part.add(&w(name), node);
        }
        app.colors = vec![Color32::default()];
        app.types = vec![0];
        app.open.insert(0);
        let mut tree = Tree::build(part, 0, path.into());
        tree.groups = Some(vec![crate::dups::Group { size: 40 << 30, ids: vec![2, 3] }]);
        app.tree = Some(Arc::new(tree));
        app
    }

    /// Each text with what it is cut off by. The search field has none.
    fn shown_texts(out: &egui::FullOutput) -> impl Iterator<Item = (&egui::epaint::TextShape, Rect)> {
        out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if !t.galley.text().is_empty() => Some((t, s.clip_rect)),
            _ => None,
        })
    }

    /// At the least width a window can have.
    #[test]
    fn nothing_is_cut_off_in_a_narrow_window() {
        let size = vec2(720.0, 460.0);
        for english in [false, true] {
            crate::text::ENGLISH.set(english);
            let ctx = egui::Context::default();
            let mut app = small(&ctx, crate::tree::tests::TOP);
            (app.space, app.admin) = (Some((931 << 30, 100 << 30)), false);
            app.note = t("Pfad kopiert.", "Path copied.").into();
            let drive = app.tree.as_ref().unwrap().path.clone();
            for (tab, within) in [(Tab::Folders, 0), (Tab::Folders, 1), (Tab::Files, 0), (Tab::Dups, 0), (Tab::Dups, 1)]
            {
                (app.tab, app.dups_in) = (tab, within);
                app.files.only = Some(0);
                for _ in 0..3 {
                    run(&mut app, &ctx, size, Vec::new());
                }
                // the name of a real drive would depend on the computer
                app.drives = vec![Drive {
                    path: drive.clone(),
                    label: "Ein Name mit vielen Zeichen".into(),
                    system: "NTFS".into(),
                    total: 931 << 30,
                    free: 100 << 30,
                    local: true,
                }];
                let out = run(&mut app, &ctx, size, Vec::new());
                let mut heights = Vec::new();
                for (text, clip) in shown_texts(&out) {
                    let (r, shown) = (text.visual_bounding_rect(), text.galley.text());
                    assert!(
                        r.right() <= clip.right().min(size.x) + 0.5 && r.left() >= clip.left() - 0.5,
                        "{tab:?}, {shown}: {r:?} in {clip:?}"
                    );
                    if shown.contains(t("frei", "free")) || shown.contains(t("nicht lesbar", "not readable")) {
                        heights.push(text.galley.rows.len());
                    }
                }
                // something of the list stays
                let row = shown_texts(&out).any(|(t, clip)| {
                    let name = ["eins.bin", "Ordner"].contains(&t.galley.text());
                    name && t.pos.x < 100.0 && t.pos.y > 200.0 && clip.contains_rect(t.visual_bounding_rect())
                });
                assert!(tab == Tab::Files || row, "{tab:?}: no row in sight");
                assert_eq!(heights, [1, 1], "{tab:?}: the line about the drive");
            }
        }
        crate::text::ENGLISH.set(false);
    }

    /// In a narrow window the last tools are in a menu, and each is locked as it would be beside the others.
    #[test]
    fn every_tool_can_be_reached() {
        let words =
            [["Laufwerke", "Neu einlesen", "Papierkorb", "Löschen"], ["Drives", "Read again", "Recycle", "Delete"]];
        let middle = [["Öffnen", "Pfad", "Eigenschaften"], ["Open", "Path", "Properties"]];
        let last = [["Vergrößern", "Verkleinern", "Suchen"], ["Zoom in", "Zoom out", "Search"]];
        let margins = 2.0 * step::S;
        // 576 is the smallest window at a zoom of 125 %
        let widths = [576.0, 720.0, SOME_TOOLS + margins, TOOLS + margins];
        for (english, width) in [false, true].into_iter().flat_map(|e| widths.map(|w| (e, w))) {
            crate::text::ENGLISH.set(english);
            let ctx = egui::Context::default();
            let mut app = small(&ctx, "Wurzel");
            (app.cur, app.sel) = (1, [1].into());
            ctx.enable_accesskit();
            let mut buttons = |events| {
                run(&mut app, &ctx, vec2(width, 460.0), events);
                run(&mut app, &ctx, vec2(width, 460.0), Vec::new());
                let out = run(&mut app, &ctx, vec2(width, 460.0), Vec::new());
                let nodes = out.platform_output.accesskit_update.unwrap().nodes;
                let named = nodes.iter().filter(|(_, n)| n.role() == egui::accesskit::Role::Button);
                let named = named.filter_map(|(_, n)| Some((n.label()?.to_string(), !n.is_disabled(), n.bounds()?)));
                named.collect::<Vec<_>>()
            };
            let state = |all: &[(String, bool, egui::accesskit::Rect)], name: &str| {
                let found = all.iter().find(|b| b.0 == name);
                found.inspect(|b| assert!(b.2.x1 <= (width - step::S) as f64, "{b:?} in {width}")).map(|b| b.1)
            };
            let more = t("Mehr", "More");
            let mut all = buttons(Vec::new());
            for name in words[english as usize] {
                assert_eq!(state(&all, name), Some(true), "{name}: {all:?}");
            }
            // nothing is in the recycle bin yet
            assert_eq!(state(&all, t("Rückgängig", "Undo")), Some(false), "{all:?}");
            assert_eq!(state(&all, more).is_some(), width < TOOLS, "{all:?}");
            assert_eq!(state(&all, middle[english as usize][0]).is_some(), width >= SOME_TOOLS, "{all:?}");
            // all in one row
            let (first, end) =
                (&all.iter().find(|b| b.0 == words[english as usize][0]).unwrap().2, last[english as usize][2]);
            let end = all.iter().find(|b| b.0 == more || b.0 == end).unwrap();
            assert!(end.2.y0 < first.y1, "{width}: {all:?}");
            if let Some(b) = all.iter().find(|b| b.0 == more) {
                let pos = pos2((b.2.x0 + b.2.x1) as f32 / 2.0, (b.2.y0 + b.2.y1) as f32 / 2.0);
                let click = |pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                buttons(vec![egui::Event::PointerMoved(pos), click(true)]);
                all = buttons(vec![click(false)]);
            }
            for name in middle[english as usize] {
                assert_eq!(state(&all, name), Some(true), "{name}: {all:?}");
            }
            let last = last[english as usize].map(|name| state(&all, name));
            assert_eq!(last, [Some(true), Some(false), Some(true)], "{width}: {all:?}");
        }
        crate::text::ENGLISH.set(false);
    }

    #[test]
    fn duplicates_are_marked_by_folder() {
        let ctx = egui::Context::default();
        let mut app = small(&ctx, "Wurzel");
        app.tab = Tab::Dups;
        let size = vec2(720.0, 460.0);
        let mut click = |on: &str| {
            texts(&mut app, &ctx, size);
            let all = texts(&mut app, &ctx, size);
            let found = all.iter().find(|t| t.0.starts_with(on)).unwrap_or_else(|| panic!("{on}: {all:?}"));
            let pos = found.1 - vec2(4.0, 4.0);
            for pressed in [true, false] {
                let button = egui::PointerButton::Primary;
                let click = egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE };
                run(&mut app, &ctx, size, vec![egui::Event::PointerMoved(pos), click]);
            }
            texts(&mut app, &ctx, size);
            (app.sel.iter().copied().collect::<Vec<_>>(), app.spare.is_some())
        };
        assert_eq!(click("Markieren"), (vec![], true));
        // the row of the menu, not the folder of the same name in the list
        assert_eq!(click("1 Datei · 40,0 GB"), (vec![2], false));
        click("Markieren");
        assert_eq!(click("Alle bis auf die älteste"), (vec![3], false));
    }

    /// Tab stops once in the list, there the keys work as without it, and one can see where one is.
    #[test]
    fn the_keyboard_reaches_the_list() {
        use egui::{Key, Modifiers};
        let ctx = egui::Context::default();
        let mut app = small(&ctx, "gibt es nicht");
        let size = vec2(1280.0, 820.0);
        let hit = |app: &mut App, key| {
            run(app, &ctx, size, press(key, Modifiers::NONE));
            run(app, &ctx, size, Vec::new())
        };
        let on_row = || on_row(&ctx);
        let rings = |out: &egui::FullOutput| {
            let accent = rust_bausteine::look::DARK.accent;
            let light = rust_bausteine::look::LIGHT.accent;
            let ring = |s: &&egui::epaint::ClippedShape| matches!(&s.shape, egui::Shape::Rect(r) if r.stroke.width > 0.0 && [accent, light].contains(&r.stroke.color));
            out.shapes.iter().filter(ring).count()
        };
        hit(&mut app, Key::F24);
        app.acts.push(Act::Pick(0, Modifiers::NONE));
        assert_eq!(rings(&hit(&mut app, Key::F24)), 0);
        let mut tabs = 0;
        while !on_row() {
            tabs += 1;
            assert!(tabs < 60);
            hit(&mut app, Key::Tab);
        }
        // the largest is the folder with the first copy
        for (key, name) in [
            (Key::ArrowDown, "Ordner"),
            (Key::ArrowDown, "zwei.bin"),
            (Key::ArrowUp, "Ordner"),
            (Key::ArrowRight, "Ordner"),
            (Key::ArrowRight, "eins.bin"),
            (Key::ArrowLeft, "Ordner"),
            (Key::ArrowLeft, "Ordner"),
        ] {
            let out = hit(&mut app, key);
            let tree = app.tree.clone().unwrap();
            assert_eq!((&*tree.name(app.cur), on_row(), rings(&out)), (name, true, 1), "{key:?}");
        }
        // faster than a picture
        for key in [Key::ArrowDown, Key::ArrowDown, Key::ArrowUp, Key::ArrowUp, Key::Enter] {
            run(&mut app, &ctx, size, press(key, Modifiers::NONE));
        }
        run(&mut app, &ctx, size, Vec::new());
        assert!(on_row() && app.cur == 1 && app.open.contains(&1));
        hit(&mut app, Key::Tab);
        assert!(!on_row());
        // with nothing chosen it takes the row where it arrives
        app.sel.clear();
        app.cur = NONE;
        while !on_row() {
            tabs += 1;
            assert!(tabs < 120);
            hit(&mut app, Key::Tab);
        }
        assert!(app.cur == 0 && app.sel.contains(&0));
        // the button that has the keyboard is meant, not the row
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique("something else")));
        let open = app.open.clone();
        run(&mut app, &ctx, size, press(Key::Enter, Modifiers::NONE));
        assert_eq!(app.open, open);
    }

    fn groups(groups: &[&[u32]]) -> Vec<crate::dups::Group> {
        groups.iter().map(|&ids| crate::dups::Group { size: 9, ids: ids.into() }).collect()
    }

    fn six_files(alike: &[&[u32]]) -> Tree {
        let mut part = crate::tree::Part::default();
        part.nodes.push(crate::tree::Node { flags: crate::tree::DIR, ..Default::default() });
        for name in ["a", "b", "c", "d", "e", "f"] {
            let file = crate::tree::Node { size: 9, alloc: 9, ..Default::default() };
            part.add(&crate::tree::tests::w(name), file);
        }
        let mut tree = Tree::build(part, 0, "gibt es nicht".into());
        tree.groups = Some(groups(alike));
        tree
    }

    #[test]
    fn duplicates_are_sorted_by_column() {
        let ctx = egui::Context::default();
        let mut app = small(&ctx, "gibt es nicht");
        let mut part = crate::tree::Part::default();
        part.nodes.push(crate::tree::Node { flags: crate::tree::DIR, ..Default::default() });
        // the big ones bring less, as there are only two of them
        for (name, size) in [("m", 5), ("z", 5), ("n", 5), ("c", 8), ("b", 8)] {
            let file = crate::tree::Node { size, alloc: size, ..Default::default() };
            part.add(&crate::tree::tests::w(name), file);
        }
        let mut tree = Tree::build(part, 0, "gibt es nicht".into());
        let found =
            || [(5, vec![1, 2, 3]), (8, vec![4, 5])].map(|(size, ids)| crate::dups::Group { size, ids }).to_vec();
        tree.groups = Some(found());
        (app.tree, app.tab) = (Some(Arc::new(tree)), Tab::Dups);
        let order = |app: &App| -> Vec<u32> {
            app.tree.iter().flat_map(|t| t.groups.iter().flatten()).flat_map(|g| g.ids.clone()).collect()
        };
        let size = vec2(1280.0, 820.0);
        for (col, wanted) in [
            ("Name", [5, 4, 1, 3, 2]),
            ("Name", [2, 3, 1, 4, 5]),
            ("Größe", [4, 5, 1, 2, 3]),
            ("Größe", [1, 2, 3, 4, 5]),
            ("Belegt", [1, 2, 3, 4, 5]),
            ("Belegt", [4, 5, 1, 2, 3]),
        ] {
            // the list lies left of the one with the types, which has a column of the same name
            let all = texts(&mut app, &ctx, size);
            let at = all.iter().filter(|t| t.0 == col).map(|t| t.1).min_by(|a, b| a.x.total_cmp(&b.x));
            let pos = at.unwrap() - vec2(4.0, 4.0);
            for pressed in [true, false] {
                let button = egui::PointerButton::Primary;
                let click = egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE };
                run(&mut app, &ctx, size, vec![egui::Event::PointerMoved(pos), click]);
            }
            run(&mut app, &ctx, size, Vec::new());
            assert_eq!(order(&app), wanted, "{col}");
        }
        // what a new search finds comes in the same order
        let (tx, rx) = std::sync::mpsc::channel();
        app.dups = Some(crate::dups::Job { within: 0, p: Default::default(), rx });
        tx.send(found()).unwrap();
        run(&mut app, &ctx, size, Vec::new());
        assert_eq!(order(&app), [4, 5, 1, 2, 3]);
    }

    /// The rows may be others then.
    #[test]
    fn the_keyboard_stays_in_the_list_when_a_search_ends() {
        use egui::{Key, Modifiers};
        let ctx = egui::Context::default();
        let size = vec2(1280.0, 820.0);
        let on_row = || on_row(&ctx);
        // what is no longer in the list is not chosen any more; a folder and a file from elsewhere stay so
        for (what, start, found, cur, chosen) in [
            ("one group more", 3, &[&[5, 6][..], &[3, 4], &[1, 2]][..], 3, &[0, 1, 3, 5][..]),
            ("one group less", 3, &[&[1, 2]], 1, &[0, 1, 5]),
            ("only the row above is left", 2, &[&[3, 4], &[5, 6]], 4, &[0, 5]),
        ] {
            let mut app = small(&ctx, "gibt es nicht");
            (app.tree, app.tab) = (Some(Arc::new(six_files(&[&[3, 4], &[1, 2]]))), Tab::Dups);
            let hit = |app: &mut App, key| {
                run(app, &ctx, size, press(key, Modifiers::NONE));
                for _ in 0..3 {
                    run(app, &ctx, size, Vec::new());
                }
            };
            app.acts.push(Act::Pick(start, Modifiers::NONE));
            hit(&mut app, Key::F24);
            tab_to_list(&mut app, &ctx, size);
            assert!(on_row() && app.cur == start, "{what}");
            app.sel.extend([0, 1, 5]);
            let (tx, rx) = std::sync::mpsc::channel();
            app.dups = Some(crate::dups::Job { within: 0, p: Default::default(), rx });
            tx.send(groups(found)).unwrap();
            hit(&mut app, Key::F24);
            assert!(app.dups.is_none() && on_row() && app.cur == cur, "{what}: {} {}", on_row(), app.cur);
            assert!(app.sel.iter().eq(chosen), "{what}: {:?}", app.sel);
            // with Shift from the row where one is now
            let mut shift = press(Key::ArrowDown, Modifiers::SHIFT);
            shift.insert(0, egui::Event::ModifiersChanged(Modifiers::SHIFT));
            run(&mut app, &ctx, size, shift);
            run(&mut app, &ctx, size, vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
            assert!(on_row() && app.sel.iter().eq(&[cur, cur + 1]), "{what}: {:?}", app.sel);
        }
    }

    /// After "Cancel" one sees again where one is.
    #[test]
    fn the_keyboard_comes_back_from_a_question() {
        use egui::{Key, Modifiers};
        let ctx = egui::Context::default();
        let mut app = small(&ctx, "gibt es nicht");
        let size = vec2(1280.0, 820.0);
        let hit = |app: &mut App, key, modifiers| {
            run(app, &ctx, size, press(key, modifiers));
            run(app, &ctx, size, Vec::new());
            run(app, &ctx, size, Vec::new());
        };
        let on_row = || on_row(&ctx);
        tab_to_list(&mut app, &ctx, size);
        hit(&mut app, Key::ArrowDown, Modifiers::NONE);
        // Enter is on "Cancel" when deleting for good
        for no in [Key::Escape, Key::Enter] {
            hit(&mut app, Key::Delete, Modifiers::SHIFT);
            assert!(app.dialog.is_some() && !on_row(), "{no:?}");
            hit(&mut app, no, Modifiers::NONE);
            assert!(app.dialog.is_none() && on_row() && app.cur == 1 && app.job.is_none(), "{no:?}");
        }
        // one message takes the place of the other
        app.tell("eins", "x", true);
        hit(&mut app, Key::F24, Modifiers::NONE);
        app.tell("zwei", "x", true);
        hit(&mut app, Key::F24, Modifiers::NONE);
        hit(&mut app, Key::Enter, Modifiers::NONE);
        assert!(app.dialog.is_none() && on_row() && app.cur == 1);
    }

    /// In each of the lists, where it works and where it does not; `now` is the row it is on then.
    #[test]
    fn the_keyboard_stays_in_the_list_after_deleting() {
        use egui::{Key, Modifiers};
        let ctx = egui::Context::default();
        let size = vec2(1280.0, 820.0);
        let on_row = || on_row(&ctx);
        for (tab, gone, now) in [
            (Tab::Folders, false, 3),
            (Tab::Folders, true, 3),
            (Tab::Files, false, 2),
            (Tab::Files, true, 3),
            (Tab::Dups, false, 2),
            (Tab::Dups, true, 3),
        ] {
            let mut app = small(&ctx, "gibt es nicht");
            app.tree = Some(Arc::new(six_files(&[&[1, 2, 3, 4]])));
            (app.tab, app.files.stale, app.rows_stale) = (tab, true, true);
            let hit = |app: &mut App, key, modifiers| {
                run(app, &ctx, size, press(key, modifiers));
                // the list of the files comes from a thread
                let gone = |app: &App| app.tree.as_ref().unwrap().node(2).is(crate::tree::GONE);
                while tab == Tab::Files && (app.files.ids.is_empty() || gone(app) && app.files.ids.contains(&2)) {
                    run(app, &ctx, size, Vec::new());
                }
                for _ in 0..3 {
                    run(app, &ctx, size, Vec::new());
                }
            };
            hit(&mut app, Key::F24, Modifiers::NONE);
            app.acts.push(Act::Pick(2, Modifiers::NONE));
            app.scroll_to_cur = true;
            tab_to_list(&mut app, &ctx, size);
            hit(&mut app, Key::F24, Modifiers::NONE);
            assert!(on_row(), "{tab:?}");
            hit(&mut app, Key::Delete, Modifiers::SHIFT);
            assert!(app.dialog.is_some() && !on_row());
            let Some(crate::app::Dialog::Delete(q)) = app.dialog.take() else { panic!() };
            let (tx, rx) = std::sync::mpsc::channel();
            app.job = Some(crate::clean::Job {
                rx,
                at: Default::default(),
                stop: Default::default(),
                count: 1,
                for_good: q.for_good,
            });
            hit(&mut app, Key::F24, Modifiers::NONE);
            let error = (!gone).then(|| "x".into());
            tx.send(vec![crate::clean::Done { id: 2, path: "b".into(), error, whole: !gone, denied: false, gone }])
                .unwrap();
            hit(&mut app, Key::F24, Modifiers::NONE);
            assert_eq!(app.dialog.is_some(), !gone);
            hit(&mut app, if gone { Key::F24 } else { Key::Enter }, Modifiers::NONE);
            assert!(app.dialog.is_none() && on_row() && app.cur == now, "{tab:?} {gone} {}", app.cur);
            // and the arrow goes on from there
            hit(&mut app, Key::ArrowDown, Modifiers::NONE);
            assert!(on_row() && app.cur == now + 1, "{tab:?} {gone} {}", app.cur);
        }
    }

    /// The folder that is chosen among the folders is the one that is searched, and one can read that before and after.
    #[test]
    fn duplicates_are_looked_for_in_the_chosen_folder() {
        let ctx = egui::Context::default();
        let mut app = small(&ctx, "gibt es nicht");
        let shows = |app: &mut App, tab, wanted: &str| {
            app.tab = tab;
            run(app, &ctx, vec2(1280.0, 820.0), Vec::new());
            let all = texts(app, &ctx, vec2(1280.0, 820.0));
            assert!(all.iter().any(|t| t.0.contains(wanted)), "{wanted}: {all:?}");
        };
        let pick = |app: &mut App, tab, id, m| {
            app.tab = tab;
            app.acts.push(Act::Pick(id, m));
            app.act(&ctx);
            app.dups_in
        };
        let none = egui::Modifiers::NONE;
        shows(&mut app, Tab::Dups, "Alles durchsuchen");
        assert_eq!(pick(&mut app, Tab::Folders, 1, none), 1);
        shows(&mut app, Tab::Folders, "sucht jetzt nur in „Ordner“");
        // neither a file of another list nor a look at it changes the folder
        assert_eq!(pick(&mut app, Tab::Dups, 3, none), 1);
        shows(&mut app, Tab::Dups, "Nur „Ordner“ durchsuchen");
        shows(&mut app, Tab::Dups, "Überall: 1 Datei, 40,0 GB zu viel");
        // a file, a junction and several entries are no folder to search
        for id in [3, 5] {
            assert_eq!(pick(&mut app, Tab::Folders, id, none), 0);
        }
        pick(&mut app, Tab::Folders, 1, none);
        assert_eq!(pick(&mut app, Tab::Folders, 4, egui::Modifiers::COMMAND), 0);
        // from the menu of a folder
        app.tab = Tab::Folders;
        app.acts.push(Act::FindDups(1));
        app.act(&ctx);
        assert!(app.tab == Tab::Dups && app.dups_in == 1 && app.dups.as_ref().is_some_and(|d| d.within == 1));
        while app.dups.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            app.collect(&ctx);
        }
        shows(&mut app, Tab::Dups, "In „Ordner“: keine Duplikate gefunden.");
    }

    /// A screen reader says what the columns, the lock and the sign for the order show.
    #[test]
    fn everything_has_a_name() {
        let ctx = egui::Context::default();
        let mut app = small(&ctx, "Wurzel");
        ctx.enable_accesskit();
        let mut names = |tab, size| {
            app.tab = tab;
            for _ in 0..3 {
                run(&mut app, &ctx, size, Vec::new());
            }
            let nodes = run(&mut app, &ctx, size, Vec::new()).platform_output.accesskit_update.unwrap().nodes;
            let named = nodes.iter().filter_map(|(_, n)| {
                let click = n.supports_action(egui::accesskit::Action::Click);
                let name = n.label().or(n.value()).or(n.placeholder()).map(str::to_string);
                assert!(!click || name.is_some(), "{n:?}");
                Some((name?, n.is_expanded()))
            });
            named.collect::<Vec<_>>()
        };
        let size = vec2(1280.0, 820.0);
        let folders = names(Tab::Folders, size);
        for (name, open) in [
            ("Wurzel, 80,0 GB, 100,0 %", Some(true)),
            ("Ordner, 40,0 GB, 50,0 %", Some(false)),
            ("gesperrt, nicht lesbar, 0 B, 0,0 %", None),
            ("Verweis, Verknüpfung, 0 B, 0,0 %", None),
            ("Belegt, absteigend sortiert", None),
            ("Größe", None),
            ("Kachelkarte: Wurzel", None),
            (".bin, 80,0 GB, 100,0 %, 2 Dateien", None),
        ] {
            assert!(folders.contains(&(name.into(), open)), "{name}: {folders:?}");
        }
        let dups = names(Tab::Dups, size);
        for name in ["2 × 40,0 GB · 40,0 GB zu viel", "zwei.bin, 40,0 GB, Wurzel"] {
            assert!(dups.contains(&(name.into(), None)), "{name}: {dups:?}");
        }
    }

    #[test]
    fn a_junction_is_not_read() {
        let ctx = egui::Context::default();
        let mut app = small(&ctx, "gibt es nicht");
        for (name, reads) in [("Verweis", false), ("Ordner", true)] {
            let tree = app.tree.clone().unwrap();
            let id = *tree.kids(0).iter().find(|&&k| tree.name(k) == name).unwrap();
            app.acts.push(Act::RescanFolder(id));
            run(&mut app, &ctx, vec2(1280.0, 820.0), Vec::new());
            assert_eq!((app.scan.is_some(), tree.can_go_in(id)), (reads, reads), "{name}");
        }
    }

    #[test]
    fn a_locked_folder_is_explained() {
        let ctx = egui::Context::default();
        let mut app = small(&ctx, "gibt es nicht");
        let size = vec2(1280.0, 820.0);
        ctx.all_styles_mut(|s| {
            (s.interaction.tooltip_delay, s.interaction.show_tooltips_only_when_still) = (0.0, false);
        });
        app.denied = 1;
        texts(&mut app, &ctx, size);
        let lock = |app: &mut App| {
            let out = run(app, &ctx, size, Vec::new());
            let found = out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == icon::LOCK_SIMPLE => Some(t.visual_bounding_rect().center()),
                _ => None,
            });
            found.unwrap()
        };
        let at = lock(&mut app);
        for (at, there) in [(at, true), (at - vec2(60.0, 0.0), false)] {
            for _ in 0..3 {
                run(&mut app, &ctx, size, vec![egui::Event::PointerMoved(at)]);
            }
            let all = texts(&mut app, &ctx, size);
            assert_eq!(all.iter().any(|t| t.0.starts_with("Nicht lesbar: ")), there, "{all:?}");
            assert!(all.iter().any(|t| t.0 == "1 Ordner nicht lesbar"), "{all:?}");
        }
    }

    #[test]
    fn a_long_path_leaves_room_for_the_rest() {
        let dir = std::env::temp_dir().join(format!("platzwart-lang-{}", std::process::id()));
        let names: Vec<String> = (0..9).map(|i| format!("{i} ein Ordner mit langem Namen")).collect();
        let deep = names.iter().fold(dir.clone(), |d, n| d.join(n));
        std::fs::create_dir_all(long_path(&deep)).unwrap();
        std::fs::write(long_path(&deep.join("a.bin")), vec![1; 5000]).unwrap();
        let (mut tree, _) = crate::scan::scan(dir.to_str().unwrap(), false, &Default::default()).unwrap();
        std::fs::remove_dir_all(long_path(&dir)).unwrap();
        tree.path = format!("X:{}", "/abcdefghi".repeat(19));
        let inside = (0..tree.nodes.len() as u32).find(|&i| tree.name(i) == names[8]).unwrap();

        let ctx = egui::Context::default();
        rust_bausteine::look::set_up(&ctx, rust_bausteine::look::Density::Normal);
        let mut app = App::new(&ctx, None, Some("x".into()), None);
        let figures = format!("{} · {}", bytes(tree.node(0).alloc), files(1));
        // while it is read again
        let (_tx, rx) = std::sync::mpsc::channel();
        let (path, p) = (tree.path.clone(), Arc::new(crate::scan::Progress::default()));
        p.files.store(7, Relaxed);
        app.scan = Some(crate::scan::Job { path, p, since: std::time::Instant::now(), rx, into: None });
        app.tree = Some(Arc::new(tree));
        for size in [vec2(720.0, 460.0), vec2(1280.0, 820.0)] {
            for (zoomed, shown) in [(0, "X:/"), (inside, &*names[8])] {
                app.tiles.root = zoomed;
                texts(&mut app, &ctx, size);
                let all = texts(&mut app, &ctx, size);
                for start in [&figures, shown, "10 ", "… 7 "] {
                    let ends = all.iter().filter(|t| t.0.starts_with(start)).map(|t| t.1.x).fold(0.0, f32::max);
                    assert!((1.0..size.x).contains(&ends), "{start} at {ends} of {}", size.x);
                }
                let map = app.tiles.map.size[0] as f32;
                assert!(map > 1.0 && map < size.x, "{map} of {}", size.x);
            }
        }
    }
}

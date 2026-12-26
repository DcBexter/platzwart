//! What stands around the lists: the menu bar and messages.

use crate::app::{App, NAME};
use crate::sys;
use eframe::egui::{self, Align, Button, Label, Layout, RichText, ScrollArea, Ui};
use rust_bausteine::look::{self, icon, menu_bar, menu_button, menu_check, menu_radio, pal, step};
use rust_bausteine::space::scan;
use rust_bausteine::space::text::t;

/// A line of a menu. True when it was clicked.
fn item(ui: &mut Ui, on: bool, name: &str, key: &str) -> bool {
    let clicked = ui.add_enabled(on, Button::new(name).shortcut_text(key)).clicked();
    if clicked {
        // by itself it only closes for the mouse
        ui.close();
    }
    clicked
}

impl App {
    pub fn menu(&mut self, ui: &mut Ui) {
        // the menus bring the room at the left along
        let mut frame = egui::Frame::new().fill(ui.visuals().panel_fill);
        frame.inner_margin = egui::Margin::from(egui::vec2(step::S, step::XS));
        frame.inner_margin.left = 0;
        egui::Panel::top("menu").frame(frame).show_separator_line(false).show(ui, |ui| {
            menu_bar(ui, |ui| {
                menu_button(ui, t("Datei", "File"), |ui| self.file_menu(ui));
                menu_button(ui, t("Bearbeiten", "Edit"), |ui| {
                    if self.view.session.tree().is_some() {
                        self.view.edit(ui);
                    } else {
                        item(ui, false, t("Erst etwas einlesen", "Read something first"), "");
                    }
                });
                menu_button(ui, t("Ansicht", "View"), |ui| self.view_menu(ui));
                menu_button(ui, t("Hilfe", "Help"), |ui| self.help_menu(ui));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.menu_right(ui));
            });
        });
    }

    fn file_menu(&mut self, ui: &mut Ui) {
        let idle = !self.changes_files();
        let loaded = self.view.session.tree().map(|t| t.root).filter(|_| self.view.session.reading().is_none());
        for d in self.view.session.drives.clone() {
            if item(ui, idle, &format!("{} {}", t("Einlesen:", "Read:"), d.name()), "") {
                self.view.read(&d.path);
            }
        }
        if item(ui, idle, t("Ordner einlesen …", "Read a folder …"), "") {
            self.pick_folder();
        }
        ui.separator();
        if item(ui, loaded.is_some(), t("Neu einlesen", "Read again"), "F5") {
            self.view.session.read_again(loaded.unwrap_or_default());
        }
        if item(ui, loaded.is_some(), t("Als CSV speichern …", "Save as CSV …"), "") {
            self.export_csv();
        }
        ui.separator();
        if sys::CAN_ELEVATE {
            let name = t("Als Administrator neu starten", "Restart as administrator");
            if item(ui, idle && !scan::is_admin(), name, "") {
                self.restart_as_admin(ui.ctx(), self.path().as_deref());
            }
        }
        if item(ui, true, t("Beenden", "Exit"), "Alt+F4") {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn view_menu(&mut self, ui: &mut Ui) {
        let mut changed = self.view.options(ui);
        let set = &mut self.set;
        if sys::CAN_ELEVATE {
            let name =
                t("Für ganze Laufwerke Administratorrechte anfordern", "Ask for administrator rights for whole drives");
            changed |= menu_check(ui, &mut set.ask_admin, name, "").changed();
        }
        let colours = [
            ("", t("Farben wie im System", "Colours of the system")),
            ("light", t("Hell", "Light")),
            ("dark", t("Dunkel", "Dark")),
        ];
        let languages =
            [("", t("Sprache wie im System", "Language of the system")), ("de", "Deutsch"), ("en", "English")];
        for (now, choices) in [(&mut set.theme, colours), (&mut set.language, languages)] {
            ui.separator();
            for (key, name) in choices {
                if menu_radio(ui, now == key, name, "").clicked() && now != key {
                    (*now, changed) = (key.into(), true);
                }
            }
        }
        if changed {
            self.apply(ui.ctx());
            self.save();
        }
    }

    fn help_menu(&mut self, ui: &mut Ui) {
        if item(ui, true, t("Nach Updates suchen", "Look for updates"), "") {
            self.update.look(ui.ctx());
        }
        if item(ui, true, t("Andere Version installieren …", "Install another version …"), "") {
            self.update.list_versions(ui.ctx());
        }
        if item(ui, true, t("Was ist neu?", "What is new?"), "") {
            self.update.whats_new(ui.ctx());
        }
        ui.separator();
        if item(ui, true, &format!("{} {NAME}", t("Über", "About")), "") {
            self.update.open_about();
        }
    }

    fn menu_right(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        if let Some(version) = self.update.newer(&self.set.update)
            && look::bar_button(ui, &format!("Update {version}")).clicked()
        {
            self.update.open_newer();
        }
        if scan::is_admin() {
            ui.label(RichText::new(format!("{} Administrator", icon::SHIELD)).small().color(p.weak));
        }
        if !self.note.is_empty() {
            ui.add(Label::new(RichText::new(&self.note).color(p.weak)).truncate()).on_hover_text(&self.note);
        }
    }

    pub fn show_message(&mut self, ctx: &egui::Context) {
        let Some(m) = self.message.take() else { return };
        let sign = if m.bad { icon::WARNING } else { icon::INFO };
        let r = look::dialog(ctx, &format!("{sign}  {}", m.title), 500.0, |ui| {
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                ui.add(Label::new(&m.text).wrap().selectable(true));
            });
            look::buttons(ui, |ui| look::main_button(ui, "OK").clicked())
        });
        if !(r.inner || r.should_close()) {
            self.message = Some(m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, run};
    use egui::accesskit::Role;
    use egui::{Event, Modifiers, PointerButton, pos2, vec2};
    use rust_bausteine::space::tree::{Builder, Kind};
    use std::time::Duration;

    /// What can be clicked: its name, whether that does something, and where it is.
    type Found = Vec<(String, bool, egui::accesskit::Rect)>;

    fn shown(app: &mut App, ctx: &egui::Context, size: egui::Vec2, events: Vec<Event>) -> Found {
        run(app, ctx, size, events);
        run(app, ctx, size, Vec::new());
        let nodes = run(app, ctx, size, Vec::new()).platform_output.accesskit_update.unwrap().nodes;
        let roles = [Role::Button, Role::MenuItem, Role::MenuItemCheckBox, Role::MenuItemRadio];
        let named = nodes.iter().filter(|(_, n)| roles.contains(&n.role()));
        named.filter_map(|(_, n)| Some((n.label()?.to_string(), !n.is_disabled(), n.bounds()?))).collect()
    }

    fn click(all: &Found, name: &str) -> Vec<Event> {
        let at = all.iter().find(|b| b.0.contains(name)).unwrap_or_else(|| panic!("{name}: {all:?}")).2;
        let pos = pos2((at.x0 + at.x1) as f32 / 2.0, (at.y0 + at.y1) as f32 / 2.0);
        let button =
            |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        vec![Event::PointerMoved(pos), button(true), button(false)]
    }

    /// Everything the program can do besides the lists, also in the smallest window at a zoom of 125 %.
    #[test]
    fn every_menu_can_be_reached() {
        let elevate = if sys::CAN_ELEVATE { "Für ganze Laufwerke Administratorrechte" } else { "Freier Speicher" };
        let menus = [
            ("Datei", vec!["Ordner einlesen …", "Neu einlesen", "Als CSV speichern …", "Beenden"]),
            ("Bearbeiten", vec!["Rückgängig", "Papierkorb", "Dateien suchen"]),
            ("Ansicht", vec!["Freier Speicher", elevate, "Hell", "Dunkel", "Deutsch", "English"]),
            ("Hilfe", vec!["Nach Updates suchen", "Andere Version", "Was ist neu?", "Über Platzwart"]),
        ];
        for size in [vec2(576.0, 460.0), vec2(720.0, 460.0), vec2(1280.0, 800.0)] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let mut app = app(&ctx, None);
            let mut b = Builder::new("X:");
            b.add(0, "eins.bin", Kind::File(9), 0);
            app.view.session.invent(Vec::new(), b.build(), Duration::ZERO);
            app.view.session.read(std::path::Path::new("X:"));
            // builds of one's own offer no update
            let release = rust_bausteine::update::Program { version: "1.0.0", ..crate::update::WINDOW };
            app.update = rust_bausteine::update::Updater::new(release);
            (app.set.update.off, app.set.update.found) = (false, "99.0.0".into());
            app.note = "Eine ziemlich lange Nachricht ".repeat(9);
            for (menu, entries) in &menus {
                let all = shown(&mut app, &ctx, size, Vec::new());
                assert!(all.iter().any(|b| b.0.contains("Update 99.0.0")), "{all:?}");
                let open = shown(&mut app, &ctx, size, click(&all, menu));
                assert!(open.iter().all(|b| b.2.x0 >= -0.5 && b.2.x1 <= size.x as f64 + 0.5), "{size}: {open:?}");
                for entry in entries {
                    assert!(open.iter().any(|b| b.0.contains(entry)), "{menu}, {entry}: {open:?}");
                }
                shown(&mut app, &ctx, size, click(&open, menu));
            }
            // and they do what they say
            for (menu, entry) in [("Ansicht", "Dunkel"), ("Ansicht", "Freier Speicher"), ("Hilfe", "Über Platzwart")] {
                let all = shown(&mut app, &ctx, size, Vec::new());
                let open = shown(&mut app, &ctx, size, click(&all, menu));
                shown(&mut app, &ctx, size, click(&open, entry));
            }
            assert!(app.set.theme == "dark" && app.view.settings.free && app.update.is_open());
        }
    }

    #[test]
    fn a_message_is_read_and_closed() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, None);
        let size = vec2(720.0, 460.0);
        let text = "Zeile\n".repeat(90);
        app.message = Some(crate::app::Message { title: "Titel".into(), text, bad: true });
        ctx.enable_accesskit();
        let all = shown(&mut app, &ctx, size, Vec::new());
        assert!(all.iter().any(|b| b.0 == "OK" && b.2.y1 < size.y as f64), "{all:?}");
        shown(&mut app, &ctx, size, click(&all, "OK"));
        assert!(app.message.is_none());
    }
}

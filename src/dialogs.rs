//! The windows in front: confirm deleting, messages, about the program, updates.

use crate::app::{Act, App, Dialog, NAME, News};
use crate::look::{bytes, count, files, icon, icons, pal, t, title};
use crate::tree::Tree;
use crate::update::{self, REPO, VERSION};
use eframe::egui::{self, Color32, Key, RichText, Ui, vec2};

/// Set when the window is done with.
struct Face {
    close: bool,
    /// just opened: the main button takes the keyboard
    fresh: bool,
}

impl Face {
    fn main(&mut self, ui: &mut Ui, text: &str, fill: Color32, ink: Color32) -> bool {
        let r = ui.add(egui::Button::new(RichText::new(text).color(ink)).fill(fill).min_size(vec2(120.0, 32.0)));
        if self.fresh {
            r.request_focus();
        }
        if r.has_focus() {
            ui.painter().rect_stroke(
                r.rect.expand(2.0),
                7.0,
                egui::Stroke::new(1.5, ui.visuals().text_color()),
                egui::StrokeKind::Outside,
            );
        }
        self.close |= r.clicked();
        r.clicked()
    }

    fn ok(&mut self, ui: &mut Ui, text: &str) -> bool {
        let p = pal(ui);
        self.main(ui, text, p.accent, p.on_accent)
    }

    fn other(&mut self, ui: &mut Ui, text: &str) -> bool {
        let r = ui.add(egui::Button::new(text).min_size(vec2(96.0, 32.0)));
        self.close |= r.clicked();
        r.clicked()
    }
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut d) = app.dialog.take() else { return };
    let mut f = Face { close: false, fresh: std::mem::take(&mut app.fresh_dialog) };
    let wide = match d {
        Dialog::Delete { .. } | Dialog::Text { .. } | Dialog::Update(..) => 500.0,
        _ => 460.0,
    };
    let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(22.0);
    let r = egui::Modal::new(egui::Id::unique("dialog"))
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(110))
        .show(ctx, |ui| {
            ui.set_width(wide);
            match &mut d {
                Dialog::Delete { list, stays, for_good } => confirm(app, ui, &mut f, list, stays, *for_good),
                Dialog::Text { title: head, lines, bad } => message(ui, &mut f, head, lines, *bad),
                Dialog::About => about(app, ui, &mut f),
                Dialog::Update(version, news) => fresh_version(app, ui, &mut f, version, news),
                Dialog::Versions(all) => versions(app, ui, &mut f, all),
                Dialog::Installing => {
                    ui.label(title(t("Die Version wird installiert", "The version is being installed"), 20.0));
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t(
                            "Bitte einen Moment warten, das Programm startet gleich neu.",
                            "Please wait a moment, the program starts again soon.",
                        ));
                    });
                }
            }
        });
    let waits = matches!(d, Dialog::Installing);
    if !(f.close || r.should_close() && !waits) && app.dialog.is_none() {
        app.dialog = Some(d);
    }
}

fn buttons(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(12.0);
    ui.horizontal(add);
}

fn confirm(app: &mut App, ui: &mut Ui, f: &mut Face, list: &[u32], stays: &[(String, &'static str)], for_good: bool) {
    let Some(tree) = app.tree.clone() else { return f.close = true };
    let p = pal(ui);
    let (mut sum, mut n) = (0, 0);
    for &i in list {
        let x = tree.node(i);
        (sum, n) = (sum + x.alloc, n + x.files as u64 + !x.is_dir() as u64);
    }
    ui.horizontal(|ui| {
        let (sign, color) = if for_good { (icon::WARNING, p.danger) } else { (icon::BIN, p.accent) };
        ui.label(RichText::new(sign).font(icons(24.0)).color(color));
        ui.label(title(
            if for_good {
                t("Endgültig löschen?", "Delete for good?")
            } else {
                t("In den Papierkorb verschieben?", "Move to the recycle bin?")
            },
            20.0,
        ));
    });
    ui.add_space(4.0);
    ui.label(title(format!("{} · {}", bytes(sum), files(n)), 15.0));
    what_goes(ui, &tree, list);
    for (path, why) in stays.iter().take(5) {
        ui.label(RichText::new(format!("{} {path}. {why}", t("Bleibt stehen:", "Stays:"))).color(p.warn));
    }
    if for_good {
        ui.label(RichText::new(t("Das lässt sich nicht rückgängig machen.", "This cannot be undone.")).color(p.danger));
    } else {
        let mut never = !app.set.ask_bin;
        ui.checkbox(&mut never, t("Beim Papierkorb nicht mehr nachfragen", "Do not ask again for the recycle bin"));
        app.set.ask_bin = !never;
    }
    buttons(ui, |ui| {
        if yes_or_no(ui, f, for_good) {
            app.save();
            app.delete(ui.ctx(), list.to_vec(), for_good);
        }
    });
}

fn what_goes(ui: &mut Ui, tree: &Tree, list: &[u32]) {
    egui::Frame::new().fill(ui.visuals().extreme_bg_color).corner_radius(6.0).inner_margin(10.0).show(ui, |ui| {
        egui::ScrollArea::vertical().max_height(180.0).auto_shrink([false, true]).show(ui, |ui| {
            for &i in list.iter().take(100) {
                ui.horizontal(|ui| path_and_size(ui, &tree.path_of(i).display().to_string(), tree.node(i).alloc));
            }
            if list.len() > 100 {
                ui.label(format!("… {} {}", t("und weitere", "and more:"), count(list.len() as u64 - 100)));
            }
        });
    });
}

fn path_and_size(ui: &mut Ui, path: &str, size: u64) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(RichText::new(bytes(size)).color(pal(ui).weak));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(path).truncate()).on_hover_text(path);
        });
    });
}

/// The buttons below the question. When deleting for good, Enter must not do it at once: "Cancel" has the keyboard.
fn yes_or_no(ui: &mut Ui, f: &mut Face, for_good: bool) -> bool {
    let fresh = f.fresh;
    let go = if for_good {
        f.fresh = false;
        let ink = if ui.visuals().dark_mode { Color32::BLACK } else { Color32::WHITE };
        f.main(ui, t("Endgültig löschen", "Delete for good"), pal(ui).danger, ink)
    } else {
        f.ok(ui, t("In den Papierkorb", "Recycle"))
    };
    let no = ui.add(egui::Button::new(t("Abbrechen", "Cancel")).min_size(vec2(96.0, 32.0)));
    if fresh && for_good {
        no.request_focus();
    }
    f.close |= no.clicked();
    go
}

fn message(ui: &mut Ui, f: &mut Face, head: &str, lines: &[String], bad: bool) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        let (sign, color) = if bad { (icon::WARNING, p.warn) } else { (icon::INFO, p.accent) };
        ui.label(RichText::new(sign).font(icons(22.0)).color(color));
        ui.add(egui::Label::new(title(head, 19.0)).wrap());
    });
    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
        for l in lines.iter().take(200) {
            ui.add(egui::Label::new(l).wrap().selectable(true));
        }
    });
    buttons(ui, |ui| _ = f.ok(ui, "OK"));
}

fn about(app: &mut App, ui: &mut Ui, f: &mut Face) {
    ui.horizontal(|ui| {
        ui.image((app.icon.id(), vec2(64.0, 64.0)));
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.add_space(6.0);
            ui.label(title(NAME, 25.0));
            ui.label(format!("Version {VERSION}"));
        });
    });
    ui.add_space(6.0);
    ui.label(t(
        "Findet die größten Dateien und Ordner und räumt sie weg.",
        "Finds the largest files and folders and clears them away.",
    ));
    ui.add_space(4.0);
    egui::Grid::new("about").num_columns(2).spacing([20.0, 6.0]).show(ui, |ui| {
        for (what, text, url) in [
            (t("Entwickelt von", "Made by"), "DcBexter", "https://github.com/DcBexter".to_string()),
            (t("Quelltext", "Source code"), REPO, REPO.to_string()),
            (t("Fehler melden", "Report a bug"), t("Auf GitHub", "On GitHub"), format!("{REPO}/issues")),
            (
                t("Bibliotheken", "Libraries"),
                t("Lizenztexte herunterladen", "Download the licence texts"),
                format!("{REPO}/releases/download/v{VERSION}/LIZENZEN.txt"),
            ),
        ] {
            ui.label(what);
            if ui.link(text).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            ui.end_row();
        }
        ui.label(t("Lizenz", "Licence"));
        ui.label("MIT, Open Source");
        ui.end_row();
    });
    ui.add_space(4.0);
    ui.label(t(
        "Jeder darf das Programm kostenlos benutzen, verändern und weitergeben. Es gibt keine Gewähr.",
        "Everyone may use, change and pass on the program free of charge. There is no warranty.",
    ));
    ui.collapsing(t("Lizenztext anzeigen", "Show the licence text"), |ui| {
        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| ui.label(include_str!("../LICENSE")));
    });
    let mut looks = !app.set.no_update_look;
    if ui
        .checkbox(
            &mut looks,
            t(
                "Beim Start nach Updates suchen (höchstens alle 6 Stunden)",
                "Look for updates at start (every 6 hours at most)",
            ),
        )
        .changed()
    {
        app.set.no_update_look = !looks;
        app.save();
    }
    buttons(ui, |ui| {
        f.ok(ui, t("Schließen", "Close"));
        ui.add_enabled_ui(!app.net_busy, |ui| {
            if f.other(ui, t("Nach Updates suchen", "Look for updates")) {
                app.acts.push(Act::LookForUpdate);
            }
            if f.other(ui, t("Andere Version …", "Another version …")) {
                app.acts.push(Act::Versions);
            }
        });
    });
}

fn fresh_version(app: &mut App, ui: &mut Ui, f: &mut Face, version: &str, news: &News) {
    ui.label(title(format!("Version {version} {}", t("ist da", "is here")), 20.0));
    ui.label(format!("{} {VERSION}.", t("Installiert ist Version", "Installed is version")));
    egui::Frame::new().fill(ui.visuals().extreme_bg_color).corner_radius(6.0).inner_margin(12.0).show(ui, |ui| {
        egui::ScrollArea::vertical().max_height(230.0).auto_shrink([false, true]).show(ui, |ui| what_is_new(ui, news));
    });
    ui.label(t(
        "Das Programm lädt die neue Version und startet dann von selbst neu. Alle Einstellungen bleiben erhalten.",
        "The program loads the new version and then starts again by itself. All settings are kept.",
    ));
    buttons(ui, |ui| {
        if f.ok(ui, t("Jetzt installieren", "Install now")) {
            app.acts.push(Act::Install(version.into()));
        }
        f.other(ui, t("Später", "Later"));
        if matches!(news, News::None(_)) && f.other(ui, t("Auf GitHub ansehen", "Look on GitHub")) {
            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{REPO}/releases")));
        }
    });
}

fn what_is_new(ui: &mut Ui, news: &News) {
    let News::There(all) = news else {
        ui.weak(if let News::None(why) = news {
            why
        } else {
            t("Neuerungen werden geladen …", "Loading what is new …")
        });
        return;
    };
    for r in all {
        if !r.notes.starts_with('#') {
            ui.label(title(format!("{} {}", t("Neu in", "New in"), r.version), 15.0));
        }
        notes(ui, &r.notes);
    }
}

/// Headings, points and paragraphs of a release text, without its signs.
fn notes(ui: &mut Ui, text: &str) {
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let plain = line.replace("**", "").replace('`', "");
        if let Some(h) = plain.strip_prefix('#') {
            ui.label(title(h.trim_start_matches('#').trim(), 15.0));
        } else if let Some(point) = plain.strip_prefix("- ").or_else(|| plain.strip_prefix("* ")) {
            ui.add(egui::Label::new(format!("•  {point}")).wrap());
        } else {
            ui.add(egui::Label::new(plain).wrap());
        }
    }
}

fn versions(app: &mut App, ui: &mut Ui, f: &mut Face, all: &[update::Release]) {
    ui.label(title(t("Andere Version installieren", "Install another version"), 20.0));
    ui.label(t(
        "Macht eine neue Version Probleme, lässt sich hier eine frühere installieren. Alle Einstellungen bleiben erhalten.",
        "If a new version causes trouble, an earlier one can be installed here. All settings are kept.",
    ));
    ui.add_space(6.0);
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        egui::Grid::new("versions").num_columns(3).striped(true).spacing([32.0, 8.0]).show(ui, |ui| {
            for r in all {
                ui.label(title(&r.version, 14.0));
                ui.label(&r.date);
                if r.version == VERSION {
                    ui.label(t("ist installiert", "is installed"));
                } else if f.other(ui, t("Installieren", "Install")) {
                    app.acts.push(Act::Install(r.version.clone()));
                }
                ui.end_row();
            }
        });
    });
    buttons(ui, |ui| _ = f.ok(ui, t("Abbrechen", "Cancel")));
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        f.close = true;
    }
}

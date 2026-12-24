//! The windows in front: confirm deleting and messages. Those about the program and for updates are in `update`.

use crate::app::{App, Dialog};
use crate::look::{bytes, count, files, icon, icons, pal, t, title};
use crate::tree::Tree;
use eframe::egui::{self, Color32, RichText, Ui, vec2};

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
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut d) = app.dialog.take() else { return };
    let mut f = Face { close: false, fresh: std::mem::take(&mut app.fresh_dialog) };
    let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(22.0);
    let r = egui::Modal::new(egui::Id::unique("dialog"))
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(110))
        .show(ctx, |ui| {
            ui.set_width(500.0);
            match &mut d {
                Dialog::Delete { list, stays, for_good } => confirm(app, ui, &mut f, list, stays, *for_good),
                Dialog::Text { title: head, lines, bad } => message(ui, &mut f, head, lines, *bad),
            }
        });
    if !(f.close || r.should_close()) && app.dialog.is_none() {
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

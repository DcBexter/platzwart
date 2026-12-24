//! The windows in front: confirm deleting and messages. Those about the program and for updates are in `update`.

use crate::app::{App, Dialog};
use crate::look::{bytes, count, files, icon, pal, t, title};
use crate::tree::Tree;
use eframe::egui::{self, Response, RichText, Ui};

/// Set when the window is done with.
struct Face {
    close: bool,
    /// just opened: the main button takes the keyboard
    fresh: bool,
}

impl Face {
    /// A button that closes the window; `first` has the keyboard when it opens.
    fn closes(&mut self, r: Response, first: bool) -> bool {
        if self.fresh && first {
            r.request_focus();
        }
        self.close |= r.clicked();
        r.clicked()
    }
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut d) = app.dialog.take() else { return };
    let mut f = Face { close: false, fresh: std::mem::take(&mut app.fresh_dialog) };
    let head = match &d {
        Dialog::Delete { for_good: true, .. } => {
            format!("{}  {}", icon::WARNING, t("Endgültig löschen?", "Delete for good?"))
        }
        Dialog::Delete { .. } => {
            format!("{}  {}", icon::TRASH, t("In den Papierkorb verschieben?", "Move to the recycle bin?"))
        }
        Dialog::Text { title, bad, .. } => format!("{}  {title}", if *bad { icon::WARNING } else { icon::INFO }),
    };
    let r = rust_bausteine::look::dialog(ctx, &head, 500.0, |ui| match &mut d {
        Dialog::Delete { list, stays, for_good } => confirm(app, ui, &mut f, list, stays, *for_good),
        Dialog::Text { lines, .. } => message(ui, &mut f, lines),
    });
    if !(f.close || r.should_close()) && app.dialog.is_none() {
        app.dialog = Some(d);
    }
}

fn confirm(app: &mut App, ui: &mut Ui, f: &mut Face, list: &[u32], stays: &[(String, &'static str)], for_good: bool) {
    let Some(tree) = app.tree.clone() else { return f.close = true };
    let p = pal(ui);
    let (mut sum, mut n) = (0, 0);
    for &i in list {
        let x = tree.node(i);
        (sum, n) = (sum + x.alloc, n + x.files as u64 + !x.is_dir() as u64);
    }
    ui.label(title(format!("{} · {}", bytes(sum), files(n)), 14.0));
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
    rust_bausteine::look::buttons(ui, |ui| {
        if yes_or_no(ui, f, for_good) {
            app.save();
            app.delete(ui.ctx(), list.to_vec(), for_good);
        }
    });
}

fn what_goes(ui: &mut Ui, tree: &Tree, list: &[u32]) {
    rust_bausteine::look::card(ui, |ui| {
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
    let go = if for_good {
        rust_bausteine::look::danger_button(ui, t("Endgültig löschen", "Delete for good"))
    } else {
        rust_bausteine::look::main_button(ui, t("In den Papierkorb", "Recycle"))
    };
    let go = f.closes(go, !for_good);
    let no = rust_bausteine::look::button(ui, t("Abbrechen", "Cancel"));
    f.closes(no, for_good);
    go
}

fn message(ui: &mut Ui, f: &mut Face, lines: &[String]) {
    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
        for l in lines.iter().take(200) {
            ui.add(egui::Label::new(l).wrap().selectable(true));
        }
    });
    rust_bausteine::look::buttons(ui, |ui| {
        let ok = rust_bausteine::look::main_button(ui, "OK");
        f.closes(ok, true)
    });
}

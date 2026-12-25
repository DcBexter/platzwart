//! The windows in front: confirm deleting and messages. Those about the program and for updates are in `update`.

use crate::app::{App, Dialog};
use crate::look::{bytes, count, files, icon, pal, t, title};
use crate::tree::Tree;
use crate::view::width;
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
    // each that stays takes its room from the list, or the buttons would not be seen in a small window
    what_goes(ui, &tree, list, 180.0 - 26.0 * stays.len().min(5) as f32);
    for (path, why) in stays.iter().take(5) {
        let room = ui.available_width();
        let end = end_of(path, |end| width(ui, end) <= room);
        let text = format!("{} {end}. {why}", t("Bleibt stehen:", "Stays:"));
        ui.label(RichText::new(text).color(p.warn)).on_hover_text(path);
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

fn what_goes(ui: &mut Ui, tree: &Tree, list: &[u32], high: f32) {
    rust_bausteine::look::card(ui, |ui| {
        let part = egui::ScrollArea::vertical().max_height(high).min_scrolled_height(0.0);
        part.auto_shrink([false, true]).show(ui, |ui| {
            for &i in list.iter().take(100) {
                ui.horizontal(|ui| path_and_size(ui, &tree.path_of(i).display().to_string(), tree.node(i).alloc));
            }
            if list.len() > 100 {
                ui.label(format!("… {} {}", t("und weitere", "and more:"), count(list.len() as u64 - 100)));
            }
        });
    });
}

/// The path without as many folders at its beginning as it takes to fit. The name always stays.
fn end_of(path: &str, fits: impl Fn(&str) -> bool) -> String {
    let ends: Vec<String> =
        path.match_indices(std::path::is_separator).map(|(at, _)| format!("…{}", &path[at..])).collect();
    if ends.is_empty() || fits(path) {
        return path.into();
    }
    ends[ends.partition_point(|end| !fits(end)).min(ends.len() - 1)].clone()
}

fn path_and_size(ui: &mut Ui, path: &str, size: u64) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(RichText::new(bytes(size)).color(pal(ui).weak));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let room = ui.available_width();
            let end = end_of(path, |end| width(ui, end) <= room);
            // a name that is too long goes on in the next line
            ui.add(egui::Label::new(end).wrap()).on_hover_text(path);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{Node, Part, tests::w};
    use std::sync::Arc;

    #[test]
    fn folders_give_way_to_the_name() {
        let end = |path: &str, most| end_of(path, |end| end.chars().count() <= most);
        assert_eq!(end("/ab/cd/ef", 9), "/ab/cd/ef");
        assert_eq!([8, 6, 3, 1].map(|most| end("/ab/cd/ef", most)), ["…/cd/ef", "…/ef", "…/ef", "…/ef"]);
        assert_eq!(end("abcdef", 3), "abcdef");
    }

    /// Of what cannot be undone the names must be seen.
    #[test]
    fn the_question_shows_all_names() {
        let names =
            ["Rechnung.pdf".to_string(), "Urlaub 2026.jpg".into(), format!("{}Ende.txt", "Ein Name ".repeat(24))];
        let mut part = Part::default();
        part.nodes.push(Node { flags: crate::tree::DIR, ..Default::default() });
        for name in &names {
            part.add(&w(name), Node { size: 5, alloc: 5, ..Default::default() });
        }
        let ctx = egui::Context::default();
        rust_bausteine::look::set_up(&ctx, rust_bausteine::look::Density::Normal);
        let mut app = App::new(&ctx, None, Some("x".into()), None);
        app.tree = Some(Arc::new(Tree::build(part, 0, format!("X:{}", "/Ein ziemlich langer Ordnername".repeat(12)))));
        app.dialog(Dialog::Delete { list: vec![1, 2, 3], stays: Vec::new(), for_good: true });
        let size = egui::vec2(720.0, 460.0);
        crate::view::tests::texts(&mut app, &ctx, size);
        let all = crate::view::tests::texts(&mut app, &ctx, size);
        for name in &names {
            let row = all.iter().find(|t| t.0.starts_with('…') && t.0.ends_with(&**name));
            assert!(row.is_some_and(|t| t.1.x < 610.0), "{name}: {all:?}");
        }
    }

    #[test]
    fn the_buttons_stay_in_view() {
        let mut part = Part::default();
        part.nodes.push(Node { flags: crate::tree::DIR, ..Default::default() });
        for i in 0..20 {
            part.add(&w(&format!("Datei {i}")), Node { size: 5, alloc: 5, ..Default::default() });
        }
        let ctx = egui::Context::default();
        rust_bausteine::look::set_up(&ctx, rust_bausteine::look::Density::Normal);
        let mut app = App::new(&ctx, None, Some("x".into()), None);
        app.tree = Some(Arc::new(Tree::build(part, 0, "X:".into())));
        let folders = "/Ein ziemlich langer Ordnername".repeat(12);
        let stays =
            (0..5).map(|i| (format!("X:{folders}/Bleibt {i}"), "Windows oder installierte Programme brauchen es."));
        app.dialog(Dialog::Delete { list: (1..21).collect(), stays: stays.collect(), for_good: true });
        let size = egui::vec2(720.0, 460.0);
        crate::view::tests::texts(&mut app, &ctx, size);
        let all = crate::view::tests::texts(&mut app, &ctx, size);
        for shown in ["Bleibt 0. W", "Bleibt 4. W", "Abbrechen"] {
            assert!(all.iter().any(|t| t.0.contains(shown) && t.1.y < size.y - 10.0), "{shown}: {all:?}");
        }
    }
}

//! Colours and fonts, and by way of `text` language and numbers.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, RichText, Stroke, Theme};
use std::sync::Arc;

pub use crate::text::*;

/// The colours of the file types, in the order of how much they take up. The last one is for all the others.
pub const TYPES: [Color32; 13] = [
    Color32::from_rgb(59, 130, 246),
    Color32::from_rgb(249, 146, 44),
    Color32::from_rgb(38, 186, 98),
    Color32::from_rgb(168, 96, 247),
    Color32::from_rgb(236, 72, 100),
    Color32::from_rgb(20, 184, 176),
    Color32::from_rgb(232, 190, 32),
    Color32::from_rgb(230, 90, 190),
    Color32::from_rgb(132, 190, 40),
    Color32::from_rgb(96, 110, 240),
    Color32::from_rgb(190, 120, 70),
    Color32::from_rgb(80, 190, 230),
    Color32::from_rgb(130, 136, 148),
];

/// What egui has no place for in its own style.
pub struct Pal {
    pub accent: Color32,
    pub on_accent: Color32,
    pub weak: Color32,
    pub line: Color32,
    pub card: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub bar: Color32,
    pub danger: Color32,
    pub warn: Color32,
}

const DARK: Pal = Pal {
    accent: Color32::from_rgb(76, 160, 255),
    on_accent: Color32::from_rgb(6, 20, 38),
    weak: Color32::from_rgb(160, 164, 172),
    line: Color32::from_rgb(54, 56, 62),
    card: Color32::from_rgb(41, 43, 48),
    hover: Color32::from_rgb(48, 51, 57),
    selected: Color32::from_rgb(34, 68, 110),
    bar: Color32::from_rgb(58, 104, 160),
    danger: Color32::from_rgb(255, 110, 104),
    warn: Color32::from_rgb(250, 190, 80),
};

const LIGHT: Pal = Pal {
    accent: Color32::from_rgb(0, 95, 184),
    on_accent: Color32::WHITE,
    weak: Color32::from_rgb(92, 96, 104),
    line: Color32::from_rgb(222, 224, 228),
    card: Color32::from_rgb(255, 255, 255),
    hover: Color32::from_rgb(234, 238, 243),
    selected: Color32::from_rgb(204, 226, 248),
    bar: Color32::from_rgb(166, 205, 243),
    danger: Color32::from_rgb(190, 30, 30),
    warn: Color32::from_rgb(150, 90, 0),
};

pub fn pal(ui: &egui::Ui) -> &'static Pal {
    if ui.visuals().dark_mode { &DARK } else { &LIGHT }
}

/// Icons of the font that comes with Windows (Segoe Fluent Icons, in Windows 10 Segoe MDL2 Assets). For Linux,
/// `packaging/symbole.ttf` has those of Phosphor in the same places; a new one must be put in there first.
pub mod icon {
    pub const FOLDER: char = '\u{E8B7}';
    pub const FOLDER_OPEN: char = '\u{E838}';
    pub const DRIVE: char = '\u{EDA2}';
    pub const REFRESH: char = '\u{E72C}';
    pub const STOP: char = '\u{E711}';
    pub const BIN: char = '\u{E74D}';
    pub const SHRED: char = '\u{E75C}';
    pub const OPEN: char = '\u{E8E5}';
    pub const COPY: char = '\u{E8C8}';
    pub const INFO: char = '\u{E946}';
    pub const ZOOM_IN: char = '\u{E8A3}';
    pub const ZOOM_OUT: char = '\u{E71F}';
    pub const SEARCH: char = '\u{E721}';
    pub const SHIELD: char = '\u{EA18}';
    pub const RIGHT: char = '\u{E76C}';
    pub const DOWN: char = '\u{E70D}';
    pub const UP: char = '\u{E70E}';
    pub const WARNING: char = '\u{E7BA}';
    pub const LINK: char = '\u{E71B}';
    pub const LOCK: char = '\u{E72E}';
    pub const HOME: char = '\u{E80F}';
}

pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn title(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(bold(size))
}

pub fn set_up(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let usual = fonts.families[&FontFamily::Proportional].clone();
    for name in ["text", "bold", "icons"] {
        let mut list = usual.clone();
        if let Some(data) = crate::sys::font(name) {
            fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(data)));
            list.insert(0, name.into());
        }
        let family = if name == "text" { FontFamily::Proportional } else { FontFamily::Name(name.into()) };
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
    style(
        ctx,
        Theme::Dark,
        &DARK,
        Color32::from_rgb(30, 31, 35),
        Color32::from_rgb(24, 25, 28),
        Color32::from_gray(232),
    );
    style(ctx, Theme::Light, &LIGHT, Color32::from_rgb(245, 246, 248), Color32::WHITE, Color32::from_gray(26));
}

fn style(ctx: &egui::Context, theme: Theme, p: &'static Pal, back: Color32, field: Color32, text: Color32) {
    ctx.style_mut_of(theme, |s| {
        use egui::TextStyle::*;
        for (style, size) in [(Body, 14.0), (Button, 14.0), (Small, 12.0), (Heading, 20.0)] {
            s.text_styles.insert(style, FontId::proportional(size));
        }
        s.spacing.button_padding = egui::vec2(12.0, 5.0);
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.interact_size.y = 26.0;
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.35;
        let v = &mut s.visuals;
        (v.panel_fill, v.window_fill, v.extreme_bg_color, v.faint_bg_color) = (back, p.card, field, p.hover);
        v.window_stroke = Stroke::new(1.0, p.line);
        v.hyperlink_color = p.accent;
        v.selection.bg_fill = p.selected;
        v.selection.stroke = Stroke::new(1.0, text);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        let w = &mut v.widgets;
        for (w, fill, line) in [
            (&mut w.noninteractive, back, p.line),
            (&mut w.inactive, p.card, p.line),
            (&mut w.hovered, p.hover, p.accent),
            (&mut w.active, p.selected, p.accent),
            (&mut w.open, p.hover, p.line),
        ] {
            (w.bg_fill, w.weak_bg_fill, w.expansion) = (fill, fill, 0.0);
            w.bg_stroke = Stroke::new(1.0, line);
            w.fg_stroke = Stroke::new(1.0, text);
            w.corner_radius = CornerRadius::same(5);
        }
        // an empty checkbox must be seen on a card as well
        w.inactive.bg_fill = field;
        w.inactive.bg_stroke.color = p.weak.gamma_multiply(0.55);
    });
}

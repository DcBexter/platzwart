//! Colours of the file types and, by way of `rust_bausteine::look`, those of all programs; by way of `text` language and numbers.

use eframe::egui::{Color32, FontId, RichText, Ui};

pub use crate::text::*;
pub use rust_bausteine::look::{
    BandButton, Pal, bold, context_menu, icon, menu_bar, menu_button, menu_check, menu_radio, pal, step,
};

/// The colours of the file types, in the order of how much they take up. The last one is for all the others.
// look: they tell the tiles of the map apart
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

/// Behind the number of a share, as far as it reaches.
pub fn share_color(ui: &Ui) -> Color32 {
    // look: a chart, and the number on it must stay readable
    if ui.visuals().dark_mode { Color32::from_rgb(58, 104, 160) } else { Color32::from_rgb(166, 205, 243) }
}

/// The signs are in every font. They have more air around them than letters.
pub fn icons(size: f32) -> FontId {
    FontId::proportional(size * 1.15)
}

pub fn title(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(bold(size))
}

#[cfg(test)]
#[test]
fn distances_and_colours_are_shared() {
    rust_bausteine::look::check::sources(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
}

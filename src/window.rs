//! Starts the window.

use crate::{app, sys};
use eframe::egui;
use rust_bausteine::space::text::t;
use rust_bausteine::space::{map, scan};
use std::path::PathBuf;
use std::time::Instant;

/// Reads a drive or folder without a window and writes what it found, and how fast, into a file.
fn measure(path: &str, file: &str) -> std::io::Result<()> {
    let since = Instant::now();
    let text = match scan::scan(&scan::tidy(path), scan::is_admin(), &Default::default()) {
        Ok(found) => {
            let (took, tree) = (since.elapsed().as_millis(), found.tree);
            let n = tree.node(tree.root);
            let look = map::Look {
                colors: vec![Default::default(); tree.exts.len()],
                only: None,
                head: 16.0,
                back: Default::default(),
                frame: Default::default(),
                free: 0,
            };
            let since = Instant::now();
            map::draw(&tree, tree.root, [1900, 600], &look);
            let map = since.elapsed().as_millis();
            let way = if found.by_table { "Table" } else { "Folders" };
            let sums = format!("files {} folders {} size {} allocated {}", n.files, n.dirs, n.size, n.alloc);
            let why = found.note.map(|why| format!(" ({why})")).unwrap_or_default();
            format!("{path} {way}{why} {took} ms, map {map} ms, {sums}\n")
        }
        Err(e) => format!("{path} {e}\n"),
    };
    use std::io::Write;
    std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(text.as_bytes())
}

/// Whether `platzwart` on Linux means the program for the terminal. In Windows the setup sees to that, see `platzwart-launcher.rs`.
#[cfg(not(windows))]
fn is_for_terminal(args: &[String], terminal: bool, desktop: bool) -> bool {
    const WINDOW: [&str; 5] = ["--window", "--scan", "--screenshot", "--show", "--measure"];
    let for_window = args.iter().any(|a| WINDOW.contains(&&**a));
    !for_window && (terminal || !desktop || args.iter().any(|a| a.starts_with('-')))
}

/// Goes on as the program beside this one that is for the terminal. Comes back only when there is none.
#[cfg(not(windows))]
fn become_terminal_program() {
    use std::os::unix::process::CommandExt;
    if let Ok(exe) = std::env::current_exe() {
        let _ =
            std::process::Command::new(exe.with_file_name("platzwart-cli")).args(std::env::args_os().skip(1)).exec();
    }
}

pub fn main() -> eframe::Result {
    #[cfg(windows)]
    sys::only_system_libraries();
    let mut args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into()).collect();
    #[cfg(not(windows))]
    {
        use std::io::{IsTerminal, stderr, stdin, stdout};
        let terminal = stdin().is_terminal() || stdout().is_terminal() || stderr().is_terminal();
        let desktop = crate::is_set("DISPLAY") || crate::is_set("WAYLAND_DISPLAY");
        if is_for_terminal(&args, terminal, desktop) {
            become_terminal_program();
        }
    }
    args.retain(|a| a != "--window");
    let after = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    if let (Some(path), Some(file)) = (after("--measure"), after("--to")) {
        let ok = measure(&path, &file).is_ok();
        std::process::exit(!ok as i32);
    }
    let shot = after("--screenshot").map(PathBuf::from);
    // a folder dropped onto the program comes without a name
    let path = after("--scan").or_else(|| args.first().filter(|a| !a.starts_with("--")).cloned());
    let icon = app::icon_image();
    let icon =
        egui::IconData { width: icon.width() as u32, height: icon.height() as u32, rgba: icon.as_raw().to_vec() };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(app::NAME)
        // the name of the .desktop file, from which Linux takes the icon
        .with_app_id("platzwart")
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([720.0, 460.0])
        .with_icon(icon);
    if shot.is_some() {
        viewport = viewport.with_active(false).with_window_level(egui::WindowLevel::AlwaysOnBottom);
    }
    let show = after("--show");
    // the settings say it too, but only once there is a window
    crate::set_german(sys::german());
    let app: eframe::AppCreator = Box::new(move |cc| {
        rust_bausteine::look::set_up(&cc.egui_ctx, rust_bausteine::look::Density::Normal);
        let app = app::App::new(&cc.egui_ctx, path, shot, show);
        Ok(Box::new(app))
    });
    let options = || eframe::NativeOptions { centered: true, viewport: viewport.clone(), ..Default::default() };
    let run = rust_bausteine::window::run(app::NAME, options, app);
    if let Err(e) = &run {
        // without a console the error would stay unseen
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(t("Platzwart startet nicht", "Platzwart does not start"))
            .set_description(e.to_string())
            .show();
    }
    run
}

#[cfg(all(test, not(windows)))]
mod tests {
    #[test]
    fn terminal_or_window() {
        let ask = |s: &str, terminal, desktop| {
            super::is_for_terminal(&s.split_whitespace().map(str::to_string).collect::<Vec<_>>(), terminal, desktop)
        };
        // typed, over SSH, in a script
        assert!(
            ask("", true, true) && ask("/home", true, true) && ask("/home", false, false) && ask("-l /", false, true)
        );
        // from the menu or the file manager, or asked for
        assert!(!ask("", false, true) && !ask("/home", false, true) && !ask("--window /home", true, true));
        assert!(!ask("--scan /usr --screenshot a.png", true, false));
    }
}

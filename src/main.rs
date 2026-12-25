#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod clean;
mod dialogs;
mod dups;
mod look;
#[cfg(windows)]
mod mft;
mod scan;
#[cfg_attr(windows, path = "sys_windows.rs")]
#[cfg_attr(not(windows), path = "sys_linux.rs")]
mod sys;
mod text;
mod tree;
mod treemap;
mod update;
mod view;
#[cfg_attr(windows, path = "walk_windows.rs")]
#[cfg_attr(not(windows), path = "walk_linux.rs")]
mod walk;

use eframe::egui;
use std::path::PathBuf;

/// Reads a drive or folder without a window and writes what it found, and how fast, into a file.
fn measure(path: &str, file: &str) -> std::io::Result<()> {
    let since = std::time::Instant::now();
    let p = scan::Progress::default();
    let text = match scan::scan(path, sys::is_admin(), &p) {
        Ok((t, way)) => {
            let took = since.elapsed().as_millis();
            let n = t.node(t.root);
            let look = treemap::Look {
                colors: &[],
                only: None,
                head: 16.0,
                back: Default::default(),
                frame: Default::default(),
                free: 0,
            };
            let since = std::time::Instant::now();
            treemap::draw(&t, t.root, 1900, 600, &look);
            let map = since.elapsed().as_millis();
            format!(
                "{path} {way:?} {took} ms, map {map} ms, files {} folders {} size {} allocated {}\n",
                n.files, n.dirs, n.size, n.alloc
            )
        }
        Err(e) => format!("{path} {e}\n"),
    };
    use std::io::Write;
    std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(text.as_bytes())
}

/// Whether `platzwart` on Linux means the program for the terminal. In Windows the setup sees to that, see `launcher.rs`.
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

/// Gives the title bar the colours of the program before the window shows: set later, Windows may keep it half dark.
fn title_bar(cc: &eframe::CreationContext<'_>) {
    use winit::window::Theme;
    let theme = match cc.egui_ctx.options(|o| o.theme_preference) {
        egui::ThemePreference::Dark => Some(Theme::Dark),
        egui::ThemePreference::Light => Some(Theme::Light),
        egui::ThemePreference::System => None,
    };
    if let Some(window) = cc.winit_window() {
        window.set_theme(theme);
    }
}

fn main() -> eframe::Result {
    #[cfg(windows)]
    sys::only_system_libraries();
    let mut args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into()).collect();
    #[cfg(not(windows))]
    {
        use std::io::{IsTerminal, stderr, stdin, stdout};
        let terminal = stdin().is_terminal() || stdout().is_terminal() || stderr().is_terminal();
        let desktop = ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()));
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
    let mut app: Option<eframe::AppCreator> = Some(Box::new(move |cc| {
        rust_bausteine::look::set_up(&cc.egui_ctx, rust_bausteine::look::Density::Normal);
        let app = app::App::new(&cc.egui_ctx, path, shot, show);
        title_bar(cc);
        Ok(Box::new(app))
    }));
    let mut open = |renderer| {
        let options =
            eframe::NativeOptions { centered: true, viewport: viewport.clone(), renderer, ..Default::default() };
        eframe::run_native(app::NAME, options, Box::new(|cc| app.take().ok_or("opened once")?(cc)))
    };
    let run = open(eframe::Renderer::Glow);
    // without a graphics driver Windows has only OpenGL 1.1, but DirectX 12 in software
    #[cfg(windows)]
    let run = match run {
        Err(eframe::Error::OpenGL(_) | eframe::Error::Glutin(_) | eframe::Error::NoGlutinConfigs(..)) => {
            open(eframe::Renderer::Wgpu)
        }
        run => run,
    };
    if let Err(e) = &run {
        // without a console the error would stay unseen
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Platzwart startet nicht")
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

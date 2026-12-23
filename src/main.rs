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

fn main() -> eframe::Result {
    #[cfg(windows)]
    sys::only_system_libraries();
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into()).collect();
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
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut options = eframe::NativeOptions { centered: true, viewport, ..Default::default() };
    // some Vulkan drivers crash at the start; DirectX 12 belongs to Windows
    #[cfg(windows)]
    if std::env::var_os("WGPU_BACKEND").is_none()
        && let eframe::egui_wgpu::WgpuSetup::CreateNew(new) = &mut options.wgpu_options.wgpu_setup
    {
        new.instance_descriptor.backends = eframe::wgpu::Backends::DX12;
    }
    let show = after("--show");
    let run = eframe::run_native(
        app::NAME,
        options,
        Box::new(move |cc| {
            // only now it is certain that the graphics work; until then the version before is still needed
            update::clean_up();
            look::set_up(&cc.egui_ctx);
            Ok(Box::new(app::App::new(&cc.egui_ctx, path, shot, show)))
        }),
    );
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

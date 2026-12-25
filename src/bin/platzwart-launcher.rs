//! `platzwart` in a Windows terminal. The setup puts this into the folder `bin`, the only one in the PATH: beside
//! `Platzwart.exe` the name would open the window. It only passes everything on, so an update need not replace it.

use std::process::{Command, exit};

fn main() {
    let exe = std::env::current_exe().unwrap_or_default();
    let cli = exe.parent().and_then(|bin| bin.parent()).unwrap_or(&exe).join("platzwart-cli.exe");
    match Command::new(&cli).args(std::env::args_os().skip(1)).status() {
        Ok(end) => exit(end.code().unwrap_or(1)),
        Err(error) => {
            eprintln!("{}: {error}", cli.display());
            exit(1);
        }
    }
}

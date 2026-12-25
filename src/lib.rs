//! The window and the program for the terminal. As both lie in one library, the compiler reports what neither of them
//! needs any more, and each test runs only once. The programs themselves, `main.rs` and `bin`, only start them.

mod app;
mod clean;
pub mod cli;
mod dialogs;
mod dups;
mod look;
#[cfg(windows)]
mod mft;
mod scan;
mod settings;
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
pub mod window;

//! The window and the program for the terminal. As both lie in one library, the compiler reports what neither of them
//! needs any more, and each test runs only once. The programs themselves, `main.rs` and `bin`, only start them.
//!
//! Reading, searching and the lists come from `rust_bausteine::space`. Here is what is done to the files, and what
//! stands around the lists.

mod app;
mod clean;
pub mod cli;
mod settings;
#[cfg_attr(windows, path = "sys_windows.rs")]
#[cfg_attr(not(windows), path = "sys_linux.rs")]
mod sys;
mod update;
mod view;
pub mod window;

/// Whether an environment variable is there and not empty.
fn is_set(variable: &str) -> bool {
    std::env::var_os(variable).is_some_and(|v| !v.is_empty())
}

/// The language of everything the program says.
fn set_german(on: bool) {
    // the tests run side by side and all expect German
    rust_bausteine::space::text::set_german(on || cfg!(test));
}

#[cfg(test)]
#[test]
fn distances_and_colours_are_shared() {
    rust_bausteine::look::check::sources(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
}

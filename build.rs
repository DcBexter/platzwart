fn main() {
    #[cfg(windows)]
    icon();
}

#[cfg(windows)]
fn icon() {
    println!("cargo::rerun-if-changed=packaging/icon.ico");
    println!("cargo::rerun-if-changed=Cargo.toml");
    winresource::WindowsResource::new().set_icon("packaging/icon.ico").compile().expect("program icon");
}

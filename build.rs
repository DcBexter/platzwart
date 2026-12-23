fn main() {
    println!("cargo::rerun-if-changed=packaging/icon.ico");
    println!("cargo::rerun-if-changed=Cargo.toml");
    winresource::WindowsResource::new().set_icon("packaging/icon.ico").compile().expect("program icon");
}

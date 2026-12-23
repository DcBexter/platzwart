fn main() {
    #[cfg(windows)]
    icon();
    // libraries named in the program file come from System32 only, never from the folder of the program
    #[cfg(all(windows, target_env = "msvc"))]
    {
        println!("cargo::rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        // these bring along others, which would still be looked for beside the program before `main`
        println!("cargo::rustc-link-arg-bin=platzwart=/DELAYLOAD:opengl32.dll");
        println!("cargo::rustc-link-arg-bin=platzwart=/DELAYLOAD:dxgi.dll");
        println!("cargo::rustc-link-arg-bin=platzwart=delayimp.lib");
    }
}

#[cfg(windows)]
fn icon() {
    println!("cargo::rerun-if-changed=packaging/icon.ico");
    println!("cargo::rerun-if-changed=Cargo.toml");
    winresource::WindowsResource::new().set_icon("packaging/icon.ico").compile().expect("program icon");
}

//! What Windows shows of `tachy.exe`: its icon in Explorer and in the taskbar, its name
//! and its version. SignPath only signs an `.exe` that has the last two.

fn main() {
    println!("cargo::rerun-if-changed=assets/icons/icon.ico");
    // The system it is built for: `cfg!(windows)` would be the one that builds.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // The two versions are those of Cargo.toml. The names would be the one of the
        // package, in small letters.
        winresource::WindowsResource::new()
            .set("ProductName", "Tachy")
            .set("FileDescription", "Tachy")
            .set_icon("assets/icons/icon.ico")
            .compile()
            .expect("cannot write the icon and the version of the program");
    }
}

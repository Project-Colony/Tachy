#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::process::ExitCode;
use std::time::Instant;
use tachy::{cli, i18n, open};

fn main() -> ExitCode {
    let started = Instant::now();
    // The system's language until the preferences are read: --help uses it.
    i18n::set_locale(i18n::system_locale());

    // Before the log, the preferences and the window, so --version and --help
    // work without a display and leave nothing on the disk.
    if let Some(code) = cli::answer(std::env::args_os().skip(1)) {
        return code;
    }

    choose_renderer();
    // What is left is `tachy` alone, or `tachy toggle`.
    open::hand(std::env::args_os().len() > 1, started)
}

/// Called at the start of main, before any other thread, which is what makes the
/// environment safe to change. A choice of the user is left alone.
fn choose_renderer() {
    let choose = |name: &str, value: &str| {
        if std::env::var_os(name).is_none() {
            // SAFETY: no other thread runs yet.
            unsafe { std::env::set_var(name, value) };
        }
    };
    // The hand is small and has to be there at once. The software renderer
    // starts faster than a graphics driver, and it cannot freeze with one, which
    // happened over other windows on NVIDIA cards.
    if cfg!(target_os = "linux") {
        choose("ICED_BACKEND", "tiny-skia");
    }
    // Through OpenGL, iced leaves out shapes.
    choose("WGPU_BACKEND", "vulkan,metal,dx12");
}

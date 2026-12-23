#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::process::ExitCode;
use std::time::Instant;
use tachy::cli::{self, Window};
use tachy::{i18n, open, tab};

fn main() -> ExitCode {
    let started = Instant::now();
    // The system's language until the preferences are read: --help uses it.
    i18n::set_locale(i18n::system_locale());

    // Before the log, the preferences and the window, so --version and --help
    // work without a display and leave nothing on the disk.
    let window = match cli::answer(std::env::args_os().skip(1)) {
        Ok(code) => return code,
        Err(window) => window,
    };

    choose_renderer();
    match window {
        // `tachy` alone, or `tachy toggle`.
        Window::Hand => open::hand(std::env::args_os().len() > 1, started),
        Window::Tab => tab::show(),
    }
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

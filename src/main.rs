#![cfg_attr(
    all(target_os = "windows", any(feature = "sandbox", not(debug_assertions))),
    windows_subsystem = "windows"
)]

//! Sous Windows, ce programme est l'installateur, `AERO-Setup.exe`. Le navigateur lui-même est
//! `AERO.dll`, chargé par `AERO.exe` (copie de `bootstrap.exe` de CEF).
//!
//! Sans la feature `sandbox`, il lance le navigateur directement : diagnostic seulement. Ailleurs,
//! il ne porte que les tests des modules purs.

#![cfg_attr(feature = "sandbox", allow(dead_code))]

pub mod ai;
pub mod app;
#[cfg(windows)]
pub mod engine;
pub mod import;
pub mod json;
pub mod lang;
pub mod logging;
pub mod navigation;
#[cfg(windows)]
pub mod net;
pub mod pages;
pub mod settings;
mod setup;
pub mod shield;
pub mod ui;
mod update;
pub mod vault;
#[cfg(windows)]
pub mod window;

#[cfg(all(feature = "sandbox", target_os = "windows"))]
fn main() {
    std::process::exit(setup::run());
}

/// Hors Windows, seuls les modules purs et leurs tests sont compilés.
#[cfg(not(windows))]
fn main() -> Result<(), &'static str> {
    Err("AERO runs on Windows (ARM64 and x64). See docs/BUILD_WINDOWS.md.")
}

#[cfg(all(not(feature = "sandbox"), target_os = "windows"))]
fn main() -> Result<(), &'static str> {
    engine::init_cef_api();

    let args = cef::args::Args::new();
    let Some(cmd_line) = args.as_cmd_line() else {
        return Err("The command line could not be read.");
    };

    let code = engine::run_main(args.as_main_args(), &cmd_line, std::ptr::null_mut());
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

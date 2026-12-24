#![cfg_attr(
    all(not(debug_assertions), not(feature = "sandbox"), target_os = "windows"),
    windows_subsystem = "windows"
)]

//! Point d'entrée exécutable de secours / hors-sandbox.
//!
//! En configuration par défaut sous Windows (`feature = "sandbox"`), le navigateur
//! doit être lancé via `AERO.exe` (copie de `bootstrap.exe` de CEF) accompagné de
//! `AERO.dll`. Utilisez les scripts de `scripts/win/`.

pub mod app;
#[cfg(windows)]
pub mod engine;
pub mod logging;
pub mod navigation;
pub mod pages;
pub mod settings;
pub mod ui;
#[cfg(windows)]
pub mod window;

#[cfg(all(feature = "sandbox", target_os = "windows"))]
fn main() -> Result<(), &'static str> {
    Err(
        "Le mode sandbox sous Windows requiert bootstrap.exe renommé en AERO.exe \
         avec AERO.dll à côté. Utilisez scripts/win/build-arm64.ps1 puis scripts/win/run-arm64.ps1.",
    )
}

/// Hors Windows, seuls les modules purs et leurs tests sont compilés.
#[cfg(not(windows))]
fn main() -> Result<(), &'static str> {
    Err("AERO cible Windows (ARM64 et x64). Voir docs/BUILD_WINDOWS.md.")
}

#[cfg(all(not(feature = "sandbox"), target_os = "windows"))]
fn main() -> Result<(), &'static str> {
    engine::init_cef_api();

    let args = cef::args::Args::new();
    let Some(cmd_line) = args.as_cmd_line() else {
        return Err("Impossible d'analyser les arguments de la ligne de commande.");
    };

    let code = engine::run_main(args.as_main_args(), &cmd_line, std::ptr::null_mut());
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

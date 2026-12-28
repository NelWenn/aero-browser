//! Point d'entrée bibliothèque (`cdylib`) d'AERO.
//!
//! Sous Windows, lorsque la feature `sandbox` est active (configuration par défaut),
//! `bootstrap.exe` (fourni par CEF et renommé en `AERO.exe`) charge `AERO.dll`
//! et appelle la fonction exportée `RunWinMain`.

// Hors Windows, seuls les tests utilisent les modules purs.
#![cfg_attr(not(windows), allow(dead_code))]

mod ai;
mod app;
#[cfg(windows)]
mod engine;
mod import;
mod json;
mod lang;
mod logging;
mod navigation;
#[cfg(windows)]
mod net;
mod pages;
mod settings;
mod shield;
mod ui;
mod update;
mod vault;
#[cfg(windows)]
mod window;

#[cfg(all(target_os = "windows", feature = "sandbox"))]
mod win_entry {
    use cef::{MainArgs, args::Args, sys};

    /// Point d'entrée invoqué par `bootstrap.exe` en mode sandbox Windows.
    ///
    /// # Safety
    /// Doit uniquement être appelé par le chargeur CEF (`bootstrap.exe`) avec un
    /// `instance` Windows valide et un pointeur `sandbox_info` initialisé pour
    /// la durée de l'appel.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn RunWinMain(
        instance: sys::HINSTANCE,
        _command_line: *const u8,
        _command_show: i32,
        sandbox_info: *mut u8,
    ) -> i32 {
        crate::engine::init_cef_api();

        let main_args = MainArgs { instance };
        let args = Args::from(main_args);
        let Some(cmd_line) = args.as_cmd_line() else {
            return 1;
        };

        crate::engine::run_main(args.as_main_args(), &cmd_line, sandbox_info)
    }
}

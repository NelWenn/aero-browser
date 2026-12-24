//! AERO Browser — prototypes techniques de l'étape 0.
//!
//! Package isolé (`prototypes/step0`) : aucune modification du moteur de
//! navigation ni de la coque de l'application racine. Le binaire packagé suit
//! le même modèle sandbox que AERO (bootstrap.exe + cdylib `RunWinMain`).

#[cfg(target_os = "windows")]
pub mod bench_mode;
#[cfg(target_os = "windows")]
pub mod bridge_mode;
#[cfg(target_os = "windows")]
pub mod cef_common;
#[cfg(target_os = "windows")]
pub mod d2d_sys;
#[cfg(target_os = "windows")]
pub mod d2d_win;
#[cfg(target_os = "windows")]
pub mod icons;
#[cfg(target_os = "windows")]
pub mod icons_mode;
#[cfg(target_os = "windows")]
pub mod render_mode;
#[cfg(target_os = "windows")]
pub mod shell_mode;
#[cfg(target_os = "windows")]
pub mod util;

#[cfg(all(target_os = "windows", feature = "sandbox"))]
mod win_entry {
    use cef::{args::Args, sys, MainArgs};

    /// Point d'entrée invoqué par `bootstrap.exe` (copie renommée AERO-STEP0.exe).
    ///
    /// # Safety
    /// Appelé uniquement par le chargeur CEF avec un `instance` Windows valide et
    /// un pointeur `sandbox_info` initialisé pour la durée de l'appel.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn RunWinMain(
        instance: sys::HINSTANCE,
        _command_line: *const u8,
        _command_show: i32,
        sandbox_info: *mut u8,
    ) -> i32 {
        cef::api_hash(sys::CEF_API_VERSION_LAST, 0);
        let main_args = MainArgs { instance };
        let args = Args::from(main_args);
        let Some(cmd_line) = args.as_cmd_line() else {
            return 1;
        };
        crate::dispatch_win(args.as_main_args(), &cmd_line, sandbox_info)
    }
}

#[cfg(all(target_os = "windows", not(feature = "sandbox")))]
pub fn run_from_exe() -> i32 {
    cef::api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
    let args = cef::args::Args::new();
    let Some(cmd_line) = args.as_cmd_line() else {
        eprintln!("AERO-STEP0: impossible d'analyser la ligne de commande");
        return 1;
    };
    dispatch_win(args.as_main_args(), &cmd_line, std::ptr::null_mut())
}

#[cfg(target_os = "windows")]
fn mode_arg() -> String {
    util::arg_value("mode").unwrap_or_else(|| "render".to_string())
}

#[cfg(target_os = "windows")]
fn dispatch_win(
    main_args: &cef::MainArgs,
    _cmd_line: &cef::CommandLine,
    sandbox_info: *mut u8,
) -> i32 {
    // Sous-processus Chromium : ne jamais dépendre de `--mode` (non transmis).
    if std::env::args().any(|a| a.starts_with("--type=")) {
        return cef_common::run_subprocess(main_args, sandbox_info);
    }
    let mode = mode_arg();
    match mode.as_str() {
        "render" => render_mode::run(),
        "icons" => icons_mode::run(),
        "shell" | "bridge" | "bench" => {
            let options = cef_common::Options::from_args();
            cef_common::run(options, main_args, sandbox_info)
        }
        other => {
            eprintln!("AERO-STEP0: mode inconnu '{other}' (render|icons|shell|bridge|bench)");
            2
        }
    }
}

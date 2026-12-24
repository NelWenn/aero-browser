#![cfg_attr(
    all(not(debug_assertions), not(feature = "sandbox"), target_os = "windows"),
    windows_subsystem = "windows"
)]

//! Point d'entrée exécutable de secours (hors sandbox). En mode sandbox,
//! utiliser `AERO-STEP0.exe` (copie de bootstrap.exe) + `AERO-STEP0.dll`.

#[cfg(all(feature = "sandbox", target_os = "windows"))]
fn main() -> Result<(), &'static str> {
    Err(
        "Le mode sandbox requiert bootstrap.exe renommé en AERO-STEP0.exe avec AERO-STEP0.dll. \
         Utilisez scripts\\win\\step0-build.ps1 puis scripts\\win\\step0-run.ps1.",
    )
}

#[cfg(not(all(feature = "sandbox", target_os = "windows")))]
fn main() {
    let code = aero_step0::run_from_exe();
    if code != 0 {
        std::process::exit(code);
    }
}

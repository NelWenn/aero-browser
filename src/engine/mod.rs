//! Cycle de vie du moteur Chromium via CEF (`cef-rs`).
//!
//! Principes de sécurité et d'architecture :
//! - Conserve l'architecture multi-processus Chromium (browser, renderer, GPU, utility).
//! - Sandbox activé par défaut (`feature = "sandbox"`).
//! - Initialisation et arrêt propres sur le thread principal.

use std::time::Instant;

use cef::*;

use crate::app::controller;
use crate::app::prefs::Prefs;
use crate::lang;
use crate::logging;
use crate::settings::{AeroSettings, LOCALES, private_folder};
use crate::{log_debug, log_error, log_info};

pub mod app;
pub mod chatgpt;
pub mod downloads;
pub mod forms;
pub mod guard;
pub mod handler;
pub mod profile;
pub mod scheme;
pub mod tabs;

/// Initialise la version de l'API CEF attendue par les bindings compilés.
pub fn init_cef_api() {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
}

/// Exécute un processus Chromium (sous-processus ou processus navigateur principal).
///
/// Retourne `0` en cas d'exécution réussie, ou un code non nul en cas d'erreur.
pub fn run_main(main_args: &MainArgs, cmd_line: &CommandLine, sandbox_info: *mut u8) -> i32 {
    let type_switch = CefString::from("type");
    let is_browser_process = cmd_line.has_switch(Some(&type_switch)) != 1;

    // Laisse CEF exécuter immédiatement les sous-processus (renderer, GPU, utility, etc.).
    // Tous doivent connaître le schéma `aero://`, donc recevoir une application CEF.
    let mut subprocess_app = app::AeroApp::new(None);
    let exit_code = execute_process(Some(main_args), Some(&mut subprocess_app), sandbox_info);
    if !is_browser_process {
        return exit_code.max(0);
    }

    let [demo, private] =
        ["demo", "private"].map(|name| cmd_line.has_switch(Some(&CefString::from(name))) == 1);
    let aero_settings = AeroSettings::load(app::url_switch(cmd_line), demo, private);
    // Le plus tôt possible : la première page en a besoin.
    guard::load(!private, Prefs::load(&aero_settings.shell_file).options.ads);

    // Journal applicatif : ouvert uniquement dans le processus navigateur principal. Une fenêtre
    // privée n'en tient pas : il nomme les sites.
    let log_level = match private {
        true => logging::Level::Error,
        false => logging::init(&aero_settings.app_log_file, &aero_settings.log_dir),
    };
    let startup_time = Instant::now();
    let debug_logging = log_level == logging::Level::Debug;
    // Une panique dans un rappel de CEF arrête le processus : sans cette trace, rien ne le dirait.
    std::panic::set_hook(Box::new(|info| {
        let at = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()));
        log_error!("panic", at = at.unwrap_or_default());
    }));

    log_info!(
        "session_start",
        version = env!("CARGO_PKG_VERSION"),
        arch = crate::settings::target_arch_label(),
        sandbox = crate::settings::is_sandbox_enabled(),
        log_level = logging::level_label(log_level),
        initial_url = match &aero_settings.initial_url {
            Some(url) => logging::sanitize_url(url),
            None => "newtab".to_string(),
        }
    );
    // Avant le premier texte. Les Paramètres la changent ensuite sans redémarrer.
    let wanted = Prefs::load(&aero_settings.shell_file).options;
    lang::choose(wanted.language, crate::window::util::french());
    let locale = LOCALES[usize::from(lang::french())];
    // Les sites, eux, restent dans les langues de l'utilisateur.
    let mut languages = crate::window::util::languages();
    if languages.is_empty() {
        languages.push_str(locale);
    }
    log_debug!(
        "settings_loaded",
        profile_dir_present = aero_settings.root_cache_path.is_dir(),
        locale = locale,
        accept_language = languages.as_str()
    );

    if exit_code != -1 {
        log_error!("main_process_unexpected_exit", code = exit_code);
        eprintln!("AERO: unexpected exit code from the main process: {exit_code}");
        log_info!(
            "session_stop",
            code = exit_code,
            reason = "main_process_unexpected_exit",
            duration_ms = startup_time.elapsed().as_millis()
        );
        return exit_code;
    }

    let mut cef_app = app::AeroApp::new(Some(aero_settings.clone()));

    // En mode DEBUG applicatif, le journal CEF passe aussi en INFO.
    let cef_log_severity = if private {
        LogSeverity::DISABLE
    } else if debug_logging {
        LogSeverity::INFO
    } else {
        LogSeverity::WARNING
    };
    log_info!(
        "cef_init_start",
        cef_log_level = if debug_logging { "info" } else { "warning" }
    );

    // Gardé jusqu'à la fin : il dit aux autres AERO que ce dossier est pris.
    let claim = profile::prepare(&aero_settings, wanted.history);
    let settings = Settings {
        no_sandbox: (!crate::settings::is_sandbox_enabled()) as _,
        root_cache_path: CefString::from(aero_settings.root_cache_path.to_string_lossy().as_ref()),
        log_file: CefString::from(aero_settings.log_file.to_string_lossy().as_ref()),
        log_severity: cef_log_severity,
        // Un raccourci modifié (`--no-sandbox`, `--disable-web-security`…) affaiblirait AERO sans
        // que rien ne le montre : aucun commutateur Chromium n'est accepté.
        command_line_args_disabled: 1,
        locale: CefString::from(locale),
        accept_language_list: CefString::from(languages.as_str()),
        ..Default::default()
    };

    let initialized = initialize(
        Some(main_args),
        Some(&settings),
        Some(&mut cef_app),
        sandbox_info,
    );
    if initialized != 1 {
        // Après un CefInitialize() en échec, CEF n'autorise que CefGetExitCode() :
        // aucun CefShutdown() ni autre appel CEF ne doit suivre.
        let cef_exit_code = get_exit_code();
        if cef_exit_code
            == sys::cef_resultcode_t::CEF_RESULT_CODE_NORMAL_EXIT_PROCESS_NOTIFIED as i32
        {
            // Seconde instance : CEF a transmis la relance à la première instance.
            log_info!("instance_already_running", cef_exit_code = cef_exit_code);
            log_info!(
                "session_stop",
                code = 0,
                reason = "already_running",
                duration_ms = startup_time.elapsed().as_millis()
            );
            return 0;
        }
        log_error!(
            "cef_init_failed",
            result = initialized,
            cef_exit_code = cef_exit_code
        );
        eprintln!("AERO: CEF could not start.");
        log_info!(
            "session_stop",
            code = 1,
            reason = "cef_init_failed",
            duration_ms = startup_time.elapsed().as_millis()
        );
        return 1;
    }
    log_info!("cef_init_ok");

    // Boucle de messages Win32 gérée par CEF (reçoit aussi les événements des HWND natifs).
    log_info!("message_loop_enter");
    run_message_loop();
    log_info!("message_loop_exit");

    // Toute référence CEF doit être libérée avant `CefShutdown()`. Dans le flux normal la
    // coque s'est déjà détachée ; il ne reste une fenêtre qu'après un arrêt anticipé.
    let leftover_window = controller::detach();

    // Arrêt ordonné du moteur et de tous ses sous-processus.
    let shutdown_start = Instant::now();
    log_info!("shutdown_start");
    shutdown();
    log_info!(
        "shutdown_done",
        duration_ms = shutdown_start.elapsed().as_millis()
    );

    controller::destroy_leftover(leftover_window);
    if private {
        profile::sweep(&aero_settings.root_cache_path);
    }
    drop(claim);
    // Un installateur ne remplace pas un programme ouvert : la fenêtre privée passe d'abord.
    if !private && profile::Claim::take(&private_folder()).is_some() {
        crate::update::fetch::install();
    }
    log_info!(
        "session_stop",
        code = 0,
        duration_ms = startup_time.elapsed().as_millis()
    );
    0
}

//! Application CEF (`CefApp`) : schéma interne, démarrage de la coque, seconde instance.

use cef::*;

use crate::app::controller;
use crate::app::prefs::Prefs;
use crate::app::state::{Event, Flight};
use crate::navigation::{Engine, file_url, normalize_user_input};
use crate::settings::AeroSettings;
use crate::{log_error, log_info};

use super::forms::AeroRenderHandler;
use super::profile;
use super::scheme::{self, Pages};

// `settings` est absent dans les sous-processus, qui n'ont besoin que du schéma.
wrap_app! {
    pub struct AeroApp {
        settings: Option<AeroSettings>,
    }

    impl App {
        fn on_before_command_line_processing(
            &self,
            process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            // `Settings` écarte tous les commutateurs reçus. Une seconde instance transmet cette
            // ligne à la première, qui a besoin de l'adresse demandée.
            let url = self.settings.as_ref().and_then(|s| s.initial_url.as_deref());
            let browser_process = process_type.is_none_or(|t| t.to_string().is_empty());
            let Some(line) = command_line.filter(|_| browser_process) else {
                return;
            };
            let set = |name: &str, value: &str| {
                let [name, value] = [name, value].map(CefString::from);
                line.append_switch_with_value(Some(&name), Some(&value));
            };
            // CEF a déjà rempli ces deux listes, que Chromium ne lit qu'une fois : AERO complète.
            let add = |name: &str, ours: &str| {
                let theirs = line.switch_value(Some(&CefString::from(name)));
                let theirs = CefString::from(&theirs).to_string();
                let comma = if theirs.is_empty() { "" } else { "," };
                set(name, &format!("{theirs}{comma}{ours}"));
            };
            let file = self.settings.as_ref().map(|s| &s.shell_file);
            let options = file.map(|f| Prefs::load(f).options).unwrap_or_default();
            // Barres de défilement fines posées sur la page, comme sur macOS, et de la couleur de
            // cette page plutôt que de celle de Windows. Puis « ne vendez pas mes données », dit aux
            // sites (Global Privacy Control).
            add("enable-features", "OverlayScrollbar,GlobalPrivacyControlApi,UniversalOptOutSettings");
            // La page du moteur de recherche ne garde pas un processus après sa fermeture. FedCm est la
            // bulle « Continuer en tant que… » de Google sur les sites : CEF 158 plante en l'ouvrant
            // (chromiumembedded/cef#4373). Sans elle, les sites montrent leur bouton habituel.
            add(
                "disable-features",
                "RootScrollbarFollowsBrowserTheme,KeepDefaultSearchEngineRendererAlive,FedCm",
            );
            // Une adresse tapée sans `https://` s'ouvre quand même en `http://` si le site ne répond pas.
            add("disable-features", "HttpsUpgradesTypedSchemelessNavigationNoTimeoutFallback");
            // Chromium ouvre d'avance une connexion à Google, même quand on cherche ailleurs.
            if options.engine != Engine::Google {
                add("disable-features", "PreconnectToSearch");
            }
            // Chromium notait à part, hors du profil, chaque page visitée et son titre. Ce journal et le
            // service qui le lit partent ensemble : sans lui, ce service arrête AERO sur un profil neuf.
            add("disable-features", "SegmentationPlatform,SegmentationPlatformUkmEngine");
            if self.settings.as_ref().is_some_and(|s| s.private) {
                // Ni les touches de lecture de Windows, qui afficheraient le titre de la page, ni
                // connexion automatique avec le compte Windows, ni dessins gardés sur le disque.
                add("disable-features", "HardwareMediaKeyHandling");
                set("auth-server-allowlist", "none.invalid");
                set("disable-gpu-shader-disk-cache", "");
            }
            if let Some(url) = url {
                set("url", url);
            }
            // La page affichée a toujours tout Chromium (ADR-050) : ni mémoire graphique, ni moteur
            // JavaScript, ni animation, ni tampon vidéo bridés. Glide n'économise que sur les pages
            // quittées : celle d'avant se recharge au lieu d'attendre en mémoire.
            if options.flight == Flight::Glide {
                set("disable-back-forward-cache", "");
                // Un processus vide que Chromium garde d'avance pour le prochain site (17 Mo).
                add("disable-features", "SpareRendererForSitePerProcess");
            }
        }

        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            scheme::register(registrar);
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(AeroRenderHandler::new())
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            self.settings.clone().map(AeroBrowserProcessHandler::new)
        }
    }
}

/// Adresse demandée : valeur de `--url`, ou le lien ou le fichier que Windows fait ouvrir.
pub fn url_switch(command_line: &CommandLine) -> Option<String> {
    let value = command_line.switch_value(Some(&CefString::from("url")));
    let value = Some(CefString::from(&value).to_string()).filter(|url| !url.trim().is_empty());
    value.or_else(|| {
        let mut list = CefStringList::new();
        command_line.arguments(Some(&mut list));
        let first = list.into_iter().next()?;
        let path = std::path::Path::new(&first);
        Some(match path.is_absolute() && path.is_file() {
            true => file_url(&first),
            false => first,
        })
    })
}

wrap_browser_process_handler! {
    struct AeroBrowserProcessHandler {
        settings: AeroSettings,
    }

    impl BrowserProcessHandler {
        fn on_already_running_app_relaunch(
            &self,
            command_line: Option<&mut CommandLine>,
            _current_directory: Option<&CefString>,
        ) -> i32 {
            // Ne jamais journaliser la ligne de commande : elle peut contenir une URL
            // sensible. Renvoyer 1 évite la fenêtre Chrome par défaut.
            log_info!("instance_relaunch_received");
            let url = command_line.and_then(|line| url_switch(line)).and_then(|url| normalize_user_input(&url));
            if let Some(app) = controller::app() {
                app.post(Event::Relaunched(url));
            }
            1
        }

        fn on_context_initialized(&self) {
            debug_assert_ne!(currently_on(ThreadId::UI), 0);
            log_info!("context_initialized");
            let pages = Pages::default();
            // Une fenêtre privée sans contexte à elle écrirait sur le disque : elle ne s'ouvre pas.
            let started = profile::open(self.settings.private, pages.clone())
                .ok_or("CEF could not create the browsing context.")
                .and_then(|context| controller::start(&self.settings, pages, context));
            if let Err(reason) = started {
                log_error!("window_create_failed", error = reason);
                controller::abort(reason);
            }
        }
    }
}

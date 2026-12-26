//! Application CEF (`CefApp`) : schéma interne, démarrage de la coque, seconde instance.

use cef::*;

use crate::app::controller;
use crate::app::prefs::Prefs;
use crate::app::state::{Event, Flight};
use crate::navigation::{file_url, normalize_user_input};
use crate::settings::AeroSettings;
use crate::{log_error, log_info};

use super::forms::AeroRenderHandler;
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
            // Barres de défilement fines posées sur la page, comme sur macOS, et de la couleur de
            // cette page plutôt que de celle de Windows.
            set("enable-features", "OverlayScrollbar");
            // La page du moteur de recherche ne garde pas un processus après sa fermeture. FedCm est la
            // bulle « Continuer en tant que… » de Google sur les sites : CEF 158 plante en l'ouvrant
            // (chromiumembedded/cef#4373). Sans elle, les sites montrent leur bouton habituel.
            set(
                "disable-features",
                "RootScrollbarFollowsBrowserTheme,KeepDefaultSearchEngineRendererAlive,FedCm",
            );
            if let Some(url) = url {
                set("url", url);
            }
            // Lue ici aussi : Chromium ne prend ces réglages qu'à son démarrage.
            let file = self.settings.as_ref().map(|s| &s.shell_file);
            let glide = file.is_some_and(|f| Prefs::load(f).options.flight == Flight::Glide);
            // Ce qu'une vidéo garde d'avance et de passé, au lieu de 150 Mo.
            let video = if glide { "30" } else { "50" };
            set("mse-video-buffer-size-limit-mb", video);
            if glide {
                // Le mode des petites machines : moins de caches, aucun processus d'avance.
                set("enable-low-end-device-mode", "");
                // Ce mode peint en 16 nuances par couleur : les dégradés et les ombres s'y tachent.
                set("disable-rgba-4444-textures", "");
                // La page précédente se recharge au lieu d'attendre en mémoire.
                set("disable-back-forward-cache", "");
                set("force-prefers-reduced-motion", "");
                // V8 compile moins et plus compact ; ses compilateurs restent.
                set("js-flags", "--optimize-for-size");
                // Tuiles des pages gardées par la carte graphique.
                set("force-gpu-mem-available-mb", "128");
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
            scheme::install(pages.clone());
            if let Err(reason) = controller::start(&self.settings, pages) {
                log_error!("window_create_failed", error = reason);
                controller::abort(reason);
            }
        }
    }
}

//! Le bloqueur, côté Chromium (ADR-049) : tout ce qu'une page demande passe par ici.
//!
//! `Guard` répond sur le thread réseau de CEF, des centaines de fois par page : il ne touche ni au
//! modèle ni au disque. `cover` cache ensuite, dans la page, la place laissée vide.
// ponytail: ni WebSocket ni WebTransport, que CEF ne montre pas ici ; aucun navigateur fondé sur CEF ne
// les filtre sans extension.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError, RwLock};

use cef::*;

use crate::logging::span;
use crate::navigation::is_web;
use crate::settings::default_local_data_dir;
use crate::shield::{CACHE, Danger, FOLDER, Rules, Shield, Verdict, untagged};
use crate::{log_info, log_warn};

use super::scheme::stand_in;

/// Du navigateur vers la page : ce qu'elle doit cacher. Et retour : les noms qu'elle donne à ses
/// éléments.
pub const HIDE: &str = "aero.hide";
pub const NAMES: &str = "aero.names";
/// Plus longue liste de noms acceptée d'une page, en octets.
const MAX_NAMES: usize = 256 * 1024;

/// Petite liste, prête en un instant : la première page demandée peut l'attendre.
static DANGER: LazyLock<Option<Danger>> = LazyLock::new(|| Danger::load(&lists()));
static SHIELD: OnceLock<Option<Shield>> = OnceLock::new();
/// Garder sur le disque les listes préparées. Faux dans une fenêtre privée.
static KEEP: AtomicBool = AtomicBool::new(false);
static RULES: RwLock<Rules> = RwLock::new(Rules::NONE);
/// Demandes arrêtées depuis l'arrivée de la page, par navigateur.
static STOPPED: Mutex<BTreeMap<i32, u32>> = Mutex::new(BTreeMap::new());

fn lists() -> PathBuf {
    std::env::current_exe()
        .unwrap_or_default()
        .with_file_name(FOLDER)
}

/// Prépare les moteurs sur un autre thread. Les quelques publicités d'ici là passent.
pub fn load(keep: bool, ads: bool) {
    KEEP.store(keep, Relaxed);
    std::thread::spawn(move || {
        if DANGER.is_none() {
            log_warn!("danger_missing");
        }
        if ads {
            arm();
        }
    });
}

/// Une douzaine de mégaoctets, que ne paie pas qui a arrêté le bloqueur.
fn arm() {
    SHIELD.get_or_init(|| {
        let _span = span("shield");
        let shield = Shield::load(
            &lists(),
            &default_local_data_dir().join(CACHE),
            KEEP.load(Relaxed),
        );
        match &shield {
            Some(_) => log_info!("shield_ready"),
            None => log_warn!("shield_missing"),
        }
        shield
    });
}

fn shield() -> Option<&'static Shield> {
    SHIELD.get()?.as_ref()
}

pub fn follow(rules: Rules) {
    if rules.ads && SHIELD.get().is_none() {
        std::thread::spawn(arm);
    }
    *RULES.write().unwrap_or_else(PoisonError::into_inner) = rules;
}

fn rules() -> std::sync::RwLockReadGuard<'static, Rules> {
    RULES.read().unwrap_or_else(PoisonError::into_inner)
}

/// Ce site est connu pour voler ou tromper, et personne n'a choisi de l'ouvrir quand même.
pub fn refuses(url: &str) -> bool {
    let rules = rules();
    let warns = |danger: &Danger| danger.knows(url) && !rules.accepts(url, danger);
    rules.danger && DANGER.as_ref().is_some_and(warns)
}

/// Une fenêtre publicitaire, ouverte par la page `from`.
pub fn stops_popup(url: &str, from: &str) -> bool {
    let rules = rules();
    let judged = |shield: &Shield| shield.judge(url, from, "popup", "GET") != Verdict::Pass;
    rules.ads && !rules.spares(from) && shield().is_some_and(judged)
}

/// Demandes arrêtées depuis l'arrivée de la page.
pub fn count(browser: &Browser) -> u32 {
    let stopped = STOPPED.lock().unwrap_or_else(PoisonError::into_inner);
    stopped
        .get(&browser.identifier())
        .copied()
        .unwrap_or_default()
}

/// Une autre page arrive dans ce navigateur, ou il se ferme.
pub fn forget(browser: &Browser) {
    let mut stopped = STOPPED.lock().unwrap_or_else(PoisonError::into_inner);
    stopped.remove(&browser.identifier());
}

fn address(frame: &Frame) -> String {
    CefString::from(&frame.url()).to_string()
}

/// Ce que la page demande, comme le disent les listes.
fn kind(kind: ResourceType) -> &'static str {
    match kind {
        ResourceType::SUB_FRAME => "sub_frame",
        ResourceType::STYLESHEET => "stylesheet",
        ResourceType::SCRIPT => "script",
        ResourceType::IMAGE | ResourceType::FAVICON => "image",
        ResourceType::FONT_RESOURCE => "font",
        ResourceType::OBJECT => "object",
        ResourceType::MEDIA => "media",
        ResourceType::XHR => "xmlhttprequest",
        ResourceType::PING => "ping",
        ResourceType::CSP_REPORT => "csp_report",
        _ => "other",
    }
}

wrap_request_context_handler! {
    pub struct Guard;

    impl RequestContextHandler {
        /// Rien : la demande suit son cours.
        fn resource_request_handler(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            is_navigation: i32,
            _is_download: i32,
            request_initiator: Option<&CefString>,
            disable_default_handling: Option<&mut i32>,
        ) -> Option<ResourceRequestHandler> {
            let request = request?;
            let rules = rules();
            let url = CefString::from(&request.url()).to_string();
            if !(rules.ads || rules.danger) || !is_web(&url) {
                return None;
            }
            let (of, method) = (request.resource_type(), CefString::from(&request.method()).to_string());
            if of == ResourceType::MAIN_FRAME {
                let clean = untagged(&url).filter(|_| rules.ads && method == "GET" && !rules.spares(&url))?;
                return Some(Detour::new(Act::Open(clean)));
            }
            let main = browser.as_ref().and_then(|b| b.main_frame()).map(|f| address(&f));
            let main = main.unwrap_or_default();
            // Un document sans origine à lui (`about:blank`, cadre isolé) répond pour sa page.
            let said = [request_initiator.map(CefString::to_string), frame.map(|f| address(f))];
            let source = said.into_iter().flatten().chain([main.clone()]).find(|url| is_web(url))?;
            // Un site ouvert malgré l'avertissement garde ce qu'il demande.
            let harms = |danger: &Danger| danger.sends(&url, &source, kind(of));
            let verdict = if rules.danger && !rules.risks(&main) && DANGER.as_ref().is_some_and(harms) {
                Verdict::Block
            } else if !rules.ads || rules.spares(&main) || rules.spares(&source) {
                Verdict::Pass
            } else {
                shield()?.judge(&url, &source, kind(of), &method)
            };
            if verdict == Verdict::Pass {
                return None;
            }
            if let Some(browser) = browser {
                let mut stopped = STOPPED.lock().unwrap_or_else(PoisonError::into_inner);
                *stopped.entry(browser.identifier()).or_default() += 1;
            }
            match verdict {
                Verdict::Stand(mime, body) => Some(Detour::new(Act::Stand(mime, body))),
                // Un cadre abandonné reste vide, au lieu de montrer une page d'erreur.
                _ if is_navigation != 0 => Some(Detour::new(Act::Cancel)),
                _ => {
                    if let Some(refused) = disable_default_handling {
                        *refused = 1;
                    }
                    None
                }
            }
        }
    }
}

#[derive(Clone)]
enum Act {
    Cancel,
    /// La même page, sans ce qui suivait la personne.
    Open(String),
    /// Ce contenu sans effet : son type, puis ses octets.
    Stand(String, Vec<u8>),
}

wrap_resource_request_handler! {
    struct Detour {
        act: Act,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            match (&self.act, request) {
                (Act::Cancel, _) => return ReturnValue::CANCEL,
                // Appelé de nouveau pour l'adresse nettoyée : elle ne change plus.
                (Act::Open(clean), Some(request)) => request.set_url(Some(&CefString::from(clean.as_str()))),
                _ => {}
            }
            ReturnValue::CONTINUE
        }

        fn resource_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            match &self.act {
                Act::Stand(mime, body) => Some(stand_in(mime, body)),
                _ => None,
            }
        }
    }
}

/// Un document arrive : lui dit ce qu'il doit cacher, avant qu'il ne se dessine.
pub fn cover(browser: &Browser, frame: &Frame) {
    let (url, rules) = (address(frame), rules());
    let main = browser
        .main_frame()
        .map(|f| address(&f))
        .unwrap_or_default();
    if rules.ads && is_web(&url) && !rules.spares(&main) {
        if let Some(shield) = shield() {
            hide(frame, &shield.hidden(&url), true);
        }
    }
}

/// `watch` : le document doit dire ensuite les noms qu'il donne à ses éléments.
fn hide(frame: &Frame, selectors: &[String], watch: bool) {
    let message = process_message_create(Some(&CefString::from(HIDE)));
    if let Some((mut message, list)) = message.and_then(|m| m.argument_list().map(|l| (m, l))) {
        list.set_string(0, Some(&CefString::from(selectors.join("\n").as_str())));
        list.set_bool(1, watch.into());
        frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
    }
}

/// Les noms qu'un document donne à ses éléments : certains sont ceux d'une publicité. Faux si ce
/// message n'est pas pour le bloqueur.
pub fn named(frame: &Frame, message: &ProcessMessage) -> bool {
    if CefString::from(&message.name()).to_string() != NAMES {
        return false;
    }
    let names = message.argument_list().map(|list| list.string(0));
    let names = names
        .map(|names| CefString::from(&names).to_string())
        .unwrap_or_default();
    if let Some(shield) = shield().filter(|_| names.len() <= MAX_NAMES) {
        let found = shield.hidden_names(&address(frame), &names);
        if !found.is_empty() {
            hide(frame, &found, false);
        }
    }
    true
}

//! Profil de Chromium : ce qu'il garde sur le disque, et le contexte où s'ouvrent les pages
//! (ADR-047, ADR-048).

use std::fs;
use std::path::Path;
use std::ptr;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use cef::*;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;

use crate::app::state::{Erase, Options};
use crate::settings::{AeroSettings, private_folder};
use crate::shield::Rules;
use crate::window::util::wide;
use crate::{log_error, log_info, log_warn};

use super::guard::{self, Guard};
use super::scheme::{self, Pages};

/// À côté des préférences : ce que le prochain démarrage doit effacer (`Erase`).
const ERASE_FILE: &str = "erase";
/// Le profil que Chromium tient dans son dossier.
const PROFILE: &str = "Default";
/// Ce que Chromium note des pages visitées, en plus de l'historique d'AERO.
const RECORDS: [&str; 7] = [
    "History",
    "Top Sites",
    "Favicons",
    "Visited Links",
    "Shortcuts",
    "Network Action Predictor",
    "DIPS",
];

/// Ce qu'il en notait à part, à côté du profil, avant qu'AERO ne l'en empêche.
const PAST_RECORD: &str = "segmentation_platform";

/// Un dossier de Chromium que personne d'autre n'ouvre, tant que ceci existe. AERO garde le sien
/// jusqu'à la fin de son processus, où Windows le libère.
pub struct Claim(HANDLE);

impl Claim {
    /// Rien si un AERO tient déjà ce dossier.
    pub fn take(root: &Path) -> Option<Self> {
        // Windows refuse les barres obliques inverses dans ce nom.
        let path = root.to_string_lossy().to_lowercase().replace('\\', "/");
        let name = wide(&format!("Local\\AERO {path}"));
        // SAFETY: nom terminé par zéro ; l'erreur est lue juste après l'appel.
        let (mutex, error) = unsafe {
            let mutex = CreateMutexW(ptr::null(), 0, name.as_ptr());
            (mutex, GetLastError())
        };
        let claim = Self(mutex);
        (!mutex.is_null() && error != ERROR_ALREADY_EXISTS).then_some(claim)
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        // SAFETY: poignée de cette structure, fermée une fois.
        unsafe { CloseHandle(self.0) };
    }
}

// SAFETY: une poignée de Windows ne dépend pas du thread qui l'a ouverte.
unsafe impl Send for Claim {}

/// Tenu tant qu'AERO répond à ceux qu'on ouvre après lui.
static OPEN: Mutex<Option<Claim>> = Mutex::new(None);

/// AERO se ferme pour de bon : celui qu'on rouvre attend son tour, au lieu de s'adresser à lui.
pub fn closing() {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner).take();
}

/// Rien si un AERO est déjà ouvert ici : Chromium lui passera la main. S'il se ferme, attend qu'il
/// ait fini : il écrit, ou efface, encore.
fn hold(root: &Path) -> Option<Claim> {
    let open = Claim::take(&root.join("open"))?;
    *OPEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(open);
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(10) {
        if let Some(folder) = Claim::take(root) {
            return Some(folder);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// Avant que Chromium n'ouvre son profil : efface ce qui a été demandé, et tout ce qu'une fenêtre
/// privée aurait laissé. À garder jusqu'à la fin ; rien si un autre AERO s'en sert déjà.
pub fn prepare(settings: &AeroSettings, history: bool) -> Option<Claim> {
    let root = &settings.root_cache_path;
    let claim = hold(root)?;
    let private = private_folder();
    if settings.private {
        sweep(&private);
        return Some(claim);
    }
    // La dernière a pu s'arrêter net, et la suivante ne jamais venir.
    if let Some(_held) = Claim::take(&private) {
        sweep(&private);
    }
    let _ = fs::remove_dir_all(root.join(PAST_RECORD));
    let asked = settings.shell_file.with_file_name(ERASE_FILE);
    let order = fs::read_to_string(&asked).unwrap_or_default();
    let profile = root.join(PROFILE);
    if order == Erase::Everything.key() {
        match fs::remove_dir_all(&profile) {
            Err(error) if profile.exists() => {
                log_warn!("erase_failed", kind = format!("{:?}", error.kind()))
            }
            _ => log_info!("erased"),
        }
    } else if !history || order == Erase::History.key() {
        for name in RECORDS {
            for name in [name.to_string(), format!("{name}-journal")] {
                let _ = fs::remove_file(profile.join(name));
            }
        }
    }
    // Un effacement resté en route, sur un fichier tenu par un autre programme, reprend au suivant.
    let done = match order == Erase::Everything.key() {
        true => !profile.exists(),
        false => RECORDS.iter().all(|name| !profile.join(name).exists()),
    };
    if done && asked.exists() {
        let _ = fs::remove_file(&asked);
    }
    Some(claim)
}

/// Vide le dossier d'une fenêtre privée. Un fichier encore tenu attend le prochain passage.
pub fn sweep(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let _ = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
    }
}

/// `prefs` : fichier des préférences, à côté duquel la demande attend.
pub fn erase_later(prefs: &Path, what: Erase) {
    let path = prefs.with_file_name(ERASE_FILE);
    // La plus large des deux demandes l'emporte.
    if what == Erase::History
        && fs::read_to_string(&path).is_ok_and(|order| order == Erase::Everything.key())
    {
        return;
    }
    if fs::write(&path, what.key()).is_err() {
        log_warn!("erase_not_saved");
    }
}

/// Contexte où s'ouvrent toutes les pages, gardé par `Guard`. Celui d'une fenêtre privée vit en
/// mémoire : rien ne s'en écrit sur le disque.
pub fn open(private: bool, pages: Pages) -> Option<RequestContext> {
    let mut guard = Guard::new();
    let context = if private {
        // Sans dossier de cache, il n'a pas de profil à lui sur le disque.
        request_context_create_context(Some(&RequestContextSettings::default()), Some(&mut guard))
    } else {
        request_context_cef_create_context_shared(
            request_context_get_global_context().as_mut(),
            Some(&mut guard),
        )
    }?;
    scheme::install(&context, pages);
    Some(context)
}

/// Oublie tout de suite les connexions aux sites, sans attendre le prochain démarrage.
pub fn sign_out(context: &RequestContext) {
    if let Some(cookies) = context.cookie_manager(None) {
        cookies.delete_cookies(None, None, None);
    }
}

/// Accorde Chromium et le bloqueur aux réglages.
pub fn settle(context: &RequestContext, options: &Options, rules: Rules) {
    // Chromium noterait de son côté ce qu'AERO n'écrit pas : pages, mots de passe, formulaires.
    prefer(context, "history.saving_disabled", !options.history);
    prefer(context, "credentials_enable_service", false);
    prefer(context, "autofill.profile_enabled", false);
    prefer(context, "autofill.credit_card_enabled", false);
    // Sujets, enchères et mesures publicitaires, puis le signal « ne vendez pas mes données ».
    prefer(context, "privacy_sandbox.m1.topics_enabled", false);
    prefer(context, "privacy_sandbox.m1.fledge_enabled", false);
    prefer(context, "privacy_sandbox.m1.ad_measurement_enabled", false);
    prefer(context, "universal_optout.enabled", true);
    // Un site resté en `http://` n'ouvrait plus : Chromium attendait une réponse à une question que CEF
    // ne pose pas. L'essai en `https://` a toujours lieu d'abord, et la barre dit « Non sécurisé ».
    prefer(context, "https_first_balanced_mode_enabled", false);
    // 1 : bloqués partout ; 0 : permis. Leur blocage lance aussi le nettoyage des sites qui
    // s'intercalent entre deux pages pour suivre.
    let cookies = value_create().inspect(|v| _ = v.set_int(options.cookies.into()));
    put(context, "profile.cookie_controls_mode", cookies);
    // Sur les pages de ces sites, tous les cookies sont permis (1). Écrit comme Chromium le garde :
    // les fonctions de CEF ne savent pas dire « n'importe quel site, dans une page de celui-ci ».
    let mut spared = dictionary_value_create();
    for site in &rules.spared {
        let mut allowed =
            dictionary_value_create().inspect(|v| _ = v.set_int(Some(&"setting".into()), 1));
        let page = CefString::from(format!("*,[*.]{site}").as_str());
        spared
            .as_ref()
            .map(|sites| sites.set_dictionary(Some(&page), allowed.as_mut()));
    }
    let spared = value_create().inspect(|v| _ = v.set_dictionary(spared.as_mut()));
    put(
        context,
        "profile.content_settings.exceptions.cookies",
        spared,
    );
    guard::follow(rules);
}

fn prefer(context: &RequestContext, name: &str, on: bool) {
    put(
        context,
        name,
        value_create().inspect(|v| _ = v.set_bool(on.into())),
    );
}

fn put(context: &RequestContext, name: &str, mut value: Option<Value>) {
    // Non vide : CEF refuse l'appel si cette chaîne n'existe pas, ce que donne `default()`.
    let mut error = CefString::from("?");
    if context.set_preference(
        Some(&CefString::from(name)),
        value.as_mut(),
        Some(&mut error),
    ) != 1
    {
        log_error!("preference_refused", name = name, error = error.to_string());
    }
}

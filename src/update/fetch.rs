//! Cherche, télécharge et vérifie une mise à jour, hors du thread de l'interface.
//!
//! L'installateur téléchargé doit avoir la taille et l'empreinte SHA-256 annoncées par GitHub, au
//! moment du téléchargement puis juste avant son lancement. Il ne demande aucun droit.
// ponytail: la confiance repose sur le compte GitHub du projet et sur TLS. Une signature du projet
// (clé hors ligne) protégerait aussi d'un compte volé ; à ajouter avec un certificat.

use std::cell::RefCell;
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::sync::{Mutex, PoisonError};

use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash,
    BCryptFinishHash, BCryptHashData,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

use super::{Act, DOWNLOADS, MAX_SIZE, REPO, Release, Status, asset, latest};
use crate::app::controller::{App, deliver};
use crate::app::state::Updates;
use crate::navigation::Page;
use crate::settings::default_local_data_dir;
use crate::window::util::wide;
use crate::window::win32;
use crate::{log_info, log_warn};

/// Copie de l'installateur, rangée à côté d'AERO : elle désigne une installation.
pub const SETUP: &str = "AERO-Setup.exe";
/// Taille maximale de la réponse de GitHub.
const MAX_REPLY: usize = 4 * 1024 * 1024;

#[derive(Default)]
pub struct Updater {
    status: RefCell<Status>,
    release: RefCell<Option<Release>>,
}

/// Installateur vérifié, à lancer quand AERO aura fini de se fermer, et s'il doit le rouvrir.
static NEXT: Mutex<Option<(PathBuf, Release, bool)>> = Mutex::new(None);

impl Updater {
    pub fn status(&self) -> Status {
        self.status.borrow().clone()
    }
}

/// Empreinte SHA-256, en hexadécimal.
pub fn sha256(mut from: impl Read) -> Option<String> {
    struct Hash(BCRYPT_HASH_HANDLE);
    impl Drop for Hash {
        fn drop(&mut self) {
            // SAFETY: créé ci-dessous et détruit une seule fois.
            unsafe { BCryptDestroyHash(self.0) };
        }
    }
    let mut hash = Hash(ptr::null_mut());
    // SAFETY: algorithme fourni par Windows, qui alloue lui-même son objet.
    let status = unsafe {
        BCryptCreateHash(
            BCRYPT_SHA256_ALG_HANDLE,
            &mut hash.0,
            ptr::null_mut(),
            0,
            ptr::null(),
            0,
            0,
        )
    };
    if status != 0 {
        return None;
    }
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = from.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        // SAFETY: `read` octets initialisés du tampon.
        if unsafe { BCryptHashData(hash.0, buffer.as_ptr(), read as u32, 0) } != 0 {
            return None;
        }
    }
    let mut out = [0u8; 32];
    // SAFETY: SHA-256 produit exactement 32 octets.
    let status = unsafe { BCryptFinishHash(hash.0, out.as_mut_ptr(), 32, 0) };
    (status == 0).then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: poignée de WinHTTP possédée, fermée une seule fois.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Lit une adresse et rend le code de la réponse. `each` reçoit les octets, et arrête tout en
/// renvoyant faux. WinHTTP suit les redirections, jamais de https vers http, et vérifie le
/// certificat.
fn get(url: &str, mut each: impl FnMut(&[u8]) -> bool) -> Option<u32> {
    let (secure, rest) = match url.strip_prefix("https://") {
        Some(rest) => (true, rest),
        // Un serveur d'essai, sur cet ordinateur : voir `feed`.
        None if cfg!(debug_assertions) => (false, url.strip_prefix("http://")?),
        None => return None,
    };
    let (host, path) = rest.split_once('/')?;
    let (host, port) = match host.split_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (host, if secure { 443 } else { 80 }),
    };
    let agent = wide(concat!("AERO-Browser/", env!("CARGO_PKG_VERSION")));
    let (host, path, verb) = (wide(host), wide(&format!("/{path}")), wide("GET"));
    // SAFETY: chaînes terminées par zéro, poignées gardées vivantes jusqu'à la fin de la lecture,
    // tampons annoncés avec leur taille.
    unsafe {
        let proxy = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        let session = WinHttpOpen(agent.as_ptr(), proxy, ptr::null(), ptr::null(), 0);
        let session = Handle::new(session)?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 30_000);
        let server = Handle::new(WinHttpConnect(session.0, host.as_ptr(), port, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            server.0,
            verb.as_ptr(),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            if secure { WINHTTP_FLAG_SECURE } else { 0 },
        ))?;
        if WinHttpSendRequest(request.0, ptr::null(), 0, ptr::null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, ptr::null_mut()) == 0
        {
            return None;
        }
        let (mut code, mut size) = (0u32, 4u32);
        let ok = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&raw mut code).cast(),
            &mut size,
            ptr::null_mut(),
        );
        if ok == 0 {
            return None;
        }
        let mut buffer = vec![0u8; 1 << 16];
        loop {
            let mut read = 0;
            let (to, room) = (buffer.as_mut_ptr().cast(), buffer.len() as u32);
            if WinHttpReadData(request.0, to, room, &mut read) == 0 {
                return None;
            }
            if read == 0 {
                return Some(code);
            }
            if !each(&buffer[..read as usize]) {
                return None;
            }
        }
    }
}

/// Adresse de la dernière publication, et début attendu de celle de ses fichiers. Une compilation
/// de développement peut viser un serveur d'essai.
fn feed() -> (String, String) {
    if cfg!(debug_assertions) {
        if let Ok(base) = std::env::var("AERO_UPDATE_FEED") {
            return (format!("{base}latest"), base);
        }
    }
    let api = format!("https://api.github.com/repos/{REPO}/releases/latest");
    (api, DOWNLOADS.into())
}

fn ask() -> Result<Option<Release>, ()> {
    let (url, downloads) = feed();
    let mut body = Vec::new();
    let code = get(&url, |bytes| {
        body.extend_from_slice(bytes);
        body.len() <= MAX_REPLY
    });
    match code.ok_or(())? {
        // Rien n'est encore publié.
        404 => Ok(None),
        200 => {
            let text = String::from_utf8(body).map_err(|_| ())?;
            let name = asset(cfg!(target_arch = "aarch64"));
            latest(&text, env!("CARGO_PKG_VERSION"), name, &downloads)
        }
        _ => Err(()),
    }
}

fn folder() -> PathBuf {
    default_local_data_dir().join("update")
}

/// Vrai si ce fichier est exactement celui que GitHub annonce.
fn genuine(path: &Path, release: &Release) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let size = file.metadata().map(|m| m.len()).ok();
    size == Some(release.size) && sha256(file).as_deref() == Some(&release.digest)
}

/// Télécharge l'installateur, sauf s'il est déjà là. `None` : réseau coupé ou fichier altéré.
fn download(release: &Release) -> Option<PathBuf> {
    let folder = folder();
    let path = folder.join(format!("AERO-Setup-{}.exe", release.version));
    if genuine(&path, release) {
        return Some(path);
    }
    // Restes d'une version plus ancienne ou d'un téléchargement interrompu.
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).ok()?;
    let part = path.with_extension("part");
    let mut file = File::create(&part).ok()?;
    let (mut done, mut shown) = (0u64, 0u8);
    let code = get(&release.url, |bytes| {
        done += bytes.len() as u64;
        let percent = (done * 100 / release.size.clamp(1, MAX_SIZE)) as u8;
        if percent > shown {
            shown = percent;
            let version = release.version.clone();
            deliver(move |app| set(app, Status::Fetching(version, percent)));
        }
        done <= release.size && file.write_all(bytes).is_ok()
    });
    file.sync_all().ok()?;
    drop(file);
    if code != Some(200) || !genuine(&part, release) {
        let _ = fs::remove_file(&part);
        return None;
    }
    fs::rename(&part, &path).ok()?;
    Some(path)
}

fn set(app: &App, status: Status) {
    *app.updater.status.borrow_mut() = status;
    for page in [Page::Settings, Page::Welcome] {
        app.refresh_shown(Some(page));
    }
}

/// Une fois la fenêtre au repos : cherche une mise à jour, si l'utilisateur le veut bien.
pub fn start(app: &App) {
    let own = std::env::current_exe().map(|exe| exe.with_file_name(SETUP));
    if !own.is_ok_and(|setup| setup.is_file()) {
        return set(app, Status::Unmanaged);
    }
    if app.state.borrow().options.updates != Updates::Off {
        check(app);
    }
}

fn check(app: &App) {
    set(app, Status::Checking);
    app.work(ask, |app, answer| match answer {
        Err(()) => {
            log_warn!("update_check_failed");
            set(app, Status::Failed);
        }
        Ok(None) => {
            // L'installateur de la version en place ne sert plus.
            let _ = fs::remove_dir_all(folder());
            set(app, Status::Latest);
        }
        Ok(Some(release)) => {
            log_info!("update_found", version = release.version.as_str());
            set(app, Status::Found(release.version.clone()));
            *app.updater.release.borrow_mut() = Some(release);
            if app.state.borrow().options.updates == Updates::Auto {
                fetch(app);
            } else {
                win32::toast(app, "A new version of AERO is available. See Settings.");
            }
        }
    });
}

fn fetch(app: &App) {
    let Some(release) = app.updater.release.borrow().clone() else {
        return;
    };
    set(app, Status::Fetching(release.version.clone(), 0));
    app.work(
        move || (download(&release), release),
        |app, (path, release)| {
            let Some(path) = path else {
                log_warn!("update_download_failed");
                return set(app, Status::Failed);
            };
            log_info!("update_ready", version = release.version.as_str());
            set(app, Status::Ready(release.version.clone()));
            *NEXT.lock().unwrap_or_else(PoisonError::into_inner) = Some((path, release, false));
            win32::toast(app, "An update is ready. It installs when you close AERO.");
        },
    );
}

pub fn run(app: &App, act: Act) {
    let status = app.updater.status();
    match (act, status) {
        (Act::Check, Status::Idle | Status::Latest | Status::Failed) => check(app),
        (Act::Get, Status::Found(_)) => fetch(app),
        (Act::Restart, Status::Ready(_)) => {
            let mut next = NEXT.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((_, _, reopen)) = next.as_mut() {
                *reopen = true;
            }
            drop(next);
            // SAFETY: fenêtre vivante ; la fermeture suit son cours habituel.
            unsafe { PostMessageW(app.window.hwnd, WM_CLOSE, 0, 0) };
        }
        _ => {}
    }
}

/// AERO est fermé : passe la main à l'installateur, vérifié une dernière fois.
pub fn install() {
    let next = NEXT.lock().unwrap_or_else(PoisonError::into_inner).take();
    let Some((path, release, reopen)) = next else {
        return;
    };
    if !genuine(&path, &release) {
        log_warn!("update_altered");
        return;
    }
    let mut setup = Command::new(path);
    setup.args(["--update", &std::process::id().to_string()]);
    if reopen {
        setup.arg("--reopen");
    }
    let started = setup.spawn().is_ok();
    log_info!("update_install", started = started);
}

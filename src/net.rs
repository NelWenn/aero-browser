//! Requêtes HTTPS d'AERO, par WinHTTP : mises à jour, prédictions, recherche, IA, météo et agendas.
//!
//! Rien n'est partagé avec les pages : ni cookie, ni identifiant. Un appel attend sa réponse, donc
//! jamais sur le thread de l'interface.

use std::ffi::c_void;
use std::ptr;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows_sys::Win32::Networking::WinHttp::*;

use crate::window::util::wide;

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

#[derive(Clone, Copy, Default)]
pub struct Call<'a> {
    pub url: &'a str,
    /// En-têtes, chacun fini par `\r\n`.
    pub headers: &'a str,
    /// Avec un corps, c'est un POST. Il porte une question, d'autres appels une clé : ceux-là ne
    /// suivent aucune redirection, WinHTTP y renverrait la clé.
    pub body: Option<&'a str>,
    /// Plus long silence accepté, en secondes ; 30 si rien n'est dit.
    pub patience: Option<i32>,
    /// Plus longue lecture : un serveur qui répond goutte à goutte n'est jamais silencieux.
    pub whole: Option<Duration>,
}

/// Une seule session : la connexion d'une prédiction sert à la suivante. Elle vit autant qu'AERO.
fn session() -> Option<*mut c_void> {
    static SESSION: OnceLock<usize> = OnceLock::new();
    let raw = *SESSION.get_or_init(|| {
        let agent = wide(concat!("AERO-Browser/", env!("CARGO_PKG_VERSION")));
        let proxy = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        // SAFETY: chaîne terminée par zéro ; la poignée sert à tous les threads, WinHTTP l'accepte.
        unsafe { WinHttpOpen(agent.as_ptr(), proxy, ptr::null(), ptr::null(), 0) as usize }
    });
    (raw != 0).then_some(raw as *mut c_void)
}

/// Fait l'appel et rend le code de la réponse. `each` le reçoit avec les octets, dès qu'ils
/// arrivent, et arrête tout en renvoyant faux. WinHTTP ne redirige jamais de https vers http, et
/// vérifie le certificat.
pub fn send(call: Call, mut each: impl FnMut(u32, &[u8]) -> bool) -> Option<u32> {
    let (secure, rest) = match call.url.strip_prefix("https://") {
        Some(rest) => (true, rest),
        None => (false, call.url.strip_prefix("http://")?),
    };
    let (host, path) = rest.split_once('/')?;
    let (host, port) = match host.split_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (host, if secure { 443 } else { 80 }),
    };
    // En clair, seulement vers cet ordinateur, ou vers un serveur d'essai.
    if !secure && host != "127.0.0.1" && !cfg!(debug_assertions) {
        return None;
    }
    let began = Instant::now();
    let verb = wide(if call.body.is_some() { "POST" } else { "GET" });
    let (host, path, headers) = (wide(host), wide(&format!("/{path}")), wide(call.headers));
    let body = call.body.unwrap_or_default().as_bytes();
    let size = u32::try_from(body.len()).ok()?;
    // SAFETY: chaînes terminées par zéro, poignées et corps gardés vivants jusqu'à la fin de la
    // lecture, tampons annoncés avec leur taille.
    unsafe {
        let server = Handle::new(WinHttpConnect(session()?, host.as_ptr(), port, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            server.0,
            verb.as_ptr(),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            if secure { WINHTTP_FLAG_SECURE } else { 0 },
        ))?;
        let wait = call.patience.unwrap_or(30).saturating_mul(1000);
        WinHttpSetTimeouts(request.0, 10_000, 10_000, 30_000, wait);
        let mut off = WINHTTP_DISABLE_COOKIES;
        if call.body.is_some() || call.headers.contains("Authorization:") {
            off |= WINHTTP_DISABLE_REDIRECTS;
        }
        let option = WINHTTP_OPTION_DISABLE_FEATURE;
        if WinHttpSetOption(request.0, option, (&raw const off).cast(), 4) == 0 {
            return None;
        }
        // Le serveur d'iCloud compresse ses agendas même quand rien ne le demande. `gzip` seulement :
        // WinHTTP échoue sur le `deflate` d'Open-Meteo. Les réponses qui s'écrivent mot à mot, elles,
        // restent telles quelles.
        if call.whole.is_some() {
            let gzip = WINHTTP_DECOMPRESSION_FLAG_GZIP;
            let option = WINHTTP_OPTION_DECOMPRESSION;
            WinHttpSetOption(request.0, option, (&raw const gzip).cast(), 4);
        }
        let (head, length) = match call.headers {
            "" => (ptr::null(), 0),
            _ => (headers.as_ptr(), headers.len() as u32 - 1),
        };
        if WinHttpSendRequest(request.0, head, length, body.as_ptr().cast(), size, size, 0) == 0
            || WinHttpReceiveResponse(request.0, ptr::null_mut()) == 0
        {
            return None;
        }
        let (mut code, mut length) = (0u32, 4u32);
        let ok = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&raw mut code).cast(),
            &mut length,
            ptr::null_mut(),
        );
        if ok == 0 {
            return None;
        }
        let mut buffer = vec![0u8; 1 << 16];
        loop {
            // Demander d'abord ce qui est arrivé : lire tout de suite attendrait un tampon plein,
            // et une réponse écrite mot à mot viendrait d'un bloc.
            let (mut ready, mut read) = (0, 0);
            if WinHttpQueryDataAvailable(request.0, &mut ready) == 0 {
                return None;
            }
            if ready == 0 {
                return Some(code);
            }
            let room = ready.min(buffer.len() as u32);
            if WinHttpReadData(request.0, buffer.as_mut_ptr().cast(), room, &mut read) == 0 {
                return None;
            }
            if read == 0 {
                return Some(code);
            }
            let late = call.whole.is_some_and(|most| began.elapsed() > most);
            if late || !each(code, &buffer[..read as usize]) {
                return None;
            }
        }
    }
}

/// La réponse entière, si elle tient dans `most` octets et arrive avec le code 200.
pub fn text(call: Call, most: usize) -> Option<String> {
    let mut body = Vec::new();
    let code = send(call, |_, bytes| {
        body.extend_from_slice(bytes);
        body.len() <= most
    });
    (code? == 200).then(|| String::from_utf8_lossy(&body).into_owned())
}

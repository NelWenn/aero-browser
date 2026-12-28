//! Schéma interne `aero://` : enregistrement et réponses.
//!
//! Seuls le document principal d'une page de la liste blanche et les images du paysage de l'accueil
//! sont servis. Le contenu vient de `pages` ; ce module ne fait que le transport.

use std::borrow::Cow;
use std::ptr;
use std::sync::{Arc, Mutex, PoisonError};

use cef::*;

use crate::log_warn;
use crate::navigation::{Page, is_internal_scheme, parse_internal};
use crate::pages::{self, Snapshot, actions};

use super::handler::Asked;

pub const SCHEME: &str = "aero";
const HTML: &str = "text/html";

/// Données des pages : écrites par le thread UI, lues par le thread IO.
#[derive(Clone, Default)]
pub struct Pages(Arc<Mutex<Snapshot>>);

impl Pages {
    pub fn update(&self, write: impl FnOnce(&mut Snapshot)) {
        write(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner));
    }

    fn respond(&self, url: &str) -> pages::Response {
        pages::respond(url, &self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// À appeler à l'identique dans tous les processus.
pub fn register(registrar: Option<&mut SchemeRegistrar>) {
    if let Some(registrar) = registrar {
        // DISPLAY_ISOLATED : une page web ne peut ni lier ni intégrer une page interne.
        let options = SchemeOptions::STANDARD.get_raw()
            | SchemeOptions::SECURE.get_raw()
            | SchemeOptions::DISPLAY_ISOLATED.get_raw();
        registrar.add_custom_scheme(Some(&CefString::from(SCHEME)), options);
    }
}

/// Sert les pages d'AERO aux navigateurs de ce contexte.
pub fn install(context: &RequestContext, pages: Pages) {
    let mut factory = AeroSchemeFactory::new(pages);
    let scheme = CefString::from(SCHEME);
    context.register_scheme_handler_factory(Some(&scheme), None, Some(&mut factory));
}

wrap_scheme_handler_factory! {
    struct AeroSchemeFactory {
        pages: Pages,
    }

    impl SchemeHandlerFactory {
        fn create(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _scheme_name: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let request = request?;
            let url = CefString::from(&request.url()).to_string();
            if !is_internal_scheme(&url) {
                return None;
            }
            let kind = request.resource_type();
            let nothing = || "default-src 'none'".to_string();
            // Le script de l'accueil demande quelque chose : la même vérification que pour un lien suit (`Asked`).
            let asks = |(page, query): (Page, Option<&str>)| page == Page::NewTab && query.is_some_and(actions::is_action);
            if let (ResourceType::XHR, true) = (kind, parse_internal(&url).is_some_and(asks)) {
                let own = |f: &&mut Frame| f.is_main() == 1 && is_internal_scheme(&CefString::from(&f.url()).to_string());
                if let (Some(browser), Some(_)) = (browser, frame.filter(own)) {
                    post_task(ThreadId::UI, Some(&mut Asked::new(browser.identifier(), url)));
                }
                return Some(answer(204, HTML, Vec::new(), Cow::default()));
            }
            // Lues par le script de la page (XHR), ou montrées par une balise.
            let image = [ResourceType::XHR, ResourceType::IMAGE].contains(&kind);
            let image = image.then(|| pages::home::image(&url)).flatten();
            let (status, mime, csp, body) = if kind == ResourceType::MAIN_FRAME {
                let pages::Response { status, csp, body } = self.pages.respond(&url);
                (status, HTML, csp, Cow::Owned(body.into_bytes()))
            } else if let Some(image) = image {
                (200, "image/avif", nothing(), Cow::Borrowed(image))
            } else {
                // Les pages internes sont autonomes : toute autre sous-ressource est étrangère.
                log_warn!("internal_resource_blocked", kind = kind.get_raw());
                (403, HTML, nothing(), Cow::default())
            };
            let headers = [
                ("Content-Security-Policy", csp),
                ("X-Content-Type-Options", "nosniff".into()),
                ("Cache-Control", "no-store".into()),
                ("Referrer-Policy", "no-referrer".into()),
                ("Cross-Origin-Resource-Policy", "same-origin".into()),
            ];
            Some(answer(status, mime, headers.into(), body))
        }
    }
}

type Headers = Vec<(&'static str, String)>;

fn answer(status: i32, mime: &str, headers: Headers, body: Cow<'static, [u8]>) -> ResourceHandler {
    AeroResource::new(status, mime.into(), headers, body, Arc::new(Mutex::new(0)))
}

/// Donne ce contenu à une page, à la place d'une demande bloquée. N'importe quel site peut le lire :
/// il ne contient rien.
pub fn stand_in(mime: &str, body: &[u8]) -> ResourceHandler {
    let headers = vec![
        ("Access-Control-Allow-Origin", "*".into()),
        ("Cross-Origin-Resource-Policy", "cross-origin".into()),
    ];
    answer(200, mime, headers, Cow::Owned(body.to_vec()))
}

wrap_resource_handler! {
    struct AeroResource {
        status: i32,
        mime: String,
        headers: Headers,
        body: Cow<'static, [u8]>,
        offset: Arc<Mutex<usize>>,
    }

    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle_request: Option<&mut i32>,
            _callback: Option<&mut Callback>,
        ) -> i32 {
            if let Some(handled) = handle_request {
                *handled = 1;
            }
            1
        }

        fn response_headers(
            &self,
            response: Option<&mut Response>,
            response_length: Option<&mut i64>,
            _redirect_url: Option<&mut CefString>,
        ) {
            let Some(response) = response else { return };
            response.set_status(self.status);
            response.set_mime_type(Some(&CefString::from(self.mime.as_str())));
            if self.mime == HTML {
                response.set_charset(Some(&CefString::from("utf-8")));
            }
            for (name, value) in &self.headers {
                let [name, value] = [*name, value.as_str()].map(CefString::from);
                response.set_header_by_name(Some(&name), Some(&value), 1);
            }
            if let Some(length) = response_length {
                *length = self.body.len() as i64;
            }
        }

        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: i32,
            bytes_read: Option<&mut i32>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> i32 {
            let mut offset = self.offset.lock().unwrap_or_else(PoisonError::into_inner);
            let rest = &self.body[*offset..];
            let count = if data_out.is_null() { 0 } else { rest.len().min(bytes_to_read.max(0) as usize) };
            // SAFETY: `data_out` offre `bytes_to_read` octets et `count` ne les dépasse pas.
            unsafe { ptr::copy_nonoverlapping(rest.as_ptr(), data_out, count) };
            *offset += count;
            if let Some(read) = bytes_read {
                *read = count as i32;
            }
            // Zéro octet et zéro en retour : fin de la réponse.
            i32::from(count > 0)
        }
    }
}

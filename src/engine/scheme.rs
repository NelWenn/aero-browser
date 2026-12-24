//! Schéma interne `aero://` : enregistrement et réponses.
//!
//! Seul le document principal d'une page de la liste blanche est servi. Le contenu vient de
//! `pages` ; ce module ne fait que le transport.

use std::ptr;
use std::sync::{Arc, Mutex, PoisonError};

use cef::*;

use crate::log_warn;
use crate::navigation::is_internal_scheme;
use crate::pages::{self, Snapshot};

pub const SCHEME: &str = "aero";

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

pub fn install(pages: Pages) {
    let mut factory = AeroSchemeFactory::new(pages);
    register_scheme_handler_factory(Some(&CefString::from(SCHEME)), None, Some(&mut factory));
}

wrap_scheme_handler_factory! {
    struct AeroSchemeFactory {
        pages: Pages,
    }

    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _scheme_name: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let request = request?;
            let url = CefString::from(&request.url()).to_string();
            if !is_internal_scheme(&url) {
                return None;
            }
            // Les pages internes sont autonomes : toute sous-ressource est étrangère.
            let response = if request.resource_type() == ResourceType::MAIN_FRAME {
                self.pages.respond(&url)
            } else {
                log_warn!("internal_resource_blocked", kind = request.resource_type().get_raw());
                pages::Response { status: 403, csp: "default-src 'none'".into(), body: String::new() }
            };
            Some(AeroResource::new(response.status, response.csp, response.body, Arc::new(Mutex::new(0))))
        }
    }
}

wrap_resource_handler! {
    struct AeroResource {
        status: i32,
        csp: String,
        body: String,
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
            response.set_mime_type(Some(&CefString::from("text/html")));
            response.set_charset(Some(&CefString::from("utf-8")));
            for (name, value) in [
                ("Content-Security-Policy", self.csp.as_str()),
                ("X-Content-Type-Options", "nosniff"),
                ("Cache-Control", "no-store"),
                ("Referrer-Policy", "no-referrer"),
                ("Cross-Origin-Resource-Policy", "same-origin"),
            ] {
                response.set_header_by_name(Some(&CefString::from(name)), Some(&CefString::from(value)), 1);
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
            let rest = &self.body.as_bytes()[*offset..];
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

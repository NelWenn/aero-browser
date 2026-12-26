//! Compte ChatGPT : est-il connecté dans AERO ?
//!
//! Seul le nom de ses cookies est regardé. Leur valeur n'est jamais lue, gardée ni écrite au journal.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cef::*;

use crate::ai::CHATGPT;
use crate::app::controller::deliver;
use crate::app::state::Event;

/// Début du nom de ce cookie, que le site coupe en plusieurs morceaux numérotés.
const SESSION: &str = "__Secure-next-auth.session-token";

/// Trouvé ou non. Chromium n'appelle pas le visiteur quand il n'y a aucun cookie : c'est la fin de
/// celui-ci qui donne la réponse, dans tous les cas.
struct Found(AtomicBool);

impl Drop for Found {
    fn drop(&mut self) {
        let found = *self.0.get_mut();
        deliver(move |app| {
            if app.state.borrow().chatgpt != found {
                app.post(Event::ChatGpt(found));
            }
        });
    }
}

wrap_cookie_visitor! {
    struct SessionVisitor {
        found: Arc<Found>,
    }

    impl CookieVisitor {
        fn visit(&self, cookie: Option<&Cookie>, _count: i32, _total: i32, _delete: Option<&mut i32>) -> i32 {
            let ours = cookie.is_some_and(|c| c.name.to_string().starts_with(SESSION));
            if ours {
                self.found.0.store(true, Ordering::Relaxed);
            }
            // Zéro : inutile de voir les suivants.
            i32::from(!ours)
        }
    }
}

/// Regarde si la session est là. La réponse est l'événement `ChatGpt`, si elle a changé.
pub fn look() {
    let Some(cookies) = cookie_manager_get_global_manager(None) else {
        return;
    };
    let mut visitor = SessionVisitor::new(Arc::new(Found(AtomicBool::new(false))));
    cookies.visit_url_cookies(Some(&CefString::from(CHATGPT)), 1, Some(&mut visitor));
}

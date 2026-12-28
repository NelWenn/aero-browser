//! Formulaires de connexion : le moteur de rendu les signale, AERO les remplit (ADR-029).
//!
//! Le script `forms.js` reçoit une fonction qu'il est seul à connaître. Ce qu'il envoie n'est cru
//! que pour le document d'où il parle, dont l'adresse vient du processus principal.

use cef::*;

use crate::json::quote;
use crate::vault::{Field, Form, Secret, origin};

use super::guard::{HIDE, NAMES};

const MESSAGE: &str = "aero.form";
/// Longueur maximale d'un nom ou d'un mot de passe reçu d'une page.
const MAX_TEXT: usize = 1024;

wrap_render_process_handler! {
    pub struct AeroRenderHandler;

    impl RenderProcessHandler {
        fn on_context_created(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            let (Some(frame), Some(context)) = (frame, context) else { return };
            // Ni pages d'AERO, ni documents vides, ni données : aucun n'a de compte.
            if origin(&CefString::from(&frame.url()).to_string()).is_none() {
                return;
            }
            // CEF n'évalue rien, sans le dire, s'il ne peut pas rendre l'erreur.
            let (mut watch, mut error) = (None, None);
            let code = CefString::from(include_str!("forms.js"));
            if context.eval(Some(&code), None, 0, Some(&mut watch), Some(&mut error)) != 1 {
                return;
            }
            let mut sender = Sender::new(MESSAGE);
            let send = v8_value_create_function(Some(&CefString::from("send")), Some(&mut sender));
            if let Some(watch) = watch {
                watch.execute_function(None, Some(&[send]));
            }
        }

        /// Ce qu'un document doit cacher (`engine::guard`).
        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> i32 {
            let sent = frame.zip(message).filter(|_| source_process == ProcessId::BROWSER);
            let Some((frame, message)) = sent else { return 0 };
            if CefString::from(&message.name()).to_string() != HIDE {
                return 0;
            }
            let (Some(list), Some(context)) = (message.argument_list(), frame.v8_context()) else { return 1 };
            let (mut hide, mut error) = (None, None);
            let code = CefString::from(include_str!("hide.js"));
            if context.enter() != 1 {
                return 1;
            }
            context.eval(Some(&code), None, 0, Some(&mut hide), Some(&mut error));
            let text = v8_value_create_string(Some(&CefString::from(&list.string(0))));
            let send = (list.bool(1) != 0).then(|| {
                v8_value_create_function(Some(&CefString::from("send")), Some(&mut Sender::new(NAMES)))
            });
            // CEF n'appelle rien, sans le dire, si un argument manque.
            let given: Vec<_> = [text, send.flatten()].into_iter().filter(Option::is_some).collect();
            if let Some(hide) = hide {
                hide.execute_function(None, Some(&given));
            }
            context.exit();
            1
        }
    }
}

wrap_v8_handler! {
    struct Sender {
        message: &'static str,
    }

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> i32 {
            let frame = v8_context_get_current_context().and_then(|context| context.frame());
            let message = process_message_create(Some(&CefString::from(self.message)));
            let (Some(frame), Some(mut message)) = (frame, message) else { return 1 };
            let Some(list) = message.argument_list() else { return 1 };
            for (at, value) in arguments.unwrap_or_default().iter().flatten().enumerate().take(8) {
                if value.is_string() == 1 {
                    let text = CefString::from(&value.string_value());
                    list.set_string(at, Some(&text));
                } else if value.is_bool() == 1 {
                    list.set_bool(at, value.bool_value());
                } else {
                    list.set_int(at, value.int_value());
                }
            }
            frame.send_process_message(ProcessId::BROWSER, Some(&mut message));
            1
        }
    }
}

/// Vrai si la page quitte l'écran avec un texte commencé.
pub fn is_draft(message: &ProcessMessage) -> bool {
    let what = message.argument_list().map(|list| list.string(0));
    CefString::from(&message.name()).to_string() == MESSAGE
        && what.is_some_and(|what| CefString::from(&what).to_string() == "draft")
}

/// Ce qu'une page signale, ou rien si le message n'a pas la forme attendue.
pub fn read(frame: &Frame, message: &ProcessMessage) -> Option<Form> {
    if CefString::from(&message.name()).to_string() != MESSAGE {
        return None;
    }
    let site = origin(&CefString::from(&frame.url()).to_string())?;
    let list = message.argument_list()?;
    let text = |at: usize| {
        let text = Secret::from(CefString::from(&list.string(at)).to_string());
        (text.text().len() <= MAX_TEXT).then_some(text)
    };
    let plain = |at: usize| Some(text(at)?.text().trim().to_string());
    match plain(0)?.as_str() {
        "field" => {
            // Un document intégré ne connaît pas sa place dans la fenêtre.
            let at = (frame.is_main() == 1 && list.size() == 6)
                .then(|| [2, 3, 4, 5].map(|at| list.int(at)));
            Some(Form::Field(Field {
                site,
                frame: CefString::from(&frame.identifier()).to_string(),
                at,
                fresh: list.bool(1) == 1,
            }))
        }
        "left" => Some(Form::Left),
        "user" => Some(Form::Named {
            site,
            user: plain(1)?,
        }),
        "sent" => Some(Form::Sent {
            site,
            user: plain(1)?,
            password: text(2).filter(|p| !p.text().is_empty())?,
            sure: list.bool(3) == 1,
        }),
        "settled" => Some(Form::Settled {
            asking: list.bool(1) == 1,
        }),
        _ => None,
    }
}

/// Remplit le formulaire du champ actif. `fresh` : un nouveau mot de passe, à confirmer aussi.
///
/// L'origine est vérifiée deux fois : ici, puis par le script, qui a pu attendre une navigation.
pub fn fill(browser: &Browser, field: &Field, user: &str, password: &Secret, fresh: bool) -> bool {
    let frame = browser.frame_by_identifier(Some(&CefString::from(field.frame.as_str())));
    let same =
        |f: &Frame| origin(&CefString::from(&f.url()).to_string()).as_ref() == Some(&field.site);
    let Some(frame) = frame.filter(same) else {
        return false;
    };
    let secret = Secret::from(quote(password.text()));
    let script = Secret::from(format!(
        "({})({},{},{},{fresh})",
        include_str!("fill.js"),
        quote(&field.site),
        quote(user),
        secret.text()
    ));
    frame.execute_java_script(Some(&CefString::from(script.text())), None, 0);
    true
}

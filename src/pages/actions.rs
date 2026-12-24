//! Actions des pages internes.
//!
//! Sans JavaScript, une page ne peut que suivre un lien : `?do=…&v=…&key=…`. AERO l'intercepte,
//! le change en commande et met la page à jour. La clé, tirée au démarrage, n'est connue que des
//! pages servies par AERO.

use crate::app::state::{Command, Handling, Options, SidebarMode};
use crate::navigation::{Engine, percent_encode, query_param};
use crate::ui::theme::ThemeMode;

pub fn href(key: &str, action: &str, value: &str) -> String {
    let value = percent_encode(value);
    format!("?do={action}&amp;v={value}&amp;key={key}")
}

/// Vrai si cette adresse demande une action, valable ou non : elle ne doit jamais s'ouvrir.
pub fn is_action(query: &str) -> bool {
    query_param(query, "do").is_some()
}

/// Commande demandée par une page. Rien si la clé ou la valeur est fausse.
pub fn command(query: &str, key: &str, options: Options) -> Option<Command> {
    if key.is_empty() || query_param(query, "key").as_deref() != Some(key) {
        return None;
    }
    let value = query_param(query, "v").unwrap_or_default();
    let on = value == "1";
    let id = || value.parse::<u32>().ok();
    let handle = |how| Some(Command::Download(id()?, how));
    match query_param(query, "do")?.as_str() {
        "theme" => {
            let mode = ThemeMode::ALL.into_iter().find(|m| m.key() == value)?;
            Some(Command::SetTheme(mode))
        }
        "sidebar" => SIDEBARS
            .into_iter()
            .find(|(mode, _)| mode.key() == value)
            .map(|(mode, _)| Command::SetSidebar(mode)),
        "engine" => {
            let engine = Engine::ALL.into_iter().find(|e| e.label() == value)?;
            Some(Command::SetOptions(Options { engine, ..options }))
        }
        "restore" => Some(Command::SetOptions(Options {
            restore: on,
            ..options
        })),
        "history" => Some(Command::SetOptions(Options {
            history: on,
            ..options
        })),
        "ask" => Some(Command::SetOptions(Options { ask: on, ..options })),
        "forget" => Some(Command::ForgetVisit(value)),
        "clear" => Some(Command::ClearHistory),
        "unstar" => Some(Command::RemoveFavorite(value)),
        "open" => handle(Handling::Open),
        "show" => handle(Handling::Show),
        "pause" => handle(Handling::Pause),
        "resume" => handle(Handling::Resume),
        "cancel" => handle(Handling::Cancel),
        "drop" => Some(Command::ForgetDownload(id()?)),
        "tidy" => Some(Command::ClearDownloads),
        _ => None,
    }
}

pub const SIDEBARS: [(SidebarMode, &str); 3] = [
    (SidebarMode::Expanded, "Ouverte"),
    (SidebarMode::Rail, "Réduite"),
    (SidebarMode::Hidden, "Masquée"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_needs_the_key_of_this_session() {
        let query = |action, value| {
            let href = href("abc", action, value);
            href.trim_start_matches('?').replace("&amp;", "&")
        };
        let options = Options::default();
        let run = |action, value| command(&query(action, value), "abc", options);
        assert_eq!(run("clear", ""), Some(Command::ClearHistory));
        assert_eq!(
            run("forget", "https://a.fr/?x=1&y=é"),
            Some(Command::ForgetVisit("https://a.fr/?x=1&y=é".into()))
        );
        assert_eq!(
            run("history", "0"),
            Some(Command::SetOptions(Options {
                history: false,
                ..options
            }))
        );
        assert_eq!((run("open", "x"), run("inconnu", "1")), (None, None));
        for (query, key) in [
            ("do=clear&key=faux", "abc"),
            ("do=clear", "abc"),
            ("do=clear&key=", ""),
        ] {
            assert_eq!(command(query, key, options), None, "{query}");
            assert!(is_action(query));
        }
    }
}

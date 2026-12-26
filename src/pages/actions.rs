//! Actions des pages internes.
//!
//! Sans JavaScript, une page ne peut que suivre un lien : `?do=…&v=…&key=…`. AERO l'intercepte,
//! le change en commande et met la page à jour. La clé, tirée au démarrage, n'est connue que des
//! pages servies par AERO.

use crate::ai::{self, CHATGPT, Finder};
use crate::app::state::{Command, Flight, Handling, Named, Options, SidebarMode, Updates};
use crate::lang::Language;
use crate::update::Act as Update;
use crate::navigation::{Engine, percent_encode, query_param};
use crate::ui::theme::{Look, ThemeMode, parse_hex};
use crate::vault::Act;

/// Question la plus longue, en caractères.
pub const LONGEST: usize = 4000;

pub fn href(key: &str, action: &str, value: &str) -> String {
    let value = percent_encode(value);
    format!("?do={action}&amp;v={value}&amp;key={key}")
}

/// Même adresse, valeur en dernier : le script de la page la complète.
pub fn live(key: &str, action: &str) -> String {
    format!("?do={action}&amp;key={key}&amp;v=")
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
    let percent = || value.parse::<u8>().ok().filter(|n| *n <= 100);
    let look = |look| Some(Command::SetOptions(Options { look, ..options }));
    let handle = |how| Some(Command::Download(id()?, how));
    let vault = |act| Some(Command::Vault(act));
    let talk = |act| Some(Command::Assistant(act));
    match query_param(query, "do")?.as_str() {
        "theme" => {
            let mode = ThemeMode::ALL.into_iter().find(|m| m.key() == value)?;
            Some(Command::SetTheme(mode))
        }
        "language" => {
            let language = Language::ALL.into_iter().find(|l| l.key() == value)?;
            Some(Command::SetOptions(Options {
                language,
                ..options
            }))
        }
        "sidebar" => SIDEBARS
            .into_iter()
            .find(|(mode, _)| mode.key() == value)
            .map(|(mode, _)| Command::SetSidebar(mode)),
        "engine" => {
            let engine = Engine::ALL.into_iter().find(|e| e.label() == value)?;
            Some(Command::SetOptions(Options { engine, ..options }))
        }
        "finder" => {
            let finder = Finder::ALL.into_iter().find(|f| f.key() == value)?;
            Some(Command::SetOptions(Options { finder, ..options }))
        }
        "predict" => Some(Command::SetOptions(Options {
            predict: on,
            ..options
        })),
        // Le champ de la page Nouvel onglet : la vraie barre de recherche s'ouvre à sa place.
        "search" => {
            let finder = Finder::ALL.into_iter().find(|f| f.key() == value);
            Some(Command::SearchWith(finder.unwrap_or(options.finder)))
        }
        "chatgpt" => Some(Command::OpenInNewTab(CHATGPT.into())),
        "say" => {
            // Un formulaire envoie chaque retour à la ligne en deux caractères ; le champ en compte un.
            let said = value.replace("\r\n", "\n");
            let said = said.trim();
            let fits = !said.is_empty() && said.chars().count() <= LONGEST;
            fits.then(|| Command::Assistant(ai::Act::Say(said.into())))
        }
        "stop" => talk(ai::Act::Stop),
        "again" => talk(ai::Act::Again),
        "clear-talk" => talk(ai::Act::Clear),
        "read" => talk(ai::Act::Read(on)),
        "close-chat" => Some(Command::ToggleAssistant),
        "copy-answer" => talk(ai::Act::Copy(value.parse().ok()?)),
        "link" => talk(ai::Act::Link(value == "google")),
        "unlink" => talk(ai::Act::Unlink),
        "flight" => {
            let flight = Flight::ALL.into_iter().find(|f| f.key() == value)?;
            Some(Command::SetOptions(Options { flight, ..options }))
        }
        "restore" => Some(Command::SetOptions(Options {
            restore: on,
            ..options
        })),
        "history" => Some(Command::SetOptions(Options {
            history: on,
            ..options
        })),
        "accent" => look(Look {
            accent: match value.as_str() {
                "space" => None,
                hex => Some(parse_hex(hex)?),
            },
            ..options.look
        }),
        "clarity" => look(Look {
            clarity: percent()?,
            ..options.look
        }),
        "grain" => look(Look {
            grain: percent()?,
            ..options.look
        }),
        "compact" => look(Look {
            compact: on,
            ..options.look
        }),
        "ask" => Some(Command::SetOptions(Options { ask: on, ..options })),
        "forget" => Some(Command::ForgetVisit(value)),
        "clear" => Some(Command::ClearHistory),
        "unstar" => Some(Command::RemoveFavorite(value)),
        "place" => {
            let (to, url) = value.split_once(' ')?;
            Some(Command::MoveFavorite(url.into(), to.parse().ok()?))
        }
        "rename" => Some(Command::AskName(Named::Favorite(value.parse().ok()?))),
        "address" => Some(Command::AskName(Named::Address(value.parse().ok()?))),
        "open" => handle(Handling::Open),
        "show" => handle(Handling::Show),
        "pause" => handle(Handling::Pause),
        "resume" => handle(Handling::Resume),
        "cancel" => handle(Handling::Cancel),
        "drop" => Some(Command::ForgetDownload(id()?)),
        "tidy" => Some(Command::ClearDownloads),
        "import" => Some(Command::Import(value.parse().ok()?)),
        "bookmarks" => Some(Command::ImportFile),
        "unfile" => Some(Command::ForgetBookmark(value)),
        "updates" => {
            let updates = Updates::ALL.into_iter().find(|u| u.key() == value)?;
            Some(Command::SetOptions(Options { updates, ..options }))
        }
        "update" => Some(Command::Update(match value.as_str() {
            "check" => Update::Check,
            "get" => Update::Get,
            "restart" => Update::Restart,
            _ => return None,
        })),
        "default" => Some(Command::MakeDefault),
        "offer" => Some(Command::SetOptions(Options {
            passwords: on,
            ..options
        })),
        "hello" => vault(Act::Hello(on)),
        "reveal" => vault(Act::Show(id()?)),
        "copy" => vault(Act::Copy(id()?)),
        "copyuser" => vault(Act::CopyUser(id()?)),
        "erase" => vault(Act::AskRemove(id()?)),
        "allow" => vault(Act::Allow(value)),
        "passwords" => vault(Act::Import),
        "found" => vault(Act::ImportFound),
        "replace" => vault(Act::Replace),
        "shred" => vault(Act::DeleteFile),
        "keep" => vault(Act::KeepFile),
        "export" => vault(Act::Export),
        _ => None,
    }
}

pub const SIDEBARS: [(SidebarMode, &str); 3] = [
    (SidebarMode::Expanded, "Full"),
    (SidebarMode::Rail, "Compact"),
    (SidebarMode::Hidden, "Immersive"),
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
        // Au plus long, avec des retours à la ligne tels qu'un formulaire les envoie.
        let long = "a\n".repeat(LONGEST / 2 - 1) + "ab";
        let sent = long.replace('\n', "\r\n");
        assert_eq!(
            run("say", &sent),
            Some(Command::Assistant(ai::Act::Say(long)))
        );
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
        assert_eq!(
            run("place", "2 https://a.fr/é b"),
            Some(Command::MoveFavorite("https://a.fr/é b".into(), 2))
        );
        for (action, value) in [("place", "x y"), ("rename", "-1"), ("grain", "101")] {
            assert_eq!(run(action, value), None);
        }
        assert_eq!(
            run("language", "fr"),
            Some(Command::SetOptions(Options {
                language: Language::French,
                ..options
            }))
        );
        assert_eq!((run("accent", "red;}"), run("language", "de")), (None, None));
        assert_eq!((run("open", "x"), run("inconnu", "1")), (None, None));
        assert_eq!(run("close-chat", ""), Some(Command::ToggleAssistant));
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

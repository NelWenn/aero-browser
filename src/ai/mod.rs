//! Recherche par IA et assistant de page.
//!
//! Tout ce qui se décide sans réseau est ici, et se teste sur n'importe quel ordinateur ;
//! `app::assistant` fait le reste.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::navigation::{Page, engine, parse_internal, percent_encode, query_param, search_url};

pub mod brain;
pub mod guess;
pub mod prose;
pub mod talk;
pub mod web;

/// À qui va une recherche. Une IA n'est pas un moteur de plus : le moteur choisi reste là quand elle
/// ne répond pas (ADR-036).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Finder {
    /// L'IA d'AERO, qui cherche sur le web et cite ses sources.
    Aero,
    /// Le moteur de recherche choisi.
    #[default]
    Engine,
    /// Le Mode IA de Google, sur son site : gratuit, sans compte ni clé.
    GoogleAi,
    /// ChatGPT, sur son site, avec le compte de la personne ou sans.
    ChatGpt,
}

static ALONE: AtomicBool = AtomicBool::new(false);

/// Retire l'IA d'AERO : une fenêtre privée ne lui confie rien.
pub fn go_alone() {
    ALONE.store(true, Ordering::Relaxed);
}

/// Destinations proposées ici.
pub fn finders() -> &'static [Finder] {
    &Finder::ALL[usize::from(ALONE.load(Ordering::Relaxed))..]
}

impl Finder {
    /// L'IA d'AERO reste la première (`finders`).
    pub const ALL: [Finder; 4] = [
        Finder::Aero,
        Finder::Engine,
        Finder::GoogleAi,
        Finder::ChatGpt,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Finder::Aero => "aero",
            Finder::Engine => "engine",
            Finder::GoogleAi => "google-ai",
            Finder::ChatGpt => "chatgpt",
        }
    }

    /// Son nom, en anglais. Seul « Google AI » se traduit.
    pub fn label(self) -> &'static str {
        match self {
            Finder::Aero => "AERO",
            Finder::Engine => engine().label(),
            Finder::GoogleAi => "Google AI",
            Finder::ChatGpt => "ChatGPT",
        }
    }

    /// Ce qu'attend un champ vide.
    pub fn hint(self) -> &'static str {
        match self {
            Finder::Engine => "Search or enter an address",
            _ => "Ask a question or enter an address",
        }
    }

    /// Adresse où mène cette recherche.
    pub fn url(self, terms: &str) -> String {
        match self {
            Finder::Aero => format!("{}?q={}", Page::Ask.url(), percent_encode(terms)),
            Finder::Engine => search_url(terms),
            // `udm=50` : l'onglet « Mode IA » de la recherche. Où il n'existe pas, Google montre ses
            // résultats ordinaires.
            Finder::GoogleAi => {
                let terms = percent_encode(terms);
                format!("https://www.google.com/search?udm=50&q={terms}")
            }
            // Connecté, ChatGPT remplit le champ et attend une touche Entrée : c'est sa protection
            // contre les liens piégés, AERO ne la contourne pas.
            Finder::ChatGpt => {
                format!("{CHATGPT}?q={}&hints=search", percent_encode(terms))
            }
        }
    }
}

/// Question que porte l'adresse d'une page de réponse : l'inverse de `Finder::Aero.url`.
pub fn question(url: &str) -> Option<String> {
    let (page, query) = parse_internal(url)?;
    let question = query_param(query.filter(|_| page == Page::Ask)?, "q")?;
    Some(question.trim().to_string()).filter(|question| !question.is_empty())
}

pub const CHATGPT: &str = "https://chatgpt.com/";

/// Ce que demandent la page de réponse et le panneau.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Pose une question dans la conversation de l'onglet.
    Say(String),
    Stop,
    /// Repose la dernière question.
    Again,
    /// Oublie la conversation.
    Clear,
    /// La page ouverte accompagne les questions, ou non.
    Read(bool),
    /// Copie cette réponse.
    Copy(usize),
    /// Demande l'accord de la personne sur le site du service. Vrai : elle y entre avec Google.
    Link(bool),
    /// Oublie la clé.
    Unlink,
}

/// Le service qui écrit les réponses est-il prêt ?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mind {
    /// Aucun compte : la page montre les sources et propose de le brancher.
    #[default]
    Missing,
    /// La personne donne son accord dans un onglet.
    Linking,
    /// Questions gratuites restantes et accordées par jour, si le service l'a dit.
    Ready(Option<(u32, u32)>),
}

/// Ce que montrent la page de réponse et le panneau, pour un onglet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desk {
    pub talk: talk::Talk,
    /// Titre et adresse de la page ouverte, si elle peut être lue.
    pub page: Option<(String, String)>,
    pub mind: Mind,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_goes_where_it_was_sent() {
        assert_eq!(Finder::Aero.url("écran 27"), "aero://ask/?q=%C3%A9cran+27");
        assert_eq!(
            Finder::ChatGpt.url("a&b"),
            "https://chatgpt.com/?q=a%26b&hints=search"
        );
        assert_eq!(
            Finder::GoogleAi.url("a&b"),
            "https://www.google.com/search?udm=50&q=a%26b"
        );
        assert_eq!(Finder::Engine.url("a"), search_url("a"));
        assert_eq!(
            question("aero://ask/?q=%C3%A9cran+27").as_deref(),
            Some("écran 27")
        );
        for none in [
            "aero://ask/",
            "aero://ask/?q=+",
            "aero://newtab/?q=a",
            "https://a.fr/?q=a",
        ] {
            assert_eq!(question(none), None, "{none}");
        }
    }
}

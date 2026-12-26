//! Lignes de la barre de commande : ce que fait Entrée, les prédictions du moteur, puis les favoris,
//! onglets et pages déjà vues. Rien ne part d'ici : `ai::guess` dit ce qui peut quitter l'ordinateur
//! pendant la frappe, et la fenêtre l'envoie.

use std::rc::Rc;

use super::state::{Command, Favicon, Favorite, State, Tab};
use crate::ai::{Finder, guess::echo};
use crate::lang::{fill, tr};
use crate::navigation::{Intent, display_parts, engine, intent, is_address, question_in};
use crate::ui::icons::Icon;
use crate::ui::tiles::{Tile, tile_for};

#[derive(Clone, Debug, PartialEq)]
pub enum Glyph {
    Icon(Icon),
    Site {
        tile: Tile,
        favicon: Option<Rc<Favicon>>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Ouvre ou cherche la saisie elle-même.
    Typed,
    /// Prédiction. Son titre redit la saisie sur autant d'octets, et le reste est ce qu'elle ajoute.
    /// Zéro : il se montre d'un bloc.
    Guess(usize),
    /// Favori, onglet ou page déjà vue.
    Known,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub kind: Kind,
    pub glyph: Glyph,
    pub title: String,
    pub sub: String,
    /// Ce que fait la ligne, ou d'où elle vient.
    pub tag: String,
    pub command: Command,
}

/// Toute la barre tient dans la plus petite fenêtre, sans défiler.
pub const MOST: usize = 7;
/// Lignes laissées aux favoris, onglets et pages vues quand les prédictions abondent.
const KNOWN: usize = 3;
const PER_SOURCE: usize = 2;

/// Ce que fait une recherche envoyée là, en toutes lettres.
pub fn says(finder: Finder) -> String {
    match finder {
        Finder::Aero => tr("Ask AERO").into(),
        Finder::Engine => fill("Search with {}", &[engine().label()]),
        Finder::GoogleAi => tr("Ask Google AI").into(),
        Finder::ChatGpt => tr("Ask ChatGPT").into(),
    }
}

/// Où mène Entrée : une adresse s'ouvre toujours, le reste va à la destination choisie.
pub fn aim(input: &str, finder: Finder) -> Option<String> {
    // `intent` laisse sa question de côté : ni un lien ni la ligne de commande n'en posent. Ici, la
    // personne a tapé ou collé l'adresse elle-même.
    if let Some(question) = question_in(input.trim()) {
        return Some(Finder::Aero.url(&question));
    }
    Some(match intent(input)? {
        Intent::Open(url) => url,
        Intent::Search(terms) => finder.url(&terms),
    })
}

/// `guesses` : prédictions du moteur pour cette saisie.
pub fn suggest(state: &State, input: &str, finder: Finder, guesses: &[String]) -> Vec<Suggestion> {
    let query = input.trim();
    let Some(url) = aim(query, finder) else {
        return Vec::new();
    };
    let search = Suggestion {
        kind: Kind::Typed,
        glyph: match finder {
            Finder::Engine => Glyph::Icon(Icon::Search),
            _ => Glyph::Site {
                tile: tile_for(&finder.url("")),
                favicon: None,
            },
        },
        title: query.into(),
        sub: String::new(),
        tag: says(finder),
        command: Command::Navigate(finder.url(query)),
    };
    let short = |url: &str| {
        let (domain, rest) = display_parts(url);
        domain + &rest
    };
    let address = is_address(query);
    let mut out = Vec::new();
    if address {
        out.push(Suggestion {
            glyph: Glyph::Icon(Icon::Globe),
            title: fill("Open {}", &[&short(&url)]),
            tag: String::new(),
            command: Command::Navigate(url),
            ..search.clone()
        });
    }
    out.push(search);

    let known = known(state, query, short);
    let room = MOST - out.len() - known.len().min(KNOWN);
    let guesses = guesses.iter().map(|text| (text, echo(text, query)));
    let adds = |(text, typed): &(&String, usize)| !address && *typed < text.len();
    out.extend(
        guesses
            .filter(adds)
            .take(room)
            .map(|(text, typed)| Suggestion {
                kind: Kind::Guess(if parts(text) { typed } else { 0 }),
                glyph: Glyph::Icon(Icon::Search),
                title: text.clone(),
                sub: String::new(),
                tag: says(finder),
                command: Command::Navigate(finder.url(text)),
            }),
    );
    out.extend(known);
    out.truncate(MOST);
    out
}

/// Vrai si ce texte peut se dessiner en deux morceaux. Des lettres liées, des accents à part ou une
/// écriture de droite à gauche y perdraient leur forme ou leur ordre.
fn parts(text: &str) -> bool {
    !text.chars().any(
        |c| matches!(c, '\u{300}'..='\u{36F}' | '\u{590}'..='\u{1DFF}' | '\u{FB1D}'..='\u{FEFF}'),
    )
}

/// Ce que l'ordinateur connaît déjà : favoris, onglets ouverts, favoris importés, historique.
fn known(state: &State, query: &str, short: impl Fn(&str) -> String) -> Vec<Suggestion> {
    let words: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let matches = |title: &str, url: &str| {
        let text = format!("{title} {url}").to_lowercase();
        words.iter().all(|word| text.contains(word.as_str()))
    };
    let row = |title: &str, url: &str, favicon: &Option<Rc<Favicon>>, tag, command| Suggestion {
        kind: Kind::Known,
        glyph: Glyph::Site {
            tile: tile_for(url),
            favicon: favicon.clone(),
        },
        title: title.into(),
        sub: short(url),
        tag: tr(tag).into(),
        command,
    };

    let space = state.space();
    let favorites: Vec<_> = (space.favorites.iter().enumerate())
        .filter(|(_, f)| matches(&f.title, &f.url))
        .take(PER_SOURCE)
        .collect();
    let mut out: Vec<_> = (favorites.iter())
        .map(|&(index, f)| {
            let command = Command::OpenFavorite(index);
            row(&f.title, &f.url, &f.favicon, "Favourite", command)
        })
        .collect();
    // L'onglet d'un favori resté chez lui est déjà proposé juste au-dessus.
    let home = |t: &Tab| {
        let own = |(_, f): &(usize, &Favorite)| f.tab == Some(t.id) && f.url == t.url;
        favorites.iter().any(own)
    };
    let tabs = (space.tabs.iter())
        .filter(|t| Some(t.id) != space.active && !home(t) && matches(t.name(), &t.url))
        .take(PER_SOURCE);
    out.extend(tabs.map(|t| row(t.name(), &t.url, &t.favicon, "Tab", Command::Activate(t.id))));
    let filed = (state.bookmarks.iter().map(|b| &b.link))
        .filter(|link| matches(&link.title, &link.url))
        .take(PER_SOURCE);
    out.extend(filed.map(|link| {
        let command = Command::Navigate(link.url.clone());
        row(&link.title, &link.url, &None, "Bookmark", command)
    }));
    let listed = |url: &str| {
        space.favorites.iter().any(|f| f.url == url) || space.tabs.iter().any(|t| t.url == url)
    };
    let visits = (state.history.iter())
        .filter(|v| !listed(&v.url) && matches(&v.title, &v.url))
        .take(PER_SOURCE);
    out.extend(visits.map(|v| {
        let command = Command::Navigate(v.url.clone());
        row(&v.title, &v.url, &None, "History", command)
    }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::{Event, WARM_TABS};

    fn tags(found: &[Suggestion]) -> Vec<&str> {
        found.iter().map(|s| s.tag.as_str()).collect()
    }

    #[test]
    fn mixes_local_sources_and_never_lists_the_active_tab() {
        let suggest = |state: &State, typed: &str| suggest(state, typed, Finder::Aero, &[]);
        let mut state = State::new(WARM_TABS);
        state.seed_demo();
        let first = state.space().tabs[0].id;
        state.update(Event::Command(Command::Activate(first)));
        assert!(suggest(&state, "  ").is_empty());

        assert_eq!(tags(&suggest(&state, "rust")), ["Ask AERO", "Tab"]);
        // Un favori ouvre son onglet, et n'est pas proposé deux fois une fois ouvert.
        let youtube = suggest(&state, "youtube");
        assert_eq!(youtube[1].command, Command::OpenFavorite(0));
        state.update(Event::Command(Command::OpenFavorite(0)));
        state.update(Event::Command(Command::Activate(first)));
        assert_eq!(tags(&suggest(&state, "youtube")), ["Ask AERO", "Favourite"]);
        assert!(
            suggest(&state, "aero")
                .iter()
                .all(|s| s.command != Command::Activate(first))
        );
    }

    #[test]
    fn the_first_row_is_what_enter_does() {
        let state = State::new(WARM_TABS);
        let guesses = ["écran 27 pouces".to_string()];
        for finder in Finder::ALL {
            let found = suggest(&state, " ecran 27 ", finder, &guesses);
            assert_eq!(found[0].title, "ecran 27");
            assert_eq!(found[0].tag, says(finder));
            let go = |text| Command::Navigate(finder.url(text));
            assert_eq!(found[0].command, go("ecran 27"));
            // Une prédiction va au même endroit, et montre ce qu'elle ajoute.
            assert_eq!(found[1].command, go("écran 27 pouces"));
            assert_eq!(found[1].kind, Kind::Guess("écran 27".len()));
            assert_eq!(aim(" ecran 27 ", finder), Some(finder.url("ecran 27")));

            // Une adresse s'ouvre, où que l'on cherche ; elle n'attend aucune prédiction.
            let found = suggest(&state, "rust-lang.org", finder, &guesses);
            let open = Command::Navigate("https://rust-lang.org".into());
            assert_eq!(found[0].command, open);
            assert_eq!(found[0].title, "Open rust-lang.org");
            assert_eq!(tags(&found), ["", &says(finder)]);
            let aimed = aim("rust-lang.org", finder).map(Command::Navigate);
            assert_eq!(aimed, Some(open));
        }
        assert_eq!(aim("  ", Finder::Aero), None);
        // L'adresse d'une réponse garde sa question ; sans question, c'est la page.
        let answer = Finder::Aero.url("écran 27 & plus");
        assert_eq!(aim(&answer, Finder::Engine), Some(answer.clone()));
        let open = Some(Command::Navigate(answer.clone()));
        let found = suggest(&state, &answer, Finder::ChatGpt, &[]);
        assert_eq!(found.first().map(|s| s.command.clone()), open);
        let bare = aim("aero://ask/?q=+", Finder::Engine);
        assert_eq!(bare.as_deref(), Some("aero://ask/"));
    }

    #[test]
    fn predictions_leave_room_and_never_repeat_the_text() {
        let mut state = State::new(WARM_TABS);
        state.seed_demo();
        let guesses: Vec<_> = (0..8).map(|i| format!("a mot {i}")).collect();
        let found = suggest(&state, "a", Finder::Engine, &guesses);
        let known: Vec<_> = found.iter().map(|s| s.kind == Kind::Known).collect();
        assert_eq!(known, [false, false, false, false, true, true, true]);
        assert!(suggest(&state, "a", Finder::Engine, &[]).len() <= MOST);
        // Rien de connu : les prédictions prennent la place.
        assert_eq!(
            suggest(&state, "a mot", Finder::Engine, &guesses).len(),
            MOST
        );
        let found = suggest(&state, "A MOT 3", Finder::Engine, &guesses);
        assert!(found[1..].iter().all(|s| s.title != "a mot 3"));
    }

    #[test]
    fn a_word_whose_letters_join_is_shown_whole() {
        let state = State::new(WARM_TABS);
        let kind = |typed: &str, text: &str| {
            suggest(&state, typed, Finder::Engine, &[text.into()])[1].kind
        };
        assert_eq!(kind("éc", "école"), Kind::Guess("éc".len()));
        assert_eq!(kind("東", "東京"), Kind::Guess("東".len()));
        for (typed, text) in [
            ("مطع", "مطعم"),
            ("של", "שלום"),
            ("क", "कि"),
            ("e", "e\u{301}te"),
        ] {
            assert_eq!(kind(typed, text), Kind::Guess(0), "{text}");
        }
    }

    #[test]
    fn an_open_favourite_is_found_by_the_title_of_its_page() {
        let suggest = |state: &State, typed: &str| suggest(state, typed, Finder::Engine, &[]);
        let mut state = State::new(WARM_TABS);
        state.update(Event::Command(Command::OpenFavorite(3)));
        let tab = state.active_id().unwrap();
        let title = "Blinding Lights • The Weeknd".into();
        state.update(Event::Title { tab, title });
        state.update(Event::Command(Command::NewTab));
        let found = suggest(&state, "weeknd");
        assert!(found.iter().any(|s| s.command == Command::Activate(tab)));
        // Déjà proposé en favori, il ne l'est pas une seconde fois.
        let found = suggest(&state, "spotify");
        assert!(found.iter().all(|s| s.command != Command::Activate(tab)));
    }
}

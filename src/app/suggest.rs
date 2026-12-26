//! Suggestions locales de la barre d'adresse : favoris, onglets ouverts, historique de
//! session. Rien n'est envoyé sur le réseau pendant la frappe.

use std::rc::Rc;

use super::state::{Command, Favicon, Favorite, State, Tab};
use crate::lang::{fill, tr};
use crate::navigation::{
    display_parts, engine, host_of, is_address, normalize_user_input, search_url,
};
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

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub section: &'static str,
    pub glyph: Glyph,
    pub title: String,
    pub sub: String,
    pub tag: &'static str,
    pub command: Command,
}

const PER_SECTION: usize = 3;

pub fn suggest(state: &State, input: &str) -> Vec<Suggestion> {
    let query = input.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let search = Suggestion {
        section: tr("Search"),
        glyph: Glyph::Icon(Icon::Search),
        title: fill("Search for “{}”", &[query]),
        sub: engine().label().into(),
        tag: tr("Search"),
        command: Command::Navigate(search_url(query)),
    };
    let mut out = Vec::new();
    if let Some(url) = normalize_user_input(query).filter(|_| is_address(query)) {
        let (domain, rest) = display_parts(&url);
        out.push(Suggestion {
            section: tr("Address"),
            glyph: Glyph::Icon(Icon::Globe),
            title: fill("Open {}", &[&(domain + &rest)]),
            sub: host_of(&url).to_string(),
            tag: tr("Open"),
            command: Command::Navigate(url),
        });
    }
    out.push(search);

    let words: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let matches = |title: &str, url: &str| {
        let text = format!("{title} {url}").to_lowercase();
        words.iter().all(|word| text.contains(word.as_str()))
    };
    let site = |url: &str, favicon: &Option<Rc<Favicon>>| Glyph::Site {
        tile: tile_for(url),
        favicon: favicon.clone(),
    };
    let short = |url: &str| {
        let (domain, rest) = display_parts(url);
        domain + &rest
    };

    let space = state.space();
    let favorites: Vec<_> = (space.favorites.iter().enumerate())
        .filter(|(_, f)| matches(&f.title, &f.url))
        .take(PER_SECTION)
        .collect();
    out.extend(favorites.iter().map(|&(index, f)| Suggestion {
        section: tr("Favourites"),
        glyph: site(&f.url, &f.favicon),
        title: f.title.clone(),
        sub: short(&f.url),
        tag: tr("Favourite"),
        command: Command::OpenFavorite(index),
    }));
    let filed = (state.bookmarks.iter())
        .filter(|b| matches(&b.link.title, &b.link.url))
        .take(PER_SECTION);
    out.extend(filed.map(|b| Suggestion {
        section: tr("Bookmarks"),
        glyph: site(&b.link.url, &None),
        title: b.link.title.clone(),
        sub: short(&b.link.url),
        tag: tr("Bookmark"),
        command: Command::Navigate(b.link.url.clone()),
    }));
    // L'onglet d'un favori resté chez lui est déjà proposé juste au-dessus.
    let home = |t: &Tab| {
        let own = |(_, f): &(usize, &Favorite)| f.tab == Some(t.id) && f.url == t.url;
        favorites.iter().any(own)
    };
    let tabs = space
        .tabs
        .iter()
        .filter(|t| Some(t.id) != space.active && !home(t) && matches(t.name(), &t.url))
        .take(PER_SECTION);
    out.extend(tabs.map(|t| Suggestion {
        section: tr("Open tabs"),
        glyph: site(&t.url, &t.favicon),
        title: t.name().into(),
        sub: short(&t.url),
        tag: tr("Tab"),
        command: Command::Activate(t.id),
    }));
    let listed = |url: &str| {
        space.favorites.iter().any(|f| f.url == url) || space.tabs.iter().any(|t| t.url == url)
    };
    let visits = state
        .history
        .iter()
        .filter(|v| !listed(&v.url) && matches(&v.title, &v.url))
        .take(PER_SECTION);
    out.extend(visits.map(|v| Suggestion {
        section: tr("History"),
        glyph: site(&v.url, &None),
        title: v.title.clone(),
        sub: short(&v.url),
        tag: "",
        command: Command::Navigate(v.url.clone()),
    }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::{Event, WARM_TABS};

    #[test]
    fn mixes_local_sources_and_never_lists_the_active_tab() {
        let mut state = State::new(WARM_TABS);
        state.seed_demo();
        let first = state.space().tabs[0].id;
        state.update(Event::Command(Command::Activate(first)));
        assert!(suggest(&state, "  ").is_empty());

        let sections = |found: &[Suggestion]| found.iter().map(|s| s.section).collect::<Vec<_>>();
        assert_eq!(sections(&suggest(&state, "rust")), ["Search", "Open tabs"]);
        // Un favori ouvre son onglet, et n'est pas proposé deux fois une fois ouvert.
        let youtube = suggest(&state, "youtube");
        assert_eq!(youtube[1].command, Command::OpenFavorite(0));
        state.update(Event::Command(Command::OpenFavorite(0)));
        state.update(Event::Command(Command::Activate(first)));
        assert_eq!(
            sections(&suggest(&state, "youtube")),
            ["Search", "Favourites"]
        );
        assert!(
            suggest(&state, "aero")
                .iter()
                .all(|s| s.command != Command::Activate(first))
        );

        let found = suggest(&state, "rust-lang.org");
        assert_eq!(
            found[0].command,
            Command::Navigate("https://rust-lang.org".into())
        );
        assert_eq!(found[1].tag, "Search");
    }

    #[test]
    fn an_open_favourite_is_found_by_the_title_of_its_page() {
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

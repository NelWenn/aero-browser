//! Suggestions locales de la barre d'adresse : favoris, onglets ouverts, historique de
//! session. Rien n'est envoyé sur le réseau pendant la frappe.

use std::rc::Rc;

use super::state::{Command, Favicon, State};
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
        section: "Search",
        glyph: Glyph::Icon(Icon::Search),
        title: format!("Search for “{query}”"),
        sub: engine().label().into(),
        tag: "Search",
        command: Command::Navigate(search_url(query)),
    };
    let mut out = Vec::new();
    if let Some(url) = normalize_user_input(query).filter(|_| is_address(query)) {
        let (domain, rest) = display_parts(&url);
        out.push(Suggestion {
            section: "Address",
            glyph: Glyph::Icon(Icon::Globe),
            title: format!("Open {domain}{rest}"),
            sub: host_of(&url).to_string(),
            tag: "Open",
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
    let favorites = space
        .favorites
        .iter()
        .filter(|f| matches(&f.title, &f.url))
        .take(PER_SECTION);
    out.extend(favorites.map(|f| Suggestion {
        section: "Favourites",
        glyph: site(&f.url, &f.favicon),
        title: f.title.clone(),
        sub: short(&f.url),
        tag: "Favourite",
        command: Command::Navigate(f.url.clone()),
    }));
    let filed = (state.bookmarks.iter())
        .filter(|b| matches(&b.link.title, &b.link.url))
        .take(PER_SECTION);
    out.extend(filed.map(|b| Suggestion {
        section: "Bookmarks",
        glyph: site(&b.link.url, &None),
        title: b.link.title.clone(),
        sub: short(&b.link.url),
        tag: "Bookmark",
        command: Command::Navigate(b.link.url.clone()),
    }));
    let tabs = space
        .tabs
        .iter()
        .filter(|t| Some(t.id) != space.active && matches(&t.title, &t.url))
        .take(PER_SECTION);
    out.extend(tabs.map(|t| Suggestion {
        section: "Open tabs",
        glyph: site(&t.url, &t.favicon),
        title: t.title.clone(),
        sub: short(&t.url),
        tag: "Tab",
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
        section: "History",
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

        let found = suggest(&state, "rust");
        let sections: Vec<&str> = found.iter().map(|s| s.section).collect();
        assert_eq!(sections, ["Search", "Favourites", "Open tabs"]);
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
}

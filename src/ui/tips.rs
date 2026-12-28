//! Texte des infobulles (nom de l'action et raccourci, ou titre et domaine d'un site) et noms lus
//! par les lecteurs d'écran.

use super::layout::Hit;
use crate::app::state::{Flight, SidebarMode, State, Trust};
use crate::lang::{fill, tr};
use crate::navigation::{Page, display_parts};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tip {
    pub title: String,
    pub sub: String,
    /// Posée à droite de la sidebar, avec une pointe.
    pub side: bool,
}

fn flight(state: &State) -> &'static str {
    match state.options.flight {
        Flight::Cruise => "Glide: use as little memory as possible",
        Flight::Glide => "Cruise: animated and instant",
    }
}

pub fn tip(state: &State, hit: Hit) -> Option<Tip> {
    let rail = state.sidebar == SidebarMode::Rail;
    let tab = state.active();
    let named = |title: &str, sub: &str| {
        Some(Tip {
            title: title.into(),
            sub: sub.into(),
            side: false,
        })
    };
    let beside = |title: &str, sub: &str| {
        Some(Tip {
            title: title.into(),
            sub: sub.into(),
            side: true,
        })
    };
    // Une action et son raccourci.
    let action = |title: &'static str, keys: &'static str| named(tr(title), tr(keys));
    let along = |title: &'static str, keys: &'static str| beside(tr(title), tr(keys));
    match hit {
        Hit::Space if rail => beside(&state.space().name, tr("Space")),
        Hit::SpaceDot(index) => named(&state.spaces.get(index)?.name, tr("Space")),
        Hit::SidebarToggle => {
            let next = match state.sidebar {
                SidebarMode::Expanded => "Compact sidebar",
                SidebarMode::Rail => "Immersive mode",
                SidebarMode::Hidden => "Show the sidebar",
            };
            action(next, "Ctrl+Shift+S")
        }
        Hit::Favorite(index) => {
            let favorite = state.space().favorites.get(index)?;
            // Ouvert, il montre la page où il en est.
            let tab = favorite.tab.and_then(|id| state.tab(id));
            let (title, url) = tab.map_or((favorite.title.as_str(), &favorite.url), |tab| {
                (tab.label(), &tab.url)
            });
            let place = if rail { beside } else { named };
            place(title, &display_parts(url).0)
        }
        Hit::AddTab => action("New tab", "Ctrl+T"),
        Hit::NewTab if rail => along("New tab", "Ctrl+T"),
        Hit::History if rail => along("History", "Ctrl+H"),
        Hit::Downloads if rail => along("Downloads", "Ctrl+J"),
        Hit::Settings if rail => along("Settings", "Ctrl+,"),
        Hit::Flight if rail => along(flight(state), "Ctrl+Shift+G"),
        Hit::Flight => action(flight(state), "Ctrl+Shift+G"),
        Hit::History => action("History", "Ctrl+H"),
        Hit::Downloads => action("Downloads", "Ctrl+J"),
        Hit::Settings => action("Settings", "Ctrl+,"),
        // Sidebar développée : seulement si le titre est coupé (`win32::show_tip`).
        Hit::Tab(id) => {
            let tab = state.tab(id)?;
            beside(tab.label(), &display_parts(&tab.url).0)
        }
        Hit::CloseTab(_) => action("Close tab", "Ctrl+W"),
        Hit::Back => action("Back", "Alt+←"),
        Hit::Forward => action("Forward", "Alt+→"),
        Hit::Site => action("Site security and address", ""),
        Hit::Reload if tab.is_some_and(|t| t.loading) => action("Stop loading", "Esc"),
        Hit::Reload => action("Reload", "F5"),
        Hit::Star if !state.can_favorite() => action("This page can’t be a favourite", ""),
        Hit::Star if state.favored() => action("Remove from favourites", "Ctrl+D"),
        Hit::Star => action("Add to favourites", "Ctrl+D"),
        Hit::Assistant if state.private => action("Private browsing", ""),
        Hit::Assistant if state.answering() => action("The conversation is on this page", ""),
        Hit::Assistant => action("Ask about this page", "Ctrl+Shift+A"),
        Hit::Menu => action("AERO menu", ""),
        _ => None,
    }
}

/// Nom d'une zone pour un lecteur d'écran.
pub fn name(state: &State, hit: Hit, maximized: bool) -> Option<String> {
    let name = match hit {
        Hit::Space => fill("Current space: {}", &[&state.space().name]),
        Hit::SpaceDot(index) => fill("Space: {}", &[&state.spaces.get(index)?.name]),
        Hit::Group(id) => {
            let group = state.space().groups.iter().find(|g| g.id == id)?;
            let fold = if group.collapsed {
                "collapsed"
            } else {
                "expanded"
            };
            fill("Group {}, {}", &[&group.name, tr(fold)])
        }
        Hit::Tab(id) => state.tab(id)?.label().into(),
        Hit::CloseTab(id) => fill("Close tab {}", &[state.tab(id)?.name()]),
        Hit::NewTab => tr("New tab").into(),
        Hit::Address => {
            let mut name = tr("Address and search").to_string();
            if let Some(tab) = state.active().filter(|t| t.page() != Some(Page::NewTab)) {
                let (domain, rest) = display_parts(tab.shown_url());
                name = fill("Address and search: {}", &[&(domain + &rest)]);
                name += tr(match tab.trust() {
                    Trust::Secure => ", secure connection",
                    Trust::Plain => ", connection not secure",
                    Trust::Refused => ", certificate refused",
                    Trust::Internal | Trust::File | Trust::Unknown => "",
                });
            }
            name
        }
        // Le nom dit ce que fera le bouton : son état ne se voit qu'à sa lumière.
        Hit::Assistant if state.private => tr("Private browsing").into(),
        Hit::Assistant if state.chatting() => tr("Close the assistant").into(),
        Hit::Assistant if !state.answering() => tr("Open the assistant").into(),
        Hit::Minimize => tr("Minimise").into(),
        Hit::Maximize if maximized => tr("Restore").into(),
        Hit::Maximize => tr("Maximise").into(),
        Hit::Close => tr("Close").into(),
        _ => tip(state, hit)?.title,
    };
    Some(name)
}

/// Faux pour un bouton affiché mais sans effet sur la page du moment.
pub fn enabled(state: &State, hit: Hit) -> bool {
    match hit {
        Hit::Back => state.active().is_some_and(|t| t.can_back),
        Hit::Forward => state.active().is_some_and(|t| t.can_forward),
        Hit::Star => state.can_favorite(),
        Hit::Assistant => !state.answering(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::{Command, Event, WARM_TABS};
    use crate::ui::layout::{DEFAULT_WINDOW, Input, RAIL, compute};

    #[test]
    fn every_zone_is_named_for_screen_readers() {
        let mut state = State::new(WARM_TABS);
        state.seed_demo();
        state.update(Event::Command(Command::ActivateIndex(1)));
        for (mode, fold, sidebar_w) in [
            (SidebarMode::Expanded, 0.0, state.sidebar_width),
            (SidebarMode::Rail, 1.0, RAIL),
            (SidebarMode::Hidden, 0.0, 0.0),
        ] {
            state.sidebar = mode;
            let layout = compute(&Input {
                state: &state,
                size: DEFAULT_WINDOW,
                fold,
                sidebar_w,
                chat: (0.0, 0.0),
                floating: mode == SidebarMode::Hidden,
                scroll: 0.0,
                fullscreen: false,
                address_w: 80.0,
            });
            let zones = layout.items.iter().map(|item| item.hit);
            for hit in zones.filter(|hit| hit.command().is_some()) {
                let name = name(&state, hit, false);
                assert!(
                    name.is_some_and(|n| !n.trim().is_empty()),
                    "{mode:?} {hit:?}"
                );
            }
        }
        assert_eq!(
            name(&state, Hit::Maximize, true).as_deref(),
            Some("Restore")
        );
        assert!(!enabled(&state, Hit::Forward));
    }

    #[test]
    fn the_assistant_button_says_what_it_will_do() {
        let mut state = State::new(WARM_TABS);
        state.seed_demo();
        state.update(Event::Command(Command::ActivateIndex(1)));
        let tab = state.active_id().unwrap();
        let mut told = |event| {
            state.update(event);
            let hit = Hit::Assistant;
            let name = name(&state, hit, false).unwrap();
            (name, enabled(&state, hit), state.chatting())
        };
        let go = |url: &str| Event::Address {
            tab,
            url: url.into(),
        };
        let toggle = || Event::Command(Command::ToggleAssistant);
        let open = ("Close the assistant".to_string(), true, true);
        let shut = ("Open the assistant".to_string(), true, false);
        assert_eq!(told(toggle()), open);
        assert_eq!(told(toggle()), shut);
        assert_eq!(told(toggle()), open);
        // La page de réponse est déjà la conversation : le panneau s'efface, puis revient.
        let (name, usable, shown) = told(go("aero://ask/?q=air"));
        assert_eq!(name, "The conversation is on this page");
        assert!(!usable && !shown);
        assert!(!told(toggle()).2);
        assert_eq!(told(go("https://example.com/")), open);
    }

    #[test]
    fn icon_only_controls_are_all_named() {
        let mut state = State::new(WARM_TABS);
        for hit in [
            Hit::SidebarToggle,
            Hit::AddTab,
            Hit::History,
            Hit::Downloads,
            Hit::Settings,
            Hit::Flight,
            Hit::Back,
            Hit::Forward,
            Hit::Reload,
            Hit::Star,
            Hit::Assistant,
            Hit::Menu,
        ] {
            assert!(
                tip(&state, hit).is_some_and(|t| !t.title.is_empty() && !t.side),
                "{hit:?}"
            );
        }
        state.sidebar = SidebarMode::Rail;
        for hit in [
            Hit::Space,
            Hit::NewTab,
            Hit::History,
            Hit::Downloads,
            Hit::Settings,
            Hit::Flight,
        ] {
            assert!(tip(&state, hit).is_some_and(|t| t.side), "{hit:?}");
        }
    }
}

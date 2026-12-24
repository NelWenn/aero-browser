//! Texte des infobulles (nom de l'action et raccourci, ou titre et domaine d'un site) et noms lus
//! par les lecteurs d'écran.

use super::layout::Hit;
use crate::app::state::{SidebarMode, State, Trust};
use crate::navigation::{Page, display_parts};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tip {
    pub title: String,
    pub sub: String,
    /// Posée à droite de la sidebar, avec une pointe.
    pub side: bool,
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
    match hit {
        Hit::Space if rail => beside(&state.space().name, "Espace de travail"),
        Hit::SpaceDot(index) => named(&state.spaces.get(index)?.name, "Espace de travail"),
        Hit::SidebarToggle if state.sidebar == SidebarMode::Hidden => {
            named("Garder la barre latérale", "Ctrl+Shift+S")
        }
        Hit::SidebarToggle if rail => beside("Masquer la barre latérale", "Ctrl+Shift+S"),
        Hit::SidebarToggle => named("Réduire la barre latérale", "Ctrl+Shift+S"),
        Hit::ShowSidebar => named("Afficher la barre latérale", "Ctrl+Shift+S"),
        Hit::Favorite(index) => {
            let favorite = state.space().favorites.get(index)?;
            named(&favorite.title, &display_parts(&favorite.url).0)
        }
        Hit::AddTab => named("Nouvel onglet", "Ctrl+T"),
        Hit::NewTab if rail => beside("Nouvel onglet", "Ctrl+T"),
        Hit::History if rail => beside("Historique", "Ctrl+H"),
        Hit::Downloads if rail => beside("Téléchargements", "Ctrl+J"),
        Hit::Settings if rail => beside("Paramètres", "Ctrl+,"),
        Hit::History => named("Historique", "Ctrl+H"),
        Hit::Downloads => named("Téléchargements", "Ctrl+J"),
        Hit::Settings => named("Paramètres", "Ctrl+,"),
        // Sidebar développée : seulement si le titre est coupé (`win32::show_tip`).
        Hit::Tab(id) => {
            let tab = state.tab(id)?;
            beside(tab.label(), &display_parts(&tab.url).0)
        }
        Hit::CloseTab(_) => named("Fermer l’onglet", "Ctrl+W"),
        Hit::Back => named("Page précédente", "Alt+←"),
        Hit::Forward => named("Page suivante", "Alt+→"),
        Hit::Site => named("Sécurité et adresse du site", ""),
        Hit::Reload if tab.is_some_and(|t| t.loading) => named("Arrêter le chargement", "Échap"),
        Hit::Reload => named("Actualiser", "F5"),
        Hit::Star if !state.can_favorite() => named("Cette page ne peut pas devenir un favori", ""),
        Hit::Star if tab.is_some_and(|t| state.is_favorite(&t.url)) => {
            named("Retirer des favoris", "Ctrl+D")
        }
        Hit::Star => named("Ajouter aux favoris", "Ctrl+D"),
        Hit::Menu => named("Menu AERO", ""),
        _ => None,
    }
}

/// Nom d'une zone pour un lecteur d'écran.
pub fn name(state: &State, hit: Hit, maximized: bool) -> Option<String> {
    let name = match hit {
        Hit::Space => format!("Espace de travail : {}", state.space().name),
        Hit::SpaceDot(index) => format!("Espace {}", state.spaces.get(index)?.name),
        Hit::Group(id) => {
            let group = state.space().groups.iter().find(|g| g.id == id)?;
            let fold = if group.collapsed {
                "replié"
            } else {
                "déplié"
            };
            format!("Groupe {}, {fold}", group.name)
        }
        Hit::Tab(id) => state.tab(id)?.label().into(),
        Hit::CloseTab(id) => format!("Fermer l’onglet {}", state.tab(id)?.title),
        Hit::NewTab => "Nouvel onglet".into(),
        Hit::Address => {
            let mut name = String::from("Adresse et recherche");
            if let Some(tab) = state.active().filter(|t| t.page() != Some(Page::NewTab)) {
                let (domain, rest) = display_parts(tab.shown_url());
                name += &format!(" : {domain}{rest}");
                name += match tab.trust() {
                    Trust::Secure => ", connexion sécurisée",
                    Trust::Plain => ", connexion non sécurisée",
                    Trust::Refused => ", certificat refusé",
                    Trust::Internal | Trust::File | Trust::Unknown => "",
                };
            }
            name
        }
        Hit::Minimize => "Réduire".into(),
        Hit::Maximize if maximized => "Restaurer".into(),
        Hit::Maximize => "Agrandir".into(),
        Hit::Close => "Fermer".into(),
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
        for (mode, sidebar_w) in [
            (SidebarMode::Expanded, state.sidebar_width),
            (SidebarMode::Rail, RAIL),
            (SidebarMode::Hidden, 0.0),
        ] {
            state.sidebar = mode;
            let layout = compute(&Input {
                state: &state,
                size: DEFAULT_WINDOW,
                mode,
                sidebar_w,
                strip: f32::from(mode != SidebarMode::Expanded),
                scroll: 0.0,
                fullscreen: false,
                peek: false,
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
            Some("Restaurer")
        );
        assert!(!enabled(&state, Hit::Forward));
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
            Hit::Back,
            Hit::Forward,
            Hit::Reload,
            Hit::Star,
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
        ] {
            assert!(tip(&state, hit).is_some_and(|t| t.side), "{hit:?}");
        }
    }
}

//! Accueil d'un nouvel onglet (`app::home`) dans le modèle : ce que la personne y règle, et les
//! icônes de ses sites.

use std::collections::HashMap;

use super::*;
use crate::app::home::{self, Home, site_name};

/// Icônes gardées en mémoire pour des sites sans onglet ni favori.
const MAX_SEEN: usize = 128;

impl State {
    /// Reprend l'accueil enregistré. Illisible, il redevient celui du début.
    pub fn restore_home(&mut self, text: &str) {
        self.home = match Home::read(text) {
            Some(home) => home.settled(&Home::default()),
            None => Home {
                places: home::places(&self.bookmarks),
                ..Home::default()
            },
        };
    }

    /// Accueil réglé dans la page de cet onglet, qui ne connaît que le nombre des sites masqués et choisit
    /// la ville à part.
    /// `turn` : le tour dont elle est partie. Un autre a changé l'accueil depuis : son envoi l'effacerait,
    /// elle va recevoir celui d'à présent.
    pub(super) fn set_home(&mut self, tab: TabId, home: Home, turn: u32) {
        if self.home_by != Some(tab) {
            if self.home_turn != turn {
                return;
            }
            self.home_turn += 1;
            self.home_by = Some(tab);
        }
        let (hidden, city) = (std::mem::take(&mut self.home.hidden), self.home.city.take());
        self.home = Home {
            hidden,
            city,
            ..home
        }
        .settled(&self.home);
    }

    /// La dernière page à avoir changé l'accueil : elle le connaît donc.
    pub fn shaped_home(&self, tab: TabId) -> bool {
        self.home_by == Some(tab)
    }

    /// Le thème a changé : les ciels connus sont ceux de l'autre. La page affichée garde le sien, qu'elle
    /// va changer sous les yeux.
    pub(super) fn forget_skies(&mut self) {
        let shown = self.sky().and(self.active_id());
        self.sky = None;
        for tab in self.spaces.iter_mut().flat_map(|s| &mut s.tabs) {
            tab.sky = tab.sky.filter(|_| Some(tab.id) == shown);
        }
    }

    /// Sites souvent ouverts, sans les favoris ni ceux que la personne a masqués. Aucun quand
    /// l'historique est coupé.
    pub fn often(&self) -> Vec<String> {
        if !self.options.history || !self.home.often {
            return Vec::new();
        }
        let favorites = self.space().favorites.iter().map(|f| &f.url);
        let skip = favorites.chain(&self.home.hidden);
        home::often(&self.history, skip, unix_now())
    }

    /// Ajoute une adresse aux favoris, sans l'ouvrir.
    pub(super) fn star(&mut self, text: &str, fx: &mut Vec<Effect>) {
        let Some(url) = typed_address(text, fx) else {
            return;
        };
        let favorites = &self.space().favorites;
        if favorites.iter().any(|f| f.url == url) {
            fx.push(Effect::Toast("This page is already in your favourites"));
        } else if favorites.len() >= VISIBLE_FAVORITES {
            fx.push(Effect::Toast("Favourites are full: remove one first"));
        } else {
            let mut favorite = Favorite::new(&site_name(&url), &url);
            favorite.favicon = self.known_icons().remove(&icon_key(&url));
            self.spaces[self.current].favorites.push(favorite);
        }
    }

    /// Retient l'icône d'un site : l'accueil le montre encore quand son onglet est fermé.
    pub(super) fn remember_icon(&mut self, url: &str, icon: &Rc<Favicon>) {
        if is_web(url) {
            let key = icon_key(url);
            self.seen.retain(|(known, _)| *known != key);
            self.seen.insert(0, (key, Rc::clone(icon)));
            self.seen.truncate(MAX_SEEN);
        }
    }

    /// Icônes connues par site (`icon_key`), celles des favoris et des onglets d'abord.
    pub fn known_icons(&self) -> HashMap<String, Rc<Favicon>> {
        let mut out: HashMap<_, _> = self.seen.iter().cloned().collect();
        let tabs = self.all_tabs().map(|t| (&t.url, &t.favicon));
        let favorites = self.spaces.iter().flat_map(|s| &s.favorites);
        for (url, icon) in tabs.chain(favorites.map(|f| (&f.url, &f.favicon))) {
            if let Some(icon) = icon.as_ref().filter(|_| is_web(url)) {
                out.insert(icon_key(url), Rc::clone(icon));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::home::{FAVORITES, OFTEN, Place};

    fn run(state: &mut State, command: Command) -> Vec<Effect> {
        state.update(Event::Command(command))
    }

    fn icon(id: u64) -> Rc<Favicon> {
        Rc::new(Favicon {
            id,
            width: 1,
            height: 1,
            bgra: vec![id as u8; 4],
            tint: None,
            png: vec![1],
        })
    }

    /// Une visite de ce site, à l'instant.
    fn visit(url: &str) -> Link {
        Link {
            title: "Titre".into(),
            url: url.into(),
            at: unix_now(),
        }
    }

    fn folder(site: &str) -> Place {
        Place {
            id: "d1".into(),
            name: "Travail".into(),
            at: 0.5,
            sites: vec![site.into()],
        }
    }

    #[test]
    fn a_site_becomes_a_favourite_from_its_address() {
        let mut state = State::new(2);
        let had = state.space().favorites.len();
        let mut star = |text: &str| run(&mut state, Command::AddFavorite(text.into()));
        assert_eq!(
            star("moi:secret@github.com"),
            [Effect::Toast("Enter a web address, such as example.com")]
        );
        assert_eq!(star("github.com"), []);
        assert_eq!(
            star("https://github.com/"),
            [Effect::Toast("This page is already in your favourites")]
        );
        for bad in ["", "deux mots", "javascript:alert(1)", "aero://settings/"] {
            assert_eq!(star(bad).len(), 1, "{bad}");
        }
        assert_eq!(state.space().favorites.len(), had + 1);
        let added = &state.space().favorites[had];
        assert_eq!(
            (added.title.as_str(), added.url.as_str()),
            ("GitHub", "https://github.com/")
        );
        for i in 0..VISIBLE_FAVORITES {
            run(
                &mut state,
                Command::AddFavorite(format!("https://site{i}.fr/")),
            );
        }
        assert_eq!(state.space().favorites.len(), VISIBLE_FAVORITES);
        let full = Effect::Toast("Favourites are full: remove one first");
        assert_eq!(run(&mut state, Command::AddFavorite("a.fr".into())), [full]);
    }

    #[test]
    fn only_a_chosen_name_is_kept_as_one() {
        let mut state = State::new(2);
        let rename = |name: &str| Command::Rename(Named::Favorite(1), name.into());
        for same in ["Gmail", " Gmail ", " "] {
            run(&mut state, rename(same));
            assert!(!state.space().favorites[1].renamed);
        }
        run(&mut state, rename("Courrier"));
        run(&mut state, Command::OpenFavorite(1));
        let text = state.session();
        // Ce que lit AERO 0.4.0 : l'onglet suit son favori, et la ligne d'après lui est inconnue.
        let at = text.find("favorite\thttps://mail.google.com/").unwrap();
        let kinds: Vec<_> = text[at..]
            .lines()
            .take(4)
            .map(|l| l.split('\t').next().unwrap())
            .collect();
        assert_eq!(kinds, ["favorite", "open", "renamed", "favorite"]);

        let mut back = State::new(2);
        assert!(back.restore(&text));
        let renamed: Vec<bool> = back.space().favorites.iter().map(|f| f.renamed).collect();
        assert_eq!(renamed, [false, true, false, false, false, false]);
        assert_eq!(back.session(), text);
        // Une ligne qui ne nomme pas le favori d'avant ne compte pas.
        assert!(back.restore(&text.replace("renamed\thttps://mail", "renamed\thttps://autre")));
        assert!(back.space().favorites.iter().all(|f| !f.renamed));
    }

    #[test]
    fn the_page_changes_the_home_without_losing_what_it_does_not_know() {
        let mut state = State::new(2);
        state.history = vec![
            visit("https://a.fr/secret"),
            visit("https://www.youtube.com/x"),
        ];
        assert_eq!(state.often(), ["https://a.fr/"]);
        run(&mut state, Command::HideSite("https://a.fr/".into()));
        assert!(state.often().is_empty());
        let sent = Home {
            places: vec![Home::default().places.remove(0), folder("https://b.fr/")],
            ..Home::default()
        };
        state.update(Event::PageAction {
            tab: 1,
            command: Command::SetHome(sent, 0),
        });
        let ids: Vec<_> = state.home.places.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            (ids, state.home.hidden.len()),
            (vec![FAVORITES, OFTEN, "d1"], 1)
        );

        let mut back = State::new(2);
        back.restore_home(&state.home.json());
        assert_eq!(back.home, state.home);
        back.restore_home("{");
        assert_eq!(back.home, Home::default());

        run(&mut state, Command::UnhideSites);
        assert_eq!(state.often(), ["https://a.fr/"]);
        state.options.history = false;
        assert!(state.often().is_empty());

        // Oublier l'historique, c'est aussi oublier les sites qu'on y a masqués.
        run(&mut state, Command::HideSite("https://a.fr/".into()));
        run(&mut state, Command::ClearHistory);
        assert!(!state.home.json().contains("a.fr"));
    }

    #[test]
    fn two_pages_do_not_undo_each_other() {
        let mut state = State::new(2);
        let mut send = |tab, turn, sites: &[&str]| {
            let places = sites.iter().enumerate().map(|(i, url)| Place {
                id: format!("d{i}"),
                ..folder(url)
            });
            let home = Home {
                places: Home::default().places.into_iter().chain(places).collect(),
                ..Home::default()
            };
            let fx = state.update(Event::PageAction {
                tab,
                command: Command::SetHome(home, turn),
            });
            // Acceptée ou non, la page reçoit l'accueil d'à présent.
            assert!(
                fx.iter()
                    .any(|fx| matches!(fx, Effect::Refresh(to) if *to == tab))
            );
            (state.home.places.len() - 2, state.home_turn)
        };
        // Une page envoie plusieurs réglages sans attendre la réponse au premier.
        assert_eq!(send(1, 0, &["https://a.fr/"]), (1, 1));
        assert_eq!(send(1, 0, &["https://a.fr/", "https://b.fr/"]), (2, 1));
        // L'autre est restée à l'accueil d'avant, puis a reçu celui d'à présent.
        assert_eq!(send(2, 0, &[]), (2, 1));
        assert_eq!(send(2, 0, &[]), (2, 1));
        assert_eq!(send(2, 1, &["https://c.fr/"]), (1, 2));
        assert_eq!(send(1, 1, &[]), (1, 2));
    }

    #[test]
    fn a_new_tab_opens_under_the_last_sky() {
        let mut state = State::new(2);
        let sky = Sky {
            tones: [Rgba::default(); 9],
            feet: [Rgba::default(); 2],
            light: true,
            glass: None,
        };
        run(&mut state, Command::NewTab);
        assert_eq!(state.sky(), None);
        // Dit par la page préparée d'avance, qui n'est encore l'onglet de personne.
        state.update(Event::PageAction {
            tab: 0,
            command: Command::Sky(sky),
        });
        run(&mut state, Command::NewTab);
        assert_eq!(state.sky(), Some(sky));
        run(&mut state, Command::OpenInNewTab("https://a.fr/".into()));
        assert_eq!(state.sky(), None);

        // L'onglet affiché change de ciel sous les yeux ; les autres n'ouvrent pas sous celui d'hier.
        let home = |t: &&Tab| t.page() == Some(Page::NewTab);
        let homes: Vec<_> = state.all_tabs().filter(home).map(|t| t.id).collect();
        for &tab in &homes {
            state.update(Event::PageAction {
                tab,
                command: Command::Sky(sky),
            });
        }
        run(&mut state, Command::Activate(homes[0]));
        run(&mut state, Command::SetTheme(ThemeMode::Dark));
        assert_eq!(state.sky(), Some(sky));
        run(&mut state, Command::Activate(homes[1]));
        assert_eq!(state.sky(), None);
        run(&mut state, Command::NewTab);
        assert_eq!(state.sky(), None);
    }

    #[test]
    fn imported_folders_furnish_a_home_left_as_it_was() {
        let haul = |folder: &str, url: &str| Haul {
            filed: vec![(folder.into(), visit(url))],
            ..Haul::default()
        };
        let mut state = State::new(2);
        state.take(haul("Un", "https://a.fr/"));
        assert_eq!(state.home.places[2].name, "Un");
        // Choisir où s'ouvrent les onglets, c'est déjà l'avoir réglé.
        state.home.start = "d1".into();
        state.take(haul("Trois", "https://c.fr/"));
        assert_eq!(state.home.places.len(), 3);
        state.home.start.clear();
        state.home.places[2].name = "Voyages".into();
        state.take(haul("Deux", "https://b.fr/"));
        assert_eq!(state.home.places.len(), 3);
    }

    #[test]
    fn icons_of_the_home_outlive_their_tabs() {
        let mut state = State::new(2);
        state.home.places.push(folder("https://b.fr/x"));
        state.history = vec![visit("https://c.fr/")];
        for (id, url) in [
            (7, "https://b.fr/y"),
            (8, "https://c.fr/"),
            (9, "https://d.fr/"),
        ] {
            run(&mut state, Command::OpenInNewTab(url.into()));
            let tab = state.active_id().unwrap();
            state.update(Event::Address {
                tab,
                url: url.into(),
            });
            state.update(Event::Icon {
                tab,
                icon: Some(icon(id)),
            });
            run(&mut state, Command::CloseTab(tab));
            state.update(Event::Closed(tab));
        }
        // Rien n'est écrit sur le disque d'un site qui n'est ni dans l'accueil, ni dans l'historique.
        run(&mut state, Command::ForgetVisit("https://d.fr/".into()));
        let saved: Vec<_> = state
            .icons()
            .into_iter()
            .map(|(key, icon)| (key, icon.id))
            .collect();
        assert_eq!(saved, [("b.fr".into(), 7), ("c.fr".into(), 8)]);
        let mut back = State::new(2);
        back.home = state.home.clone();
        back.give_icons(&state.icons());
        assert_eq!(back.known_icons()["b.fr"].id, 7);
    }
}

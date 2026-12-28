//! Icônes gardées d'une session à l'autre (`app::icons`).

use super::*;
use crate::navigation::icon_key;

impl State {
    /// Une icône par site, celles des favoris d'abord. Seulement les sites que `session`, l'accueil ou
    /// l'historique écrivent : le fichier des icônes n'apprend rien de plus que les leurs.
    pub fn icons(&self) -> Vec<(String, Rc<Favicon>)> {
        let mut out: Vec<(String, Rc<Favicon>)> = Vec::new();
        let favorites = self.spaces.iter().flat_map(|s| &s.favorites);
        // Une adresse demandée remplace la sienne dans la session ; l'icône, elle, est encore celle
        // de la page quittée.
        let kept = |t: &&Tab| {
            (self.options.restore || t.pinned) && icon_key(t.shown_url()) == icon_key(&t.url)
        };
        let tabs = self.all_tabs().filter(kept).map(|t| (&t.url, &t.favicon));
        for (url, icon) in favorites.map(|f| (&f.url, &f.favicon)).chain(tabs) {
            let Some(icon) = icon.as_ref().filter(|_| is_web(url)) else {
                continue;
            };
            let key = icon_key(url);
            if out.iter().all(|(known, _)| *known != key) {
                out.push((key, Rc::clone(icon)));
            }
        }
        let known = self.known_icons();
        let often = self.often();
        for url in self.home.places.iter().flat_map(|p| &p.sites).chain(&often) {
            let icon = known.get_key_value(&icon_key(url));
            if let Some((key, icon)) = icon.filter(|(key, _)| out.iter().all(|(k, _)| k != *key)) {
                out.push((key.clone(), Rc::clone(icon)));
            }
        }
        out
    }

    /// Rend ces icônes aux onglets et aux favoris qui n'en ont pas, et à l'accueil.
    pub fn give_icons(&mut self, icons: &[(String, Rc<Favicon>)]) {
        self.seen.extend(icons.iter().cloned());
        let give = |url: &str, slot: &mut Option<Rc<Favicon>>| {
            if slot.is_none() && is_web(url) {
                let key = icon_key(url);
                let known = icons.iter().find(|(known, _)| *known == key);
                *slot = known.map(|(_, icon)| Rc::clone(icon));
            }
        };
        for space in &mut self.spaces {
            for favorite in &mut space.favorites {
                give(&favorite.url, &mut favorite.favicon);
            }
            for tab in &mut space.tabs {
                give(&tab.url, &mut tab.favicon);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_follow_the_session_and_nothing_else() {
        let icon = |id| {
            Rc::new(Favicon {
                id,
                width: 1,
                height: 1,
                bgra: vec![id as u8; 4],
                tint: None,
                png: Vec::new(),
            })
        };
        let keys = |state: &State| -> Vec<(String, u64)> {
            let icons = state.icons().into_iter();
            icons.map(|(key, icon)| (key, icon.id)).collect()
        };
        let text = "aero-session 1\nspace\t1\t0\tA\nfavorite\thttps://a.fr/\tA\n\
                    tab\t1\t0\t0\thttps://b.fr/x\tB\ntab\t0\t0\t0\thttps://www.a.fr/y\tA\n\
                    tab\t0\t1\t0\thttps://c.fr/\tC\ntab\t0\t0\t0\taero://settings/\tS\n\
                    tab\t0\t0\t0\tfile:///C:/c.html\tF";
        let mut state = State::new(2);
        assert!(state.restore(text));
        let known = ["a.fr", "b.fr", "c.fr", "settings", "", "ailleurs.fr"];
        let known: Vec<_> = (1..)
            .zip(known)
            .map(|(id, key)| (key.to_string(), icon(id)))
            .collect();
        state.give_icons(&known);
        let expected = [("a.fr".into(), 1), ("b.fr".into(), 2), ("c.fr".into(), 3)];
        assert_eq!(keys(&state), expected);
        assert!(state.space().tabs[3].favicon.is_none() && state.space().tabs[4].favicon.is_none());
        // Une icône déjà là n'est pas remplacée.
        state.give_icons(&[("a.fr".into(), icon(9))]);
        assert_eq!(keys(&state)[0].1, 1);

        // L'onglet part ailleurs : la session ne nomme plus `c.fr`.
        state.update(Event::Command(Command::Navigate("https://d.fr/".into())));
        assert_eq!(keys(&state), expected[..2]);
        // Sans reprise des onglets, il ne reste que les favoris et les épinglés.
        state.spaces[0].favorites.clear();
        state.options.restore = false;
        assert_eq!(keys(&state), expected[1..2]);
    }
}

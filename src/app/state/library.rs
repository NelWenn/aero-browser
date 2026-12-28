//! Favoris repris d'un autre navigateur (ADR-028) : ceux de sa barre rejoignent les favoris de
//! l'espace, les autres gardent leur dossier.

use std::collections::HashSet;

use super::*;
use crate::app::home;
use crate::import::{Haul, Profile};

/// Un favori rangé dans un dossier, commun à tous les espaces.
#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub folder: String,
    pub link: Link,
}

/// Dossier des favoris de la barre qui ne tiennent pas dans la sidebar.
const BAR: &str = "Bookmarks bar";

/// Dossiers nommés par AERO : enregistrés en anglais, traduits par la page qui les montre.
pub const GIVEN: [&str; 4] = [BAR, "Bookmarks menu", "Other bookmarks", "Mobile bookmarks"];

/// Ce qu'une reprise a ajouté.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub bookmarks: usize,
    pub visits: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Progress {
    #[default]
    Idle,
    Running,
    Done(Summary),
    Failed,
}

/// Navigateur trouvé sur cet ordinateur, et où en est sa reprise.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub profile: Profile,
    pub progress: Progress,
}

fn clean(text: &str) -> String {
    let clean = |c: char| if c.is_control() { ' ' } else { c };
    text.chars().map(clean).collect()
}

impl State {
    /// Nouvelle liste des navigateurs trouvés. Une reprise déjà faite garde son résultat.
    pub fn set_sources(&mut self, profiles: Vec<Profile>) {
        let before = std::mem::take(&mut self.sources);
        let source = |profile: Profile| Source {
            progress: (before.iter())
                .find(|s| s.profile == profile)
                .map_or(Progress::Idle, |s| s.progress),
            profile,
        };
        self.sources = profiles.into_iter().map(source).collect();
    }

    /// Ajoute ce qu'AERO n'a pas encore. Reprendre deux fois le même navigateur ne double rien.
    pub fn take(&mut self, haul: Haul) -> Summary {
        let Haul { bar, filed, visits } = haul;
        // Tant que la personne n'a rien rangé elle-même, l'accueil reprend les dossiers les plus fournis.
        let untouched =
            self.home.places == home::places(&self.bookmarks) && self.home.start.is_empty();
        let links = |s: &Space| {
            s.favorites
                .iter()
                .map(|f| f.url.clone())
                .collect::<Vec<_>>()
        };
        let mut known: HashSet<String> = self.spaces.iter().flat_map(links).collect();
        known.extend(self.bookmarks.iter().map(|b| b.link.url.clone()));
        let before = known.len();
        let barred = bar.into_iter().map(|link| (String::new(), link));
        for (folder, link) in barred.chain(filed) {
            let url = without_credentials(&link.url);
            if !known.insert(url.clone()) {
                continue;
            }
            let title = clean(&link.title);
            let favorites = &mut self.spaces[self.current].favorites;
            if folder.is_empty() && favorites.len() < VISIBLE_FAVORITES {
                let title = if title.is_empty() {
                    fallback_title(&url)
                } else {
                    title
                };
                favorites.push(Favorite::new(&title, &url));
                continue;
            }
            let folder = if folder.is_empty() {
                BAR.into()
            } else {
                clean(&folder)
            };
            let link = Link { title, url, at: 0 };
            self.bookmarks.push(Bookmark { folder, link });
        }
        let bookmarks = known.len() - before;
        if untouched {
            self.home.places = home::places(&self.bookmarks);
            (self.home_turn, self.home_by) = (self.home_turn + 1, None);
        }

        let before = self.history.len();
        let mut seen: HashSet<String> = HashSet::new();
        let mut all = std::mem::take(&mut self.history);
        all.extend(visits.into_iter().map(|visit| Link {
            title: clean(&visit.title),
            url: without_credentials(&visit.url),
            at: visit.at,
        }));
        // Tri stable : à la même seconde, la visite d'AERO passe devant.
        all.sort_by_key(|v| std::cmp::Reverse(v.at));
        all.retain(|v| v.url.len() <= MAX_HISTORY_URL && seen.insert(v.url.clone()));
        all.truncate(MAX_HISTORY);
        self.history = all;
        Summary {
            bookmarks,
            visits: self.history.len().saturating_sub(before),
        }
    }

    /// Une ligne par favori rangé : dossier, adresse, titre.
    pub fn library(&self) -> String {
        let line = |b: &Bookmark| format!("{}\t{}\t{}\n", b.folder, b.link.url, b.link.title);
        self.bookmarks.iter().map(line).collect()
    }

    pub fn restore_library(&mut self, text: &str) {
        let bookmark = |line: &str| {
            let mut parts = line.splitn(3, '\t');
            let (folder, url, title) = (parts.next()?, parts.next()?, parts.next()?);
            is_web(url).then(|| Bookmark {
                folder: folder.into(),
                link: Link {
                    title: title.into(),
                    url: url.into(),
                    at: 0,
                },
            })
        };
        self.bookmarks = text.lines().filter_map(bookmark).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_adds_what_is_missing_once() {
        let link = |n: usize, at: i64| Link {
            title: format!("T\t{n}"),
            url: format!("https://s{n}.fr/"),
            at,
        };
        let haul = Haul {
            bar: (0..14).map(|n| link(n, 0)).collect(),
            filed: vec![("Dev".into(), link(20, 0)), ("Dev".into(), link(0, 0))],
            visits: vec![link(1, 50), link(2, 90)],
        };
        let mut state = State::new(2);
        let had = state.space().favorites.len();
        state.history = vec![Link {
            title: "à moi".into(),
            ..link(1, 70)
        }];
        let first = state.take(haul.clone());
        assert_eq!((first.bookmarks, first.visits), (15, 1));
        assert_eq!(state.space().favorites.len(), VISIBLE_FAVORITES.max(had));
        assert_eq!(state.bookmarks.last().unwrap().folder, "Dev");
        let order: Vec<i64> = state.history.iter().map(|v| v.at).collect();
        assert_eq!(order, [90, 70]);
        assert_eq!(state.take(haul), Summary::default());

        let text = state.library();
        let mut other = State::new(2);
        other.restore_library(&(text + "abîmé\n\tjavascript:x\tT\n"));
        assert_eq!(other.bookmarks, state.bookmarks);
    }
}

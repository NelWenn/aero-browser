//! Espaces, onglets, favoris, téléchargements et historique gardés d'une session à l'autre
//! (ADR-021).
//!
//! Une ligne par élément, champs séparés par des tabulations. Une ligne inconnue ou abîmée est
//! ignorée : les autres restent.
// ponytail: fichiers texte réécrits en entier, quelques centaines de Ko au plus ; SQLite si
// l'historique doit dépasser quelques milliers de pages.

use super::*;
use crate::navigation::without_credentials;

const HEADER: &str = "aero-session 1";

/// Favoris de départ d'AERO 0.2.
const FORMER: [(&str, &str); 8] = [
    ("GitHub", "https://github.com/"),
    ("Rust", "https://www.rust-lang.org/"),
    ("Figma", "https://www.figma.com/"),
    ("Notion", "https://www.notion.com/"),
    ("MDN", "https://developer.mozilla.org/en-US/"),
    ("Linear", "https://linear.app/"),
    ("Vercel", "https://vercel.com/"),
    ("Are.na", "https://www.are.na/"),
];

/// Un titre vient de la page : ni tabulation ni saut de ligne.
fn field(text: &str) -> String {
    let clean = |c: char| if c.is_control() { ' ' } else { c };
    text.chars().map(clean).collect()
}

/// Adresse qu'on sait rouvrir. Un mot de passe contenu dans l'adresse n'est jamais écrit.
fn lasting(url: &str) -> Option<String> {
    let internal = parse_internal(url).map(|(page, _)| page);
    let kept = match internal {
        Some(page) => !matches!(
            page,
            Page::NewTab | Page::Error | Page::Welcome | Page::Chat
        ),
        None => is_web(url) || url.starts_with("file://"),
    };
    kept.then(|| field(&without_credentials(url)))
}

fn color_index(color: WorkspaceColor) -> usize {
    let mut all = WorkspaceColor::ALL.iter();
    all.position(|c| *c == color).unwrap_or(0)
}

fn color_of(index: &str) -> WorkspaceColor {
    let index = index.parse::<usize>().unwrap_or(0);
    WorkspaceColor::ALL[index % WorkspaceColor::ALL.len()]
}

impl State {
    pub fn session(&self) -> String {
        let mut out = format!("{HEADER}\n");
        let mut line = |parts: &[&str]| {
            out += &parts.join("\t");
            out.push('\n');
        };
        for (index, space) in self.spaces.iter().enumerate() {
            let current = if index == self.current { "1" } else { "0" };
            let color = color_index(space.color).to_string();
            line(&["space", current, &color, &field(&space.name)]);
            for favorite in &space.favorites {
                let Some(url) = lasting(&favorite.url) else {
                    continue;
                };
                line(&["favorite", &url, &field(&favorite.title)]);
                let open = favorite.tab.filter(|_| self.options.restore);
                let open = open.filter(|&id| space.kept(id).is_some());
                let open = open.and_then(|id| space.tabs.iter().find(|t| t.id == id));
                if let Some((tab, url)) = open.and_then(|t| Some((t, lasting(t.shown_url())?))) {
                    let active = if space.active == Some(tab.id) {
                        "1"
                    } else {
                        "0"
                    };
                    line(&["open", active, &url, &field(&tab.title)]);
                }
                // En dernier : AERO 0.4.0 ignore cette ligne, mais veut l'onglet juste après son favori.
                if favorite.renamed {
                    line(&["renamed", &url]);
                }
            }
            let groups: Vec<&Group> = space.shown_groups().collect();
            for (index, group) in groups.iter().enumerate() {
                line(&[
                    "group",
                    &(index + 1).to_string(),
                    &color_index(group.color).to_string(),
                    if group.collapsed { "1" } else { "0" },
                    &field(&group.name),
                ]);
            }
            for tab in space.tabs.iter().filter(|t| space.kept(t.id).is_none()) {
                // Sans reprise au démarrage, seuls les onglets épinglés reviennent.
                let kept = self.options.restore || tab.pinned;
                let Some(url) = lasting(tab.shown_url()).filter(|_| kept) else {
                    continue;
                };
                let group = groups.iter().position(|g| Some(g.id) == tab.group);
                line(&[
                    "tab",
                    if tab.pinned { "1" } else { "0" },
                    if space.active == Some(tab.id) {
                        "1"
                    } else {
                        "0"
                    },
                    &group.map_or(0, |at| at + 1).to_string(),
                    &url,
                    &field(&tab.title),
                ]);
            }
        }
        for item in &self.downloads {
            line(&[
                "download",
                if item.state == Fetch::Done { "1" } else { "0" },
                &item.received.to_string(),
                &field(&without_credentials(&item.url)),
                &field(&item.path),
            ]);
        }
        out
    }

    /// Reprend une session enregistrée. Faux si le texte n'en est pas une : rien n'a changé.
    pub fn restore(&mut self, text: &str) -> bool {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return false;
        }
        let (mut spaces, mut current): (Vec<Space>, usize) = (Vec::new(), 0);
        // Numéros du fichier et identifiants de cette session.
        let mut groups: Vec<(&str, u32)> = Vec::new();
        // La ligne lue juste avant est un favori retenu : son onglet peut suivre.
        let mut owner = false;
        for line in lines {
            let parts: Vec<&str> = line.split('\t').collect();
            let owned = std::mem::take(&mut owner);
            match (&parts[..], spaces.last_mut()) {
                (["space", shown, color, name], _) => {
                    if *shown == "1" {
                        current = spaces.len();
                    }
                    groups.clear();
                    spaces.push(Space::new(name, color_of(color)));
                }
                (["favorite", url, title], Some(space)) => {
                    let url = lasting(url);
                    owner = url.is_some();
                    let favorite = url.map(|url| Favorite::new(title, &url));
                    space.favorites.extend(favorite);
                }
                // Onglet du favori qui précède : il attend, comme les autres, qu'on y revienne.
                (["open", active, url, title], Some(space))
                    if owned && lasting(url).is_some() =>
                {
                    if let Some(favorite) = space.favorites.last_mut() {
                        let mut tab = self.make_tab(url.to_string());
                        tab.title = title.to_string();
                        favorite.tab = Some(tab.id);
                        if *active == "1" {
                            space.active = Some(tab.id);
                        }
                        space.tabs.push(tab);
                    }
                }
                (["renamed", url], Some(space)) => {
                    if let Some(favorite) = space.favorites.last_mut().filter(|f| f.url == *url) {
                        favorite.renamed = true;
                    }
                }
                (["group", old, color, collapsed, name], Some(space)) => {
                    let id = self.new_id();
                    groups.push((old, id));
                    space.groups.push(Group {
                        id,
                        name: name.to_string(),
                        color: color_of(color),
                        collapsed: *collapsed == "1",
                    });
                }
                (["tab", pinned, active, group, url, title], Some(space))
                    if lasting(url).is_some() =>
                {
                    let mut tab = self.make_tab(url.to_string());
                    tab.title = title.to_string();
                    tab.pinned = *pinned == "1";
                    tab.group = groups.iter().find(|(old, _)| old == group).map(|g| g.1);
                    if *active == "1" {
                        space.active = Some(tab.id);
                    }
                    space.tabs.push(tab);
                }
                (["download", done, size, url, path], _) => {
                    // CEF numérote les siens à partir de 1.
                    let id = u32::MAX - self.downloads.len() as u32;
                    let size = size.parse().unwrap_or(0);
                    self.downloads.push(Download {
                        id,
                        url: url.to_string(),
                        path: path.to_string(),
                        received: size,
                        total: size,
                        speed: 0,
                        state: if *done == "1" {
                            Fetch::Done
                        } else {
                            Fetch::Stopped
                        },
                    });
                }
                _ => {}
            }
        }
        // Les favoris d'AERO 0.2, laissés tels quels, deviennent ceux d'aujourd'hui.
        for space in &mut spaces {
            space.settle();
            let old = space
                .favorites
                .iter()
                .map(|f| (f.title.as_str(), f.url.as_str()));
            if old.eq(FORMER) {
                space.favorites = starters(self.shop);
            }
        }
        if !spaces.is_empty() {
            (self.spaces, self.current) = (spaces, current);
        }
        true
    }

    /// Historique, la visite la plus récente d'abord.
    pub fn visits(&self) -> String {
        let line = |v: &Link| {
            let url = field(&without_credentials(&v.url));
            format!("{}\t{url}\t{}\n", v.at, field(&v.title))
        };
        self.history.iter().map(line).collect()
    }

    pub fn restore_visits(&mut self, text: &str) {
        let visit = |line: &str| {
            let mut parts = line.splitn(3, '\t');
            let (at, url, title) = (parts.next()?, parts.next()?, parts.next()?);
            is_web(url).then_some(Link {
                at: at.parse().ok()?,
                url: url.into(),
                title: title.into(),
            })
        };
        self.history = text.lines().filter_map(visit).take(MAX_HISTORY).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(state: &mut State, command: Command) {
        state.update(Event::Command(command));
    }

    #[test]
    fn a_session_comes_back_as_it_was_left() {
        let mut state = State::new(2);
        state.seed_demo();
        let ids: Vec<TabId> = state.space().tabs.iter().map(|t| t.id).collect();
        run(&mut state, Command::Activate(ids[2]));
        let group = state.space().groups[0].id;
        run(&mut state, Command::ToggleGroup(group));
        run(&mut state, Command::NewSpace);
        run(
            &mut state,
            Command::Navigate("https://moi:secret@exemple.fr/a".into()),
        );
        let text = state.session();
        assert!(!text.contains("secret") && !text.contains("newtab"));

        let mut back = State::new(2);
        assert!(back.restore(&text));
        assert_eq!(back.session(), text);
        assert_eq!((back.current, back.spaces.len()), (1, 2));
        assert_eq!(back.active().unwrap().url, "https://exemple.fr/a");
        let first = &back.spaces[0];
        assert_eq!(first.tabs.len(), ids.len());
        assert!(first.tabs[0].pinned && first.groups[0].collapsed);
        assert_eq!(first.tabs[1].group, Some(first.groups[0].id));
        assert_eq!(first.active, Some(first.tabs[2].id));

        // Sans reprise des onglets, les épinglés et les favoris reviennent quand même.
        state.options.restore = false;
        assert!(back.restore(&state.session()));
        assert_eq!(back.spaces[0].tabs.len(), 1);
        assert_eq!(
            back.spaces[0].favorites.len(),
            state.spaces[0].favorites.len()
        );
        assert_eq!(back.active_id(), None);
    }

    #[test]
    fn no_password_reaches_the_disk() {
        let mut state = State::new(2);
        let secret = "https://moi:secret@exemple.fr/a";
        run(&mut state, Command::OpenInNewTab(secret.into()));
        let tab = state.active_id().unwrap();
        state.update(Event::Address {
            tab,
            url: secret.into(),
        });
        run(&mut state, Command::ToggleFavorite);
        assert!(state.favored() && state.session().contains("open\t1\thttps://exemple.fr/a"));
        assert!(
            state
                .space()
                .favorites
                .iter()
                .all(|f| !f.url.contains("secret"))
        );
        assert!(state.session().contains("favorite\thttps://exemple.fr/a"));
        assert!(!(state.session() + &state.visits()).contains("secret"));
        // Un fichier écrit avant ce filtre est nettoyé dès sa lecture.
        let old =
            format!("{HEADER}\nspace\t1\t0\tA\nfavorite\t{secret}\tA\nfavorite\tjavascript:x\tB");
        assert!(state.restore(&old));
        assert_eq!(state.space().favorites.len(), 1);
        assert_eq!(state.space().favorites[0].url, "https://exemple.fr/a");
    }

    #[test]
    fn an_open_favorite_comes_back_once_and_waits() {
        let mut state = State::new(2);
        run(&mut state, Command::OpenInNewTab("https://a.fr/".into()));
        run(&mut state, Command::OpenFavorite(0));
        let tab = state.active_id().unwrap();
        let watch = "https://www.youtube.com/watch?v=abc";
        state.update(Event::Address {
            tab,
            url: watch.into(),
        });
        let text = state.session();

        let mut back = State::new(2);
        assert!(back.restore(&text));
        assert_eq!(back.session(), text);
        let space = back.space();
        assert_eq!((space.tabs.len(), space.rows().len()), (2, 1));
        assert_eq!(space.favorites[0].tab, space.active);
        assert!(space.favorites[1].tab.is_none() && back.favored());
        let tab = back.active().unwrap();
        assert_eq!((tab.url.as_str(), tab.life), (watch, Life::Cold));

        // Sans reprise des onglets, il repart de son adresse.
        state.options.restore = false;
        assert!(back.restore(&state.session()));
        assert!(back.space().tabs.is_empty() && back.space().favorites[0].tab.is_none());
    }

    #[test]
    fn the_first_favorites_of_an_old_profile_are_replaced_once() {
        let old = |last: &str| {
            let line = |(title, url): &(&str, &str)| format!("favorite\t{url}\t{title}\n");
            let lines: String = FORMER[..7].iter().map(line).collect();
            format!("{HEADER}\nspace\t1\t0\tA\n{lines}{last}")
        };
        let mut state = State::new(2);
        state.settle("fr");
        assert!(state.restore(&old("favorite\thttps://www.are.na/\tAre.na")));
        let urls: Vec<_> = state
            .space()
            .favorites
            .iter()
            .map(|f| f.url.as_str())
            .collect();
        assert_eq!((urls.len(), urls[0]), (6, "https://www.youtube.com/"));
        assert_eq!(urls[4], "https://www.amazon.fr/");
        // Une liste retouchée est la sienne.
        assert!(state.restore(&old("favorite\thttps://a.fr/\tA")));
        assert_eq!(state.space().favorites.len(), 8);
    }

    #[test]
    fn a_damaged_file_is_ignored_line_by_line() {
        let mut state = State::new(2);
        assert!(!state.restore("autre chose") && !state.restore(""));
        let text = "aero-session 1\ntab\t0\t1\t0\thttps://perdu.fr/\tx\nspace\t1\t99\tÀ moi\n\
                    \u{0}\ntab\t0\t1\ntab\t0\t1\t7\tjavascript:alert(1)\tx\ntab\t0\t1\t7\thttps://a.fr/\tA";
        assert!(state.restore(text));
        let space = state.space();
        assert_eq!((space.name.as_str(), space.tabs.len()), ("À moi", 1));
        assert_eq!(
            (space.tabs[0].group, space.active),
            (None, Some(space.tabs[0].id))
        );

        state.restore_visits("12\thttps://a.fr/\tUn\tdeux\nabc\thttps://b.fr/\tB\n9\tfile:///c\tC");
        assert_eq!(state.visits(), "12\thttps://a.fr/\tUn deux\n");
    }

    #[test]
    fn a_damaged_favourite_does_not_give_its_tab_to_the_one_before() {
        let mut state = State::new(2);
        let text = format!(
            "{HEADER}\nspace\t1\t0\tA\nfavorite\thttps://www.youtube.com/\tYouTube\n\
             favorit\thttps://mail.google.com/\tGmail\nopen\t1\thttps://mail.google.com/a\tInbox\n"
        );
        assert!(state.restore(&text));
        let favorite = &state.space().favorites[0];
        assert_eq!((favorite.title.as_str(), favorite.tab), ("YouTube", None));
    }
}

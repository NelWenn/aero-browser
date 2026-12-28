//! Langue d'AERO : l'anglais du code, ou le français de `pages::french::WORDS`, le seul tableau.
//!
//! La coque demande ses mots ici, à chaque image ; les pages internes sont traduites après coup
//! (`pages::french::page`), d'après la langue de leur copie des données.

use std::collections::HashMap;
use std::sync::OnceLock;
#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};

use crate::pages::french::WORDS;

/// Choix de la page Paramètres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    /// Celle de Windows.
    #[default]
    Auto,
    English,
    French,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::Auto, Language::English, Language::French];

    pub fn key(self) -> &'static str {
        match self {
            Language::Auto => "auto",
            Language::English => "en",
            Language::French => "fr",
        }
    }

    /// Chaque langue se nomme elle-même : ces deux noms ne se traduisent jamais.
    pub fn label(self) -> &'static str {
        match self {
            Language::Auto => "Automatic",
            Language::English => "English",
            Language::French => "Français",
        }
    }
}

#[cfg(not(test))]
static FRENCH: AtomicBool = AtomicBool::new(false);

// Les tests se suivent sur plusieurs fils : chacun a sa langue, et la liste de ce qui lui a manqué.
#[cfg(test)]
thread_local! {
    static FRENCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static MISSED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// AERO parle-t-il français ?
pub fn french() -> bool {
    #[cfg(test)]
    return FRENCH.get();
    #[cfg(not(test))]
    FRENCH.load(Ordering::Relaxed)
}

/// Applique le réglage. `windows` : Windows est affiché en français.
pub fn choose(language: Language, windows: bool) {
    let french = match language {
        Language::Auto => windows,
        Language::English => false,
        Language::French => true,
    };
    #[cfg(test)]
    FRENCH.set(french);
    #[cfg(not(test))]
    FRENCH.store(french, Ordering::Relaxed);
}

/// La phrase française, si le tableau la connaît telle quelle.
pub fn known(en: &str) -> Option<&'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let table = TABLE.get_or_init(|| WORDS.iter().copied().collect());
    table.get(en).copied()
}

/// `en` dans la langue demandée. Une phrase inconnue reste en anglais.
pub fn word(french: bool, en: &'static str) -> &'static str {
    if !french {
        return en;
    }
    known(en).unwrap_or_else(|| {
        missed(en);
        en
    })
}

/// `en` dans la langue du moment.
pub fn tr(en: &'static str) -> &'static str {
    word(french(), en)
}

/// `word`, puis ses `{}` remplacés dans l'ordre. Les valeurs viennent de la personne ou des sites :
/// posées après la traduction, elles ne sont jamais traduites.
pub fn fill_in(french: bool, en: &'static str, values: &[&str]) -> String {
    let mut parts = word(french, en).split("{}");
    let mut out = parts.next().unwrap_or_default().to_string();
    for (value, part) in values.iter().zip(parts) {
        out += value;
        out += part;
    }
    out
}

/// `fill_in` dans la langue du moment.
pub fn fill(en: &'static str, values: &[&str]) -> String {
    fill_in(french(), en, values)
}

/// Note, pour les tests, un texte resté en anglais.
pub fn missed(_text: &str) {
    #[cfg(test)]
    MISSED.with_borrow_mut(|all| all.push(_text.into()));
}

#[cfg(test)]
pub fn take_missed() -> Vec<String> {
    MISSED.take()
}

/// Vrai pour un texte pareil dans les deux langues : nom propre, touche ou nombre.
#[cfg(test)]
pub fn same(text: &str) -> bool {
    use crate::{ai::Finder, import::Browser, navigation::Engine};
    let key = |k: &str| matches!(k, "Ctrl" | "Alt" | "F4" | "F5") || k.chars().count() < 2;
    known(text) == Some(text)
        || text.split('+').all(key)
        || text.replace(['.', '/', ' '], "").parse::<u64>().is_ok()
        || Engine::ALL.iter().any(|e| e.label() == text)
        || Finder::ALL.iter().any(|f| f.label() == text)
        || Browser::ALL
            .iter()
            .any(|b| [b.name(), b.export_page()].contains(&text))
        || [Language::English.label(), Language::French.label()].contains(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::Finder;
    use crate::app::state::{Command, Event, Named, State, Target, WARM_TABS};
    use crate::app::suggest::suggest;
    use crate::navigation::Page;
    use crate::ui::layout::Hit;
    use crate::ui::menu::{self, Menu, Row};
    use crate::ui::tips::{name, tip};
    use crate::vault::DRAFT;

    #[test]
    fn the_setting_wins_over_windows() {
        assert_eq!(tr("Yes"), "Yes");
        for (language, windows, french) in [
            (Language::Auto, true, true),
            (Language::Auto, false, false),
            (Language::English, true, false),
            (Language::French, false, true),
        ] {
            choose(language, windows);
            assert_eq!(super::french(), french);
        }
        assert_eq!(tr("Yes"), "Oui");
        // La valeur d'un trou n'est jamais traduite, ni prise pour un trou.
        assert_eq!(fill("Remove {}", &["Yes"]), "Supprimer Yes");
        assert_eq!(fill("Group {}, {}", &["{}", "Yes"]), "Groupe {}, Yes");
    }

    /// Tout ce qu'un menu montre et fait lire.
    fn words(menu: Menu) -> Vec<String> {
        let targets = menu.layout().targets.into_iter();
        let mut all: Vec<String> = targets.flat_map(|t| [t.name, t.help.into()]).collect();
        for row in menu.rows {
            match row {
                Row::Section(name) => all.push(name.into()),
                Row::Note { title, lines, .. } => all.extend([title].into_iter().chain(lines)),
                Row::Question { title, .. } => all.push(title),
                _ => {}
            }
        }
        all
    }

    /// Les textes de la coque pour un état chargé. Ceux de la personne portent « § ».
    fn shell() -> Vec<String> {
        let mut state = State::new(WARM_TABS);
        state.seed_demo();
        for command in [
            Command::ActivateIndex(4),
            Command::ToggleFavorite,
            Command::NewSpace,
            Command::SelectSpace(0),
        ] {
            state.update(Event::Command(command));
        }
        // Ce qu'AERO a nommé lui-même.
        let mut all: Vec<String> = state.spaces.iter().map(|s| s.name.clone()).collect();
        for space in &mut state.spaces {
            space.name.push('§');
            space.groups.iter_mut().for_each(|g| g.name.push('§'));
            space.favorites.iter_mut().for_each(|f| f.title.push('§'));
            space.tabs.iter_mut().for_each(|t| t.title.push('§'));
        }
        let ids: Vec<_> = state.space().tabs.iter().map(|t| t.id).collect();
        let group = state.space().groups[0].id;
        let site = "§.fr";
        let target = Target {
            at: (0, 0),
            link: "https://§.fr/".into(),
            image: "https://§.fr/a.png".into(),
            selection: "§".into(),
            editable: true,
            can: [true; 6],
            misspelled: "§".into(),
            corrections: vec!["§".into()],
        };
        let plain = Target {
            link: String::new(),
            image: String::new(),
            selection: String::new(),
            editable: false,
            ..target.clone()
        };
        let mut menus = vec![
            menu::main_menu(false),
            menu::main_menu(true),
            menu::erase_menu(),
            menu::list_menu(),
            menu::space_menu(&state),
            menu::move_menu(&state, ids[1]),
            menu::group_menu(&state, group),
            menu::login_menu(site, &[(1, "".into()), (2, DRAFT.into())], true),
            menu::save_menu(site, "§", true),
            menu::save_menu(site, "", false),
            menu::password_menu(1, site, "§", "§"),
            menu::remove_menu(1, site, "§"),
            menu::page_menu(&state, &target),
            menu::page_menu(&state, &plain),
            menu::question(site, true),
            menu::question("", false),
        ];
        menus.extend(menu::send_menu(&state, 0));
        menus.extend(menu::favorite_menu(&state, 0));
        for &id in &ids {
            menus.extend([menu::tab_menu(&state, id), menu::grouping_menu(&state, id)]);
        }
        for named in [
            Named::Group(group),
            Named::Space(0),
            Named::Favorite(0),
            Named::Address(0),
        ] {
            menus.push(menu::naming_bar(named, 480.0));
        }
        let mut tab = state.tab(ids[1]).cloned().expect("onglet");
        for url in [
            "aero://about/",
            "https://§.fr/",
            "http://§.fr/",
            "file:///C:/§",
            "x:§",
        ] {
            tab.url = url.into();
            let certificate = Some(("§".into(), "§".into()));
            for guard in [None, Some((false, None)), Some((true, None))]
                .into_iter()
                .chain(
                    [(false, 0), (true, 0), (true, 1), (true, 2)]
                        .map(|(on, n)| Some((on, Some(n)))),
                )
            {
                menus.push(menu::site_menu(&tab, certificate.clone(), true, guard));
            }
        }
        for typed in ["", "§", "linear", "a", "§.fr"] {
            for finder in Finder::ALL {
                let list = suggest(&state, typed, finder, &["a §".into()]);
                menus.push(menu::command_bar(list, finder, 480.0));
            }
        }
        all.extend(menus.into_iter().flat_map(words));

        for (active, loading) in [(0, false), (1, true)] {
            state.update(Event::Command(Command::ActivateIndex(active)));
            state.spaces[0].groups[0].collapsed = loading;
            state.spaces[0].tabs[active].loading = loading;
            let shown = ids[active];
            for sidebar in crate::pages::actions::SIDEBARS {
                state.sidebar = sidebar.0;
                for hit in [
                    Hit::Space,
                    Hit::SpaceDot(1),
                    Hit::SidebarToggle,
                    Hit::Favorite(0),
                    Hit::AddTab,
                    Hit::NewTab,
                    Hit::History,
                    Hit::Downloads,
                    Hit::Settings,
                    Hit::Flight,
                    Hit::Group(group),
                    Hit::Tab(shown),
                    Hit::CloseTab(shown),
                    Hit::Back,
                    Hit::Forward,
                    Hit::Site,
                    Hit::Address,
                    Hit::Reload,
                    Hit::Star,
                    Hit::Menu,
                    Hit::Minimize,
                    Hit::Maximize,
                    Hit::Close,
                ] {
                    all.extend(name(&state, hit, loading));
                    let tip = tip(&state, hit).unwrap_or_default();
                    all.extend([tip.title, tip.sub]);
                }
            }
        }
        all.extend(menu::UNSAVED.map(tr).map(String::from));
        all.extend(Page::ALL.map(|page| tr(page.title()).into()));
        all
    }

    #[test]
    fn nothing_of_the_shell_is_left_in_english() {
        let english = shell();
        choose(Language::French, false);
        let french = shell();
        assert_eq!(english.len(), french.len());
        assert!(english.len() > 400 && french.contains(&"Nouvel onglet".into()));
        for (en, fr) in english.iter().zip(&french) {
            let address = en.contains(['.', '/']) && !en.contains(' ');
            let own = en.contains('§') || address;
            assert!(en != fr || own || same(en), "sans traduction : {en}");
        }
        let missed = take_missed();
        let missed: Vec<_> = missed.iter().filter(|text| !same(text)).collect();
        assert!(missed.is_empty(), "sans traduction : {missed:#?}");
    }

    /// Les textes que le code donne à `call(…)`.
    fn given(code: &str, call: &str) -> Vec<String> {
        let mut all = Vec::new();
        for (at, _) in code.match_indices(call) {
            if code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let (mut depth, mut text) = (1, None);
            let mut chars = code[at + call.len()..].chars();
            while let Some(c) = chars.next().filter(|_| depth > 0) {
                match (c, &mut text) {
                    ('"', None) => text = Some(String::new()),
                    ('"', Some(_)) => all.extend(text.take()),
                    ('\\', Some(text)) => text.extend(chars.next()),
                    (c, Some(text)) => text.push(c),
                    ('(', None) => depth += 1,
                    (')', None) => depth -= 1,
                    _ => {}
                }
            }
        }
        all
    }

    /// Une bonne part de la coque ne se compile que pour Windows : ses textes sont lus dans le code.
    #[test]
    fn every_text_given_by_the_code_is_in_the_table() {
        let mut folders = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        ))];
        let mut seen = 0;
        while let Some(folder) = folders.pop() {
            for file in std::fs::read_dir(folder).expect("dossier").flatten() {
                let path = file.path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") {
                    continue;
                }
                let code = std::fs::read_to_string(&path).expect("fichier");
                let code = code
                    .split("#[cfg(test)]\nmod tests")
                    .next()
                    .unwrap_or_default();
                for call in [
                    "tr(",
                    "fill(",
                    "word(",
                    "fill_in(",
                    "Toast(",
                    "toast(",
                    "Notice(",
                    "verified(",
                ] {
                    // Un nom de journal, dans la suite donnée à `verified`, n'est pas un texte.
                    for text in given(code, call).iter().filter(|text| !text.contains('_')) {
                        seen += 1;
                        assert!(
                            text.is_empty() || text == ".csv" || known(text).is_some(),
                            "{} : {text}",
                            path.display()
                        );
                    }
                }
            }
        }
        assert!(seen > 100, "{seen}");
        // Dossiers nommés pendant un import.
        for folder in ["bar", "menu"] {
            assert!(known(&format!("Bookmarks {folder}")).is_some());
        }
        assert!(
            ["Other bookmarks", "Mobile bookmarks"]
                .map(known)
                .iter()
                .all(Option::is_some)
        );
    }
}

//! Page Nouvel onglet : un paysage, un endroit par dossier. Jamais de page visitée, seulement des sites.

use std::collections::HashSet;

use super::{Snapshot, base64, tile};
use crate::app::home::{FAVORITES, Home, OFTEN, address, list, site_name};
use crate::app::state::{Flight, State, VISIBLE_FAVORITES};
use crate::json::quote;
use crate::lang::word;
use crate::navigation::{Page, icon_key, is_web};
use crate::ui::layout::Rect;
use crate::ui::theme::{WorkspaceColor, ink, rgb};
use crate::ui::tiles::tile_for;

/// Largeur de l'heure, réservée d'avance : la vraie barre ne peut pas mesurer celle de la page.
const CLOCK: f32 = 2.4;
/// Hauteur du champ de recherche.
pub const TALL: f32 = 56.0;
/// Sites proposés quand on en ajoute un.
const MOST_KNOWN: usize = 60;
/// Poids de toutes les icônes d'une page, en octets. Les suivantes montrent leur initiale.
const MAX_ICONS: usize = 256 * 1024;

/// Mots que demande `home.js`, avec ceux des couleurs.
pub const WORDS: [&str; 35] = [
    "Customise",
    "Done",
    "Folders",
    "New folder",
    "Bring back {}",
    "More sites",
    "Name of the folder",
    "Drag to move, click to rename",
    "Wind",
    "Colour",
    "Blue",
    "Sage",
    "Amber",
    "Coral",
    "Plum",
    "Slate",
    "Appearance",
    "Light",
    "Dark",
    "System",
    "New tabs open",
    "Where you left off",
    "Always at the same place",
    "Often-opened sites",
    "Show the hidden sites again",
    "Address of a site",
    "Add",
    "Add a site to {}",
    "Remove {}",
    "Stop suggesting {}",
    "Remove this folder",
    "Open new tabs here",
    "This folder is empty. Add sites to it with Customise.",
    "Your favourite sites will appear here. Add some with Customise.",
    "That address isn’t valid",
];

/// Un site montré : son nom et son icône, jamais le titre d'une page.
#[derive(Clone, Debug, PartialEq)]
struct Site {
    url: String,
    name: String,
    /// PNG ; vide si le site a un logo embarqué, ou aucune icône connue.
    icon: Vec<u8>,
}

/// Ce que montre l'accueil, tiré du modèle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Landing {
    /// Chaque dossier avec ses sites, favoris et sites souvent ouverts compris.
    home: Home,
    sites: Vec<Site>,
    /// Sites à proposer pour un dossier, un par `icon_key`.
    known: Vec<String>,
    /// Teinte claire du moment.
    tint: u32,
    turn: u32,
}

impl Landing {
    pub fn of(state: &State) -> Self {
        let shown = state.space().favorites.iter().take(VISIBLE_FAVORITES);
        let favorites: Vec<_> = shown.filter(|f| is_web(&f.url)).collect();
        let mut home = state.home.clone();
        for place in &mut home.places {
            match place.id.as_str() {
                FAVORITES => place.sites = favorites.iter().map(|f| f.url.clone()).collect(),
                OFTEN => place.sites = state.often(),
                _ => {}
            }
        }

        // Les favoris d'abord : à un même site, c'est leur adresse qu'on propose.
        let (first, rest): (Vec<_>, Vec<_>) = home.places.iter().partition(|p| p.id == FAVORITES);
        let placed = || first.iter().chain(&rest).flat_map(|p| &p.sites);
        let mut keys = HashSet::new();
        let known: Vec<String> = placed()
            .chain(state.bookmarks.iter().map(|b| &b.link.url))
            .filter_map(|url| address(url))
            .filter(|url| keys.insert(icon_key(url)))
            .take(MOST_KNOWN)
            .collect();

        let icons = state.known_icons();
        let (mut urls, mut room) = (HashSet::new(), MAX_ICONS);
        let site = |url: &String| {
            let own = favorites.iter().find(|f| f.renamed && f.url == *url);
            let mut icon = Vec::new();
            if let (None, Some(known)) = (tile_for(url).logo, icons.get(&icon_key(url))) {
                if let Some(left) = room.checked_sub(known.png.len()) {
                    room = left;
                    icon = known.png.clone();
                }
            }
            Site {
                url: url.clone(),
                name: own.map_or_else(|| site_name(url), |f| f.title.clone()),
                icon,
            }
        };
        let all = placed().chain(&known).filter(|url| urls.insert(*url));
        let sites = all.map(site).collect();
        Self {
            sites,
            known,
            tint: state.tint()[0].hex(),
            turn: state.home_turn,
            home,
        }
    }
}

/// Données de la page, en JSON : lues à son ouverture, puis données à `home.update`. `search` : le
/// champ, qui change avec la destination des recherches.
pub(super) fn data(data: &Snapshot, search: &str, tiles: &mut Vec<String>) -> String {
    let Landing {
        home,
        sites,
        known,
        tint,
        turn,
    } = &data.home;
    let shown = (home.places.iter()).filter(|p| p.id != OFTEN || !p.sites.is_empty());
    let sites = sites.iter().map(|Site { url, name, icon }| {
        let tile = if icon.is_empty() {
            tile(url, tiles)
        } else {
            format!(
                "<span class=\"tile icon\" aria-hidden=\"true\"><img alt=\"\" src=\"data:image/png;base64,{}\"></span>",
                base64(icon)
            )
        };
        format!("{}:{{\"name\":{},\"tile\":{}}}", quote(url), quote(name), quote(&tile))
    });
    let sites = sites.collect::<Vec<_>>().join(",");
    let accents = WorkspaceColor::ALL.map(|color| {
        let hex = color.color(false).hex();
        format!("[\"#{hex:06x}\",{},{}]", quote(color.label()), hex == *tint)
    });
    let words = WORDS.map(|en| format!("{}:{}", quote(en), quote(word(true, en))));
    let ink = ink(rgb(*tint));
    let json = format!(
        "{{\"key\":{},\"turn\":{turn},\"french\":{},\"dark\":{},\"still\":{},\"search\":{},\
         \"colour\":{{\"wing\":\"{}\",\"flap\":\"{}\",\"blue\":{}}},\"accents\":[{}],\"theme\":\"{}\",\
         \"often\":{},\"hidden\":{},\"start\":{},\"last\":{},\"wind\":{},\
         \"places\":{},\"sites\":{{{sites}}},\"known\":{},\"words\":{{{}}}}}",
        quote(&data.key),
        data.french,
        data.dark,
        data.options.flight == Flight::Glide,
        quote(search),
        ink.main.css(),
        ink.flap.css(),
        *tint == WorkspaceColor::Blue.color(false).hex(),
        accents.join(","),
        data.theme.key(),
        home.often,
        home.hidden.len(),
        quote(&home.start),
        quote(&home.last),
        home.wind,
        list(shown.map(|p| p.json(p.label(data.french)))),
        list(known.iter().map(|url| quote(url))),
        if data.french {
            words.join(",")
        } else {
            String::new()
        },
    );
    inert(&json)
}

/// Texte JSON posé dans la page : un nom de dossier peut contenir `</script>`.
fn inert(json: &str) -> String {
    json.replace('<', "\\u003c")
}

/// Le script de la page, après celui de toutes les pages.
pub(super) fn script() -> String {
    let scene = inert(&quote(include_str!("home.glsl")));
    format!("const SCENE={scene};{}", include_str!("home.js"))
}

/// Les plans du paysage, peints par `outils/panorama`.
static IMAGES: [(&str, &[u8]); 7] = [
    ("plan-0", include_bytes!("../../assets/home/plan-0.avif")),
    ("plan-1", include_bytes!("../../assets/home/plan-1.avif")),
    ("plan-2", include_bytes!("../../assets/home/plan-2.avif")),
    ("plan-3", include_bytes!("../../assets/home/plan-3.avif")),
    ("plan-4", include_bytes!("../../assets/home/plan-4.avif")),
    ("bruit", include_bytes!("../../assets/home/bruit.avif")),
    ("nuages", include_bytes!("../../assets/home/nuages.avif")),
];

/// Image AVIF servie à cette adresse, écrite exactement ainsi. Toute autre ressource est refusée.
pub fn image(url: &str) -> Option<&'static [u8]> {
    let name = url
        .strip_prefix(&Page::NewTab.url())?
        .strip_suffix(".avif")?;
    let known = IMAGES.iter().find(|(known, _)| *known == name);
    known.map(|(_, bytes)| *bytes)
}

/// Place du champ de recherche dans une page de cette taille. `field` de `home.js` fait le même calcul.
pub fn field(w: f32, h: f32) -> Rect {
    let margin = (w * 0.048).clamp(24.0, 72.0);
    let clock = (h * 0.205).clamp(96.0, 190.0).round();
    let top = (h * 0.05).clamp(20.0, 48.0);
    // Hauteur de la date et de l'heure, sans le vide au-dessus et au-dessous des lettres.
    let tall = (h * 0.025).clamp(16.0, 21.0) * 0.7 + (h * 0.022).clamp(12.0, 20.0) + clock * 0.7;
    let room = w - 2.0 * margin - clock * CLOCK - 48.0;
    let (x, y, width) = if room >= 480.0 {
        let width = room.min(640.0);
        (w - margin - width, top + tall / 2.0 - TALL / 2.0, width)
    } else {
        let gap = (h * 0.045).clamp(22.0, 40.0);
        (margin, top + tall + gap, (w - 2.0 * margin).min(700.0))
    };
    Rect::new(x.round(), y.round(), width.round(), TALL)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::super::{Link, patch, respond};
    use super::*;
    use crate::app::dates::unix_now;
    use crate::app::home::Place;
    use crate::app::state::{Favicon, Favorite};
    use crate::json::Json;

    fn visit(title: &str, url: &str) -> Link {
        Link {
            title: title.into(),
            url: url.into(),
            at: unix_now(),
        }
    }

    fn icon(size: usize) -> Option<Rc<Favicon>> {
        Some(Rc::new(Favicon {
            id: 1,
            width: 1,
            height: 1,
            bgra: vec![0; 4],
            tint: None,
            png: vec![7; size],
        }))
    }

    fn snapshot(state: &State, french: bool) -> Snapshot {
        Snapshot {
            key: "abc".into(),
            french,
            home: Landing::of(state),
            // La page peut recevoir tout l'historique : elle ne doit rien en montrer.
            history: state.history.clone(),
            ..Default::default()
        }
    }

    /// Les données posées dans la page, relues comme elle les lit.
    fn given(body: &str) -> Json {
        let data = body
            .split("id=\"data\">")
            .nth(1)
            .and_then(|s| s.split("</script>").next());
        Json::parse(data.expect("données")).expect("JSON")
    }

    #[test]
    fn nothing_of_a_visited_page_reaches_the_home() {
        let mut state = State::new(2);
        state.history = vec![
            visit(
                "Secret médical",
                "https://www.visite.fr/dossier/secret?q=secret#secret",
            ),
            visit("Secret médical", "https://www.google.com/search?q=secret"),
            visit(
                "Secret médical",
                "https://docs.google.com/document/d/secret/edit",
            ),
        ];
        let mut kept = Favorite::new("Boîte secrète (3)", "https://courrier.fr/");
        kept.favicon = icon(3);
        let mut renamed = Favorite::new("Mes « plantes »", "https://jardin.fr/");
        renamed.renamed = true;
        state.spaces[0].favorites = vec![kept, renamed];
        for french in [true, false] {
            let data = snapshot(&state, french);
            let url = Page::NewTab.url();
            let script = patch(&url, &data).unwrap();
            for text in [respond(&url, &data).body, script] {
                let text = text.to_lowercase();
                assert!(!text.contains("secret") && !text.contains("secrète"));
                assert!(text.contains("https://www.visite.fr/"));
            }
            let data = given(&respond(&url, &data).body);
            let name = |url: &str| data.get("sites")?.get(url)?.str("name");
            assert_eq!(name("https://courrier.fr/"), Some("courrier.fr"));
            assert_eq!(name("https://jardin.fr/"), Some("Mes « plantes »"));
            assert_eq!(
                name("https://docs.google.com/document/"),
                Some("Google Docs")
            );
        }
        state.options.history = false;
        let body = respond("aero://newtab/", &snapshot(&state, true)).body;
        assert!(!body.contains("visite.fr"));
    }

    #[test]
    fn the_page_gets_its_folders_and_every_site_they_show() {
        let mut state = State::new(2);
        let hostile = "</script><script>alert(1)</script>";
        state.home.places.push(Place {
            id: "d1".into(),
            name: hostile.into(),
            at: 0.5,
            sites: vec!["https://a.fr/\"><b>".into()],
        });
        state.home.hide("https://b.fr/");
        let body = respond("aero://newtab/", &snapshot(&state, true)).body;
        assert!(!body.contains(hostile) && !body.contains("<b>"));
        let (page, _) = body.split_once("<script").unwrap();
        assert!(page.contains(
            "<body class=\"newtab\"><canvas class=\"view\" aria-hidden=\"true\"></canvas><main"
        ));
        let data = given(&body);
        let places = data.get("places").unwrap().list();
        let names: Vec<_> = places.iter().filter_map(|p| p.str("name")).collect();
        // Rien d'ouvert encore : l'endroit des sites souvent ouverts n'y est pas.
        assert_eq!(names, ["Favoris", hostile]);
        let sites = data.get("sites").unwrap();
        let shown = places.iter().flat_map(|p| p.get("sites").unwrap().list());
        for url in shown.chain(data.get("known").unwrap().list()) {
            assert!(sites.get(url.text().unwrap()).is_some(), "{url:?}");
        }
        assert_eq!(data.get("hidden").and_then(Json::number), Some(1));
        let words = data.get("words").unwrap();
        assert_eq!(words.str("Customise"), Some("Personnaliser"));
        let accents = data.get("accents").unwrap().list();
        let chosen = |a: &&Json| a.list()[2] == Json::Bool(true);
        let chosen: Vec<_> = accents
            .iter()
            .filter(chosen)
            .map(|a| a.list()[1].text())
            .collect();
        assert_eq!((accents.len(), chosen), (6, vec![Some("Blue")]));

        let body = respond("aero://newtab/", &snapshot(&state, false)).body;
        assert_eq!(given(&body).get("words"), Some(&Json::Object(Vec::new())));
    }

    #[test]
    fn icons_never_make_the_page_too_heavy() {
        let mut state = State::new(2);
        state.spaces[0].favorites = (0..VISIBLE_FAVORITES)
            .map(|i| {
                let mut favorite = Favorite::new("a", &format!("https://site{i}.fr/"));
                favorite.favicon = icon(MAX_ICONS / 4);
                favorite
            })
            .collect();
        let landing = Landing::of(&state);
        let drawn = landing.sites.iter().filter(|s| !s.icon.is_empty());
        assert_eq!((drawn.count(), landing.sites.len()), (4, VISIBLE_FAVORITES));
    }

    /// Places relevées dans la page, où `home.js` les calcule de son côté.
    #[test]
    fn the_field_is_where_the_page_draws_it() {
        for (page, x, y, w) in [
            ((1220.0, 860.0), 529.0, 93.0, 632.0),
            ((1920.0, 1000.0), 1208.0, 104.0, 640.0),
            ((3440.0, 1300.0), 2728.0, 104.0, 640.0),
            ((900.0, 620.0), 43.0, 173.0, 700.0),
            ((640.0, 560.0), 31.0, 157.0, 579.0),
            ((500.0, 700.0), 24.0, 195.0, 452.0),
        ] {
            assert_eq!(field(page.0, page.1), Rect::new(x, y, w, TALL), "{page:?}");
        }
    }

    #[test]
    fn only_the_images_of_the_landscape_are_served() {
        for (name, bytes) in IMAGES {
            assert_eq!(image(&format!("aero://newtab/{name}.avif")), Some(bytes));
            assert_eq!(&bytes[4..12], b"ftypavif", "{name}");
        }
        for url in [
            "aero://newtab/",
            "aero://newtab/.avif",
            "aero://newtab/plan-5.avif",
            "aero://newtab/plan-0.avif?x",
            "aero://newtab/plan-0.avif#x",
            "aero://newtab/plan-0.AVIF",
            "aero://newtab/../plan-0.avif",
            "aero://newtab//plan-0.avif",
            "aero://newtab/%70lan-0.avif",
            "aero://settings/plan-0.avif",
            "aero://newtab.fr/plan-0.avif",
            "https://newtab/plan-0.avif",
        ] {
            assert_eq!(image(url), None, "{url}");
        }
    }

    #[test]
    fn every_word_the_script_asks_for_is_given() {
        let script = include_str!("home.js");
        let mut asked = 0;
        for text in script.split("say('").skip(1) {
            let word = text.split('\'').next().unwrap();
            assert!(WORDS.contains(&word), "{word}");
            asked += 1;
        }
        assert!(asked > 20);
        // Les deux phrases d'un dossier vide sont choisies dans l'appel.
        for word in WORDS.iter().filter(|word| word.contains("Customise.")) {
            assert!(script.contains(&format!("'{word}'")), "{word}");
        }
    }
}

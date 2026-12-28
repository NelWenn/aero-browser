//! Page Nouvel onglet : un paysage, un endroit par dossier. Jamais de page visitée, seulement des sites.

use std::collections::HashSet;

use super::{Snapshot, base64, tile};
use crate::app::calendar::Calendar;
use crate::app::dates::unix_now;
use crate::app::home::{FAVORITES, Home, OFTEN, Place, address, list, site_name};
use crate::app::state::{Flight, State, VISIBLE_FAVORITES};
use crate::json::quote;
use crate::lang::{tr, word};
use crate::navigation::{Page, icon_key, is_web};
use crate::ui::layout::Rect;
use crate::ui::theme::{WorkspaceColor, ink, rgb};
use crate::ui::tiles::tile_for;

/// Hauteur du champ de recherche.
pub const TALL: f32 = 56.0;
/// Sites proposés quand on en ajoute un.
const MOST_KNOWN: usize = 60;
/// Poids de toutes les icônes d'une page, en octets. Les suivantes montrent leur initiale.
const MAX_ICONS: usize = 256 * 1024;

/// Mots que demande `home.js`, avec ceux des couleurs.
pub const WORDS: &[&str] = &[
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
    PRIVATE,
    "Landscape",
    "Coast",
    "Rooftops",
    "Forest",
    "Peaks",
    "Sky",
    "Follows the time",
    "Follows the appearance",
    "Widgets",
    "Weather",
    "Clear sky",
    "Mostly clear",
    "Partly cloudy",
    "Overcast",
    "Fog",
    "Drizzle",
    "Light rain",
    "Rain",
    "Heavy rain",
    "Freezing rain",
    "Light snow",
    "Snow",
    "Heavy snow",
    "Showers",
    "Heavy showers",
    "Snow showers",
    "Thunderstorm",
    "feels like {}",
    "wind {} km/h",
    "Next 24 hours, from {} to {}",
    "Search for a city",
    "Cities",
    "Choose a city",
    "Change the city",
    "No city by that name",
    "Open-Meteo didn’t answer. Check your connection.",
    "AERO asks Open-Meteo, a free weather service, for the city you type here, then for the weather around it.",
    "Asking…",
    "Asking for the weather…",
    "Not available right now",
    "The weather isn’t available right now. AERO will try again.",
    "Weather data by Open-Meteo.com",
    "Calendar",
    "Calendars",
    "Add yours",
    "Today",
    "Tomorrow",
    "All day",
    "Until {}",
    "in {} min",
    "Next event",
    "Untitled",
    "Nothing planned",
    "Nothing planned that day",
    "In the next two weeks",
    "Previous month",
    "Next month",
    "Not answering",
    "Paste the address of a calendar",
    "That isn’t the address of a calendar",
    "This calendar is too large for AERO.",
    "This calendar didn’t answer. Check your connection.",
    "You already have as many calendars as AERO can show.",
    "This calendar is already here.",
    "In Google Calendar on a computer, open the settings of your calendar and copy its “Secret address in iCal format”.",
    "In the Calendar app, share your calendar, turn on “Public calendar” and copy the link. Anyone who has that link can read the calendar.",
    "AERO keeps this address encrypted on this computer, and only reads the calendar.",
    "Hide the titles on the home page",
];

/// Ce que dit une fenêtre privée, sans promettre plus qu'elle ne fait.
const PRIVATE: &str = "When you close this window, AERO forgets its history, cookies and sign-ins. Your downloads stay. Sites, your internet provider, and your school or employer can still see what you visit.";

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
    /// Météo en JSON, si elle est connue.
    weather: Option<String>,
    calendars: Vec<Calendar>,
    /// Fenêtre privée : pas de dossier, seulement ce qu'elle garde et ne garde pas.
    private: bool,
}

impl Landing {
    /// Reprend de `now` ce que la page sait déjà : l'endroit où l'on s'est arrêté et, si elle a fait ce
    /// tour elle-même, le tour. Rien de cela ne vaut de la refaire.
    pub fn catch_up(&mut self, now: &Self, mine: bool) {
        self.home.last.clone_from(&now.home.last);
        if mine {
            self.turn = now.turn;
        }
    }

    /// Ce qu'il en reste à dire à la page qui était prête d'avance.
    pub fn whereabouts(&self) -> String {
        format!(
            "{{\"last\":{},\"turn\":{}}}",
            quote(&self.home.last),
            self.turn
        )
    }

    pub fn of(state: &State) -> Self {
        let shown = state.space().favorites.iter().take(VISIBLE_FAVORITES);
        let favorites: Vec<_> = shown.filter(|f| is_web(&f.url)).collect();
        let mut home = state.home.clone();
        if state.private {
            return Self {
                home: Home {
                    places: vec![Place {
                        id: FAVORITES.into(),
                        name: tr("Private browsing").into(),
                        at: 0.0,
                        sites: Vec::new(),
                    }],
                    widgets: Vec::new(),
                    city: None,
                    ..home
                },
                tint: state.tint()[0].hex(),
                turn: state.home_turn,
                private: true,
                ..Self::default()
            };
        }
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
            weather: state.weather(unix_now()),
            calendars: state.calendars(),
            private: false,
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
        weather,
        calendars,
        private,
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
    let words = WORDS
        .iter()
        .map(|en| format!("{}:{}", quote(en), quote(word(true, en))));
    let ink = ink(rgb(*tint));
    let events = calendars.iter().enumerate();
    let events = events.flat_map(|(at, c)| c.entries.iter().map(move |entry| entry.json(at)));
    let json = format!(
        "{{\"key\":{},\"turn\":{turn},\"french\":{},\"dark\":{},\"still\":{},\"private\":{private},\"search\":{},\
         \"colour\":{{\"wing\":\"{}\",\"flap\":\"{}\",\"blue\":{}}},\"accents\":[{}],\"theme\":\"{}\",\
         \"often\":{},\"hidden\":{},\"start\":{},\"last\":{},\"wind\":{},\"land\":\"{}\",\
         \"sky\":\"{}\",\"widgets\":{},\"discreet\":{},\"city\":{},\"weather\":{},\"calendars\":{},\"events\":{},\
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
        home.land,
        home.sky(),
        list(home.widgets.iter().map(|w| quote(w.key()))),
        home.discreet,
        home.city_json(),
        weather.as_deref().unwrap_or("null"),
        list(calendars.iter().map(
            |Calendar {
                 id,
                 name,
                 host,
                 failed,
                 read,
                 ..
             }| {
                let (name, host) = (quote(name), quote(host));
                format!("{{\"id\":{id},\"name\":{name},\"host\":{host},\"failed\":{failed},\"read\":{read}}}")
            }
        )),
        list(events),
        list(shown.map(|p| p.json(p.label(data.french)))),
        list(known.iter().map(|url| quote(url))),
        if data.french {
            words.collect::<Vec<_>>().join(",")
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
    let (agenda, home) = (include_str!("agenda.js"), include_str!("home.js"));
    let lands = LANDS.join("\n");
    format!("const SCENE={scene},LANDS={{}};{lands}{agenda}{home}")
}

/// Les paysages : leurs plans, leurs tons et le nuanceur de leurs matières.
const LANDS: [&str; 4] = [
    include_str!("lands/coast.js"),
    include_str!("lands/roofs.js"),
    include_str!("lands/forest.js"),
    include_str!("lands/peaks.js"),
];

macro_rules! images {
    ($($name:literal)*) => {
        &[$(($name, include_bytes!(concat!("../../assets/home/", $name, ".avif")))),*]
    };
}

/// Les plans des paysages, leur lumière au fil du jour et leurs lampes, peints par `outils/panorama`.
#[rustfmt::skip]
static IMAGES: &[(&str, &[u8])] = images!(
    "bruit" "nuages"
    "coast-vue" "roofs-vue" "forest-vue" "peaks-vue"
    "coast-plan-0" "coast-plan-1" "coast-plan-2" "coast-plan-3" "coast-plan-4"
    "coast-jour-0" "coast-jour-1" "coast-jour-2" "coast-jour-3" "coast-jour-4"
    "roofs-plan-0" "roofs-plan-1" "roofs-plan-2" "roofs-plan-3" "roofs-plan-4"
    "roofs-jour-0" "roofs-jour-1" "roofs-jour-2" "roofs-jour-3" "roofs-jour-4"
    "roofs-own" "roofs-nuit"
    "forest-plan-0" "forest-plan-1" "forest-plan-2" "forest-plan-3" "forest-plan-4"
    "forest-jour-0" "forest-jour-1" "forest-jour-2" "forest-jour-3" "forest-jour-4"
    "peaks-plan-0" "peaks-plan-1" "peaks-plan-2" "peaks-plan-3" "peaks-plan-4"
    "peaks-jour-0" "peaks-jour-1" "peaks-jour-2" "peaks-jour-3" "peaks-jour-4"
    "peaks-own" "peaks-nuit"
);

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
    let margin = (w * 0.048).clamp(16.0, 72.0);
    let clock = (h * 0.235).min(w * 0.3).clamp(72.0, 230.0).round();
    // De la date et de l'heure, sans le vide au-dessus et au-dessous des lettres.
    let date = (h * 0.025).clamp(16.0, 21.0) * 0.7 + (h * 0.024).clamp(12.0, 22.0);
    let y = (h * 0.062).clamp(24.0, 64.0) + date + clock * 0.7 + (h * 0.045).clamp(18.0, 42.0);
    let width = (w - 2.0 * margin).min(620.0);
    Rect::new(((w - width) / 2.0).round(), y.round(), width.round(), TALL)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::super::{Link, patch, respond};
    use super::*;
    use crate::app::calendar::{self, Reply};
    use crate::app::state::{Event, Favicon, Favorite};
    use crate::json::Json;
    use crate::vault::Secret;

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
                "La cachette",
                "https://www.visite.fr/dossier/cachette?q=cachette#cachette",
            ),
            visit("La cachette", "https://www.google.com/search?q=cachette"),
            visit(
                "La cachette",
                "https://docs.google.com/document/d/cachette/edit",
            ),
        ];
        let mut kept = Favorite::new("La cachette (3)", "https://courrier.fr/");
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
                assert!(!text.contains("cachette"));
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
            sites: vec!["https://a.fr/\"><u>".into()],
        });
        state.home.hide("https://b.fr/");
        let body = respond("aero://newtab/", &snapshot(&state, true)).body;
        assert!(!body.contains(hostile) && !body.contains("<u>"));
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
    fn widgets_reach_the_page_without_an_address_and_never_in_private() {
        let mut state = State::new(2);
        let city = "{\"name\":\"Lyon\",\"lat\":45.76,\"lon\":4.84}";
        let home = Home::default()
            .json()
            .replace("\"sky\":\"time\"", "\"sky\":\"theme\"");
        let home = home.replace("\"widgets\":[]", "\"widgets\":[\"calendar\",\"weather\"]");
        state.restore_home(&home.replace("\"city\":null", &format!("\"city\":{city}")));
        let address = Secret::from("https://agenda.fr/secret/basic.ics".to_string());
        state.restore_calendars(&format!(
            "[{{\"name\":\"</script>\",\"address\":\"{}\"}}]",
            address.text()
        ));
        let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:</script>\nDTSTART:20200101\nRRULE:FREQ=DAILY\nEND:VEVENT\n";
        let feed = calendar::read(text.as_bytes(), unix_now()).unwrap();
        state.update(Event::Calendar {
            address,
            reply: Reply::Feed(feed),
        });

        let body = respond("aero://newtab/", &snapshot(&state, true)).body;
        assert!(
            !body.contains("secret")
                && !format!("{:?}", snapshot(&state, true)).contains("basic.ics")
        );
        let data = given(&body);
        let texts = |name: &str| {
            data.get(name)
                .unwrap()
                .list()
                .iter()
                .map(|j| j.text().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            (data.str("sky"), texts("widgets")),
            (Some("theme"), vec!["calendar".into(), "weather".into()])
        );
        assert_eq!(
            (data.get("city"), data.get("weather")),
            (Json::parse(city).as_ref(), Some(&Json::Null))
        );
        let calendar = &data.get("calendars").unwrap().list()[0];
        assert_eq!(
            (calendar.str("name"), calendar.str("host")),
            (Some("</script>"), Some("agenda.fr"))
        );
        assert!(calendar.get("id").unwrap().number::<u32>().is_some());
        let event = &data.get("events").unwrap().list()[0];
        assert_eq!(
            (event.str("title"), event.str("rule")),
            (Some("</script>"), Some("FREQ=DAILY"))
        );

        // Même si le modèle en avait gardé quelque chose.
        state.private = true;
        let body = respond("aero://newtab/", &snapshot(&state, true)).body;
        let data = given(&body);
        for (name, empty) in [
            ("widgets", "[]"),
            ("city", "null"),
            ("weather", "null"),
            ("calendars", "[]"),
            ("events", "[]"),
        ] {
            assert_eq!(data.get(name), Json::parse(empty).as_ref(), "{name}");
        }
        assert!(data.str("sky") == Some("theme") && !body.contains("agenda.fr"));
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
            ((1220.0, 860.0), 300.0, 269.0, 620.0),
            ((1920.0, 1000.0), 650.0, 302.0, 620.0),
            ((3440.0, 1300.0), 1410.0, 304.0, 620.0),
            ((900.0, 620.0), 140.0, 195.0, 620.0),
            ((640.0, 560.0), 31.0, 177.0, 579.0),
            ((500.0, 700.0), 24.0, 209.0, 452.0),
            ((360.0, 300.0), 17.0, 116.0, 325.0),
        ] {
            assert_eq!(field(page.0, page.1), Rect::new(x, y, w, TALL), "{page:?}");
        }
    }

    #[test]
    fn only_the_images_of_the_landscape_are_served() {
        for &(name, bytes) in IMAGES {
            assert_eq!(image(&format!("aero://newtab/{name}.avif")), Some(bytes));
            assert_eq!(&bytes[4..12], b"ftypavif", "{name}");
        }
        for land in crate::app::home::LANDS {
            let planes = (0..5).flat_map(|k| [format!("plan-{k}"), format!("jour-{k}")]);
            for name in planes.chain(["vue".into()]) {
                let url = format!("aero://newtab/{land}-{name}.avif");
                assert!(image(&url).is_some(), "{url}");
            }
        }
        for url in [
            "aero://newtab/",
            "aero://newtab/.avif",
            "aero://newtab/coast-plan-5.avif",
            "aero://newtab/coast-plan-0.avif?x",
            "aero://newtab/coast-plan-0.avif#x",
            "aero://newtab/coast-plan-0.AVIF",
            "aero://newtab/../coast-plan-0.avif",
            "aero://newtab//coast-plan-0.avif",
            "aero://newtab/%63oast-plan-0.avif",
            "aero://settings/coast-plan-0.avif",
            "aero://newtab.fr/coast-plan-0.avif",
            "https://newtab/coast-plan-0.avif",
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
        // Aucun mot n'est donné pour rien.
        let colours = WorkspaceColor::ALL.map(WorkspaceColor::label);
        for word in WORDS.iter().filter(|word| !colours.contains(word)) {
            assert!(script.contains(&format!("'{word}'")), "{word}");
        }
        // Un texte choisi dans l'appel ne se voit pas ci-dessus : il est dans le tableau français.
        for text in script
            .lines()
            .flat_map(|line| line.split('\'').skip(1).step_by(2))
        {
            let spoken = text.contains(' ') && word(true, text) != text;
            assert!(!spoken || WORDS.contains(&text), "{text}");
        }
    }
}

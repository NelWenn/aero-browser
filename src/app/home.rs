//! Accueil d'un nouvel onglet : des dossiers de sites, chacun à son endroit du paysage.
//!
//! Module pur. L'historique n'y donne que des sites (`often`), recalculés à chaque fois et jamais
//! enregistrés : ni titre, ni adresse de page, ni heure n'en sort.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use super::dates::DAY;
use super::state::{Bookmark, GIVEN};
use super::weather::City;
use crate::json::{Json, quote};
use crate::lang::{known, tr, word};
use crate::navigation::{host_of, icon_key, is_web, without_credentials};
use crate::pages::Link;
use crate::ui::icons::AMAZON;
use crate::ui::tiles::tile_for;

/// Les favoris de la barre latérale : toujours là, leurs sites ne sont pas gardés ici.
pub const FAVORITES: &str = "favourites";
/// Les sites souvent ouverts, tirés de l'historique.
pub const OFTEN: &str = "often";

/// Dossiers de la personne, en plus de ces deux-là : la page en laisse créer six quand elle ne montre
/// pas `OFTEN`, qui peut revenir ensuite.
const MOST_FOLDERS: usize = 6;
const MOST_SITES: usize = 24;
const MOST_HIDDEN: usize = 200;
const MOST_OFTEN: usize = 8;
const MAX_NAME: usize = 40;
const MAX_ADDRESS: usize = 2048;
/// Plus long que le plus gros accueil possible, dont chaque caractère serait échappé.
const MAX_TEXT: usize = 2 * 1024 * 1024;

/// Un dossier et sa place, du bord de mer (0) aux hauts plateaux (1).
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub at: f32,
    pub sites: Vec<String>,
}

/// Ce qui se pose sur le paysage, au choix de la personne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widget {
    Weather,
    Calendar,
}

impl Widget {
    pub const ALL: [Self; 2] = [Self::Weather, Self::Calendar];

    pub fn key(self) -> &'static str {
        match self {
            Self::Weather => "weather",
            Self::Calendar => "calendar",
        }
    }
}

/// Ce que suit le ciel : le thème, ou l'heure.
const SKIES: [(&str, bool); 2] = [("time", false), ("theme", true)];

/// Les paysages, comme ils s'écrivent. Le premier est celui d'origine.
pub const LANDS: [&str; 4] = ["coast", "roofs", "forest", "peaks"];

#[derive(Clone, Debug, PartialEq)]
pub struct Home {
    /// Du bord de mer aux plateaux. `FAVORITES` et `OFTEN` y sont toujours, sans leurs sites.
    pub places: Vec<Place>,
    /// Sites à ne plus proposer.
    pub hidden: Vec<String>,
    /// Montre les sites souvent ouverts.
    pub often: bool,
    /// Dossier sur lequel s'ouvre un nouvel onglet ; vide : le dernier affiché.
    pub start: String,
    pub last: String,
    pub wind: u8,
    /// Le paysage : un de `LANDS`.
    pub land: &'static str,
    /// Le ciel suit le thème clair ou sombre, et non l'heure.
    pub themed: bool,
    /// Dans l'ordre choisi.
    pub widgets: Vec<Widget>,
    /// Ville de la météo.
    pub city: Option<City>,
    /// L'agenda de l'accueil ne montre pas le titre des événements.
    pub discreet: bool,
}

impl Default for Home {
    fn default() -> Self {
        let place = |id, at| Place {
            id: String::from(id),
            name: given(id).unwrap_or_default().into(),
            at,
            sites: Vec::new(),
        };
        Self {
            places: vec![place(FAVORITES, 0.0), place(OFTEN, 0.2)],
            hidden: Vec::new(),
            often: true,
            start: String::new(),
            last: FAVORITES.into(),
            wind: 50,
            land: LANDS[0],
            themed: false,
            widgets: Vec::new(),
            city: None,
            discreet: false,
        }
    }
}

/// Nom d'un dossier d'AERO, enregistré en anglais tant que la personne ne l'a pas changé.
fn given(id: &str) -> Option<&'static str> {
    match id {
        FAVORITES => Some("Favourites"),
        OFTEN => Some("Often opened"),
        _ => None,
    }
}

impl Place {
    fn read(json: &Json) -> Option<Self> {
        let (id, name) = (json.str("id")?, json.str("name")?.trim());
        let at: f32 = json.get("at")?.number()?;
        let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        let valid = (1..=24).contains(&id.len())
            && id.bytes().all(plain)
            && (1..=MAX_NAME).contains(&name.chars().count())
            && !name.contains(char::is_control)
            && (0.0..=1.0).contains(&at);
        // La page renvoie le nom d'AERO dans sa langue : il doit suivre la suivante.
        let given = given(id);
        let own = given.filter(|en| name == *en || known(en) == Some(name));
        valid.then_some(Self {
            id: id.into(),
            name: own.unwrap_or(name).into(),
            at,
            sites: match given {
                Some(_) => Vec::new(),
                None => addresses(json.get("sites")?, MOST_SITES)?,
            },
        })
    }

    /// Son nom, traduit s'il vient d'AERO.
    pub fn label(&self, french: bool) -> &str {
        match given(&self.id) {
            Some(en) if en == self.name => word(french, en),
            _ => &self.name,
        }
    }

    pub fn json(&self, name: &str) -> String {
        format!(
            "{{\"id\":{},\"name\":{},\"at\":{},\"sites\":{}}}",
            quote(&self.id),
            quote(name),
            self.at,
            list(self.sites.iter().map(|url| quote(url)))
        )
    }
}

impl Home {
    /// Accueil du disque ou envoyé par la page. Rien si une seule chose y est fausse.
    pub fn read(text: &str) -> Option<Self> {
        let json = Json::parse(Some(text).filter(|text| text.len() <= MAX_TEXT)?)?;
        let places = json.get("places")?.list().iter().map(Place::read);
        let places: Vec<Place> = places.collect::<Option<_>>()?;
        let ids: HashSet<&str> = places.iter().map(|p| p.id.as_str()).collect();
        let folders = ids.iter().filter(|id| given(id).is_none()).count();
        // `OFTEN` manque à la page quand il est vide.
        let here = |id: &str| id.is_empty() || given(id).is_some() || ids.contains(id);
        let valid = ids.len() == places.len() && ids.contains(FAVORITES) && folders <= MOST_FOLDERS;
        let start = json.str("start").filter(|id| here(id))?.to_string();
        // Le dossier affiché vient d'être supprimé : l'oublier, sans refuser sa suppression.
        let last = Some(json.str("last")?)
            .filter(|id| here(id))
            .unwrap_or_default()
            .to_string();
        valid.then_some(Self {
            hidden: match json.get("hidden") {
                Some(hidden) => addresses(hidden, MOST_HIDDEN)?,
                None => Vec::new(),
            },
            often: match json.get("often")? {
                Json::Bool(often) => *often,
                _ => return None,
            },
            start,
            last,
            wind: json.get("wind")?.number().filter(|wind| *wind <= 100)?,
            // Ceux-ci manquent à un accueil d'avant la 0.6.
            // Un paysage inconnu, venu d'une version plus récente, redevient la Côte : le reste ne se perd pas.
            land: json
                .get("land")
                .and_then(|land| LANDS.into_iter().find(|key| land.text() == Some(key)))
                .unwrap_or(LANDS[0]),
            themed: match json.get("sky") {
                Some(sky) => SKIES.iter().find(|(key, _)| sky.text() == Some(key))?.1,
                None => false,
            },
            widgets: json.get("widgets").map_or(Some(Vec::new()), widgets)?,
            city: match json.get("city") {
                None | Some(Json::Null) => None,
                Some(city) => Some(City::read(city)?),
            },
            discreet: match json.get("discreet") {
                None => false,
                Some(Json::Bool(discreet)) => *discreet,
                Some(_) => return None,
            },
            places,
        })
    }

    /// Ce que suit le ciel, comme il s'écrit.
    pub fn sky(&self) -> &'static str {
        SKIES[usize::from(self.themed)].0
    }

    /// La ville, en JSON.
    pub fn city_json(&self) -> String {
        self.city.as_ref().map_or("null".into(), City::json)
    }

    /// Range les dossiers. `OFTEN`, que la page ne voit pas toujours, garde la place d'avant.
    pub fn settled(mut self, before: &Home) -> Self {
        if self.places.iter().all(|p| p.id != OFTEN) {
            let often = before.places.iter().filter(|p| p.id == OFTEN);
            self.places.extend(often.cloned());
        }
        self.places.sort_by(|a, b| a.at.total_cmp(&b.at));
        self
    }

    pub fn json(&self) -> String {
        format!(
            "{{\"places\":{},\"hidden\":{},\"often\":{},\"start\":{},\"last\":{},\"wind\":{},\"land\":\"{}\",\
             \"sky\":\"{}\",\"widgets\":{},\"city\":{},\"discreet\":{}}}",
            list(self.places.iter().map(|p| p.json(&p.name))),
            list(self.hidden.iter().map(|url| quote(url))),
            self.often,
            quote(&self.start),
            quote(&self.last),
            self.wind,
            self.land,
            self.sky(),
            list(self.widgets.iter().map(|w| quote(w.key()))),
            self.city_json(),
            self.discreet
        )
    }

    /// Ne propose plus ce site. Au-delà de la limite, le plus ancien revient.
    pub fn hide(&mut self, url: &str) {
        let Some(url) = address(url) else { return };
        self.hidden.retain(|old| icon_key(old) != icon_key(&url));
        self.hidden.push(url);
        let extra = self.hidden.len().saturating_sub(MOST_HIDDEN);
        self.hidden.drain(..extra);
    }
}

pub fn list(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<_>>().join(","))
}

/// Adresse que l'accueil peut garder : une page du web, sans le mot de passe qu'elle contiendrait. Un
/// favori écrit à la main peut contenir des espaces.
pub fn address(url: &str) -> Option<String> {
    let url = url.replace(' ', "%20");
    let odd = |c: char| c.is_control() || c.is_whitespace();
    let valid =
        is_web(&url) && url.len() <= MAX_ADDRESS && !url.contains(odd) && !host_of(&url).is_empty();
    valid.then(|| without_credentials(&url))
}

/// Rien si l'un est inconnu ou s'y trouve deux fois.
fn widgets(json: &Json) -> Option<Vec<Widget>> {
    let Json::List(items) = json else { return None };
    let mut out = Vec::new();
    for item in items {
        let named = |w: &Widget| item.text() == Some(w.key());
        let widget = Widget::ALL.into_iter().find(named)?;
        if out.contains(&widget) {
            return None;
        }
        out.push(widget);
    }
    Some(out)
}

/// Texte venu d'ailleurs, sur une ligne et d'au plus `most` caractères.
pub fn tidy(text: &str, most: usize) -> String {
    let flat = |c: char| if c.is_whitespace() { ' ' } else { c };
    let kept = text.trim().chars().map(flat).filter(|c| !c.is_control());
    kept.take(most).collect()
}

/// Adresses d'une liste, sans doublon. Rien si l'une est fausse ou s'il y en a plus de `most`.
fn addresses(json: &Json, most: usize) -> Option<Vec<String>> {
    let Json::List(items) = json else { return None };
    let mut out: Vec<String> = Vec::new();
    for item in Some(items).filter(|items| items.len() <= most)? {
        let url = address(item.text()?)?;
        if !out.contains(&url) {
            out.push(url);
        }
    }
    Some(out)
}

/// Endroits proposés d'abord : ceux d'AERO, puis les dossiers les plus fournis de ceux repris d'un
/// autre navigateur, un site n'y comptant qu'une fois.
pub fn places(bookmarks: &[Bookmark]) -> Vec<Place> {
    let mut all: Vec<(&str, Vec<String>)> = Vec::new();
    let mut seen = HashSet::new();
    for Bookmark { folder, link } in bookmarks {
        let Some(url) = address(&link.url) else {
            continue;
        };
        if !seen.insert((folder, icon_key(&url))) {
            continue;
        }
        match all.iter_mut().find(|(name, _)| name == folder) {
            Some((_, sites)) => sites.push(url),
            None => all.push((folder, vec![url])),
        }
    }
    all.sort_by_key(|(_, sites)| Reverse(sites.len()));
    let spots = all.into_iter().zip([0.4, 0.6, 0.8]).enumerate();
    let place = |(index, ((folder, mut sites), at))| {
        // Un dossier dans un autre porte son chemin (« Barre / Voyages ») : la fin suffit.
        let name: &str = str::rsplit(folder, " / ").next().unwrap_or(folder);
        let given = GIVEN.into_iter().find(|given| *given == name);
        let name = given.map_or(name, |given| tr(given));
        let name: String = name
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_NAME)
            .collect();
        Vec::truncate(&mut sites, MOST_SITES);
        let id = format!("d{}", index + 1);
        let name = match name.trim() {
            "" => tr("New folder"),
            name => name,
        };
        Place {
            id,
            name: name.into(),
            at,
            sites,
        }
    };
    let own = Home::default().places.into_iter();
    own.chain(spots.map(place)).collect()
}

/// Premiers noms d'un site qui sert à se connecter : `accounts.google.com`, `login.live.com`.
const LOGIN: [&str; 18] = [
    "account", "accounts", "appleid", "auth", "auth0", "cas", "consent", "id", "identity", "idmsa",
    "idp", "login", "logon", "oauth", "openid", "passport", "signin", "sso",
];
/// Dernier nom d'une machine du réseau de la maison ou du bureau.
const LOCAL: [&str; 10] = [
    "arpa",
    "corp",
    "home",
    "internal",
    "intranet",
    "invalid",
    "lan",
    "local",
    "localhost",
    "test",
];
/// Moteurs et assistants, où qu'ils soient (`fr.search.yahoo.com`) : le champ de recherche y mène déjà.
/// Google a une adresse par pays.
const FINDERS: [&str; 11] = [
    "bing.com",
    "chatgpt.com",
    "duckduckgo.com",
    "ecosia.org",
    "gemini.google.com",
    "lite.qwant.com",
    "perplexity.ai",
    "qwant.com",
    "search.brave.com",
    "search.yahoo.com",
    "startpage.com",
];

/// Vrai pour un nom du web : ni adresse en chiffres, ni machine du réseau de la maison ou du bureau.
pub fn is_public(host: &str) -> bool {
    let last = host.rsplit('.').next().unwrap_or_default();
    host.contains('.')
        && host.split('.').all(|name| !name.is_empty())
        && !host.starts_with('[')
        && !last.starts_with(|c: char| c.is_ascii_digit())
        && !LOCAL.contains(&last)
}

/// Adresse de l'accueil du site de cette page. Rien s'il n'est pas à proposer.
fn front(url: &str, key: &str) -> Option<String> {
    let url = without_credentials(url);
    let start = url.find("://")? + 3;
    let path = url[start..].find(['/', '\\', '?', '#']);
    let site = path.map_or(&url[..], |at| &url[..start + at]);
    let host = host_of(site);
    let names: Vec<&str> = host.split('.').collect();
    let login = names.iter().rev().skip(2).any(|name| LOGIN.contains(name));
    let finder = |site: &&str| {
        let sub = host.strip_suffix(*site);
        sub.is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
    };
    if !is_public(host) || login || names[0] == "google" || FINDERS.iter().any(finder) {
        return None;
    }
    // Docs, Sheets et Slides se partagent un hôte.
    let app = key.split_once('/').filter(|(_, app)| !app.is_empty());
    address(&app.map_or(format!("{site}/"), |(_, app)| format!("{site}/{app}/")))
}

/// Sites les plus ouverts ces derniers temps, par l'adresse de leur accueil : chaque page vue compte,
/// deux fois moins au bout d'une semaine. `skip` : ceux qui n'ont pas à y être.
// ponytail: l'historique ne retient que la dernière visite d'une adresse, un site toujours ouvert à la
// même page pèse donc peu ; compter les visites s'il manque trop souvent.
pub fn often<'a>(
    history: &[Link],
    skip: impl Iterator<Item = &'a String>,
    now: i64,
) -> Vec<String> {
    let skip: HashSet<String> = skip.map(|url| icon_key(url)).collect();
    // Rien à la place de l'adresse : un site à ne pas proposer.
    let mut sites: HashMap<String, (f64, Option<String>)> = HashMap::new();
    for Link { url, at, .. } in history {
        let home = |key: &String| front(url, key).filter(|_| !skip.contains(key));
        let site = sites.entry(icon_key(url));
        let weeks = (now - at).max(0) as f64 / (7 * DAY) as f64;
        site.or_insert_with_key(|key| (0.0, home(key))).0 += 0.5f64.powf(weeks);
    }
    let sites = sites
        .into_values()
        .filter_map(|(seen, url)| Some((seen, url?)));
    let mut sites: Vec<_> = sites.collect();
    sites.sort_by(|(a, first), (b, second)| b.total_cmp(a).then_with(|| first.cmp(second)));
    let sites = sites.into_iter().take(MOST_OFTEN);
    sites.map(|(_, url)| url).collect()
}

/// Sites dont l'adresse ne dit pas bien le nom.
const NAMES: [(&str, &str); 38] = [
    ("app.slack.com", "Slack"),
    ("apple.com", "Apple"),
    ("are.na", "Are.na"),
    ("calendar.google.com", "Google Calendar"),
    ("chatgpt.com", "ChatGPT"),
    ("claude.ai", "Claude"),
    ("developer.mozilla.org", "MDN"),
    ("discord.com", "Discord"),
    ("docs.google.com/document", "Google Docs"),
    ("docs.google.com/presentation", "Google Slides"),
    ("docs.google.com/spreadsheets", "Google Sheets"),
    ("drive.google.com", "Google Drive"),
    ("facebook.com", "Facebook"),
    ("figma.com", "Figma"),
    ("github.com", "GitHub"),
    ("instagram.com", "Instagram"),
    ("linear.app", "Linear"),
    ("linkedin.com", "LinkedIn"),
    ("mail.google.com", "Gmail"),
    ("maps.google.com", "Google Maps"),
    ("music.youtube.com", "YouTube Music"),
    ("netflix.com", "Netflix"),
    ("notion.com", "Notion"),
    ("notion.so", "Notion"),
    ("open.spotify.com", "Spotify"),
    ("outlook.live.com", "Outlook"),
    ("outlook.office.com", "Outlook"),
    ("photos.google.com", "Google Photos"),
    ("reddit.com", "Reddit"),
    ("rust-lang.org", "Rust"),
    ("spotify.com", "Spotify"),
    ("stackoverflow.com", "Stack Overflow"),
    ("twitch.tv", "Twitch"),
    ("vercel.com", "Vercel"),
    ("web.whatsapp.com", "WhatsApp"),
    ("wikipedia.org", "Wikipedia"),
    ("x.com", "X"),
    ("youtube.com", "YouTube"),
];

/// Nom d'un site d'après son adresse seule. Le titre d'une page dirait ce qui y a été lu.
pub fn site_name(url: &str) -> String {
    let (key, host) = (icon_key(url), host_of(url));
    let known = NAMES.iter().find(|(site, _)| *site == key);
    match known {
        Some((_, name)) => *name,
        None if host.ends_with(".wikipedia.org") => "Wikipedia",
        // Ses vraies boutiques seulement : `amazon.pirate.fr` garde son adresse.
        None if tile_for(url).logo == Some(&AMAZON) => "Amazon",
        None => host,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn visit(url: &str, days: i64) -> Link {
        let title = "Titre secret".into();
        Link {
            title,
            url: url.into(),
            at: NOW - days * DAY,
        }
    }

    fn favorites_and(more: &str) -> String {
        let favorites =
            "{\"id\":\"favourites\",\"name\":\"Favoris\",\"at\":0,\"sites\":[\"javascript:1\"]}";
        format!(
            "{{\"places\":[{favorites}{more}],\"often\":true,\"start\":\"\",\"last\":\"often\",\"wind\":50}}"
        )
    }

    fn folder(id: &str, name: &str, at: &str, sites: &str) -> String {
        format!(",{{\"id\":\"{id}\",\"name\":\"{name}\",\"at\":{at},\"sites\":[{sites}]}}")
    }

    #[test]
    fn a_home_comes_back_as_it_was_written() {
        let mut home = Home::default();
        home.places.push(Place {
            id: "d1".into(),
            name: "</script> « \"Été\\ »".into(),
            at: 0.4321,
            sites: vec!["https://a.fr/\"b\"".into(), "http://b.fr/".into()],
        });
        (home.start, home.last, home.wind, home.often) = ("d1".into(), "often".into(), 0, false);
        home.land = "peaks";
        home.hide("https://moi:secret@c.fr/");
        home.hide("https://www.c.fr/");
        assert_eq!(home.hidden, ["https://www.c.fr/"]);
        assert_eq!(Home::read(&home.json()), Some(home));
        assert_eq!(Home::read(&Home::default().json()), Some(Home::default()));
    }

    #[test]
    fn a_wrong_home_is_refused_as_a_whole() {
        let site = "\"https://a.fr/\"";
        let good = favorites_and(&folder("d1", "Travail", "0.4", site));
        let home = Home::read(&good).unwrap();
        // Le nom traduit par la page redevient celui d'AERO, et les sites des favoris restent ailleurs.
        assert_eq!(
            (home.places[0].name.as_str(), home.places[0].sites.len()),
            ("Favourites", 0)
        );
        assert_eq!(home.places[0].label(true), "Favoris");
        assert_eq!(home.places[1].sites, ["https://a.fr/"]);

        // Un favori écrit à la main, rangé dans un dossier.
        let spaced = Home::read(&good.replace("https://a.fr/", "https://a.fr/Mer Noire")).unwrap();
        assert_eq!(spaced.places[1].sites, ["https://a.fr/Mer%20Noire"]);

        // Le dossier affiché vient d'être supprimé.
        let gone = Home::read(&good.replace("\"last\":\"often\"", "\"last\":\"d9\"")).unwrap();
        assert_eq!((gone.last.as_str(), gone.places.len()), ("", 2));

        let long = format!("\"https://a.fr/{}\"", "a".repeat(MAX_ADDRESS));
        let many = (0..=MOST_SITES)
            .map(|i| format!("\"https://a.fr/{i}\""))
            .collect::<Vec<_>>();
        let name = "é".repeat(MAX_NAME + 1);
        let more: String = (0..=MOST_FOLDERS)
            .map(|i| folder(&format!("d{i}"), "A", "0", ""))
            .collect();
        for bad in [
            folder("d1", "A", "NaN", ""),
            folder("d1", "A", "1e999", ""),
            folder("d1", "A", "-0.1", ""),
            folder("d1", "A", "1.1", ""),
            folder("d1", "A", "\"0.4\"", ""),
            folder("d1", " ", "0.4", ""),
            folder("d1", &name, "0.4", ""),
            folder("d1", "a\\u0007b", "0.4", ""),
            folder("D1", "A", "0.4", ""),
            folder("", "A", "0.4", ""),
            folder("favourites", "A", "0.4", ""),
            folder("d1", "A", "0.4", "\"javascript:alert(1)\""),
            folder("d1", "A", "0.4", "\"aero://settings/\""),
            folder("d1", "A", "0.4", "\"https://a.fr/\\tb\""),
            folder("d1", "A", "0.4", "\"https://www./\""),
            folder("d1", "A", "0.4", "\"https://\""),
            folder("d1", "A", "0.4", "7"),
            folder("d1", "A", "0.4", &long),
            folder("d1", "A", "0.4", &many.join(",")),
            folder("d1", "A", "0.4", "") + &folder("d1", "B", "0.5", ""),
            more,
        ] {
            assert_eq!(Home::read(&favorites_and(&bad)), None, "{bad}");
        }
        for (from, to) in [
            ("favourites", "d2"),
            ("\"start\":\"\"", "\"start\":\"d9\""),
            ("\"last\":\"often\"", "\"last\":9"),
            ("\"wind\":50", "\"wind\":101"),
            ("\"wind\":50", "\"wind\":-1"),
            ("\"often\":true", "\"often\":1"),
            ("\"often\":true,", ""),
            ("}", ""),
        ] {
            assert_eq!(Home::read(&good.replacen(from, to, 1)), None, "{to}");
        }
        assert_eq!(Home::read(&(good + &" ".repeat(MAX_TEXT))), None);
    }

    #[test]
    fn widgets_and_their_city_are_kept_or_refused() {
        // Un accueil enregistré avant eux.
        let old = favorites_and("");
        let home = Home::read(&old).unwrap();
        assert_eq!(
            (home.sky(), &home.widgets, &home.city, home.discreet),
            ("time", &Vec::new(), &None, false)
        );
        assert_eq!(home.land, "coast");

        let with = |more: &str| Home::read(&old.replacen('{', &format!("{{{more},"), 1));
        let city = "\"city\":{\"name\":\"Lyon\",\"lat\":45.764,\"lon\":4.8357}";
        let more = format!(
            "\"sky\":\"theme\",\"widgets\":[\"calendar\",\"weather\"],\"discreet\":true,{city}"
        );
        let home = with(&more).unwrap();
        assert!(home.discreet);
        assert_eq!(
            (home.sky(), &home.widgets[..]),
            ("theme", &[Widget::Calendar, Widget::Weather][..])
        );
        assert_eq!(
            home.city_json(),
            "{\"name\":\"Lyon\",\"lat\":45.76,\"lon\":4.84}"
        );
        assert_eq!(Home::read(&home.json()), Some(home));
        assert!(with("\"sky\":\"time\",\"widgets\":[],\"city\":null").is_some());
        // Le paysage d'une version plus récente ne fait pas perdre les dossiers.
        for land in ["\"moon\"", "null"] {
            assert_eq!(with(&format!("\"land\":{land}")).unwrap().land, "coast");
        }
        for bad in [
            "\"sky\":\"night\"",
            "\"sky\":null",
            "\"widgets\":null",
            "\"widgets\":\"weather\"",
            "\"widgets\":[\"mail\"]",
            "\"widgets\":[1]",
            "\"widgets\":[\"weather\",\"weather\"]",
            "\"discreet\":1",
            "\"city\":\"Lyon\"",
            "\"city\":{}",
            "\"city\":{\"name\":\"Lyon\",\"lat\":1e999,\"lon\":4}",
            "\"city\":{\"name\":\"Lyon\",\"lat\":45,\"lon\":-181}",
            "\"city\":{\"name\":\" \",\"lat\":45,\"lon\":4}",
        ] {
            assert_eq!(with(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_page_may_not_know_where_often_opened_sites_were() {
        let mut before = Home::default();
        before.places[1].at = 0.7;
        let sent = Home::read(&favorites_and(&folder("d1", "A", "0.9", ""))).unwrap();
        let ids = |home: &Home| home.places.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
        let home = sent.settled(&before);
        assert_eq!(ids(&home), ["favourites", "often", "d1"]);
        assert_eq!(home.places[1].at, 0.7);
        assert_eq!(home.clone().settled(&Home::default()), home);
    }

    #[test]
    fn often_opened_sites_say_nothing_of_the_pages() {
        let favorites = [
            "https://mail.google.com/mail/u/0/".to_string(),
            "https://cache.fr/".into(),
        ];
        let mut history: Vec<Link> = [
            "https://accounts.google.com/v3/signin?continue=secret",
            "https://login.live.com/x",
            "https://eu.signin.aws.amazon.com/x",
            "https://mail.google.com/mail/u/0/#inbox/secret",
            "https://www.google.fr/search?q=secret",
            "https://duckduckgo.com/?q=secret",
            "https://fr.search.yahoo.com/search?p=secret",
            "https://chatgpt.com/c/secret",
            "http://localhost:3000/",
            "http://192.168.1.1/",
            "http://[::1]/",
            "http://nas.local/",
            "http://intranet/",
            "https://www.cache.fr/secret",
            "aero://settings/",
        ]
        .map(|url| visit(url, 0))
        .into();
        assert!(often(&history, favorites.iter(), NOW).is_empty());

        history.extend((0..3).map(|i| visit(&format!("https://ancien.fr/{i}"), 30)));
        history.push(visit("https://moi:secret@www.recent.fr/secret?q=secret", 0));
        history.push(visit("https://docs.google.com/document/d/secret/edit", 1));
        history.push(visit("https://docs.google.com/spreadsheets/d/secret", 2));
        // Une horloge en avance ne donne pas plus de poids.
        history.push(visit("https://demain.fr/secret", -300));
        let sites = often(&history, favorites.iter(), NOW);
        assert_eq!(
            sites,
            [
                "https://demain.fr/",
                "https://www.recent.fr/",
                "https://docs.google.com/document/",
                "https://docs.google.com/spreadsheets/",
                "https://ancien.fr/",
            ]
        );
        assert!(!sites.concat().contains("secret"));
        history.extend((0..20).map(|i| visit(&format!("https://site{i}.fr/"), 0)));
        assert_eq!(often(&history, favorites.iter(), NOW).len(), MOST_OFTEN);
    }

    #[test]
    fn a_site_is_named_after_its_address() {
        for (url, name) in [
            ("https://www.youtube.com/watch?v=x", "YouTube"),
            ("https://docs.google.com/document/u/0/", "Google Docs"),
            ("https://docs.google.com/forms/d/x", "docs.google.com"),
            ("https://fr.wikipedia.org/wiki/Mer", "Wikipedia"),
            ("https://www.amazon.fr/dp/x", "Amazon"),
            ("https://amazon.pirate.fr/", "amazon.pirate.fr"),
            ("https://github.com@pirate.fr/", "pirate.fr"),
            ("https://www.lemonde.fr/article", "lemonde.fr"),
        ] {
            assert_eq!(site_name(url), name, "{url}");
        }
    }

    #[test]
    fn the_fullest_imported_folders_come_first() {
        let bookmark = |folder: &str, url: &str| Bookmark {
            folder: folder.into(),
            link: visit(url, 0),
        };
        let mut all = vec![
            bookmark("Un", "https://a.fr/1"),
            bookmark("Un", "https://a.fr/2"),
            bookmark("Un", "ftp://b.fr/"),
            bookmark("Bookmarks bar", "https://a.fr/"),
            bookmark("Bookmarks bar", "https://b.fr/"),
            bookmark("Deux", "https://a.fr/"),
        ];
        let name = format!("Bookmarks bar / {}", "V".repeat(60));
        all.extend((0..30).map(|i| bookmark(&name, &format!("https://site{i}.fr/x"))));
        let home = Home {
            places: places(&all),
            ..Home::default()
        };
        let folders = &home.places[2..];
        let shown: Vec<_> = folders
            .iter()
            .map(|p| (p.id.as_str(), p.sites.len()))
            .collect();
        assert_eq!(shown, [("d1", MOST_SITES), ("d2", 2), ("d3", 1)]);
        assert_eq!(
            (folders[0].name.as_str(), folders[2].name.as_str()),
            (&*"V".repeat(40), "Un")
        );
        assert_eq!(Home::read(&home.json()), Some(home));
        assert_eq!(places(&[]), Home::default().places);
    }
}

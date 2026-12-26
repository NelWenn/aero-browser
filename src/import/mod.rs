//! Reprise des favoris et de l'historique d'un autre navigateur (ADR-028).
//!
//! AERO lit les fichiers de l'autre navigateur sans jamais y écrire. Les mots de passe n'en font
//! pas partie : Chrome, Edge et Brave les chiffrent pour eux seuls, et leur export est la seule
//! voie prévue (`vault::csv`).

use std::fs;
use std::path::{Path, PathBuf};

use crate::json::Json;
use crate::navigation::is_web;
use crate::pages::Link;

mod html;
#[cfg(windows)]
mod sqlite;

pub use html::bookmarks as html_bookmarks;

/// Visites reprises : autant qu'AERO en garde.
const MAX_VISITS: usize = 2000;
/// Favoris repris au plus, tous dossiers confondus.
const MAX_BOOKMARKS: usize = 20_000;
/// Secondes entre 1601, origine de Chromium, et 1970.
const CHROMIUM_EPOCH: i64 = 11_644_473_600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Browser {
    Chrome,
    Edge,
    Brave,
    Firefox,
    Zen,
}

impl Browser {
    pub const ALL: [Browser; 5] = [
        Browser::Chrome,
        Browser::Edge,
        Browser::Brave,
        Browser::Firefox,
        Browser::Zen,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Browser::Chrome => "Chrome",
            Browser::Edge => "Edge",
            Browser::Brave => "Brave",
            Browser::Firefox => "Firefox",
            Browser::Zen => "Zen",
        }
    }

    /// Son programme, tel que Windows le connaît.
    pub fn program(self) -> &'static str {
        match self {
            Browser::Chrome => "chrome.exe",
            Browser::Edge => "msedge.exe",
            Browser::Brave => "brave.exe",
            Browser::Firefox => "firefox.exe",
            Browser::Zen => "zen.exe",
        }
    }

    /// Page de ce navigateur d'où exporter ses mots de passe.
    pub fn export_page(self) -> &'static str {
        match self {
            Browser::Chrome => "chrome://password-manager/settings",
            Browser::Edge => "edge://settings/passwords",
            Browser::Brave => "brave://password-manager/settings",
            Browser::Firefox | Browser::Zen => "about:logins",
        }
    }

    fn gecko(self) -> bool {
        matches!(self, Browser::Firefox | Browser::Zen)
    }

    /// Dossier de ses profils, dans `%LOCALAPPDATA%` ou `%APPDATA%`.
    fn folder(self, local: &Path, roaming: &Path) -> PathBuf {
        match self {
            Browser::Chrome => local.join("Google/Chrome/User Data"),
            Browser::Edge => local.join("Microsoft/Edge/User Data"),
            Browser::Brave => local.join("BraveSoftware/Brave-Browser/User Data"),
            Browser::Firefox => roaming.join("Mozilla/Firefox"),
            Browser::Zen => roaming.join("zen"),
        }
    }
}

/// Un profil trouvé sur cet ordinateur.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub browser: Browser,
    pub name: String,
    pub path: PathBuf,
    /// Icône du navigateur, en adresse `data:`. Vide si Windows ne l'a pas donnée.
    pub icon: String,
}

/// Ce qu'un navigateur contenait.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Haul {
    /// Favoris posés directement sur la barre.
    pub bar: Vec<Link>,
    /// Les autres, avec le nom de leur dossier.
    pub filed: Vec<(String, Link)>,
    /// La visite la plus récente d'abord.
    pub visits: Vec<Link>,
}

impl Haul {
    /// `folder` vide : la barre elle-même.
    fn add(&mut self, folder: &str, title: &str, url: &str) {
        if !is_web(url) || self.bar.len() + self.filed.len() >= MAX_BOOKMARKS {
            return;
        }
        let link = Link {
            title: title.trim().into(),
            url: url.into(),
            at: 0,
        };
        match folder {
            "" => self.bar.push(link),
            folder => self.filed.push((folder.into(), link)),
        }
    }
}

/// « Travail » dans « Projets » : « Projets / Travail ». Borné : chaque favori garde ce nom, qu'un
/// fichier malveillant pourrait rendre énorme.
fn inside(folder: &str, name: &str) -> String {
    let path = match (folder, name.trim()) {
        (folder, "") => folder.into(),
        ("", name) => name.to_owned(),
        (folder, name) => format!("{folder} / {name}"),
    };
    path.chars().take(200).collect()
}

/// Profils des navigateurs installés, à partir de `%LOCALAPPDATA%` et `%APPDATA%`.
pub fn find(local: &Path, roaming: &Path) -> Vec<Profile> {
    let mut found = Vec::new();
    for browser in Browser::ALL {
        let folder = browser.folder(local, roaming);
        let names = if browser.gecko() {
            let ini = fs::read_to_string(folder.join("profiles.ini")).unwrap_or_default();
            gecko_profiles(&ini)
        } else {
            let state = fs::read_to_string(folder.join("Local State")).unwrap_or_default();
            chromium_profiles(&state)
        };
        let marks: &[&str] = if browser.gecko() {
            &["places.sqlite"]
        } else {
            &["Bookmarks", "History"]
        };
        found.extend(names.into_iter().filter_map(|(at, name)| {
            // Un chemin absolu remplace le dossier : c'est ce que Firefox prévoit.
            let path = folder.join(at);
            let used = marks.iter().any(|mark| path.join(mark).is_file());
            used.then_some(Profile {
                browser,
                name,
                path,
                icon: String::new(),
            })
        }));
    }
    found
}

/// Dossier et nom de chaque profil, d'après « Local State ».
fn chromium_profiles(state: &str) -> Vec<(String, String)> {
    let known = Json::parse(state)
        .and_then(|json| json.get("profile")?.get("info_cache").cloned())
        .map(|cache| {
            let name = |(folder, info): &(String, Json)| {
                let name = info.str("name").unwrap_or(folder);
                (folder.clone(), name.to_string())
            };
            cache.fields().iter().map(name).collect::<Vec<_>>()
        });
    // Un nom de dossier vient d'un fichier : il ne doit désigner qu'un sous-dossier.
    let plain = |(folder, _): &(String, String)| !folder.contains(['/', '\\', ':']);
    match known {
        Some(known) if !known.is_empty() => known.into_iter().filter(plain).collect(),
        _ => vec![("Default".into(), "Default".into())],
    }
}

/// Dossier et nom de chaque profil, d'après `profiles.ini`.
fn gecko_profiles(ini: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for section in ini
        .split("\n[")
        .filter(|s| s.trim_start_matches('[').starts_with("Profile"))
    {
        let value = |key: &str| {
            let mut lines = section
                .lines()
                .filter_map(|line| line.trim().split_once('='));
            lines.find(|(name, _)| *name == key).map(|(_, value)| value)
        };
        if let Some(path) = value("Path") {
            found.push((path.into(), value("Name").unwrap_or("Default").into()));
        }
    }
    found
}

/// Favoris d'un fichier « Bookmarks » de Chromium.
fn chromium_bookmarks(text: &str) -> Option<Haul> {
    fn walk(haul: &mut Haul, folder: &str, node: &Json) {
        for child in node.get("children").map_or(&[][..], Json::list) {
            let name = child.str("name").unwrap_or_default();
            match child.str("url") {
                Some(url) => haul.add(folder, name, url),
                None => walk(haul, &inside(folder, name), child),
            }
        }
    }
    let json = Json::parse(text)?;
    let roots = json.get("roots")?;
    let mut haul = Haul::default();
    for (root, folder) in [
        ("bookmark_bar", ""),
        ("other", "Other bookmarks"),
        ("synced", "Mobile bookmarks"),
    ] {
        if let Some(node) = roots.get(root) {
            walk(&mut haul, folder, node);
        }
    }
    Some(haul)
}

/// Favoris de Firefox : une ligne par élément, `[id, parent, guid, titre, adresse]`, rangées par
/// dossier puis par place.
fn gecko_bookmarks(rows: &[Vec<String>]) -> Haul {
    fn walk(haul: &mut Haul, rows: &[Vec<String>], folder: &str, parent: &str, depth: usize) {
        for row in rows.iter().filter(|row| row[1] == parent) {
            match row[4].as_str() {
                "" if depth < 32 => {
                    walk(haul, rows, &inside(folder, &row[3]), &row[0], depth + 1);
                }
                url => haul.add(folder, &row[3], url),
            }
        }
    }
    let mut haul = Haul::default();
    for (guid, folder) in [
        ("toolbar_____", ""),
        ("menu________", "Bookmarks menu"),
        ("unfiled_____", "Other bookmarks"),
        ("mobile______", "Mobile bookmarks"),
    ] {
        if let Some(root) = rows.iter().find(|row| row[2] == guid) {
            walk(&mut haul, rows, folder, &root[0], 0);
        }
    }
    haul
}

/// Visites `[adresse, titre, instant]`. `epoch` : secondes entre l'origine des temps du
/// navigateur et 1970.
fn visits(rows: Vec<Vec<String>>, epoch: i64) -> Vec<Link> {
    let visit = |row: Vec<String>| {
        let [url, title, at] = <[String; 3]>::try_from(row).ok()?;
        let at = at.parse::<i64>().ok()? / 1_000_000 - epoch;
        (is_web(&url) && at > 0).then_some(Link { title, url, at })
    };
    rows.into_iter().filter_map(visit).collect()
}

/// Lit un profil. Une partie illisible n'empêche pas de prendre l'autre ; rien si tout l'est.
#[cfg(windows)]
pub fn read(profile: &Profile) -> Option<Haul> {
    let limit = MAX_VISITS;
    if profile.browser.gecko() {
        let db = sqlite::Copy::open(&profile.path.join("places.sqlite"))?;
        let rows = db.rows(
            "SELECT b.id, b.parent, b.guid, b.title, p.url FROM moz_bookmarks b \
             LEFT JOIN moz_places p ON p.id = b.fk WHERE b.type IN (1, 2) \
             ORDER BY b.parent, b.position",
            5,
        );
        let mut haul = gecko_bookmarks(&rows);
        let sql = format!(
            "SELECT url, title, last_visit_date FROM moz_places \
             WHERE visit_count > 0 AND hidden = 0 ORDER BY last_visit_date DESC LIMIT {limit}"
        );
        haul.visits = visits(db.rows(&sql, 3), 0);
        return Some(haul);
    }
    let text = fs::read_to_string(profile.path.join("Bookmarks")).ok();
    let bookmarks = text.and_then(|text| chromium_bookmarks(&text));
    let db = sqlite::Copy::open(&profile.path.join("History"));
    if bookmarks.is_none() && db.is_none() {
        return None;
    }
    let mut haul = bookmarks.unwrap_or_default();
    if let Some(db) = db {
        let sql = format!(
            "SELECT url, title, last_visit_time FROM urls WHERE hidden = 0 \
             ORDER BY last_visit_time DESC LIMIT {limit}"
        );
        haul.visits = visits(db.rows(&sql, 3), CHROMIUM_EPOCH);
    }
    Some(haul)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(links: &[Link]) -> Vec<&str> {
        links.iter().map(|l| l.url.as_str()).collect()
    }

    #[test]
    fn chromium_folders_keep_their_path() {
        let haul = chromium_bookmarks(
            r#"{"roots":{"bookmark_bar":{"children":[
                {"type":"url","name":" A ","url":"https://a.fr/"},
                {"type":"url","name":"js","url":"javascript:alert(1)"},
                {"type":"folder","name":"Projets","children":[
                    {"type":"folder","name":"Web","children":[{"type":"url","name":"B","url":"https://b.fr/"}]}]}]},
              "other":{"children":[{"type":"url","name":"C","url":"https://c.fr/"}]},"synced":{}}}"#,
        )
        .unwrap();
        assert_eq!(
            (urls(&haul.bar), haul.bar[0].title.as_str()),
            (vec!["https://a.fr/"], "A")
        );
        let folders: Vec<&str> = haul.filed.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(folders, ["Projets / Web", "Other bookmarks"]);
        assert_eq!(chromium_bookmarks("{}"), None);
    }

    #[test]
    fn firefox_rows_become_the_same_tree() {
        let rows = [
            ["1", "0", "root________", "", ""],
            ["3", "1", "toolbar_____", "toolbar", ""],
            ["5", "1", "unfiled_____", "unfiled", ""],
            ["9", "3", "x", "Dossier", ""],
            ["10", "3", "y", "A", "https://a.fr/"],
            ["11", "9", "z", "B", "https://b.fr/"],
            ["12", "5", "t", "C", "https://c.fr/"],
        ]
        .map(|row| row.map(String::from).to_vec());
        let haul = gecko_bookmarks(&rows);
        assert_eq!(urls(&haul.bar), ["https://a.fr/"]);
        assert_eq!(haul.filed[0].0, "Dossier");
        assert_eq!(haul.filed[1].0, "Other bookmarks");
    }

    #[test]
    fn profiles_come_from_the_browser_own_list() {
        let state = r#"{"profile":{"info_cache":{"Default":{"name":"Perso"},"Profile 1":{},"../x":{"name":"y"}}}}"#;
        assert_eq!(
            chromium_profiles(state),
            [
                ("Default".into(), "Perso".into()),
                ("Profile 1".into(), "Profile 1".into())
            ]
        );
        assert_eq!(chromium_profiles("")[0].0, "Default");
        let ini = "[Install4F96]\r\nDefault=Profiles/a.default\r\n\r\n[Profile1]\r\nName=default-release\r\n\
                   IsRelative=1\r\nPath=Profiles/a.default\r\n\r\n[General]\r\nVersion=2\r\n";
        assert_eq!(
            gecko_profiles(ini),
            [("Profiles/a.default".into(), "default-release".into())]
        );
    }

    #[test]
    fn times_of_both_families_become_unix_seconds() {
        let row = |at: &str| vec![vec!["https://a.fr/".into(), "A".into(), at.into()]];
        assert_eq!(
            visits(row("13380000000000000"), CHROMIUM_EPOCH)[0].at,
            1_735_526_400
        );
        assert_eq!(visits(row("1735526400000000"), 0)[0].at, 1_735_526_400);
        assert!(visits(row(""), 0).is_empty());
    }
}

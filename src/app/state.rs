//! Modèle de la coque : espaces de travail, onglets, favoris, historique de session, thème.
//!
//! Aucun appel Win32 ni CEF : `State::update` applique un événement et renvoie les effets à
//! exécuter. Le cycle de vie des onglets (ACTIVE / WARM / PARKED) est donc testable seul.

use std::rc::Rc;

use super::calendar::Reply;
use super::dates::unix_now;
use super::home::Home;
use super::weather::City;
use crate::ai::{self, Finder};
use crate::import::{Haul, Profile};
use crate::lang::{Language, fill, tr};
use crate::navigation::{
    CRASHED, DANGER, Engine, Page, display_parts, error_page_url, host_of, icon_key, is_address,
    is_web, normalize_user_input, parse_internal, query_param, question_in, resume_at, set_engine,
    without_credentials,
};
use crate::pages::Link;
use crate::pages::welcome::Step;
use crate::shield::{Rules, covers};
use crate::ui::theme::{Look, Rgba, Sky, ThemeMode, WorkspaceColor};
use crate::ui::tiles::{Tile, tile_for, tint_of};
use crate::update;
use crate::vault;

mod home;
mod icons;
mod library;
mod session;
mod widgets;

#[cfg(test)]
pub use library::Summary;
pub use library::{Bookmark, GIVEN, Progress, Source};

pub type TabId = u32;

/// Onglets masqués gardés vivants (WARM) sur une petite machine, en plus de l'onglet actif.
pub const WARM_TABS: usize = 2;
/// Au-delà, un onglet de plus en mémoire ne se remarque plus.
const MAX_WARM_TABS: usize = 10;

/// Plafond d'onglets masqués vivants, selon la mémoire vive en Go : revenir sur l'un d'eux est
/// immédiat, alors qu'un onglet parqué se recharge.
/// Fixé au démarrage ; quand Windows manque de mémoire, ils partent plus tôt (`Flight::patience`).
pub fn warm_tabs(memory_gb: usize) -> usize {
    memory_gb.saturating_sub(1).clamp(WARM_TABS, MAX_WARM_TABS)
}
pub const SIDEBAR_DEFAULT: f32 = 264.0;
pub const SIDEBAR_RANGE: (f32, f32) = (240.0, 320.0);
/// Favoris visibles dans la sidebar et la page Nouvel onglet.
pub const VISIBLE_FAVORITES: usize = 12;
/// Temps laissé à une page, en secondes, pour se donner son titre définitif.
const SETTLED: i64 = 10;
/// Favoris masqués qui gardent leur page, sans compter ceux qu'on écoute.
const WARM_FAVORITES: usize = 2;
/// Silence, en secondes, au bout duquel une page qu'on écoutait est interrogée de nouveau.
const SILENCE: i64 = 60;
/// Temps, en secondes, pendant lequel un son sans lecteur visible protège sa page alors qu'un
/// autre onglet explique ce qu'on entend.
const UNSEEN: i64 = 60 * 60;
/// Boutiques Amazon par pays. La première vaut pour les autres.
const SHOPS: [(&str, &str); 14] = [
    ("US", "https://www.amazon.com/"),
    ("FR", "https://www.amazon.fr/"),
    ("GB", "https://www.amazon.co.uk/"),
    ("DE", "https://www.amazon.de/"),
    ("AT", "https://www.amazon.de/"),
    ("CH", "https://www.amazon.de/"),
    ("ES", "https://www.amazon.es/"),
    ("IT", "https://www.amazon.it/"),
    ("BE", "https://www.amazon.com.be/"),
    ("NL", "https://www.amazon.nl/"),
    ("CA", "https://www.amazon.ca/"),
    ("JP", "https://www.amazon.co.jp/"),
    ("AU", "https://www.amazon.com.au/"),
    ("BR", "https://www.amazon.com.br/"),
];
const MAX_CLOSED: usize = 25;
/// Longueur d'un nom de groupe ou d'espace, en caractères.
const MAX_NAME: usize = 40;
const MAX_HISTORY: usize = 2000;
/// Sites sans protection. Personne n'en tient une si longue liste à la main.
const MAX_EXCEPTIONS: usize = 500;
const MAX_DOWNLOADS: usize = 100;
/// Une page choisit la longueur de son adresse : au-delà, la visite n'est pas retenue.
const MAX_HISTORY_URL: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    /// Jamais chargé (onglet d'arrière-plan différé ou de démonstration).
    Cold,
    /// Un `Browser` CEF existe : ACTIVE s'il est affiché, WARM sinon.
    Live,
    /// `Browser` fermé pour libérer la mémoire ; l'URL est rechargée à l'activation.
    Parked,
}

/// Favicon décodé, BGRA prémultiplié.
#[derive(Debug, PartialEq)]
pub struct Favicon {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    /// Couleur dominante ; aucune pour un logo gris, noir ou blanc.
    pub tint: Option<Rgba>,
    /// La même image, compressée, pour la garder d'une session à l'autre.
    pub png: Vec<u8>,
}

impl Favicon {
    fn same(&self, other: &Favicon) -> bool {
        (self.width, self.height) == (other.width, other.height) && self.bgra == other.bgra
    }
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub id: TabId,
    pub url: String,
    /// Adresse demandée mais pas encore validée par le moteur.
    pub pending: Option<String>,
    /// `pending` vient de la page qui a ouvert l'onglet. Tant que le site n'a pas répondu, cette
    /// page peut écrire dans l'onglet : afficher l'adresse la ferait passer pour ce site.
    claimed: bool,
    pub title: String,
    pub favicon: Option<Rc<Favicon>>,
    /// Le site a annoncé une icône, encore en route.
    icon_due: bool,
    pub pinned: bool,
    pub group: Option<u32>,
    pub life: Life,
    pub loading: bool,
    /// La page d'erreur AERO est affichée à la place de `url`.
    pub failed: bool,
    pub can_back: bool,
    pub can_forward: bool,
    /// Le certificat du site a été refusé.
    pub insecure: bool,
    /// Le formulaire dont la page est le résultat devrait être renvoyé pour la réafficher.
    expired: bool,
    /// Un site a répondu depuis la création du navigateur.
    answered: bool,
    /// Onglet dont la page a ouvert celui-ci.
    opener: Option<TabId>,
    /// Fermeture demandée au moteur, réponse attendue.
    closing: bool,
    used: u64,
    /// Heure à laquelle il a quitté l'écran, en secondes.
    left: i64,
    /// Ce que sa page retient, d'après sa dernière réponse, reçue à l'heure `known`.
    hold: Hold,
    known: i64,
    /// Heure à laquelle elle a commencé un son, ou 0 si elle n'en a fait aucun.
    heard: i64,
    /// Un de ses lecteurs a servi.
    player: bool,
    /// Heure de son premier silence après un son, ou 0.
    quiet: i64,
    /// Un texte y est commencé.
    draft: bool,
    /// De trop en mémoire : elle part si rien ne la retient, sa réponse le dira.
    due: bool,
    /// Où elle en était quand elle a été déchargée : elle y revient.
    spot: Spot,
    /// Seconde ajoutée par AERO à l'adresse de sa vidéo, quand il l'a rechargée.
    resumed: u32,
    /// Ciel que montre sa page Nouvel onglet.
    sky: Option<Sky>,
}

/// Ce qui empêche de décharger une page sans que cela se remarque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hold {
    #[default]
    Free,
    /// Un lecteur arrêté en cours de route.
    Paused,
    /// Un son, une caméra ou un micro : jamais déchargée.
    Playing,
    /// Une saisie qu'elle perdrait : jamais déchargée.
    Typed,
}

/// Endroit où une page a été laissée.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    /// Défilement, en pixels CSS.
    pub scroll: u32,
    /// Position du lecteur, en secondes.
    pub seconds: u32,
    /// Rang de ce lecteur dans la page.
    pub player: u32,
}

/// Réponse d'une page à `Effect::Probe`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub hold: Hold,
    /// Un de ses lecteurs a déjà servi, et pouvait s'entendre.
    pub player: bool,
    pub spot: Spot,
    /// Elle sait qu'on veut la décharger : `beforeunload` a été consulté.
    pub leaving: bool,
}

impl Report {
    /// Lit la réponse de la page dans celle de Chromium : `{"result":{"value":"paused 1 0 75 1"}}`.
    /// Illisible, elle garde la page.
    pub fn read(answer: &str) -> Self {
        let value = answer.split_once("\"value\"").map_or("", |(_, rest)| rest);
        let words: Vec<&str> = value
            .split('"')
            .nth(1)
            .unwrap_or_default()
            .split(' ')
            .collect();
        let number = |at: usize| words.get(at).and_then(|w| w.parse().ok()).unwrap_or(0);
        Self {
            hold: match words[0] {
                "free" => Hold::Free,
                "paused" => Hold::Paused,
                "playing" => Hold::Playing,
                _ => Hold::Typed,
            },
            player: number(1) == 1,
            spot: Spot {
                scroll: number(2),
                seconds: number(3),
                player: number(5),
            },
            leaving: number(4) == 1,
        }
    }
}

/// Où en est la page interrogée avant de fermer la fenêtre.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Asked {
    /// Pas encore de réponse.
    Waiting,
    /// L'utilisateur se sert encore d'AERO : sa réponse ne ferme plus la fenêtre.
    Dropped,
}

impl Tab {
    /// L'anneau de chargement remplace l'icône jusqu'à l'arrivée de celle du site : sa lettre
    /// n'apparaît pas un instant entre les deux.
    pub fn busy(&self) -> bool {
        self.loading || self.icon_due && self.favicon.is_none() && self.tile().logo.is_none()
    }

    pub fn shown_url(&self) -> &str {
        let pending = self.pending.as_deref().filter(|_| !self.claimed);
        pending.unwrap_or(&self.url)
    }

    pub fn trust(&self) -> Trust {
        match self.shown_url().split_once(':').map(|(scheme, _)| scheme) {
            Some("aero") => Trust::Internal,
            // Rien n'est prouvé avant la réponse du site.
            _ if self.pending.is_some() || !self.answered => Trust::Unknown,
            _ if self.insecure => Trust::Refused,
            _ if self.failed => Trust::Unknown,
            Some("https") => Trust::Secure,
            Some("http") => Trust::Plain,
            Some("file") => Trust::File,
            _ => Trust::Unknown,
        }
    }

    pub fn tile(&self) -> Tile {
        tile_for(&self.url)
    }

    /// Couleur de son icône.
    pub fn tint(&self) -> Option<Rgba> {
        tint_of(&self.url, self.favicon.as_deref())
    }

    pub fn page(&self) -> Option<Page> {
        parse_internal(&self.url).map(|(page, _)| page)
    }

    /// Titre affiché : « Chargement… » tant que la page n'a pas annoncé le sien.
    pub fn label(&self) -> &str {
        let unnamed = || self.page().is_none() && self.title == fallback_title(&self.url);
        if self.loading && unnamed() {
            tr("Loading…")
        } else {
            self.name()
        }
    }

    /// Son titre. Celui d'une page d'AERO suit la langue du moment.
    pub fn name(&self) -> &str {
        match self.page() {
            Some(page) if self.title == page.title() => tr(page.title()),
            _ => &self.title,
        }
    }

    /// La question à laquelle répond cet onglet : la barre la propose, et non son adresse.
    pub fn question(&self) -> Option<String> {
        question_in(self.shown_url())
    }

    /// Nouvel onglet où rien n'est encore demandé.
    pub fn is_blank(&self) -> bool {
        matches!(parse_internal(self.shown_url()), Some((Page::NewTab, _)))
    }

    /// Change d'adresse. L'icône d'un autre site ne suit pas.
    fn set_url(&mut self, url: String) {
        if icon_key(&self.url) != icon_key(&url) {
            self.favicon = None;
        }
        if host_of(&self.url) != host_of(&url) {
            (self.hold, self.heard, self.quiet) = (Hold::Free, 0, 0);
        }
        self.url = url;
        (self.claimed, self.answered) = (false, true);
    }

    /// La page d'erreur AERO prend la place de `url`.
    fn fail(&mut self, url: String, code: i32) {
        self.set_url(url);
        (self.failed, self.pending) = (true, None);
        // Famille ERR_CERT_* de Chromium, puis ERR_CACHE_MISS. Un site arrêté avant de s'ouvrir n'est
        // pas non plus dans l'historique de l'onglet : le recharger ramènerait la page d'avant.
        self.insecure = (-299..=-200).contains(&code);
        self.expired = code == -400 || code == DANGER;
    }

    /// L'onglet perd son navigateur : l'adresse demandée devient la sienne, même si le site n'a
    /// pas encore répondu.
    fn unload(&mut self, life: Life) {
        (self.life, self.loading, self.closing) = (life, false, false);
        (self.icon_due, self.due, self.draft) = (false, false, false);
        (self.hold, self.heard, self.quiet) = (Hold::Free, 0, 0);
        if let Some(url) = self.pending.take().filter(|url| *url != self.url) {
            self.title = fallback_title(&url);
            self.set_url(url);
        }
    }
}

/// Ce que la coque peut affirmer de la page affichée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    Internal,
    Secure,
    /// HTTP, sans chiffrement.
    Plain,
    /// Certificat refusé.
    Refused,
    File,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: u32,
    pub name: String,
    pub color: WorkspaceColor,
    pub collapsed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Favorite {
    pub title: String,
    /// La personne a choisi ce nom. Sinon, c'est souvent le titre d'une page : l'accueil ne le montre pas.
    pub renamed: bool,
    /// Adresse de départ : son onglet y revient, où qu'il soit allé.
    pub url: String,
    pub favicon: Option<Rc<Favicon>>,
    /// Son onglet, dans `Space::tabs`. Aucun tant qu'on ne l'a pas ouvert : il ne coûte rien.
    pub tab: Option<TabId>,
}

impl Favorite {
    pub fn new(title: &str, url: &str) -> Self {
        Self {
            title: title.into(),
            renamed: false,
            url: url.into(),
            favicon: None,
            tab: None,
        }
    }

    /// Couleur de son icône.
    pub fn tint(&self) -> Option<Rgba> {
        tint_of(&self.url, self.favicon.as_deref())
    }
}

#[derive(Clone, Debug)]
pub struct Space {
    pub name: String,
    pub color: WorkspaceColor,
    pub tabs: Vec<Tab>,
    pub groups: Vec<Group>,
    pub favorites: Vec<Favorite>,
    pub active: Option<TabId>,
}

/// Ce que la barre de commande peut renommer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    Group(u32),
    Space(usize),
    /// Favori de l'espace affiché : son nom, puis son adresse.
    Favorite(usize),
    Address(usize),
}

/// Place d'un onglet dans la liste : derrière un autre dans l'ordre affiché, ou en tête.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub after: Option<TabId>,
    pub pinned: bool,
    pub group: Option<u32>,
}

/// Allure d'AERO (ADR-027).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flight {
    /// Vol de croisière : animé, translucide, et les onglets récents reviennent aussitôt.
    #[default]
    Cruise,
    /// Vol plané, moteurs coupés : seules restent en mémoire la page affichée et celles qu'on
    /// vient de quitter.
    Glide,
}

impl Flight {
    pub const ALL: [Flight; 2] = [Flight::Cruise, Flight::Glide];

    pub fn key(self) -> &'static str {
        match self {
            Flight::Cruise => "cruise",
            Flight::Glide => "glide",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Flight::Cruise => "Cruise",
            Flight::Glide => "Glide",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Flight::Cruise => Flight::Glide,
            Flight::Glide => Flight::Cruise,
        }
    }

    /// Repos, en secondes, au bout duquel un onglet masqué rend sa mémoire. `tight` : Windows
    /// commence à en manquer. Un favori attend moins, puisqu'il reste à un clic ; un lecteur en
    /// pause attend plus, puisqu'on y revient souvent.
    fn patience(self, tight: bool, favorite: bool, paused: bool) -> i64 {
        let easy = self == Flight::Cruise && !tight;
        60 * match (paused, favorite) {
            (true, _) => {
                if easy {
                    30
                } else {
                    10
                }
            }
            (_, true) => {
                if easy {
                    5
                } else {
                    1
                }
            }
            _ if easy => 30,
            _ => {
                if self == Flight::Cruise {
                    2
                } else {
                    1
                }
            }
        }
    }
}

/// Réglages de la page Paramètres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub language: Language,
    pub flight: Flight,
    /// Rouvrir au démarrage les onglets de la dernière session.
    pub restore: bool,
    /// Garder l'historique sur le disque.
    pub history: bool,
    /// Demander où enregistrer chaque téléchargement.
    pub ask: bool,
    pub engine: Engine,
    /// À qui va une recherche quand on appuie sur Entrée.
    pub finder: Finder,
    /// Demander des prédictions au moteur pendant la frappe.
    pub predict: bool,
    pub look: Look,
    /// Proposer d'enregistrer les mots de passe.
    pub passwords: bool,
    /// Demander Windows Hello avant d'en remplir un.
    pub hello: bool,
    pub updates: Updates,
    /// Retirer des pages les publicités et ce qui suit d'un site à l'autre.
    pub ads: bool,
    /// Refuser les cookies d'autres sites que celui de la page.
    pub cookies: bool,
    /// Avertir avant un site connu pour voler ou tromper.
    pub danger: bool,
}

/// Ce que Chromium garde n'a pas de bouton pour s'effacer pendant qu'il tourne : c'est fait au
/// prochain démarrage, avant lui (`engine::profile`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Erase {
    /// Ce qu'il note des pages visitées.
    History,
    /// Tout : cookies, connexions, données des sites, cache.
    Everything,
}

impl Erase {
    pub fn key(self) -> &'static str {
        match self {
            Erase::History => "history",
            Erase::Everything => "everything",
        }
    }
}

/// Que faire d'une nouvelle version d'AERO.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Updates {
    /// La télécharger, puis l'installer au prochain démarrage.
    #[default]
    Auto,
    /// Prévenir seulement.
    Notify,
    Off,
}

impl Updates {
    pub const ALL: [Updates; 3] = [Updates::Auto, Updates::Notify, Updates::Off];

    pub fn key(self) -> &'static str {
        match self {
            Updates::Auto => "auto",
            Updates::Notify => "notify",
            Updates::Off => "off",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Updates::Auto => "Automatic",
            Updates::Notify => "Tell me",
            Updates::Off => "Off",
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            language: Language::Auto,
            flight: Flight::Cruise,
            restore: true,
            history: true,
            ask: false,
            engine: Engine::Google,
            finder: Finder::Engine,
            predict: true,
            look: Look::default(),
            passwords: true,
            hello: true,
            updates: Updates::Auto,
            ads: true,
            cookies: true,
            danger: true,
        }
    }
}

/// Avancement d'un téléchargement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fetch {
    Running,
    Paused,
    Done,
    Stopped,
    Failed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Download {
    pub id: u32,
    pub url: String,
    pub path: String,
    pub received: u64,
    /// Nul si le site n'annonce pas de taille.
    pub total: u64,
    /// Octets par seconde.
    pub speed: u64,
    pub state: Fetch,
}

impl Download {
    pub fn name(&self) -> &str {
        self.path.rsplit(['\\', '/']).next().unwrap_or_default()
    }

    pub fn active(&self) -> bool {
        matches!(self.state, Fetch::Running | Fetch::Paused)
    }
}

/// Ce qu'on peut faire d'un téléchargement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handling {
    Open,
    Show,
    Pause,
    Resume,
    Cancel,
}

/// Actions sur la page affichée, choisies dans son menu.
#[derive(Clone, Debug, PartialEq)]
pub enum PageAct {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    PastePlain,
    SelectAll,
    Print,
    Save(String),
    /// Remplace le mot mal écrit.
    Correct(String),
    Learn(String),
}

/// Ce qui se trouve sous le clic droit dans une page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target {
    /// Position dans la page, en DIP.
    pub at: (i32, i32),
    pub link: String,
    pub image: String,
    pub selection: String,
    pub editable: bool,
    /// Annuler, rétablir, couper, copier, coller, tout sélectionner.
    pub can: [bool; 6],
    pub misspelled: String,
    pub corrections: Vec<String>,
}

impl Space {
    fn new(name: &str, color: WorkspaceColor) -> Self {
        Self {
            name: name.to_string(),
            color,
            tabs: Vec::new(),
            groups: Vec::new(),
            favorites: Vec::new(),
            active: None,
        }
    }

    fn index(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    /// Rang du favori qui garde cet onglet. Il est alors dans la grille, pas dans la liste.
    pub fn kept(&self, id: TabId) -> Option<usize> {
        let shown = self.favorites.iter().take(VISIBLE_FAVORITES);
        shown.map(|f| f.tab).position(|tab| tab == Some(id))
    }

    /// Un favori au-delà de la grille ne garde pas d'onglet : le sien rejoint la liste.
    fn settle(&mut self) {
        let hidden = self.favorites.iter_mut().skip(VISIBLE_FAVORITES);
        hidden.for_each(|f| f.tab = None);
    }

    /// Onglets qu'on parcourt au clavier : ceux des favoris, puis la liste.
    fn ring(&self) -> Vec<TabId> {
        let shown = self.favorites.iter().take(VISIBLE_FAVORITES);
        let mut ring: Vec<TabId> = shown.filter_map(|f| f.tab).collect();
        ring.extend(self.order());
        ring
    }

    /// Lignes de la liste, dans l'ordre affiché : épinglés, puis onglets et groupes.
    pub fn rows(&self) -> Vec<ListRow> {
        let listed = |t: &&Tab| self.kept(t.id).is_none();
        let mut rows: Vec<ListRow> = self
            .tabs
            .iter()
            .filter(|t| t.pinned)
            .filter(listed)
            .map(|t| ListRow::Tab(t.id))
            .collect();
        let mut seen: Vec<u32> = Vec::new();
        for tab in self.tabs.iter().filter(|t| !t.pinned).filter(listed) {
            match tab
                .group
                .and_then(|id| self.groups.iter().find(|g| g.id == id))
            {
                None => rows.push(ListRow::Tab(tab.id)),
                Some(group) if !seen.contains(&group.id) => {
                    seen.push(group.id);
                    rows.push(ListRow::Group(group.id));
                    let members = self
                        .tabs
                        .iter()
                        .filter(|t| !t.pinned && t.group == Some(group.id));
                    // L'onglet actif reste visible même si son groupe est replié.
                    rows.extend(
                        members
                            .filter(|t| !group.collapsed || Some(t.id) == self.active)
                            .map(|t| ListRow::Tab(t.id)),
                    );
                }
                Some(_) => {}
            }
        }
        rows
    }

    /// Groupes qui ont au moins un onglet. Un groupe vidé attend le retour d'un onglet fermé.
    pub fn shown_groups(&self) -> impl Iterator<Item = &Group> {
        let used = |id: u32| self.tabs.iter().any(|t| !t.pinned && t.group == Some(id));
        self.groups.iter().filter(move |g| used(g.id))
    }

    /// Onglets d'un groupe, dans l'ordre affiché.
    pub fn members(&self, group: u32) -> Vec<TabId> {
        let tabs = self.tabs.iter();
        tabs.filter(|t| !t.pinned && t.group == Some(group))
            .map(|t| t.id)
            .collect()
    }

    /// Place actuelle d'un onglet.
    pub fn place(&self, id: TabId) -> Option<Place> {
        let (tab, order) = (&self.tabs[self.index(id)?], self.order());
        let at = order.iter().position(|&t| t == id)?;
        Some(Place {
            after: at.checked_sub(1).map(|i| order[i]),
            pinned: tab.pinned,
            group: tab.group.filter(|_| !tab.pinned),
        })
    }

    /// Range un onglet à cette place. Les onglets suivent ensuite l'ordre affiché.
    fn put(&mut self, id: TabId, place: Place) {
        let order = self.order();
        let rank = |t: &Tab| order.iter().position(|&id| id == t.id);
        self.tabs.sort_by_key(rank);
        let Some(at) = self.index(id) else { return };
        let mut tab = self.tabs.remove(at);
        (tab.pinned, tab.group) = (place.pinned, place.group);
        let after = place.after.and_then(|after| self.index(after));
        self.tabs.insert(after.map_or(0, |i| i + 1), tab);
    }

    /// Onglets dans l'ordre affiché, groupes repliés compris.
    pub fn order(&self) -> Vec<TabId> {
        let mut expanded = self.clone();
        expanded.groups.iter_mut().for_each(|g| g.collapsed = false);
        expanded
            .rows()
            .into_iter()
            .filter_map(|row| match row {
                ListRow::Tab(id) => Some(id),
                ListRow::Group(_) => None,
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListRow {
    Tab(TabId),
    Group(u32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidebarMode {
    #[default]
    Expanded,
    Rail,
    Hidden,
}

impl SidebarMode {
    pub const ALL: [SidebarMode; 3] = [
        SidebarMode::Expanded,
        SidebarMode::Rail,
        SidebarMode::Hidden,
    ];

    pub fn next(self) -> Self {
        match self {
            SidebarMode::Expanded => SidebarMode::Rail,
            SidebarMode::Rail => SidebarMode::Hidden,
            SidebarMode::Hidden => SidebarMode::Expanded,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            SidebarMode::Expanded => "expanded",
            SidebarMode::Rail => "rail",
            SidebarMode::Hidden => "hidden",
        }
    }
}

/// Intentions de l'utilisateur, communes aux clics, aux menus et aux raccourcis.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    NewTab,
    CloseTab(TabId),
    CloseActive,
    ReopenClosed,
    Activate(TabId),
    ActivateIndex(usize),
    ActivateLast,
    Cycle {
        back: bool,
    },
    Navigate(String),
    OpenInNewTab(String),
    Back,
    Forward,
    Reload {
        hard: bool,
    },
    ReloadOrStop,
    Stop,
    /// Montre l'onglet de ce favori, ou l'ouvre.
    OpenFavorite(usize),
    /// Ramène l'onglet de ce favori à son adresse de départ.
    ResetFavorite(usize),
    ToggleFavorite,
    FavoriteTab(TabId),
    TogglePin(TabId),
    Duplicate(TabId),
    MoveToSpace(TabId, usize),
    CloseOthers(TabId),
    CloseRight(TabId),
    /// Range un onglet à une autre place, à la souris.
    PlaceTab(TabId, Place),
    /// Avance ou recule l'onglet affiché d'une place, au clavier.
    ShiftTab {
        back: bool,
    },
    ToggleGroup(u32),
    /// Crée un groupe autour d'un onglet, puis demande son nom.
    NewGroup(TabId),
    /// Range un onglet dans un groupe, ou l'en sort.
    SetGroup(TabId, Option<u32>),
    OpenInGroup(u32),
    /// Dissout un groupe : ses onglets restent.
    Ungroup(u32),
    CloseGroup(u32),
    Rename(Named, String),
    Recolor(Named, WorkspaceColor),
    NewSpace,
    /// Supprime un espace : ses onglets et ses favoris rejoignent son voisin.
    RemoveSpace(usize),
    SelectSpace(usize),
    CycleSidebar,
    SetSidebar(SidebarMode),
    SetOptions(Options),
    /// Passe d'une allure à l'autre.
    ToggleFlight,
    /// Ajoute aux favoris une adresse tapée, ou un site de l'accueil.
    AddFavorite(String),
    RemoveFavorite(String),
    /// Range un favori, désigné par son adresse, à une autre place.
    MoveFavorite(String, usize),
    /// Un onglet lâché sur les favoris y entre, à cette place.
    DropFavorite(TabId, usize),
    /// Envoie un favori dans un autre espace.
    SendFavorite(String, usize),
    /// Range l'accueil d'un nouvel onglet.
    /// Et le tour de l'accueil dont la page est partie.
    SetHome(Home, u32),
    /// Ne propose plus ce site parmi les plus ouverts.
    HideSite(String),
    UnhideSites,
    // Traités pour l'onglet qui les demande : la réponse y revient.
    /// Cherche les villes qui portent ce nom.
    FindCity(String),
    /// Ville de la météo, ou aucune.
    SetCity(Option<City>),
    /// Suit l'agenda de cette adresse, telle qu'elle a été tapée.
    AddCalendar(vault::Secret),
    DropCalendar(u32),
    /// Reprend les favoris et l'historique d'un navigateur trouvé.
    Import(usize),
    /// Choisit un fichier de favoris à reprendre.
    ImportFile,
    ForgetBookmark(String),
    /// Traité par `keeper`.
    Vault(vault::Act),
    /// Traité par `update::fetch`.
    Update(update::Act),
    /// Traité par `app::assistant`, dans la conversation de l'onglet affiché.
    Assistant(ai::Act),
    /// Ouvre ou ferme le panneau de l'assistant.
    ToggleAssistant,
    /// Ouvre le réglage de Windows qui choisit le navigateur.
    MakeDefault,
    ForgetVisit(String),
    ClearHistory,
    /// Protège ce site, ou non.
    Protect(String, bool),
    /// Ouvre malgré l'avertissement un site connu pour voler ou tromper.
    Risk(String),
    /// Demande confirmation, puis efface tout ce que les sites gardent.
    AskErase,
    EraseSites,
    /// Ouvre une fenêtre privée.
    OpenPrivate,
    ForgetDownload(u32),
    /// Vide la liste des téléchargements terminés. Les fichiers restent.
    ClearDownloads,
    /// Ouvre un lien à côté de sa page, sans quitter celle-ci.
    OpenLink(String),
    SetSidebarWidth(f32),
    SetTheme(ThemeMode),
    OpenPage(Page),
    Quit,
    // Traités par la fenêtre, sans effet sur le modèle.
    FocusAddress,
    /// Ouvre la barre de recherche, réglée sur cette destination.
    SearchWith(Finder),
    /// Ouvre la barre de recherche et y écrit ce qui est tapé dans un nouvel onglet.
    Type(String),
    /// Le ciel d'un nouvel onglet a changé.
    Sky(Sky),
    CycleFocus {
        back: bool,
    },
    OpenMainMenu,
    OpenSpaceMenu,
    OpenTabMenu(TabId),
    /// Menu de la partie vide de la sidebar.
    OpenListMenu,
    OpenMoveMenu(TabId),
    OpenGroupMenu(u32),
    OpenFavoriteMenu(usize),
    /// Choix de l'espace où envoyer un favori.
    OpenSendMenu(usize),
    /// Choix du groupe d'un onglet.
    OpenGroupingMenu(TabId),
    /// Sécurité et adresse de la page affichée.
    OpenSiteMenu,
    /// Menu du clic droit dans une page.
    OpenPageMenu(Box<Target>),
    AskName(Named),
    /// Copie l'adresse de la page affichée.
    CopyAddress,
    CopyText(String),
    PasteAndGo,
    Page(PageAct),
    Download(u32, Handling),
    /// Réponse à la question affichée : quitter la page, ou non.
    Answer(bool),
    ToggleFullscreen,
    Minimize,
    ToggleMaximize,
}

#[derive(Clone, Debug)]
pub enum Event {
    Command(Command),
    /// Notifications du moteur pour un onglet.
    Address {
        tab: TabId,
        url: String,
    },
    Title {
        tab: TabId,
        title: String,
    },
    Loading {
        tab: TabId,
        loading: bool,
        can_back: bool,
        can_forward: bool,
    },
    LoadFailed {
        tab: TabId,
        code: i32,
        url: String,
    },
    /// Le site annonce une icône.
    IconDue(TabId),
    /// Absente si elle n'a pas pu être lue.
    Icon {
        tab: TabId,
        icon: Option<Rc<Favicon>>,
    },
    /// Passage régulier. `tight` : Windows manque de mémoire ; `away` : la fenêtre est réduite ;
    /// `sounding` : AERO se fait entendre.
    Tick {
        tight: bool,
        away: bool,
        sounding: bool,
    },
    /// Une session ChatGPT est ouverte dans AERO, ou ne l'est plus.
    ChatGpt(bool),
    /// Réponse à `Effect::Probe`.
    Probed {
        tab: TabId,
        report: Report,
    },
    /// La page commence un son.
    Heard(TabId),
    /// Elle quitte l'écran avec un texte commencé.
    Draft(TabId),
    /// Lien ouvert dans un nouvel onglet par une page. `browser` désigne le navigateur
    /// que CEF a déjà créé pour `window.open` ; le modèle ne s'en sert pas.
    OpenedByPage {
        tab: TabId,
        url: String,
        background: bool,
        browser: Option<u32>,
    },
    /// Un téléchargement commence, avance ou finit. `tab` : onglet qui l'a demandé.
    Download {
        tab: Option<TabId>,
        item: Download,
    },
    /// Action choisie dans une page interne, qui se met ensuite à jour.
    PageAction {
        tab: TabId,
        command: Command,
    },
    /// Une page demande confirmation avant d'être quittée ; son onglet, sauf si elle est dans une
    /// fenêtre indépendante.
    UnloadPrompt(Option<TabId>),
    /// L'utilisateur a choisi de rester sur cette page.
    Stays(TabId),
    /// La page a accepté sa fermeture.
    Closed(TabId),
    /// À refermer : navigateur arrivé après la fermeture ou le parcage de son onglet, ou
    /// fenêtre indépendante plantée sous sa question.
    Unclaimed(u32),
    SystemTheme {
        dark: bool,
    },
    /// Une page signale un formulaire de connexion. Traité par `keeper`.
    Form {
        tab: TabId,
        form: vault::Form,
    },
    /// Navigateurs trouvés sur cet ordinateur.
    Sources(Vec<Profile>),
    /// Contenu d'un navigateur, ou d'un fichier de favoris sans `source` ; rien si illisible.
    Imported {
        source: Option<usize>,
        haul: Option<Haul>,
    },
    /// Villes trouvées, en JSON ; rien sans réseau.
    Cities(Option<String>),
    /// Météo de cette ville, en JSON ; rien si elle n'est pas venue.
    Weather {
        city: City,
        weather: Option<String>,
    },
    Calendar {
        address: vault::Secret,
        reply: Reply,
    },
    /// Seconde instance lancée, avec ou sans URL.
    Relaunched(Option<String>),
    /// Message du moteur à montrer brièvement.
    Notice(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Crée le `Browser` d'un onglet.
    Create {
        tab: TabId,
        url: String,
    },
    /// Affiche cet onglet dans la zone web et masque l'autre.
    Show(TabId),
    /// Ramène une page rechargée là où elle avait été laissée.
    Return {
        tab: TabId,
        spot: Spot,
    },
    /// Demande au `Browser` de se fermer. `force` : second essai, qui ne compte que si la page
    /// ne répond plus.
    Close {
        tab: TabId,
        force: bool,
    },
    /// Ferme le `Browser` sans fermer l'onglet (parcage).
    Park(TabId),
    /// Demande à une page si la décharger se remarquerait. `leaving` : elle va l'être, ce que
    /// ses brouillons peuvent refuser.
    Probe {
        tab: TabId,
        leaving: bool,
    },
    FlightChanged,
    LanguageChanged,
    Load {
        tab: TabId,
        url: String,
    },
    Back(TabId),
    Forward(TabId),
    Reload {
        tab: TabId,
        hard: bool,
    },
    Stop(TabId),
    FocusPage,
    /// Affiche la question de la page qui attend.
    Ask,
    AskName(Named),
    /// Met à jour le contenu d'une page interne sans la recharger.
    Refresh(TabId),
    ThemeChanged,
    SavePrefs,
    /// Accorde le bloqueur et Chromium aux réglages. Avec le site qui n'est plus une exception.
    Guard,
    Erase(Erase),
    /// Lit ce navigateur sur un autre thread.
    Import(usize, Profile),
    ImportFile,
    /// Demandes de l'accueil, faites par `app::widgets`.
    FindCity(String),
    Weather(City),
    Calendar(vault::Secret),
    /// Récrit le fichier scellé des agendas.
    KeepCalendars,
    /// Fait exécuter ce script d'AERO par la page interne d'un onglet.
    Tell(TabId, String),
    Toast(&'static str),
    /// Ferme tous les `Browser` restants puis la fenêtre.
    CloseAll,
    Raise,
}

struct ClosedTab {
    space: usize,
    /// Rang dans la liste, onglets des favoris exclus.
    index: usize,
    tab: Tab,
}

pub struct State {
    pub spaces: Vec<Space>,
    pub current: usize,
    /// Pages visitées, la plus récente d'abord.
    pub history: Vec<Link>,
    /// Favoris rangés dans des dossiers, repris d'un autre navigateur.
    pub bookmarks: Vec<Bookmark>,
    pub home: Home,
    /// Tour de l'accueil : il avance quand un autre onglet que `home_by` le change.
    pub home_turn: u32,
    home_by: Option<TabId>,
    /// Météo et agendas de l'accueil.
    widgets: widgets::Widgets,
    /// Icônes des derniers sites ouverts et de ceux de l'accueil, par `icon_key`.
    seen: Vec<(String, Rc<Favicon>)>,
    /// Dernier ciel décrit par une page Nouvel onglet : la suivante s'ouvre au même endroit.
    sky: Option<Sky>,
    /// Navigateurs trouvés sur cet ordinateur.
    pub sources: Vec<Source>,
    /// Le plus récent d'abord.
    pub downloads: Vec<Download>,
    pub options: Options,
    /// Sites où le bloqueur ne retire rien.
    pub spared: Vec<String>,
    /// Sites signalés que l'utilisateur a voulu ouvrir, jusqu'à la fermeture d'AERO.
    risked: Vec<String>,
    /// Fenêtre privée : rien de ce qu'on y fait n'est gardé.
    pub private: bool,
    pub theme: ThemeMode,
    pub system_dark: bool,
    pub sidebar: SidebarMode,
    pub sidebar_width: f32,
    /// Le panneau de l'assistant est ouvert.
    pub chat: bool,
    /// Une session ChatGPT est ouverte dans AERO.
    pub chatgpt: bool,
    /// Onglet interrogé avant de fermer la fenêtre. Sa fermeture vaut accord, `Stays` refus.
    asked: Option<(TabId, Asked)>,
    /// Fermer AERO interromprait un téléchargement : l'utilisateur en est averti.
    warned: bool,
    warm_limit: usize,
    /// Boutique Amazon du pays, pour les favoris de départ.
    shop: &'static str,
    /// État de Windows et de la fenêtre au dernier passage.
    tight: bool,
    away: bool,
    sounding: bool,
    closed: Vec<ClosedTab>,
    /// Dernier onglet fermé, même vide : sa ligne se referme sous les yeux.
    gone: Option<Tab>,
    /// Dernier onglet affiché, tous espaces confondus.
    shown: Option<TabId>,
    next_id: u32,
    clock: u64,
}

impl State {
    /// Ciel que la barre du haut prolonge : celui du nouvel onglet affiché, jusqu'à l'arrivée d'un site.
    pub fn sky(&self) -> Option<Sky> {
        let home = |t: &&Tab| t.page() == Some(Page::NewTab) && !t.failed;
        self.active().filter(home)?.sky
    }

    /// L'onglet affiché est lui-même sa conversation : le panneau n'aurait rien à y ajouter.
    pub fn answering(&self) -> bool {
        self.active().and_then(Tab::page) == Some(Page::Ask)
    }

    /// Le panneau est visible.
    pub fn chatting(&self) -> bool {
        self.chat && self.active().is_some() && !self.answering()
    }

    pub fn new(warm_limit: usize) -> Self {
        let mut personal = Space::new(tr("Personal"), WorkspaceColor::Blue);
        personal.favorites = starters(SHOPS[0].1);
        Self {
            spaces: vec![personal],
            current: 0,
            history: Vec::new(),
            bookmarks: Vec::new(),
            home: Home::default(),
            home_turn: 0,
            home_by: None,
            widgets: Default::default(),
            seen: Vec::new(),
            sky: None,
            sources: Vec::new(),
            downloads: Vec::new(),
            options: Options::default(),
            spared: Vec::new(),
            risked: Vec::new(),
            private: false,
            theme: ThemeMode::System,
            system_dark: false,
            sidebar: SidebarMode::Expanded,
            sidebar_width: SIDEBAR_DEFAULT,
            chat: false,
            chatgpt: false,
            asked: None,
            warned: false,
            warm_limit,
            shop: SHOPS[0].1,
            tight: false,
            away: false,
            sounding: false,
            closed: Vec::new(),
            gone: None,
            shown: None,
            next_id: 1,
            clock: 0,
        }
    }

    /// Change ce modèle, déjà rétabli, en celui d'une fenêtre privée : un seul espace, avec les
    /// favoris de celui d'où l'on vient. Rien n'en sort, ni sur le disque ni vers un moteur.
    pub fn go_private(&mut self) {
        let mut space = Space::new(tr("Private browsing"), WorkspaceColor::Plum);
        space.favorites = std::mem::take(&mut self.spaces[self.current].favorites);
        space.favorites.iter_mut().for_each(|f| f.tab = None);
        (self.spaces, self.current, self.shown) = (vec![space], 0, None);
        (self.private, self.theme, self.chat) = (true, ThemeMode::Dark, false);
        self.downloads.clear();
        // Du paysage, seulement le lieu et ce que suit son ciel.
        self.home = Home {
            land: self.home.land,
            themed: self.home.themed,
            ..Home::default()
        };
        let options = &mut self.options;
        (options.history, options.predict, options.passwords) = (false, false, false);
        options.updates = Updates::Off;
        options.look.accent = None;
        if options.finder == Finder::Aero {
            options.finder = Finder::Engine;
        }
    }

    /// Réglages du bloqueur.
    pub fn rules(&self) -> Rules {
        Rules {
            ads: self.options.ads,
            danger: self.options.danger,
            spared: self.spared.clone(),
            risked: self.risked.clone(),
        }
    }

    /// Sites sans protection, un par ligne, et leur lecture. Sans fichier, YouTube en est un : il
    /// arrête la lecture chez qui bloque ses publicités.
    pub fn exceptions(&self) -> String {
        self.spared.iter().map(|site| format!("{site}\n")).collect()
    }

    pub fn restore_exceptions(&mut self, text: Option<&str>) {
        let sites = text.unwrap_or("youtube.com\n").lines().map(str::trim);
        // Un site s'écrit comme `host_of` le rend.
        let valid = |site: &&str| !site.is_empty() && host_of(&format!("https://{site}/")) == *site;
        self.spared = sites
            .filter(valid)
            .take(MAX_EXCEPTIONS)
            .map(String::from)
            .collect();
    }

    /// Favoris de départ de ce pays (« FR »), avant de reprendre une session.
    pub fn settle(&mut self, region: &str) {
        let shop = SHOPS
            .iter()
            .find(|(code, _)| code.eq_ignore_ascii_case(region));
        self.shop = shop.unwrap_or(&SHOPS[0]).1;
        self.spaces[self.current].favorites = starters(self.shop);
    }

    /// Reproduit les onglets des maquettes (option `--demo`). Ce sont de vrais onglets,
    /// chargés seulement quand on les active.
    pub fn seed_demo(&mut self) {
        let group = self.new_id();
        let space = &mut self.spaces[self.current];
        space.groups.push(Group {
            id: group,
            name: "Research".into(),
            color: WorkspaceColor::Sage,
            collapsed: false,
        });
        for (title, url, grouped) in [
            ("AERO", "aero://about/", false),
            (
                "Calm software",
                "https://en.wikipedia.org/wiki/Calm_technology",
                true,
            ),
            (
                "Rust 2026 · What’s new",
                "https://blog.rust-lang.org/",
                true,
            ),
            (
                "MDN — Fetch API",
                "https://developer.mozilla.org/en-US/docs/Web/API/Fetch_API",
                true,
            ),
            ("Linear — Roadmap", "https://linear.app/roadmap", false),
            ("Figma — AERO UI", "https://www.figma.com/", false),
            ("GitHub — aero-browser", "https://github.com/", false),
            ("Are.na — References", "https://www.are.na/", false),
        ] {
            let mut tab = self.make_tab(url.to_string());
            tab.title = title.to_string();
            tab.pinned = title == "AERO";
            tab.group = grouped.then_some(group);
            self.spaces[self.current].tabs.push(tab);
        }
    }

    pub fn space(&self) -> &Space {
        &self.spaces[self.current]
    }

    pub fn active(&self) -> Option<&Tab> {
        let space = self.space();
        space
            .active
            .and_then(|id| space.tabs.iter().find(|tab| tab.id == id))
    }

    pub fn active_id(&self) -> Option<TabId> {
        self.space().active
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        self.spaces
            .iter()
            .flat_map(|s| &s.tabs)
            .find(|tab| tab.id == id)
    }

    /// Cet onglet, même s'il vient d'être fermé.
    pub fn leaving(&self, id: TabId) -> Option<&Tab> {
        let closed = self.closed.iter().rev().map(|c| &c.tab);
        let mut last = self.gone.iter().chain(closed);
        self.tab(id).or_else(|| last.find(|tab| tab.id == id))
    }

    fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.spaces
            .iter_mut()
            .flat_map(|s| &mut s.tabs)
            .find(|tab| tab.id == id)
    }

    /// L'accueil montre son premier écran : l'installateur, qui a la même image, se retire dessus.
    pub fn arriving(&self) -> bool {
        let tab = self.active().filter(|t| !t.failed);
        let first =
            |query: Option<&str>| Step::from_query(query.unwrap_or_default()) == Step::Hello;
        tab.and_then(|t| parse_internal(&t.url))
            .is_some_and(|(page, query)| page == Page::Welcome && first(query))
    }

    /// Couleur de l'interface en thème clair, puis en thème sombre.
    pub fn tint(&self) -> [Rgba; 2] {
        self.options.look.tint(self.space().color)
    }

    pub fn dark(&self) -> bool {
        match self.theme {
            ThemeMode::System => self.system_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        }
    }

    /// L'onglet affiché est celui d'un favori.
    pub fn favored(&self) -> bool {
        self.active_id()
            .is_some_and(|id| self.space().kept(id).is_some())
    }

    /// L'adresse peut devenir un favori (pas une page interne ni une page d'erreur).
    pub fn can_favorite(&self) -> bool {
        self.active()
            .is_some_and(|tab| !tab.failed && is_web(&tab.url))
    }

    #[cfg(test)]
    fn live_count(&self) -> usize {
        self.spaces
            .iter()
            .flat_map(|s| &s.tabs)
            .filter(|t| t.life == Life::Live)
            .count()
    }

    /// Vrai si `event` vient d'un `Browser` déjà parqué ou fermé.
    fn is_stale(&self, event: &Event) -> bool {
        let tab = match event {
            Event::Address { tab, .. }
            | Event::Title { tab, .. }
            | Event::Loading { tab, .. }
            | Event::LoadFailed { tab, .. }
            | Event::IconDue(tab)
            | Event::Icon { tab, .. }
            | Event::Heard(tab)
            | Event::Draft(tab)
            | Event::Probed { tab, .. } => *tab,
            _ => return false,
        };
        self.tab(tab).is_none_or(|t| t.life != Life::Live)
    }

    pub fn update(&mut self, event: Event) -> Vec<Effect> {
        let mut fx = self.change(event);
        self.freshen(unix_now(), &mut fx);
        fx
    }

    fn change(&mut self, event: Event) -> Vec<Effect> {
        let mut fx = Vec::new();
        if self.is_stale(&event) {
            return fx;
        }
        match event {
            Event::Command(command) => {
                if command != Command::Quit {
                    self.stay_open(&mut fx);
                }
                self.command(command, &mut fx);
                self.spaces.iter_mut().for_each(Space::settle);
            }
            Event::Address { tab, url } => self.on_address(tab, url),
            Event::Title { tab, title } => self.on_title(tab, title),
            Event::Loading {
                tab,
                loading,
                can_back,
                can_forward,
            } => {
                if let Some(t) = self.tab_mut(tab) {
                    (t.loading, t.can_back, t.can_forward) = (loading, can_back, can_forward);
                    if !loading {
                        t.pending = None;
                        // Une page d'erreur n'est pas l'arrivée : un nouvel essai retrouvera sa place.
                        let mut spot = match t.failed {
                            true => Spot::default(),
                            false => std::mem::take(&mut t.spot),
                        };
                        if resume_at(&t.url, t.resumed).is_some() {
                            spot.seconds = 0; // Son adresse l'a déjà dit.
                        }
                        if spot != Spot::default() {
                            fx.push(Effect::Return { tab, spot });
                        }
                        // Un onglet protégé pendant son chargement redevient parcable.
                        self.enforce_limit(&mut fx);
                    }
                }
            }
            Event::LoadFailed { tab, code, url } => {
                // Une page d'erreur qui plante à son tour n'est pas rechargée en boucle.
                let again = |t: &&mut Tab| t.failed && code == CRASHED;
                if let Some(t) = self.tab_mut(tab).filter(|t| !again(t)) {
                    // Une page plantée n'a plus d'adresse : celle de l'onglet reste valable.
                    let url = if url.is_empty() { t.url.clone() } else { url };
                    let page = error_page_url(code, &url);
                    t.fail(url, code);
                    fx.push(Effect::Load { tab, url: page });
                }
            }
            Event::IconDue(tab) => {
                if let Some(t) = self.tab_mut(tab) {
                    t.icon_due = true;
                }
            }
            Event::Icon { tab, icon } => {
                if let Some(t) = self.tab_mut(tab) {
                    t.icon_due = false;
                    let Some(icon) = icon else { return fx };
                    // Un site qui annonce de nouveau la même image ne la fait pas redessiner.
                    let known = t.favicon.take().filter(|known| known.same(&icon));
                    let icon = known.unwrap_or(icon);
                    t.favicon = Some(Rc::clone(&icon));
                    let url = t.url.clone();
                    self.remember_icon(&url, &icon);
                    // Un favori garde son icône quand son onglet passe par un autre site.
                    let own = |f: &&mut Favorite| {
                        f.url == url || f.tab == Some(tab) && icon_key(&f.url) == icon_key(&url)
                    };
                    let favorites = self.spaces.iter_mut().flat_map(|s| &mut s.favorites);
                    for favorite in favorites.filter(own) {
                        favorite.favicon = Some(Rc::clone(&icon));
                    }
                }
            }
            Event::Tick {
                tight,
                away,
                sounding,
            } => {
                (self.tight, self.away, self.sounding) = (tight, away, sounding);
                let (active, now) = (self.active_id(), unix_now());
                if let Some(t) = active.filter(|_| !away).and_then(|id| self.tab_mut(id)) {
                    // Visible, elle redira en quittant l'écran si elle retient un texte.
                    (t.left, t.draft) = (now, false);
                }
                for t in self.spaces.iter_mut().flat_map(|s| &mut s.tabs) {
                    // Une icône qui ne vient pas ne fait pas tourner l'anneau sans fin, et une page
                    // qui n'a pas répondu est interrogée de nouveau.
                    (t.icon_due, t.due) = (false, false);
                    // L'heure de Windows a pu reculer.
                    (t.left, t.known) = (t.left.min(now), t.known.min(now));
                    (t.heard, t.quiet) = (t.heard.min(now), t.quiet.min(now));
                }
                self.enforce_limit(&mut fx);
                // Une vidéo à l'écran n'explique ce qu'on entend que si elle joue encore.
                let shown = |t: &Tab| {
                    Some(t.id) == active
                        && t.life == Life::Live
                        && t.hold == Hold::Playing
                        && now - t.known >= SILENCE
                };
                fx.extend(self.all_tabs().filter_map(|t| {
                    // `beforeunload` ne se joue que dans une page qui peut vraiment partir.
                    let (tab, leaving) = (t.id, t.hold != Hold::Playing && !t.draft);
                    (self.rested(t) && !t.due || shown(t)).then_some(Effect::Probe { tab, leaving })
                }));
            }
            Event::Heard(tab) => {
                self.sounding = true;
                if let Some(t) = self.tab_mut(tab) {
                    let now = unix_now();
                    (t.hold, t.heard, t.known, t.quiet) = (Hold::Playing, now, now, 0);
                }
            }
            Event::Draft(tab) => {
                if let Some(t) = self.tab_mut(tab) {
                    t.draft = true;
                }
            }
            Event::Probed { tab, report } => self.probed(tab, report, &mut fx),
            Event::OpenedByPage {
                tab,
                url,
                background,
                browser,
            } => {
                if let Some(space) = self.spaces.iter().position(|s| s.index(tab).is_some()) {
                    let tabs = &self.spaces[space].tabs;
                    let from = self.spaces[space].index(tab).unwrap_or(0);
                    let group = if tabs[from].pinned {
                        None
                    } else {
                        tabs[from].group
                    };
                    // Des liens ouverts à la suite restent dans l'ordre des clics.
                    let siblings = tabs[from + 1..]
                        .iter()
                        .take_while(|t| t.opener == Some(tab))
                        .count();
                    let (url, claimed) = match browser {
                        Some(_) => ("about:blank".to_string(), Some(url)),
                        None => (url, None),
                    };
                    // Un favori n'est pas dans la liste : ses liens s'ouvrent à la fin.
                    let at = match self.spaces[space].kept(tab) {
                        Some(_) => self.spaces[space].tabs.len(),
                        None => from + 1 + siblings,
                    };
                    let id = self.insert(space, at, url, group);
                    if let Some(t) = self.tab_mut(id) {
                        t.opener = Some(tab);
                        t.claimed = claimed.is_some();
                        t.pending = claimed.filter(|url| is_web(url));
                    }
                    if background || space != self.current {
                        self.load_in_background(id, &mut fx);
                    } else {
                        self.activate(id, &mut fx);
                    }
                    if let Some(t) = self.tab_mut(id) {
                        if t.life != Life::Live {
                            t.unload(Life::Cold);
                        } else if t.claimed && t.pending.is_none() {
                            // `window.open("")` : rien ne se charge.
                            t.loading = false;
                        }
                    }
                }
            }
            Event::Download { tab, item } => self.on_download(tab, item, &mut fx),
            Event::PageAction {
                tab,
                command: Command::Sky(sky),
            } => {
                self.sky = Some(sky);
                if let Some(tab) = self.tab_mut(tab) {
                    tab.sky = Some(sky);
                }
            }
            // La page n'en attend que la réponse.
            Event::PageAction {
                tab,
                command: Command::FindCity(name),
            } => self.find_city(tab, name),
            Event::PageAction { tab, command } => {
                match command {
                    Command::SetHome(home, turn) => self.set_home(tab, home, turn),
                    Command::SetCity(city) => self.set_city(city),
                    Command::AddCalendar(address) => self.add_calendar(tab, &address, &mut fx),
                    Command::DropCalendar(id) => self.drop_calendar(id, &mut fx),
                    command => self.command(command, &mut fx),
                }
                fx.push(Effect::Refresh(tab));
            }
            Event::UnloadPrompt(tab) => {
                if let Some(tab) = tab {
                    // Si la page est quittée, sa remplaçante annoncera son adresse.
                    if let Some(t) = self.tab_mut(tab) {
                        (t.closing, t.pending) = (false, None);
                    }
                    // La question porte sur cette page : elle passe à l'écran.
                    let space = self.spaces.iter().position(|s| s.index(tab).is_some());
                    if let Some(space) = space.filter(|_| self.active_id() != Some(tab)) {
                        self.current = space;
                        self.activate(tab, &mut fx);
                    }
                }
                fx.push(Effect::Ask);
            }
            Event::Stays(tab) => {
                self.asked = self.asked.filter(|(id, _)| *id != tab);
                // Sa question a pu disparaître avant d'être affichée.
                if let Some(t) = self.tab_mut(tab) {
                    t.closing = false;
                }
            }
            Event::Closed(tab) => {
                let asked = self.asked.filter(|(id, _)| *id == tab).map(|a| a.1);
                let dropped = asked == Some(Asked::Dropped);
                match self.tab_mut(tab) {
                    // La page suivante peut encore refuser : celle-ci garde son onglet.
                    Some(t) if asked.is_some() && !(dropped && t.closing) => {
                        t.unload(Life::Parked);
                        if dropped {
                            self.stay_open(&mut fx);
                            self.asked = None;
                        } else {
                            self.close_window(&mut fx);
                        }
                    }
                    _ => self.remove(tab, &mut fx),
                }
            }
            Event::SystemTheme { dark } => {
                if self.system_dark != dark {
                    self.system_dark = dark;
                    if self.theme == ThemeMode::System {
                        self.forget_skies();
                        fx.push(Effect::ThemeChanged);
                    }
                }
            }
            Event::Form { .. } => {}
            Event::Sources(profiles) => self.set_sources(profiles),
            Event::ChatGpt(open) => self.chatgpt = open,
            Event::Imported { source, haul } => {
                let progress =
                    haul.map_or(Progress::Failed, |haul| Progress::Done(self.take(haul)));
                match source.and_then(|index| self.sources.get_mut(index)) {
                    Some(source) => source.progress = progress,
                    None => fx.push(Effect::Toast(match progress {
                        Progress::Done(summary) if summary.bookmarks > 0 => "Bookmarks added",
                        Progress::Done(_) => "No new bookmarks in this file",
                        _ => "This file couldn’t be read",
                    })),
                }
            }
            Event::Cities(cities) => self.cities_found(cities, &mut fx),
            Event::Weather { city, weather } => self.weather_came(&city, weather, unix_now()),
            Event::Calendar { address, reply } => {
                self.calendar_came(&address, reply, unix_now(), &mut fx);
            }
            Event::Relaunched(url) => {
                self.stay_open(&mut fx);
                fx.push(Effect::Raise);
                if let Some(url) = url {
                    self.open(url, &mut fx);
                }
            }
            Event::Notice(text) => fx.push(Effect::Toast(text)),
            Event::Unclaimed(_) => {}
        }
        fx
    }

    /// Ce qu'une fenêtre privée ne fait pas, et ce qu'elle en dit.
    pub fn refused(&self, command: &Command) -> Option<&'static str> {
        let page = match command {
            Command::OpenPage(page) => Some(*page),
            Command::Navigate(url) | Command::OpenInNewTab(url) => {
                parse_internal(url).map(|(page, _)| page)
            }
            _ => None,
        };
        match (command, page) {
            _ if !self.private => None,
            (_, Some(Page::NewTab | Page::Downloads | Page::About | Page::Error)) => None,
            (_, Some(_)) => Some("This page opens in a normal window"),
            (Command::ToggleAssistant | Command::Assistant(_), _) => {
                Some("AERO forgets this window when you close it")
            }
            // Remplir un formulaire ne fait que lire le coffre.
            (Command::Vault(vault::Act::Fill(_) | vault::Act::NotNow), _) => None,
            (Command::Vault(_), _) => Some("Passwords are changed in a normal window"),
            (
                Command::ToggleFavorite
                | Command::FavoriteTab(_)
                | Command::AddFavorite(_)
                | Command::RemoveFavorite(_)
                | Command::DropFavorite(..)
                | Command::Rename(Named::Favorite(_) | Named::Address(_), _),
                _,
            ) => Some("Favourites are changed in a normal window"),
            (Command::NewSpace, _) => Some("A private window has a single space"),
            _ => None,
        }
    }

    fn command(&mut self, command: Command, fx: &mut Vec<Effect>) {
        let active = self.active_id();
        match command {
            Command::NewTab => self.open(Page::NewTab.url(), fx),
            Command::OpenInNewTab(url) => self.open(url, fx),
            Command::CloseActive => {
                if let Some(id) = active {
                    self.close(id, fx);
                }
            }
            Command::CloseTab(id) => self.close(id, fx),
            Command::ReopenClosed => {
                if let Some(closed) = self.closed.pop() {
                    let space = closed.space.min(self.spaces.len() - 1);
                    let mut tab = closed.tab;
                    tab.id = self.new_id();
                    if !self.spaces[space]
                        .groups
                        .iter()
                        .any(|g| Some(g.id) == tab.group)
                    {
                        tab.group = None;
                    }
                    let id = tab.id;
                    let space_tabs = &self.spaces[space];
                    let mut listed = (0..space_tabs.tabs.len())
                        .filter(|&at| space_tabs.kept(space_tabs.tabs[at].id).is_none());
                    let at = listed.nth(closed.index).unwrap_or(space_tabs.tabs.len());
                    self.spaces[space].tabs.insert(at, tab);
                    self.current = space;
                    self.activate(id, fx);
                }
            }
            Command::Activate(id) => self.activate(id, fx),
            Command::ActivateIndex(index) => {
                let favorites = self.space().favorites.len().min(VISIBLE_FAVORITES);
                match index.checked_sub(favorites) {
                    None => self.command(Command::OpenFavorite(index), fx),
                    Some(at) => {
                        if let Some(&id) = self.space().order().get(at) {
                            self.activate(id, fx);
                        }
                    }
                }
            }
            Command::ActivateLast => {
                if let Some(&id) = self.space().ring().last() {
                    self.activate(id, fx);
                }
            }
            Command::Cycle { back } => {
                let order = self.space().ring();
                if let Some(at) = order.iter().position(|&id| Some(id) == active) {
                    let step = if back { order.len() - 1 } else { 1 };
                    self.activate(order[(at + step) % order.len()], fx);
                }
            }
            Command::Navigate(url) => {
                let space = self.space();
                let base = active
                    .and_then(|id| space.kept(id))
                    .map(|at| &space.favorites[at].url);
                let here = self.active().map(|t| &t.url);
                // Une adresse tapée dans Gmail ne transforme pas Gmail en un autre site. Un favori
                // peut mener ailleurs que son adresse : ce site-là est aussi le sien.
                let own = |home: &String| host_of(home) == host_of(&url);
                let leaves = base.is_some_and(|base| !own(base) && !here.is_some_and(own));
                match active.filter(|_| !leaves) {
                    Some(tab) => self.load(tab, url, fx),
                    None => self.open(url, fx),
                }
            }
            Command::Back => {
                if let Some(tab) = self.active().filter(|t| t.can_back) {
                    fx.push(Effect::Back(tab.id));
                }
            }
            Command::Forward => {
                if let Some(tab) = self.active().filter(|t| t.can_forward) {
                    fx.push(Effect::Forward(tab.id));
                }
            }
            Command::Reload { hard } => {
                let Some(tab) = active.and_then(|id| self.tab_mut(id)) else {
                    return;
                };
                let (id, url) = (tab.id, tab.url.clone());
                if tab.failed {
                    // Un essai déjà en cours n'est pas interrompu par un second appui.
                    if tab.pending.is_some() {
                        return;
                    }
                    tab.pending = Some(url.clone());
                    tab.loading = true;
                }
                fx.push(if tab.expired {
                    Effect::Load { tab: id, url }
                } else {
                    Effect::Reload { tab: id, hard }
                });
            }
            Command::ReloadOrStop => {
                let loading = self.active().is_some_and(|t| t.loading);
                let command = match loading {
                    true => Command::Stop,
                    false => Command::Reload { hard: false },
                };
                self.command(command, fx);
            }
            Command::Stop => {
                let loading = self.active().filter(|t| t.loading);
                fx.extend(loading.map(|t| Effect::Stop(t.id)));
            }
            Command::OpenFavorite(index) => {
                let space = &self.spaces[self.current];
                let Some(favorite) = space.favorites.get(index).cloned() else {
                    return;
                };
                let open = favorite.tab.filter(|&id| space.index(id).is_some());
                let id = open.unwrap_or_else(|| {
                    let id = self.insert(self.current, 0, favorite.url, None);
                    if let Some(tab) = self.tab_mut(id) {
                        (tab.title, tab.favicon) = (favorite.title, favorite.favicon);
                    }
                    self.spaces[self.current].favorites[index].tab = Some(id);
                    id
                });
                // Le nouvel onglet d'où l'on part n'a servi qu'à choisir ce favori.
                let blank = self
                    .active()
                    .filter(|t| t.is_blank() && t.id != id)
                    .map(|t| t.id);
                self.activate(id, fx);
                if let Some(blank) = blank {
                    self.close(blank, fx);
                }
            }
            Command::ResetFavorite(index) => {
                let Some(favorite) = self.space().favorites.get(index).cloned() else {
                    return;
                };
                let live = |t: &&Tab| t.life == Life::Live;
                match favorite
                    .tab
                    .filter(|&id| self.tab(id).filter(live).is_some())
                {
                    Some(id) => {
                        if active != Some(id) {
                            self.activate(id, fx);
                        }
                        self.load(id, favorite.url, fx);
                    }
                    None => {
                        if let Some(tab) = favorite.tab.and_then(|id| self.tab_mut(id)) {
                            (tab.pending, tab.spot) = (Some(favorite.url), Spot::default());
                        }
                        self.command(Command::OpenFavorite(index), fx);
                    }
                }
            }
            Command::ToggleFavorite => {
                if let Some(id) = active {
                    self.command(Command::FavoriteTab(id), fx);
                }
            }
            Command::FavoriteTab(id) => {
                if let Some(at) = self.space().kept(id) {
                    self.release(at);
                    fx.push(Effect::Toast("Removed from favourites"));
                    return;
                }
                let usable = |t: &&Tab| !t.failed && is_web(&t.url);
                let Some(tab) = self.tab(id).filter(usable).cloned() else {
                    fx.push(Effect::Toast("This page can’t be a favourite"));
                    return;
                };
                // Un favori ne garde jamais le mot de passe contenu dans une adresse.
                let url = without_credentials(&tab.url);
                let space = &mut self.spaces[self.current];
                let known = space.favorites.iter().position(|f| f.url == url);
                match known.map(|at| (at, space.favorites[at].tab)) {
                    Some((at, None)) if at < VISIBLE_FAVORITES => {
                        space.favorites[at].tab = Some(id);
                    }
                    Some((_, None)) => {
                        fx.push(Effect::Toast("Favourites are full: remove one first"));
                        return;
                    }
                    Some(_) => {
                        fx.push(Effect::Toast("This page is already in your favourites"));
                        return;
                    }
                    None if space.favorites.len() >= VISIBLE_FAVORITES => {
                        fx.push(Effect::Toast("Favourites are full: remove one first"));
                        return;
                    }
                    None => space.favorites.push(Favorite {
                        favicon: tab.favicon,
                        tab: Some(id),
                        ..Favorite::new(&tab.title, &url)
                    }),
                }
                if let Some(tab) = self.tab_mut(id) {
                    (tab.pinned, tab.group) = (false, None);
                }
                fx.push(Effect::Toast("Added to favourites"));
            }
            Command::TogglePin(id) => {
                let listed = self.space().kept(id).is_none();
                if let Some(tab) = self.tab_mut(id).filter(|_| listed) {
                    tab.pinned = !tab.pinned;
                }
            }
            Command::Duplicate(id) => {
                let space = &self.spaces[self.current];
                if let Some(at) = space.index(id) {
                    let (url, group) = (space.tabs[at].url.clone(), space.tabs[at].group);
                    let at = space.kept(id).map_or(at + 1, |_| space.tabs.len());
                    let id = self.insert(self.current, at, url, group);
                    self.activate(id, fx);
                }
            }
            Command::MoveToSpace(id, target) => match self.space().kept(id) {
                Some(at) => {
                    let url = self.space().favorites[at].url.clone();
                    self.command(Command::SendFavorite(url, target), fx);
                }
                None => self.transfer(id, target, fx),
            },
            Command::CloseOthers(id) => {
                for other in self.space().order() {
                    if other != id && self.tab(other).is_some_and(|t| !t.pinned) {
                        self.close(other, fx);
                    }
                }
                self.activate(id, fx);
            }
            Command::CloseRight(id) => {
                let order = self.space().order();
                let after = order
                    .iter()
                    .position(|&t| t == id)
                    .map_or(order.len(), |at| at + 1);
                for &other in &order[after..] {
                    if self.tab(other).is_some_and(|t| !t.pinned) {
                        self.close(other, fx);
                    }
                }
            }
            Command::ToggleGroup(id) => {
                let groups = &mut self.spaces[self.current].groups;
                if let Some(group) = groups.iter_mut().find(|g| g.id == id) {
                    group.collapsed = !group.collapsed;
                }
            }
            Command::PlaceTab(id, place) => {
                // Un favori lâché dans la liste redevient un onglet comme les autres.
                if let Some(at) = self.space().kept(id) {
                    self.release(at);
                }
                self.spaces[self.current].put(id, place);
            }
            Command::ShiftTab { back } => {
                let space = &mut self.spaces[self.current];
                if let Some(at) = active.and_then(|id| space.kept(id)) {
                    let last = space.favorites.len().min(VISIBLE_FAVORITES) - 1;
                    let to = if back {
                        at.saturating_sub(1)
                    } else {
                        last.min(at + 1)
                    };
                    space.favorites.swap(at, to);
                    return;
                }
                let order = space.order();
                let at = order.iter().position(|&id| Some(id) == active);
                let next = at.and_then(|at| {
                    if back {
                        at.checked_sub(1)
                    } else {
                        Some(at + 1)
                    }
                });
                let (Some(id), Some(next)) = (active, next.filter(|&i| i < order.len())) else {
                    return;
                };
                let (Some(own), Some(near)) = (space.place(id), space.place(order[next])) else {
                    return;
                };
                if own.pinned == near.pinned {
                    let after = if back { near.after } else { Some(order[next]) };
                    space.put(id, Place { after, ..near });
                }
            }
            Command::NewGroup(id) => {
                let group = self.new_id();
                let space = &mut self.spaces[self.current];
                let color = WorkspaceColor::ALL[(space.groups.len() + 1) % 6];
                if space.place(id).is_some() {
                    space.groups.push(Group {
                        id: group,
                        name: tr("New group").into(),
                        color,
                        collapsed: false,
                    });
                    self.command(Command::SetGroup(id, Some(group)), fx);
                    fx.push(Effect::AskName(Named::Group(group)));
                }
            }
            Command::SetGroup(id, group) => {
                let space = &mut self.spaces[self.current];
                let Some(place) = space.place(id) else { return };
                // À la fin du groupe rejoint, ou juste après celui qu'il quitte.
                let near = group.or(place.group).map(|g| space.members(g));
                let near = near.unwrap_or_default().into_iter().rfind(|&t| t != id);
                let after = near.or(place.after);
                let place = Place {
                    after,
                    pinned: false,
                    group,
                };
                space.put(id, place);
            }
            Command::OpenInGroup(group) => {
                let space = &mut self.spaces[self.current];
                if let Some(group) = space.groups.iter_mut().find(|g| g.id == group) {
                    group.collapsed = false;
                }
                let last = space.members(group).pop().and_then(|id| space.index(id));
                let at = last.map_or(space.tabs.len(), |at| at + 1);
                let id = self.insert(self.current, at, Page::NewTab.url(), Some(group));
                self.activate(id, fx);
            }
            Command::Ungroup(group) => {
                let space = &mut self.spaces[self.current];
                space.groups.retain(|g| g.id != group);
                let members = space.tabs.iter_mut().filter(|t| t.group == Some(group));
                members.for_each(|t| t.group = None);
            }
            Command::CloseGroup(group) => {
                for id in self.space().members(group) {
                    self.close(id, fx);
                }
            }
            Command::Rename(Named::Address(index), text) => self.readdress(index, &text, fx),
            Command::Rename(named, name) => {
                let name = name.trim();
                let slot = match named {
                    Named::Favorite(index) => {
                        let favorites = &mut self.spaces[self.current].favorites;
                        favorites.get_mut(index).map(|f| {
                            // Validé sans y toucher, le titre de la page n'est pas devenu un nom.
                            f.renamed |= !name.is_empty() && name != f.title.trim();
                            &mut f.title
                        })
                    }
                    named => self.named(named).map(|(slot, _)| slot),
                };
                if let Some(slot) = slot.filter(|_| !name.is_empty()) {
                    *slot = name.chars().take(MAX_NAME).collect();
                }
            }
            Command::Recolor(named, color) => {
                if let Some((_, slot)) = self.named(named) {
                    *slot = color;
                }
            }
            Command::RemoveSpace(index) => {
                if index >= self.spaces.len() || self.spaces.len() < 2 {
                    return;
                }
                let shown = index == self.current;
                let mut gone = self.spaces.remove(index);
                let heir = index.saturating_sub(1);
                let space = &mut self.spaces[heir];
                space.tabs.append(&mut gone.tabs);
                space.groups.append(&mut gone.groups);
                for favorite in gone.favorites {
                    match space.favorites.iter_mut().find(|f| f.url == favorite.url) {
                        // Sinon, son onglet rejoint la liste.
                        Some(own) => own.tab = own.tab.or(favorite.tab),
                        None => space.favorites.push(favorite),
                    }
                }
                space.active = gone.active.filter(|_| shown).or(space.active);
                for closed in &mut self.closed {
                    if closed.space == index {
                        closed.space = heir;
                    } else if closed.space > index {
                        closed.space -= 1;
                    }
                }
                if shown {
                    self.current = heir;
                    let next = self.active_id();
                    self.activate_or_open(next, fx);
                } else if self.current > index {
                    self.current -= 1;
                }
                fx.push(Effect::Toast("Its tabs moved to the space next to it"));
            }
            Command::NewSpace => {
                let count = self.spaces.len();
                let color = WorkspaceColor::ALL[count % WorkspaceColor::ALL.len()];
                self.spaces.push(Space::new(
                    &fill("Space {}", &[&(count + 1).to_string()]),
                    color,
                ));
                self.command(Command::SelectSpace(count), fx);
                fx.push(Effect::AskName(Named::Space(count)));
            }
            Command::SelectSpace(index) => {
                if index < self.spaces.len() && (index != self.current || active.is_none()) {
                    self.current = index;
                    let next = self
                        .active_id()
                        .or_else(|| self.space().order().first().copied());
                    self.activate_or_open(next, fx);
                }
            }
            Command::CycleSidebar => {
                self.sidebar = self.sidebar.next();
                fx.push(Effect::SavePrefs);
            }
            Command::SetSidebar(mode) => {
                self.sidebar = mode;
                fx.push(Effect::SavePrefs);
            }
            Command::SetOptions(options) => {
                let before = std::mem::replace(&mut self.options, options);
                set_engine(options.engine);
                fx.push(Effect::SavePrefs);
                let guards = |o: &Options| (o.ads, o.cookies, o.danger, o.history);
                if guards(&before) != guards(&options) {
                    fx.push(Effect::Guard);
                }
                if before.language != options.language {
                    fx.push(Effect::LanguageChanged);
                }
                if before.flight != options.flight {
                    self.enforce_limit(fx);
                    fx.push(Effect::FlightChanged);
                    // L'accueil l'explique déjà, là où le message se poserait.
                    if self.active().and_then(Tab::page) != Some(Page::Welcome) {
                        fx.push(Effect::Toast(match options.flight {
                            Flight::Cruise => "Cruise: everything stays one click away",
                            Flight::Glide => "Glide: tabs unload after a minute away",
                        }));
                    }
                }
            }
            Command::ToggleFlight => {
                let flight = self.options.flight.other();
                let options = Options {
                    flight,
                    ..self.options
                };
                self.command(Command::SetOptions(options), fx);
            }
            Command::Import(index) => {
                let idle = |s: &&mut Source| s.progress != Progress::Running;
                if let Some(source) = self.sources.get_mut(index).filter(idle) {
                    source.progress = Progress::Running;
                    fx.push(Effect::Import(index, source.profile.clone()));
                }
            }
            Command::ImportFile => fx.push(Effect::ImportFile),
            Command::ForgetBookmark(url) => self.bookmarks.retain(|b| b.link.url != url),
            Command::AddFavorite(address) => self.star(&address, fx),
            Command::HideSite(url) => self.home.hide(&url),
            Command::UnhideSites => self.home.hidden.clear(),
            Command::RemoveFavorite(url) => {
                if let Some(at) = self.space().favorites.iter().position(|f| f.url == url) {
                    self.release(at);
                }
            }
            Command::MoveFavorite(url, to) => {
                let favorites = &mut self.spaces[self.current].favorites;
                if let Some(from) = favorites.iter().position(|f| f.url == url) {
                    let favorite = favorites.remove(from);
                    favorites.insert(to.min(favorites.len()), favorite);
                }
            }
            Command::DropFavorite(id, to) => {
                if self.space().kept(id).is_none() {
                    self.command(Command::FavoriteTab(id), fx);
                }
                if let Some(at) = self.space().kept(id) {
                    let url = self.space().favorites[at].url.clone();
                    self.command(Command::MoveFavorite(url, to), fx);
                }
            }
            Command::SendFavorite(url, target) => {
                let Some(at) = self.space().favorites.iter().position(|f| f.url == url) else {
                    return;
                };
                let Some(there) = self.spaces.get(target).filter(|_| target != self.current) else {
                    return;
                };
                if there.favorites.iter().any(|f| f.url == url) {
                    fx.push(Effect::Toast("That space already has this favourite"));
                    return;
                }
                if there.favorites.len() >= VISIBLE_FAVORITES {
                    fx.push(Effect::Toast("Favourites are full in that space"));
                    return;
                }
                let favorite = self.spaces[self.current].favorites[at].clone();
                self.spaces[target].favorites.push(favorite.clone());
                if let Some(id) = favorite.tab {
                    self.transfer(id, target, fx);
                }
                self.spaces[self.current].favorites.remove(at);
            }
            Command::ForgetVisit(url) => {
                self.history.retain(|v| v.url != url);
                fx.push(Effect::Erase(Erase::History));
            }
            Command::ClearHistory => {
                self.history.clear();
                self.home.hidden.clear();
                fx.push(Effect::Erase(Erase::History));
            }
            Command::EraseSites => fx.push(Effect::Erase(Erase::Everything)),
            Command::Protect(site, on) => {
                // `m.exemple.fr` est protégé de nouveau avec `exemple.fr`, qui le couvrait.
                let page = format!("https://{site}/");
                self.spared
                    .retain(|s| !covers(std::slice::from_ref(s), &page));
                if !on {
                    // Le plus récent d'abord : c'est aussi le dernier qu'on oublierait.
                    self.spared.insert(0, site);
                    self.spared.truncate(MAX_EXCEPTIONS);
                }
                fx.push(Effect::Guard);
                // La page affichée se recharge pour en montrer l'effet.
                if self.active().is_some_and(|t| is_web(&t.url)) {
                    self.command(Command::Reload { hard: false }, fx);
                }
            }
            Command::Risk(url) => {
                self.risked.push(url.clone());
                fx.push(Effect::Guard);
                self.command(Command::Navigate(url), fx);
            }
            Command::ForgetDownload(id) => {
                self.downloads.retain(|d| d.id != id || d.active());
            }
            Command::ClearDownloads => self.downloads.retain(Download::active),
            Command::OpenLink(url) => {
                if let Some(tab) = active {
                    let more = self.update(Event::OpenedByPage {
                        tab,
                        url,
                        background: true,
                        browser: None,
                    });
                    fx.extend(more);
                }
            }
            Command::SetSidebarWidth(width) => {
                self.sidebar_width = width.clamp(SIDEBAR_RANGE.0, SIDEBAR_RANGE.1);
            }
            Command::SetTheme(mode) => {
                self.theme = mode;
                self.forget_skies();
                fx.extend([Effect::ThemeChanged, Effect::SavePrefs]);
            }
            Command::OpenPage(page) => {
                // Une page interne déjà ouverte est réutilisée ; un nouvel onglet vierge aussi.
                let same = |t: &&Tab| t.page() == Some(page);
                let open = self.space().tabs.iter().find(same);
                if let Some((id, life)) = open.map(|t| (t.id, t.life)) {
                    self.activate(id, fx);
                    // Ses données datent de son dernier chargement.
                    if life == Life::Live {
                        fx.push(Effect::Reload {
                            tab: id,
                            hard: false,
                        });
                    }
                } else if self
                    .active()
                    .is_some_and(|t| t.page() == Some(Page::NewTab))
                {
                    self.command(Command::Navigate(page.url()), fx);
                } else {
                    self.open(page.url(), fx);
                }
            }
            Command::Quit => {
                let busy = self.downloads.iter().any(Download::active);
                if busy && !std::mem::replace(&mut self.warned, true) {
                    fx.push(Effect::Toast(
                        "A download is running: close again to stop it",
                    ));
                } else {
                    self.close_window(fx);
                }
            }
            Command::ToggleAssistant => self.chat ^= !self.answering(),
            Command::OpenPrivate
            | Command::AskErase
            | Command::Vault(_)
            | Command::Assistant(_)
            | Command::Update(_)
            | Command::MakeDefault
            | Command::FocusAddress
            | Command::SearchWith(_)
            | Command::Type(_)
            | Command::Sky(_)
            | Command::SetHome(..)
            | Command::FindCity(_)
            | Command::SetCity(_)
            | Command::AddCalendar(_)
            | Command::DropCalendar(_)
            | Command::CycleFocus { .. }
            | Command::OpenMainMenu
            | Command::OpenSpaceMenu
            | Command::OpenTabMenu(_)
            | Command::OpenListMenu
            | Command::OpenMoveMenu(_)
            | Command::OpenGroupMenu(_)
            | Command::OpenGroupingMenu(_)
            | Command::OpenSiteMenu
            | Command::OpenPageMenu(_)
            | Command::OpenFavoriteMenu(_)
            | Command::OpenSendMenu(_)
            | Command::AskName(_)
            | Command::CopyAddress
            | Command::CopyText(_)
            | Command::PasteAndGo
            | Command::Page(_)
            | Command::Download(..)
            | Command::Answer(_)
            | Command::ToggleFullscreen
            | Command::Minimize
            | Command::ToggleMaximize => {}
        }
    }

    /// Demande une adresse à la page d'un onglet affiché.
    fn load(&mut self, tab: TabId, url: String, fx: &mut Vec<Effect>) {
        if let Some(t) = self.tab_mut(tab) {
            t.pending = Some(url.clone());
            (t.claimed, t.loading, t.spot) = (false, true, Spot::default());
        }
        fx.push(Effect::Load { tab, url });
        fx.push(Effect::FocusPage);
    }

    /// Retire un favori. Son onglet, s'il est ouvert, redescend en tête de la liste.
    fn release(&mut self, at: usize) {
        let space = &mut self.spaces[self.current];
        let favorite = space.favorites.remove(at);
        if let Some(id) = favorite.tab.filter(|&id| space.index(id).is_some()) {
            let pinned = |&id: &TabId| space.index(id).is_some_and(|i| space.tabs[i].pinned);
            let after = space.order().into_iter().rfind(|t| *t != id && pinned(t));
            space.put(
                id,
                Place {
                    after,
                    ..Place::default()
                },
            );
        }
    }

    /// Envoie un onglet dans un autre espace.
    fn transfer(&mut self, id: TabId, target: usize, fx: &mut Vec<Effect>) {
        if target >= self.spaces.len() || target == self.current {
            return;
        }
        let next = self.neighbour(id);
        let Some(at) = self.space().index(id) else {
            return;
        };
        let was_active = self.active_id() == Some(id);
        let mut tab = self.spaces[self.current].tabs.remove(at);
        tab.group = None;
        let space = &mut self.spaces[target];
        space.tabs.push(tab);
        space.active.get_or_insert(id);
        if was_active {
            self.spaces[self.current].active = None;
            self.activate_or_open(next, fx);
        }
    }

    /// Nom et couleur d'un espace, ou d'un groupe de l'espace affiché.
    fn named(&mut self, named: Named) -> Option<(&mut String, &mut WorkspaceColor)> {
        match named {
            Named::Space(index) => {
                let space = self.spaces.get_mut(index)?;
                Some((&mut space.name, &mut space.color))
            }
            Named::Group(id) => {
                let groups = &mut self.spaces[self.current].groups;
                let group = groups.iter_mut().find(|g| g.id == id)?;
                Some((&mut group.name, &mut group.color))
            }
            Named::Favorite(_) | Named::Address(_) => None,
        }
    }

    /// Change l'adresse d'un favori. Son nom et sa place restent.
    fn readdress(&mut self, index: usize, text: &str, fx: &mut Vec<Effect>) {
        let Some(url) = typed_address(text, fx) else {
            return;
        };
        let favorites = &mut self.spaces[self.current].favorites;
        let taken = favorites.iter().position(|f| f.url == url);
        if taken.is_some_and(|at| at != index) {
            fx.push(Effect::Toast("This page is already in your favourites"));
        } else if let Some(favorite) = favorites.get_mut(index) {
            if icon_key(&favorite.url) != icon_key(&url) {
                favorite.favicon = None;
            }
            favorite.url = url;
        }
    }

    pub fn name_of(&self, named: Named) -> Option<&str> {
        match named {
            Named::Space(index) => self.spaces.get(index).map(|s| s.name.as_str()),
            Named::Group(id) => {
                let group = self.space().groups.iter().find(|g| g.id == id)?;
                Some(&group.name)
            }
            Named::Favorite(index) => (self.space().favorites.get(index)).map(|f| f.title.as_str()),
            Named::Address(index) => (self.space().favorites.get(index)).map(|f| f.url.as_str()),
        }
    }

    fn on_download(&mut self, tab: Option<TabId>, item: Download, fx: &mut Vec<Effect>) {
        let before = self.downloads.iter().position(|d| d.id == item.id);
        let (state, known) = (item.state, before.map(|at| self.downloads[at].state));
        match before {
            Some(at) => self.downloads[at] = item,
            // Abandonné au choix de l'emplacement.
            None if state == Fetch::Stopped => return,
            None => {
                self.downloads.insert(0, item);
                self.downloads.truncate(MAX_DOWNLOADS);
                // Un lien qui s'ouvre dans un nouvel onglet n'y laisse qu'une page vide.
                let empty = |t: &&Tab| t.opener.is_some() && !t.answered;
                if let Some(id) = tab.filter(|&id| self.tab(id).filter(empty).is_some()) {
                    self.close(id, fx);
                }
            }
        }
        if known != Some(state) {
            fx.extend(match (state, known) {
                (Fetch::Running, None) => Some(Effect::Toast("Download started")),
                (Fetch::Done, _) => Some(Effect::Toast("Download finished")),
                (Fetch::Failed, _) => Some(Effect::Toast("Download interrupted")),
                _ => None,
            });
        }
    }

    fn on_address(&mut self, id: TabId, url: String) {
        let internal = parse_internal(&url).map(|(page, query)| (page, query.map(str::to_string)));
        let known_icon = self.icon_of(&url);
        let Some(tab) = self.tab_mut(id) else { return };
        if let Some((Page::Error, query)) = internal {
            // La barre continue d'afficher l'adresse demandée, pas `aero://error`.
            let query = query.unwrap_or_default();
            if let Some(failed) = query_param(&query, "url") {
                let code = query_param(&query, "code").and_then(|code| code.parse().ok());
                tab.fail(failed, code.unwrap_or_default());
            }
            return;
        }
        // La seconde de reprise vient d'AERO : ni l'adresse ni l'historique ne la gardent.
        let asked = tab.pending.as_ref().unwrap_or(&tab.url);
        let url = match resume_at(asked, tab.resumed) {
            Some(resumed) if resumed == url => asked.clone(),
            _ => url,
        };
        // Une ancre de la même page garde son titre : Chromium ne l'annonce pas de nouveau.
        let page = |url: &str| url.split('#').next().map(str::to_string);
        // Une page de connexion à sa place, par exemple, s'ouvre en haut.
        if page(tab.pending.as_ref().unwrap_or(&tab.url)) != page(&url) {
            (tab.spot, tab.draft) = (Spot::default(), false);
        }
        let known = (!tab.failed && page(&tab.url) == page(&url)).then(|| tab.title.clone());
        tab.set_url(url.clone());
        tab.favicon = tab.favicon.take().or(known_icon);
        (tab.failed, tab.pending, tab.insecure, tab.expired) = (false, None, false, false);
        if is_web(&url) && url.len() <= MAX_HISTORY_URL && !self.private {
            let title = known.unwrap_or_else(|| display_parts(&url).0);
            self.history.retain(|visit| visit.url != url);
            let at = unix_now();
            self.history.insert(0, Link { title, url, at });
            self.history.truncate(MAX_HISTORY);
        }
    }

    /// Icône déjà connue du site de cette adresse, dans un onglet ou un favori.
    fn icon_of(&self, url: &str) -> Option<Rc<Favicon>> {
        let key = icon_key(url);
        let same = |other: &str| !key.is_empty() && icon_key(other) == key;
        self.spaces.iter().find_map(|space| {
            let tabs = space.tabs.iter().map(|t| (&t.url, &t.favicon));
            let favorites = space.favorites.iter().map(|f| (&f.url, &f.favicon));
            tabs.chain(favorites)
                .find_map(|(url, icon)| icon.clone().filter(|_| same(url)))
        })
    }

    fn on_title(&mut self, id: TabId, title: String) {
        let title = title.trim().to_string();
        let Some(tab) = self.tab_mut(id) else { return };
        // Une page d'AERO garde son nom anglais : `Tab::name` le traduit.
        let own = tab.page().is_some() && !tab.failed;
        tab.title = if title.is_empty() || own {
            fallback_title(&tab.url)
        } else {
            title.clone()
        };
        let (url, loading) = (tab.url.clone(), tab.loading);
        if !title.is_empty() && !tab.failed {
            // Un site qui anime son titre réécrirait sinon l'historique, et les pages qui le
            // montrent, à chaque pas.
            let fresh = |v: &&mut Link| loading || unix_now() - v.at <= SETTLED;
            let visit = self.history.iter_mut().find(|visit| visit.url == url);
            if let Some(visit) = visit.filter(fresh) {
                visit.title = title;
            }
        }
    }

    fn new_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn make_tab(&mut self, url: String) -> Tab {
        Tab {
            id: self.new_id(),
            title: fallback_title(&url),
            url,
            pending: None,
            claimed: false,
            sky: self.sky,
            favicon: None,
            icon_due: false,
            pinned: false,
            group: None,
            life: Life::Cold,
            loading: false,
            failed: false,
            can_back: false,
            can_forward: false,
            insecure: false,
            expired: false,
            answered: false,
            opener: None,
            closing: false,
            used: 0,
            left: 0,
            hold: Hold::Free,
            known: 0,
            heard: 0,
            player: false,
            quiet: 0,
            draft: false,
            due: false,
            spot: Spot::default(),
            resumed: 0,
        }
    }

    fn insert(&mut self, space: usize, at: usize, url: String, group: Option<u32>) -> TabId {
        let mut tab = self.make_tab(url);
        tab.group = group;
        let id = tab.id;
        self.spaces[space].tabs.insert(at, tab);
        id
    }

    fn open(&mut self, url: String, fx: &mut Vec<Effect>) {
        let id = self.insert(self.current, self.space().tabs.len(), url, None);
        self.activate(id, fx);
    }

    fn activate(&mut self, id: TabId, fx: &mut Vec<Effect>) {
        if self.space().index(id).is_none() {
            return;
        }
        self.spaces[self.current].active = Some(id);
        // L'onglet quitté vient d'être utilisé : il doit être parqué en dernier.
        if let Some(left) = self.shown.replace(id) {
            self.touch(left);
            let live = self.tab(left).is_some_and(|t| t.life == Life::Live);
            if live && left != id {
                fx.push(Effect::Probe {
                    tab: left,
                    leaving: false,
                });
            }
        }
        self.wake(id, fx);
        fx.push(Effect::Show(id));
        self.enforce_limit(fx);
        fx.push(Effect::FocusPage);
    }

    fn activate_or_open(&mut self, id: Option<TabId>, fx: &mut Vec<Effect>) {
        match id {
            Some(id) => self.activate(id, fx),
            None => self.open(Page::NewTab.url(), fx),
        }
    }

    fn touch(&mut self, id: TabId) {
        self.clock += 1;
        let clock = self.clock;
        if let Some(tab) = self.tab_mut(id) {
            (tab.used, tab.left) = (clock, unix_now());
        }
    }

    /// Donne un `Browser` à l'onglet s'il n'en a pas et le marque comme récent.
    fn wake(&mut self, id: TabId, fx: &mut Vec<Effect>) {
        self.touch(id);
        let Some(tab) = self.tab_mut(id) else { return };
        (tab.due, tab.draft) = (false, false);
        if tab.life != Life::Live {
            (tab.life, tab.loading, tab.failed) = (Life::Live, true, false);
            (tab.can_back, tab.can_forward, tab.answered) = (false, false, false);
            if !tab.claimed {
                tab.pending.get_or_insert_with(|| tab.url.clone());
            }
            let url = tab.pending.as_ref().unwrap_or(&tab.url);
            tab.resumed = tab.spot.seconds;
            fx.push(Effect::Create {
                tab: id,
                url: resume_at(url, tab.resumed).unwrap_or_else(|| url.clone()),
            });
        }
    }

    /// Charge un onglet d'arrière-plan s'il reste une place sans interrompre un autre
    /// chargement ; sinon il attend (COLD) d'être activé.
    fn load_in_background(&mut self, id: TabId, fx: &mut Vec<Effect>) {
        let busy = self.warm().iter().filter(|(loading, ..)| *loading).count();
        if busy < self.limit() {
            self.wake(id, fx);
            self.enforce_limit(fx);
        }
    }

    pub fn all_tabs(&self) -> impl Iterator<Item = &Tab> {
        self.spaces.iter().flat_map(|s| &s.tabs)
    }

    /// Garder une page « Nouvel onglet » prête : elle coûte un processus.
    pub fn spare(&self) -> bool {
        self.warm_limit > 0 && self.options.flight == Flight::Cruise
    }

    /// Onglets masqués qui peuvent rester en mémoire.
    fn limit(&self) -> usize {
        match self.options.flight {
            Flight::Cruise => self.warm_limit,
            Flight::Glide => self.warm_limit.min(WARM_TABS),
        }
    }

    /// Une page masquée répond : elle est déchargée si c'est demandé et que rien ne la retient.
    fn probed(&mut self, tab: TabId, report: Report, fx: &mut Vec<Effect>) {
        let now = unix_now();
        // Un autre onglet qui explique le son qu'on entend, par un lecteur visible ou non.
        let other = |seen: bool| {
            let plays = |t: &&Tab| t.life == Life::Live && t.hold == Hold::Playing;
            let mut others = self.all_tabs().filter(plays);
            others.any(|t| t.id != tab && (t.player || !seen))
        };
        let (explained, seen, sounding) = (other(false), other(true), self.sounding);
        let Some(t) = self.tab_mut(tab) else { return };
        // Un lecteur dans le cadre d'un autre site, ou hors de la page : elle se croit silencieuse.
        let unseen = sounding
            && t.heard > 0
            && match report.player {
                true => !explained,
                false => !seen || now - t.heard < UNSEEN,
            };
        let mut hold = match report.hold {
            Hold::Free | Hold::Paused if t.draft => Hold::Typed,
            Hold::Free | Hold::Paused if unseen => Hold::Playing,
            hold => hold,
        };
        // Entre deux morceaux, tout se tait un instant : un second silence décide.
        if hold == Hold::Free && t.hold == Hold::Playing {
            if t.quiet == 0 {
                t.quiet = now;
            }
            if now - t.quiet < SILENCE {
                hold = Hold::Playing;
            }
        } else {
            t.quiet = 0;
        }
        // Le délai part du dernier texte vu, ou de la fin du son.
        let over = t.hold == Hold::Playing && hold != Hold::Playing;
        if hold == Hold::Typed || over {
            t.left = now;
        }
        let due = std::mem::take(&mut t.due);
        (t.hold, t.known, t.player) = (hold, now, report.player);
        let ready = report.leaving
            && matches!(hold, Hold::Free | Hold::Paused)
            && (self.tab(tab)).is_some_and(|t| self.hidden(t) && (due || self.rested(t)));
        if let Some(t) = self.tab_mut(tab).filter(|_| ready) {
            t.unload(Life::Parked);
            t.spot = report.spot;
            fx.push(Effect::Park(tab));
        } else if due {
            // Celle-ci reste : une autre part peut-être à sa place.
            self.enforce_limit(fx);
        }
    }

    /// Vivant et hors de l'écran. En vol plané, l'onglet affiché l'est aussi quand la fenêtre est
    /// réduite.
    fn hidden(&self, tab: &Tab) -> bool {
        let glide = self.options.flight == Flight::Glide;
        let away = Some(tab.id) != self.active_id() || self.away && glide;
        away && tab.life == Life::Live && !tab.closing
    }

    /// Masqué depuis assez longtemps pour être interrogé.
    fn rested(&self, tab: &Tab) -> bool {
        let now = unix_now();
        self.hidden(tab)
            && !tab.loading
            && match tab.hold {
                // Rien ne prévient quand un son finit. Si AERO se tait, la réponse presse.
                Hold::Playing if self.sounding && tab.quiet == 0 => now - tab.known >= 5 * SILENCE,
                Hold::Playing => now - tab.known >= SILENCE,
                _ => now - tab.left >= self.patience(tab),
            }
    }

    /// Un onglet s'est fait entendre : Windows peut dire si c'est encore le cas.
    pub fn listened(&self) -> bool {
        self.all_tabs().any(|t| t.life == Life::Live && t.heard > 0)
    }

    fn patience(&self, tab: &Tab) -> i64 {
        let favorite = self.is_kept(tab.id);
        let paused = tab.hold == Hold::Paused;
        self.options.flight.patience(self.tight, favorite, paused)
    }

    /// L'onglet d'un favori, dans n'importe quel espace.
    fn is_kept(&self, id: TabId) -> bool {
        self.spaces.iter().any(|s| s.kept(id).is_some())
    }

    /// Onglets WARM : `(en chargement, dernière utilisation, id)`.
    fn warm(&self) -> Vec<(bool, u64, TabId)> {
        let active = self.active_id();
        self.spaces
            .iter()
            .flat_map(|s| &s.tabs)
            .filter(|t| t.life == Life::Live && !t.closing && Some(t.id) != active)
            .map(|t| (t.loading, t.used, t.id))
            .collect()
    }

    /// Parque les WARM en trop, les moins récents d'abord, puis ceux qui se chargent. Celle qu'on
    /// vient de quitter part en dernier. L'onglet actif, un son et une saisie ne partent jamais.
    fn enforce_limit(&mut self, fx: &mut Vec<Effect>) {
        let mut warm = self.warm();
        let latest = warm.iter().map(|&(_, used, _)| used).max();
        let hold = |id| match self.tab(id) {
            Some(t) if t.draft => Hold::Typed,
            tab => tab.map_or(Hold::Free, |t| t.hold),
        };
        warm.retain(|&(_, _, id)| !matches!(hold(id), Hold::Playing | Hold::Typed));
        warm.sort_unstable_by_key(|&(loading, used, id)| {
            (
                Some(used) == latest,
                loading,
                hold(id) == Hold::Paused,
                used,
                id,
            )
        });
        let mut excess = warm.len().saturating_sub(self.limit());
        // Les favoris restent à un clic : peu d'entre eux gardent leur mémoire.
        let mut favorites = warm.iter().filter(|w| self.is_kept(w.2)).count();
        for (loading, _, id) in warm {
            let kept = self.is_kept(id);
            if excess == 0 && !(kept && favorites > WARM_FAVORITES) {
                continue;
            }
            excess = excess.saturating_sub(1);
            favorites -= usize::from(kept);
            let Some(tab) = self.tab_mut(id) else {
                continue;
            };
            // Une page qui n'a pas encore répondu n'a rien à perdre. Les autres ont leur mot à dire.
            if loading && !tab.answered {
                tab.unload(Life::Parked);
                fx.push(Effect::Park(id));
            } else if !std::mem::replace(&mut tab.due, true) {
                let (tab, leaving) = (id, true);
                fx.push(Effect::Probe { tab, leaving });
            }
        }
    }

    /// Interroge les pages vivantes l'une après l'autre, celle à l'écran d'abord : chacune peut
    /// retenir un brouillon. Tout se ferme quand il n'en reste plus.
    fn close_window(&mut self, fx: &mut Vec<Effect>) {
        let shown = self.active_id();
        let tabs = self.spaces.iter().flat_map(|s| &s.tabs);
        // Un onglet qui se ferme déjà passe d'abord : sa réponse est en route.
        let next = tabs
            .filter(|t| t.life == Life::Live)
            .max_by_key(|t| (t.closing, Some(t.id) == shown, t.used));
        fx.push(match next.map(|t| (t.id, Asked::Waiting)) {
            // Un second essai n'a d'effet que sur une page qui ne répond plus. Les autres restent
            // à interroger.
            Some(asked) => Effect::Close {
                tab: asked.0,
                force: self.asked.replace(asked) == Some(asked),
            },
            None => Effect::CloseAll,
        });
    }

    /// L'utilisateur se sert encore d'AERO : une fermeture en cours est abandonnée.
    fn stay_open(&mut self, fx: &mut Vec<Effect>) {
        self.warned = false;
        let Some((_, asked)) = &mut self.asked else {
            return;
        };
        *asked = Asked::Dropped;
        // La page affichée s'est peut-être déjà fermée.
        if let Some(tab) = self.active().filter(|t| t.life != Life::Live) {
            self.activate(tab.id, fx);
        }
    }

    fn close(&mut self, id: TabId, fx: &mut Vec<Effect>) {
        // Fermé pour lui-même : il ne reviendra pas quand AERO reste ouvert.
        self.asked = self.asked.filter(|(tab, _)| *tab != id);
        let Some(tab) = self.tab_mut(id) else { return };
        if tab.life == Life::Live {
            // Un second clic force la fermeture d'une page qui ne répond pas.
            fx.push(Effect::Close {
                tab: id,
                force: std::mem::replace(&mut tab.closing, true),
            });
        } else {
            self.remove(id, fx);
        }
    }

    /// Voisin à activer si `id` disparaît : celui de droite, sinon celui de gauche. Un favori n'a
    /// pas de voisin : on revient à l'onglet d'où l'on venait.
    fn neighbour(&self, id: TabId) -> Option<TabId> {
        let space = self.space();
        if space.kept(id).is_some() {
            let usable = |t: &&Tab| t.life == Life::Live || space.kept(t.id).is_none();
            let others = space.tabs.iter().filter(|t| t.id != id).filter(usable);
            return others.max_by_key(|t| t.used).map(|t| t.id);
        }
        // Un lien ouvert depuis Gmail ramène à Gmail, si on en vient. Un favori pas encore visité
        // ne se réveille pas pour autant.
        let others = space.tabs.iter().filter(|t| t.id != id && t.used > 0);
        let last = others.max_by_key(|t| t.used).map(|t| t.id);
        if let Some(home) = last.filter(|&t| space.kept(t).is_some()) {
            return Some(home);
        }
        let order = space.order();
        let at = order.iter().position(|&t| t == id)?;
        let next = order.get(at + 1);
        next.or_else(|| at.checked_sub(1).and_then(|i| order.get(i)))
            .copied()
    }

    fn remove(&mut self, id: TabId, fx: &mut Vec<Effect>) {
        let Some(space) = self.spaces.iter().position(|s| s.index(id).is_some()) else {
            return;
        };
        let next = if space == self.current {
            self.neighbour(id)
        } else {
            None
        };
        let index = self.spaces[space].index(id).unwrap_or_default();
        let kept = self.spaces[space].kept(id).is_some();
        let owner = self.spaces[space]
            .favorites
            .iter_mut()
            .find(|f| f.tab == Some(id));
        if let Some(favorite) = owner {
            favorite.tab = None;
        }
        let mut tab = self.spaces[space].tabs.remove(index);
        tab.unload(Life::Cold);
        self.gone = Some(tab.clone());
        // Un favori fermé reste à sa place : un clic le rouvre.
        if tab.page() != Some(Page::NewTab) && !kept {
            let here = &self.spaces[space];
            let before = here.tabs[..index].iter();
            let index = before.filter(|t| here.kept(t.id).is_none()).count();
            self.closed.push(ClosedTab { space, index, tab });
            if self.closed.len() > MAX_CLOSED {
                self.closed.remove(0);
            }
        }
        if self.spaces[space].active == Some(id) {
            self.spaces[space].active = None;
            if space == self.current {
                self.activate_or_open(next, fx);
            }
        }
    }
}

/// Favoris d'un nouveau profil.
fn starters(shop: &str) -> Vec<Favorite> {
    [
        ("YouTube", "https://www.youtube.com/"),
        ("Gmail", "https://mail.google.com/mail/u/0/"),
        ("Figma", "https://www.figma.com/files/"),
        ("Spotify", "https://open.spotify.com/"),
        ("Amazon", shop),
        ("Google Docs", "https://docs.google.com/document/u/0/"),
    ]
    .map(|(title, url)| Favorite::new(title, url))
    .into()
}

/// Adresse tapée pour un favori. Comme à l'ajout, son mot de passe n'est jamais gardé.
fn typed_address(text: &str, fx: &mut Vec<Effect>) -> Option<String> {
    let url = Some(text)
        .filter(|text| is_address(text))
        .and_then(normalize_user_input)
        .filter(|url| is_web(url))
        .map(|url| without_credentials(&url));
    let Some(mut url) = url else {
        fx.push(Effect::Toast("Enter a web address, such as example.com"));
        return None;
    };
    // Chromium écrit toujours la barre qui suit un domaine seul.
    if url.matches('/').count() == 2 && !url.contains(['?', '#']) {
        url.push('/');
    }
    Some(url)
}

fn fallback_title(url: &str) -> String {
    match parse_internal(url) {
        // Chaque réponse porte sa question.
        Some((page, _)) => ai::question(url).unwrap_or_else(|| page.title().into()),
        None => display_parts(url).0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_notifications_of_a_parked_tab_are_ignored() {
        let mut state = State::new(0);
        run(&mut state, Command::OpenInNewTab("https://a.fr/".into()));
        let first = state.active_id().unwrap();
        run(&mut state, Command::OpenInNewTab("https://b.fr/".into()));
        assert_eq!(state.tab(first).unwrap().life, Life::Parked);
        state.update(Event::Loading {
            tab: first,
            loading: true,
            can_back: true,
            can_forward: false,
        });
        state.update(Event::Address {
            tab: first,
            url: "about:blank".into(),
        });
        let tab = state.tab(first).unwrap();
        assert!(!tab.loading && !tab.can_back);
        assert_eq!(tab.url, "https://a.fr/");
    }

    #[test]
    fn warm_limit_follows_the_memory_within_bounds() {
        assert_eq!([0, 2, 6, 8, 64].map(warm_tabs), [2, 2, 5, 7, 10]);
    }

    #[test]
    fn escape_stops_a_load_and_nothing_else() {
        let (mut state, ids) = with_tabs(1);
        assert_eq!(run(&mut state, Command::Stop), []);
        state.update(Event::Loading {
            tab: ids[0],
            loading: true,
            can_back: false,
            can_forward: false,
        });
        assert_eq!(run(&mut state, Command::Stop), [Effect::Stop(ids[0])]);
    }

    #[test]
    fn links_opened_in_a_row_keep_their_order() {
        let (mut state, ids) = with_tabs(2);
        for url in ["https://un.fr/", "https://deux.fr/", "https://trois.fr/"] {
            state.update(Event::OpenedByPage {
                tab: ids[0],
                url: url.into(),
                background: true,
                browser: None,
            });
        }
        let urls: Vec<_> = state.space().tabs[1..4]
            .iter()
            .map(|t| t.url.as_str())
            .collect();
        assert_eq!(
            urls,
            ["https://un.fr/", "https://deux.fr/", "https://trois.fr/"]
        );
        assert_eq!(state.space().index(ids[1]), Some(4));
    }

    fn run(state: &mut State, command: Command) -> Vec<Effect> {
        let fx = state.update(Event::Command(command));
        answered(state, fx)
    }

    fn loaded(state: &mut State, tab: TabId) -> Vec<Effect> {
        let fx = state.update(Event::Loading {
            tab,
            loading: false,
            can_back: false,
            can_forward: false,
        });
        answered(state, fx)
    }

    /// Chaque page qu'on veut décharger répond que rien ne la retient.
    fn answered(state: &mut State, mut fx: Vec<Effect>) -> Vec<Effect> {
        let ask = |e: &Effect| matches!(e, Effect::Probe { leaving: true, .. });
        while let Some(at) = fx.iter().position(ask) {
            if let Effect::Probe { tab, .. } = fx.remove(at) {
                fx.extend(state.update(say(tab, Hold::Free, false, Spot::default())));
            }
        }
        fx
    }

    fn say(tab: TabId, hold: Hold, player: bool, spot: Spot) -> Event {
        let report = Report {
            hold,
            player,
            spot,
            leaving: true,
        };
        Event::Probed { tab, report }
    }

    fn tick(sounding: bool) -> Event {
        Event::Tick {
            tight: false,
            away: false,
            sounding,
        }
    }

    /// Le temps passe pour cet onglet.
    fn pass(state: &mut State, tab: TabId, seconds: i64) {
        let t = state.tab_mut(tab).unwrap();
        for at in [&mut t.left, &mut t.known, &mut t.heard, &mut t.quiet] {
            *at -= if *at == 0 { 0 } else { seconds };
        }
    }

    /// Ouvre `n` onglets chargés et renvoie leurs identifiants.
    fn with_tabs(n: usize) -> (State, Vec<TabId>) {
        let mut state = State::new(WARM_TABS);
        let ids = (0..n)
            .map(|i| {
                run(
                    &mut state,
                    Command::OpenInNewTab(format!("https://site{i}.fr/")),
                );
                let id = state.active_id().unwrap();
                state.update(Event::Address {
                    tab: id,
                    url: format!("https://site{i}.fr/"),
                });
                loaded(&mut state, id);
                id
            })
            .collect();
        (state, ids)
    }

    #[test]
    fn a_private_window_starts_empty_and_remembers_nothing() {
        let (mut state, _) = with_tabs(2);
        run(&mut state, Command::AddFavorite("figma.com".into()));
        run(&mut state, Command::NewSpace);
        run(&mut state, Command::AddFavorite("a.fr".into()));
        state.downloads.push(Download {
            id: 1,
            url: "https://a.fr/x.pdf".into(),
            path: "C:\\x.pdf".into(),
            received: 1,
            total: 1,
            speed: 0,
            state: Fetch::Done,
        });
        let mut state = {
            let mut fresh = State::new(WARM_TABS);
            fresh.options.finder = Finder::Aero;
            assert!(fresh.restore(&state.session()) && !fresh.downloads.is_empty());
            fresh.go_private();
            assert!(fresh.downloads.is_empty());
            fresh
        };
        assert_eq!((state.spaces.len(), state.all_tabs().count()), (1, 0));
        let shown = |s: &State| {
            s.space()
                .favorites
                .iter()
                .any(|f| host_of(&f.url) == "a.fr" && f.tab.is_none())
        };
        assert!(shown(&state) && state.dark() && state.options.finder == Finder::Engine);

        run(
            &mut state,
            Command::OpenInNewTab("https://secret.fr/".into()),
        );
        let tab = state.active_id().unwrap();
        state.update(Event::Address {
            tab,
            url: "https://secret.fr/page".into(),
        });
        state.update(Event::Title {
            tab,
            title: "Secret".into(),
        });
        assert!(state.history.is_empty() && state.often().is_empty());

        for command in [
            Command::OpenPage(Page::History),
            Command::Navigate("aero://ask/?q=a".into()),
            Command::Assistant(ai::Act::Say("a".into())),
            Command::ToggleAssistant,
            Command::Vault(vault::Act::Save),
            Command::Vault(vault::Act::Strong),
            Command::ToggleFavorite,
            Command::NewSpace,
        ] {
            let reason = state
                .refused(&command)
                .unwrap_or_else(|| panic!("permis : {command:?}"));
            assert!(crate::lang::known(reason).is_some(), "{reason}");
            state.private = false;
            assert_eq!(state.refused(&command), None);
            state.private = true;
        }
        for command in [
            Command::NewTab,
            Command::Navigate("https://a.fr/".into()),
            Command::OpenPage(Page::Downloads),
            Command::Vault(vault::Act::Fill(1)),
        ] {
            assert_eq!(state.refused(&command), None);
        }
    }

    #[test]
    fn a_site_left_alone_is_kept_and_a_risk_is_not() {
        let mut state = State::new(WARM_TABS);
        state.restore_exceptions(None);
        assert_eq!(state.exceptions(), "youtube.com\n");
        state.restore_exceptions(Some(""));
        assert!(state.spared.is_empty());

        run(
            &mut state,
            Command::OpenInNewTab("https://www.a.fr/x".into()),
        );
        let tab = state.active_id();
        let fx = run(&mut state, Command::Protect("a.fr".into(), false));
        assert_eq!(
            fx,
            [
                Effect::Guard,
                Effect::Reload {
                    tab: tab.unwrap(),
                    hard: false
                }
            ]
        );
        assert!(
            state.rules().spares("https://www.a.fr/x") && !state.rules().spares("https://b.fr/")
        );
        let fx = run(&mut state, Command::Risk("https://faux.example/".into()));
        assert!(fx.contains(&Effect::Guard) && state.rules().risks("https://faux.example/y"));

        let mut next = State::new(WARM_TABS);
        next.restore_exceptions(Some(&(state.exceptions() + "\n https://b.fr/ \nB..fr/x\n")));
        assert_eq!(next.exceptions(), "a.fr\n");
        assert!(!next.rules().risks("https://faux.example/y"));
        // Depuis une partie du site, l'interrupteur agit sur tout le site.
        let fx = run(&mut next, Command::Protect("m.a.fr".into(), true));
        assert_eq!(fx[0], Effect::Guard);
        assert_eq!(next.exceptions(), "");
    }

    #[test]
    fn never_exceeds_three_browsers_and_never_parks_the_active_tab() {
        for count in [10, 30, 50] {
            let (mut state, ids) = with_tabs(count);
            assert_eq!(state.live_count(), 3);
            for &id in ids.iter().chain(ids.iter().rev()) {
                let fx = run(&mut state, Command::Activate(id));
                assert!(!fx.contains(&Effect::Park(id)));
                assert_eq!(state.tab(id).unwrap().life, Life::Live);
                assert!(state.live_count() <= 3);
                loaded(&mut state, id);
            }
        }
    }

    #[test]
    fn parks_the_least_recently_used_tab_and_reloads_it_on_return() {
        let (mut state, ids) = with_tabs(3);
        run(&mut state, Command::Activate(ids[0]));
        let fx = run(&mut state, Command::OpenInNewTab("https://neuf.fr/".into()));
        assert!(fx.contains(&Effect::Park(ids[1])), "{fx:?}");
        assert_eq!(state.tab(ids[1]).unwrap().life, Life::Parked);
        let fx = run(&mut state, Command::Activate(ids[1]));
        assert!(fx.contains(&Effect::Create {
            tab: ids[1],
            url: "https://site1.fr/".into()
        }));
    }

    #[test]
    fn gliding_unloads_a_tab_after_a_minute_unless_its_page_is_held() {
        let (mut state, ids) = with_tabs(3);
        let rest = |state: &mut State| {
            ids.iter()
                .for_each(|&id| state.tab_mut(id).unwrap().left -= 61);
        };
        let tick = |away| Event::Tick {
            tight: false,
            away,
            sounding: false,
        };
        let probe = |tab| Effect::Probe { tab, leaving: true };
        let probed = |tab, held| {
            let hold = if held { Hold::Typed } else { Hold::Free };
            let report = Report {
                hold,
                leaving: true,
                ..Report::default()
            };
            Event::Probed { tab, report }
        };
        rest(&mut state);
        assert_eq!(state.update(tick(true)), [], "en croisière, ils restent");

        let fx = run(&mut state, Command::ToggleFlight);
        assert!(fx.contains(&Effect::FlightChanged) && fx.contains(&Effect::SavePrefs));
        assert!(!state.spare());
        rest(&mut state);
        assert_eq!(state.update(tick(false)), [probe(ids[0]), probe(ids[1])]);
        assert_eq!(state.update(probed(ids[0], true)), []);
        assert_eq!(state.update(probed(ids[1], false)), [Effect::Park(ids[1])]);
        assert_eq!(state.live_count(), 2);
        assert_eq!(
            state.update(tick(false)),
            [],
            "on la laisse tranquille un moment"
        );

        rest(&mut state);
        assert!(state.update(tick(true)).contains(&probe(ids[2])), "réduite");
        run(&mut state, Command::Activate(ids[0]));
        assert_eq!(
            state.update(probed(ids[0], false)),
            [],
            "revenue entre-temps"
        );
    }

    #[test]
    fn the_icon_of_a_known_site_shows_at_once_and_is_drawn_once() {
        let (mut state, ids) = with_tabs(2);
        let icon = |id| {
            Some(Rc::new(Favicon {
                id,
                width: 1,
                height: 1,
                bgra: vec![7; 4],
                tint: None,
                png: Vec::new(),
            }))
        };
        let shown = |state: &State, tab| state.tab(tab).unwrap().favicon.as_ref().map(|i| i.id);
        state.update(Event::IconDue(ids[0]));
        assert!(state.tab(ids[0]).unwrap().busy());
        for id in [1, 2] {
            state.update(Event::Icon {
                tab: ids[0],
                icon: icon(id),
            });
        }
        assert!(!state.tab(ids[0]).unwrap().busy());
        state.update(Event::Address {
            tab: ids[1],
            url: "https://site0.fr/page".into(),
        });
        assert_eq!(
            (shown(&state, ids[0]), shown(&state, ids[1])),
            (Some(1), Some(1))
        );
        state.update(Event::Address {
            tab: ids[1],
            url: "https://ailleurs.fr/".into(),
        });
        assert_eq!(shown(&state, ids[1]), None);
    }

    #[test]
    fn a_burst_of_background_links_stays_within_the_limit() {
        let (mut state, ids) = with_tabs(1);
        let open = |state: &mut State| {
            state.update(Event::OpenedByPage {
                tab: ids[0],
                url: "https://lien.fr/".into(),
                background: true,
                browser: None,
            })
        };
        for _ in 0..8 {
            open(&mut state);
            assert!(state.live_count() <= 3);
        }
        assert_eq!(state.active_id(), Some(ids[0]));
        assert_eq!(state.space().tabs.len(), 9);
        // Un onglet en chargement est protégé tant qu'un autre candidat existe.
        let waiting = state
            .space()
            .tabs
            .iter()
            .find(|t| t.life == Life::Cold)
            .unwrap()
            .id;
        let busy: Vec<TabId> = state.warm().iter().map(|t| t.2).collect();
        loaded(&mut state, busy[1]);
        let fx = run(&mut state, Command::Activate(waiting));
        assert!(
            fx.contains(&Effect::Park(busy[1])) && !fx.contains(&Effect::Park(busy[0])),
            "{fx:?}"
        );
    }

    #[test]
    fn closing_selects_right_then_left_then_opens_a_new_tab() {
        let (mut state, ids) = with_tabs(3);
        run(&mut state, Command::Activate(ids[1]));
        assert!(
            run(&mut state, Command::CloseActive).contains(&Effect::Close {
                tab: ids[1],
                force: false
            })
        );
        assert!(
            state.tab(ids[1]).is_some(),
            "l'onglet attend l'accord de la page"
        );
        state.update(Event::Closed(ids[1]));
        assert_eq!(state.active_id(), Some(ids[2]));
        state.update(Event::Closed(ids[2]));
        assert_eq!(state.active_id(), Some(ids[0]));
        state.update(Event::Closed(ids[0]));
        assert_eq!(state.space().tabs.len(), 1);
        assert_eq!(state.active().unwrap().page(), Some(Page::NewTab));

        run(&mut state, Command::ReopenClosed);
        assert_eq!(state.active().unwrap().url, "https://site0.fr/");
    }

    #[test]
    fn a_second_close_forces_unless_the_page_is_asking() {
        let (mut state, ids) = with_tabs(1);
        let close = |force| vec![Effect::Close { tab: ids[0], force }];
        assert_eq!(run(&mut state, Command::CloseActive), close(false));
        assert_eq!(run(&mut state, Command::CloseActive), close(true));
        state.update(Event::UnloadPrompt(Some(ids[0])));
        assert_eq!(run(&mut state, Command::CloseActive), close(false));
        // Question retirée avant d'avoir été affichée.
        state.update(Event::Stays(ids[0]));
        assert_eq!(run(&mut state, Command::CloseActive), close(false));
    }

    #[test]
    fn window_close_asks_the_page_then_closes_everything() {
        let (mut state, ids) = with_tabs(2);
        assert_eq!(
            run(&mut state, Command::Quit),
            vec![Effect::Close {
                tab: ids[1],
                force: false
            }]
        );
        // Refus de la page : l'utilisateur continue, puis ferme un seul onglet.
        run(&mut state, Command::Activate(ids[0]));
        assert!(
            !state
                .update(Event::Closed(ids[0]))
                .contains(&Effect::CloseAll)
        );

        run(&mut state, Command::Quit);
        assert_eq!(state.update(Event::Closed(ids[1])), vec![Effect::CloseAll]);
        assert_eq!(run(&mut state, Command::Quit), vec![Effect::CloseAll]);
    }

    #[test]
    fn window_close_asks_every_live_page_and_loses_nothing_if_one_refuses() {
        let (mut state, ids) = with_tabs(3);
        let ask = |tab| vec![Effect::Close { tab, force: false }];
        assert_eq!(run(&mut state, Command::Quit), ask(ids[2]));
        assert_eq!(state.update(Event::Closed(ids[2])), ask(ids[1]));
        // Un brouillon attend dans un onglet masqué : sa page passe devant, sous la question.
        let fx = state.update(Event::UnloadPrompt(Some(ids[1])));
        assert!(fx.contains(&Effect::Show(ids[1])));
        // « Annuler » : l'onglet déjà fermé garde sa place et se rechargera.
        state.update(Event::Stays(ids[1]));
        assert_eq!(state.space().tabs.len(), 3);
        assert_eq!(state.tab(ids[2]).unwrap().life, Life::Parked);
        assert_eq!(run(&mut state, Command::Quit), ask(ids[1]));
        assert_eq!(state.update(Event::Closed(ids[1])), ask(ids[0]));
        assert_eq!(state.update(Event::Closed(ids[0])), vec![Effect::CloseAll]);
    }

    #[test]
    fn a_page_that_stayed_no_longer_closes_aero() {
        let (mut state, ids) = with_tabs(2);
        run(&mut state, Command::Quit);
        state.update(Event::UnloadPrompt(Some(ids[1])));
        state.update(Event::Stays(ids[1]));
        // Bien plus tard, la page se ferme d'elle-même : l'autre onglet n'est pas concerné.
        let fx = state.update(Event::Closed(ids[1]));
        assert!(!fx.iter().any(|e| matches!(e, Effect::Close { .. })));
        assert!(state.tab(ids[1]).is_none() && state.tab(ids[0]).is_some());
    }

    #[test]
    fn a_page_that_stayed_then_left_the_screen_may_close_itself() {
        let (mut state, ids) = with_tabs(2);
        run(&mut state, Command::Quit);
        state.update(Event::UnloadPrompt(Some(ids[1])));
        run(&mut state, Command::Activate(ids[0]));
        state.update(Event::Stays(ids[1]));
        state.update(Event::Closed(ids[1]));
        assert!(state.tab(ids[1]).is_none());
    }

    #[test]
    fn a_tab_closed_by_hand_after_staying_does_not_come_back() {
        let (mut state, ids) = with_tabs(2);
        run(&mut state, Command::Quit);
        state.update(Event::UnloadPrompt(Some(ids[1])));
        run(&mut state, Command::CloseActive);
        state.update(Event::UnloadPrompt(Some(ids[1])));
        state.update(Event::Closed(ids[1]));
        assert!(state.tab(ids[1]).is_none());
    }

    #[test]
    fn the_question_of_a_hidden_tab_shows_its_page() {
        let (mut state, ids) = with_tabs(3);
        run(&mut state, Command::CloseTab(ids[1]));
        let fx = state.update(Event::UnloadPrompt(Some(ids[1])));
        assert!(fx.contains(&Effect::Show(ids[1])));
    }

    #[test]
    fn a_hurried_second_click_on_close_still_asks_the_other_pages() {
        let (mut state, ids) = with_tabs(3);
        let ask = |tab, force| vec![Effect::Close { tab, force }];
        assert_eq!(run(&mut state, Command::Quit), ask(ids[2], false));
        assert_eq!(run(&mut state, Command::Quit), ask(ids[2], true));
        assert_eq!(state.update(Event::Closed(ids[2])), ask(ids[1], false));
        assert_eq!(run(&mut state, Command::Quit), ask(ids[1], true));
        assert_eq!(state.update(Event::Closed(ids[1])), ask(ids[0], false));
    }

    #[test]
    fn using_aero_again_cancels_its_closing_without_losing_a_tab() {
        for resume in [
            Event::Relaunched(None),
            Event::Command(Command::CycleSidebar),
        ] {
            let (mut state, ids) = with_tabs(3);
            run(&mut state, Command::Quit);
            state.update(Event::Closed(ids[2]));
            // La page affichée est fermée, la suivante n'a pas encore répondu.
            state.update(resume);
            assert_eq!(state.active().unwrap().life, Life::Live);
            let fx = state.update(Event::Closed(ids[1]));
            assert!(!fx.contains(&Effect::CloseAll));
            assert_eq!(state.space().tabs.len(), 3);
        }
    }

    #[test]
    fn a_tab_parked_by_the_window_close_is_asked_again_later() {
        let (mut state, ids) = with_tabs(2);
        run(&mut state, Command::CloseActive);
        run(&mut state, Command::Quit);
        state.update(Event::Closed(ids[1]));
        state.update(Event::UnloadPrompt(Some(ids[0])));
        run(&mut state, Command::Activate(ids[1]));
        let ask = Effect::Close {
            tab: ids[1],
            force: false,
        };
        assert_eq!(run(&mut state, Command::CloseActive), vec![ask]);
    }

    #[test]
    fn staying_on_a_page_brings_its_address_back() {
        let (mut state, ids) = with_tabs(1);
        run(&mut state, Command::Navigate("https://ailleurs.fr/".into()));
        assert_eq!(state.active().unwrap().shown_url(), "https://ailleurs.fr/");
        state.update(Event::UnloadPrompt(Some(ids[0])));
        assert_eq!(state.active().unwrap().shown_url(), "https://site0.fr/");
    }

    #[test]
    fn reloading_a_failed_page_keeps_the_address_typed_since() {
        let (mut state, ids) = with_tabs(1);
        state.update(Event::LoadFailed {
            tab: ids[0],
            code: -105,
            url: "https://faute.fr/".into(),
        });
        run(&mut state, Command::Navigate("https://juste.fr/".into()));
        assert!(run(&mut state, Command::Reload { hard: false }).is_empty());
        assert_eq!(state.active().unwrap().shown_url(), "https://juste.fr/");
    }

    #[test]
    fn no_padlock_before_the_site_answers() {
        let mut state = State::new(WARM_TABS);
        run(
            &mut state,
            Command::OpenInNewTab("https://site.fr/fichier.zip".into()),
        );
        let id = state.active_id().unwrap();
        // Téléchargement refusé ou arrêt demandé : le chargement finit sans réponse du site.
        loaded(&mut state, id);
        assert_eq!(state.active().unwrap().trust(), Trust::Unknown);
        state.update(Event::Address {
            tab: id,
            url: "https://site.fr/".into(),
        });
        assert_eq!(state.active().unwrap().trust(), Trust::Secure);
    }

    #[test]
    fn the_page_just_left_is_parked_last() {
        let (mut state, ids) = with_tabs(1);
        for url in ["https://un.fr/", "https://deux.fr/"] {
            state.update(Event::OpenedByPage {
                tab: ids[0],
                url: url.into(),
                background: true,
                browser: None,
            });
        }
        let fx = run(&mut state, Command::NewTab);
        assert!(!fx.contains(&Effect::Park(ids[0])), "{fx:?}");
        assert_eq!(state.live_count(), 3);
    }

    #[test]
    fn going_back_to_a_refused_certificate_still_says_so() {
        let (mut state, ids) = with_tabs(1);
        for url in [
            "https://ailleurs.fr/".to_string(),
            error_page_url(-201, "https://expire.fr/"),
        ] {
            state.update(Event::Address { tab: ids[0], url });
        }
        assert_eq!(state.active().unwrap().trust(), Trust::Refused);
    }

    #[test]
    fn choosing_to_stay_cancels_the_window_close() {
        let (mut state, ids) = with_tabs(2);
        let ask = vec![Effect::Close {
            tab: ids[1],
            force: false,
        }];
        assert_eq!(run(&mut state, Command::Quit), ask);
        state.update(Event::UnloadPrompt(Some(ids[1])));
        // « Annuler » : ni un autre onglet qui se ferme seul, ni un second essai ne force.
        state.update(Event::Stays(ids[1]));
        assert!(
            !state
                .update(Event::Closed(ids[0]))
                .contains(&Effect::CloseAll)
        );
        assert_eq!(run(&mut state, Command::Quit), ask);
        // Une page qui n'a rien demandé ne répond plus : le second essai la force.
        let force = Effect::Close {
            tab: ids[1],
            force: true,
        };
        assert_eq!(run(&mut state, Command::Quit), vec![force]);
    }

    #[test]
    fn a_tab_already_closing_is_still_asked_before_aero_closes() {
        let (mut state, ids) = with_tabs(2);
        let ask = |tab| vec![Effect::Close { tab, force: false }];
        // Croix d'un onglet masqué, puis celle d'AERO avant que sa page réponde.
        run(&mut state, Command::CloseTab(ids[0]));
        assert_eq!(run(&mut state, Command::Quit), ask(ids[0]));
        assert_eq!(state.update(Event::Closed(ids[0])), ask(ids[1]));
        assert_eq!(state.update(Event::Closed(ids[1])), vec![Effect::CloseAll]);
    }

    #[test]
    fn cancelling_keeps_aero_open_even_after_a_second_close() {
        let (mut state, ids) = with_tabs(2);
        run(&mut state, Command::Quit);
        state.update(Event::UnloadPrompt(Some(ids[1])));
        // Fermeture redemandée depuis la barre des tâches, sous la question.
        run(&mut state, Command::Quit);
        state.update(Event::Stays(ids[1]));
        // Bien plus tard, la page se ferme d'elle-même.
        let fx = state.update(Event::Closed(ids[1]));
        assert!(
            !fx.iter().any(|e| matches!(e, Effect::Close { .. })),
            "{fx:?}"
        );
        assert!(state.tab(ids[1]).is_none() && state.tab(ids[0]).is_some());
    }

    #[test]
    fn a_page_cannot_display_an_address_that_did_not_answer() {
        let (mut state, ids) = with_tabs(1);
        let open = |state: &mut State, url: &str, background| {
            state.update(Event::OpenedByPage {
                tab: ids[0],
                url: url.into(),
                background,
                browser: Some(7),
            })
        };
        open(&mut state, "https://banque.fr/", false);
        let tab = state.active().unwrap();
        assert_eq!(
            (tab.shown_url(), tab.trust()),
            ("about:blank", Trust::Unknown)
        );
        let id = tab.id;
        // Navigation annulée par la page d'origine : l'adresse n'apparaît toujours pas.
        loaded(&mut state, id);
        assert_eq!(state.active().unwrap().shown_url(), "about:blank");
        state.update(Event::Address {
            tab: id,
            url: "https://banque.fr/".into(),
        });
        let tab = state.active().unwrap();
        assert_eq!(
            (tab.shown_url(), tab.trust()),
            ("https://banque.fr/", Trust::Secure)
        );

        // Sans navigateur, l'onglet n'est plus accessible à la page : il garde l'adresse demandée,
        // sauf si Chromium l'aurait refusée.
        for url in ["https://a.fr/", "https://b.fr/", "https://c.fr/", "data:,x"] {
            open(&mut state, url, true);
        }
        let cold = |state: &State| -> Vec<String> {
            let tabs = &state.space().tabs;
            let cold = tabs.iter().filter(|t| t.life == Life::Cold);
            cold.map(|t| t.url.clone()).collect()
        };
        assert_eq!(cold(&state), ["https://c.fr/", "about:blank"]);
    }

    #[test]
    fn the_padlock_waits_for_the_answer_of_the_site() {
        let (mut state, ids) = with_tabs(1);
        let trust = |state: &State| state.active().unwrap().trust();
        assert_eq!(trust(&state), Trust::Secure);
        run(&mut state, Command::Navigate("https://autre.fr/".into()));
        assert_eq!(trust(&state), Trust::Unknown);
        for (code, expected) in [(-102, Trust::Unknown), (-202, Trust::Refused)] {
            let url = "https://autre.fr/".to_string();
            let tab = ids[0];
            state.update(Event::LoadFailed { tab, code, url });
            assert_eq!(trust(&state), expected);
        }
        let url = "http://autre.fr/".to_string();
        state.update(Event::Address { tab: ids[0], url });
        assert_eq!(trust(&state), Trust::Plain);
    }

    #[test]
    fn closing_to_the_right_spares_pinned_tabs() {
        let (mut state, ids) = with_tabs(3);
        run(&mut state, Command::TogglePin(ids[0]));
        run(&mut state, Command::TogglePin(ids[1]));
        assert_eq!(
            run(&mut state, Command::CloseRight(ids[0])),
            vec![Effect::Close {
                tab: ids[2],
                force: false
            }]
        );
    }

    #[test]
    fn a_requested_address_survives_parking_and_closing() {
        let (mut state, ids) = with_tabs(1);
        run(&mut state, Command::Navigate("https://lent.fr/".into()));
        for i in 0..3 {
            run(
                &mut state,
                Command::OpenInNewTab(format!("https://{i}.fr/")),
            );
        }
        let tab = state.tab(ids[0]).unwrap();
        assert_eq!(
            (tab.life, tab.url.as_str()),
            (Life::Parked, "https://lent.fr/")
        );
        run(&mut state, Command::NewTab);
        let id = state.active_id().unwrap();
        assert!(state.active().unwrap().is_blank());
        run(&mut state, Command::Navigate("https://aussi.fr/".into()));
        assert!(
            !state.active().unwrap().is_blank(),
            "la page prend le clavier"
        );
        state.update(Event::Closed(id));
        run(&mut state, Command::ReopenClosed);
        assert_eq!(state.active().unwrap().url, "https://aussi.fr/");
    }

    #[test]
    fn an_internal_page_already_open_is_refreshed() {
        let (mut state, ids) = with_tabs(1);
        run(&mut state, Command::OpenPage(Page::History));
        let page = state.active_id().unwrap();
        run(&mut state, Command::Activate(ids[0]));
        assert!(
            run(&mut state, Command::OpenPage(Page::History)).contains(&Effect::Reload {
                tab: page,
                hard: false
            })
        );
        assert_eq!(state.active_id(), Some(page));
    }

    #[test]
    fn the_language_changes_at_once_and_names_the_pages_of_aero() {
        let (mut state, _) = with_tabs(1);
        run(&mut state, Command::OpenPage(Page::History));
        let tab = state.active_id().unwrap();
        let options = Options {
            language: Language::French,
            ..state.options
        };
        let fx = run(&mut state, Command::SetOptions(options));
        assert!(fx.contains(&Effect::LanguageChanged) && fx.contains(&Effect::SavePrefs));
        assert!(!run(&mut state, Command::SetOptions(options)).contains(&Effect::LanguageChanged));

        // Le titre annoncé par la page change avec la langue : l'onglet garde celui du code.
        crate::lang::choose(options.language, false);
        let title = "Historique".to_string();
        state.update(Event::Title { tab, title });
        let shown = state.tab(tab).unwrap();
        assert_eq!((&*shown.title, shown.name()), ("History", "Historique"));
        run(&mut state, Command::NewSpace);
        assert_eq!(state.space().name, "Espace 2");
    }

    #[test]
    fn an_answer_is_named_by_its_question() {
        let (mut state, _) = with_tabs(1);
        for (url, name) in [
            ("aero://ask/?q=%C3%A9cran+27", "écran 27"),
            ("aero://ask/", "Answer"),
        ] {
            run(&mut state, Command::OpenInNewTab(url.into()));
            let tab = state.active_id().unwrap();
            assert_eq!(state.tab(tab).unwrap().title, name);
            let title = "Réponse".to_string();
            state.update(Event::Title { tab, title });
            assert_eq!(state.tab(tab).unwrap().title, name);
        }
    }

    #[test]
    fn history_keeps_titles_but_not_endless_addresses() {
        let (mut state, ids) = with_tabs(1);
        let tab = ids[0];
        let go = |state: &mut State, url: String| state.update(Event::Address { tab, url });
        go(&mut state, "https://a.fr/guide".into());
        let title = "Guide".to_string();
        state.update(Event::Title { tab, title });
        go(&mut state, "https://a.fr/guide#suite".into());
        assert_eq!(state.history[0].title, "Guide");
        state.history[0].at -= SETTLED + 1;
        let title = "(1) Guide".to_string();
        state.update(Event::Title { tab, title });
        assert_eq!(state.history[0].title, "Guide");
        assert_eq!(state.tab(tab).unwrap().title, "(1) Guide");
        let known = state.history.len();
        go(
            &mut state,
            format!("https://a.fr/{}", "a".repeat(MAX_HISTORY_URL)),
        );
        assert_eq!(state.history.len(), known);
    }

    #[test]
    fn a_crashed_page_offers_to_retry_once() {
        let (mut state, ids) = with_tabs(1);
        let before = state.active().unwrap().url.clone();
        let crash = || Event::LoadFailed {
            tab: ids[0],
            code: CRASHED,
            url: String::new(),
        };
        assert_eq!(
            state.update(crash()),
            vec![Effect::Load {
                tab: ids[0],
                url: error_page_url(CRASHED, &before)
            }]
        );
        assert_eq!(state.active().unwrap().url, before);
        assert!(state.update(crash()).is_empty(), "pas de boucle");
    }

    #[test]
    fn a_failed_page_keeps_its_address_and_retries_it() {
        let (mut state, ids) = with_tabs(1);
        let failed = "https://introuvable.example/";
        let fx = state.update(Event::LoadFailed {
            tab: ids[0],
            code: -105,
            url: failed.into(),
        });
        let Effect::Load { url, .. } = &fx[0] else {
            panic!("{fx:?}")
        };
        state.update(Event::Address {
            tab: ids[0],
            url: url.clone(),
        });
        let tab = state.active().unwrap();
        assert!(tab.failed && tab.url == failed && tab.favicon.is_none());
        assert_eq!(
            run(&mut state, Command::Reload { hard: false }),
            vec![Effect::Reload {
                tab: ids[0],
                hard: false
            }]
        );
        assert!(
            run(&mut state, Command::Reload { hard: false }).is_empty(),
            "un essai en cours n'est pas interrompu"
        );
        assert!(!state.can_favorite());
        assert!(
            state.history.iter().all(|v| v.url != failed),
            "un échec n'entre pas dans l'historique"
        );
        // Résultat d'un formulaire : le redemander exige une nouvelle visite de l'adresse.
        state.update(Event::LoadFailed {
            tab: ids[0],
            code: -400,
            url: failed.into(),
        });
        assert_eq!(
            run(&mut state, Command::Reload { hard: false }),
            vec![Effect::Load {
                tab: ids[0],
                url: failed.into()
            }]
        );
    }

    #[test]
    fn list_order_puts_pinned_first_and_folds_groups_around_the_active_tab() {
        let mut state = State::new(WARM_TABS);
        state.seed_demo();
        let titles = |state: &State| -> Vec<String> {
            let space = state.space();
            space
                .rows()
                .iter()
                .map(|row| match row {
                    ListRow::Tab(id) => state.tab(*id).unwrap().title.clone(),
                    ListRow::Group(id) => format!(
                        "[{}]",
                        space.groups.iter().find(|g| g.id == *id).unwrap().name
                    ),
                })
                .collect()
        };
        assert_eq!(
            titles(&state)[..4],
            [
                "AERO",
                "[Research]",
                "Calm software",
                "Rust 2026 · What’s new"
            ]
        );
        // Ctrl+chiffre compte les favoris d'abord.
        let favorites = state.space().favorites.len();
        run(&mut state, Command::ActivateIndex(favorites + 1));
        assert_eq!(state.active().unwrap().title, "Calm software");
        let group = state.space().groups[0].id;
        run(&mut state, Command::ToggleGroup(group));
        assert_eq!(
            titles(&state)[..4],
            ["AERO", "[Research]", "Calm software", "Linear — Roadmap"]
        );
        run(&mut state, Command::ActivateLast);
        assert_eq!(state.active().unwrap().title, "Are.na — References");
        run(&mut state, Command::Cycle { back: false });
        assert_eq!(state.active().unwrap().title, "AERO");
    }

    #[test]
    fn spaces_keep_their_own_tabs() {
        let (mut state, ids) = with_tabs(2);
        run(&mut state, Command::NewSpace);
        assert_eq!((state.current, state.space().name.as_str()), (1, "Space 2"));
        assert_eq!(state.active().unwrap().page(), Some(Page::NewTab));
        run(&mut state, Command::SelectSpace(0));
        assert_eq!(state.active_id(), Some(ids[1]));
        run(&mut state, Command::MoveToSpace(ids[1], 1));
        assert_eq!(state.active_id(), Some(ids[0]));
        assert_eq!(state.spaces[1].tabs.len(), 2);
        assert!(state.live_count() <= 3);
    }

    #[test]
    fn favorites_toggle_on_the_page_address() {
        let (mut state, _) = with_tabs(1);
        let before = state.space().favorites.len();
        assert_eq!(
            run(&mut state, Command::ToggleFavorite),
            vec![Effect::Toast("Added to favourites")]
        );
        assert!(state.favored() && state.space().rows().is_empty());
        run(&mut state, Command::ToggleFavorite);
        assert_eq!(state.space().favorites.len(), before);
        assert!(!state.favored() && state.space().rows().len() == 1);
    }

    #[test]
    fn a_favorite_owns_one_tab_and_outlives_it() {
        let (mut state, ids) = with_tabs(1);
        run(&mut state, Command::NewTab);
        let blank = state.active_id().unwrap();
        let fx = run(&mut state, Command::OpenFavorite(0));
        let tab = state.active_id().unwrap();
        // Le nouvel onglet d'où l'on part se referme : il n'a servi qu'à choisir.
        assert!(fx.contains(&Effect::Close {
            tab: blank,
            force: false
        }));
        state.update(Event::Closed(blank));
        assert_eq!(state.space().rows(), [ListRow::Tab(ids[0])]);

        run(&mut state, Command::Activate(ids[0]));
        let fx = run(&mut state, Command::OpenFavorite(0));
        assert_eq!(state.active_id(), Some(tab), "un seul onglet par favori");
        assert!(!fx.iter().any(|e| matches!(e, Effect::Create { .. })));

        // Rester sur le site y reste ; un autre site s'ouvre à côté.
        run(
            &mut state,
            Command::Navigate("https://www.youtube.com/watch?v=a".into()),
        );
        assert_eq!(state.active_id(), Some(tab));
        run(&mut state, Command::Navigate("https://ailleurs.fr/".into()));
        let other = state.active_id().unwrap();
        assert!(other != tab && state.space().rows().len() == 2);

        // Ctrl+Tab passe par lui, et fermer son onglet garde sa tuile.
        run(&mut state, Command::Cycle { back: false });
        assert_eq!(state.active_id(), Some(tab));
        run(&mut state, Command::CloseActive);
        state.update(Event::Closed(tab));
        assert_eq!(state.active_id(), Some(other), "l'onglet d'où l'on venait");
        assert_eq!(
            (
                state.space().favorites.len(),
                state.space().favorites[0].tab
            ),
            (6, None)
        );
        run(&mut state, Command::ReopenClosed);
        assert_ne!(state.active().unwrap().url, "https://www.youtube.com/");

        // Envoyé ailleurs, il emmène son onglet.
        run(&mut state, Command::NewSpace);
        run(&mut state, Command::SelectSpace(0));
        run(&mut state, Command::OpenFavorite(1));
        let gmail = state.active_id().unwrap();
        let url = state.space().favorites[1].url.clone();
        run(&mut state, Command::SendFavorite(url, 1));
        assert!(state.space().index(gmail).is_none() && state.active_id().is_some());
        assert_eq!(state.spaces[1].kept(gmail), Some(0));
    }

    #[test]
    fn the_grid_stops_at_twelve_and_no_tab_is_lost() {
        let (mut state, ids) = with_tabs(8);
        for &id in &ids {
            run(&mut state, Command::FavoriteTab(id));
        }
        assert_eq!(state.space().favorites.len(), VISIBLE_FAVORITES);
        assert_eq!(state.space().rows().len(), 2);
        // Un favori d'une ancienne session, au-delà de la grille : son onglet va dans la liste.
        let extra = Favorite::new("Treize", "https://treize.fr/");
        state.spaces[0].favorites.push(extra);
        run(&mut state, Command::OpenFavorite(VISIBLE_FAVORITES));
        assert_eq!(state.space().rows().len(), 3);
    }

    #[test]
    fn a_song_outlives_the_limit_and_a_pause_between_songs_is_not_its_end() {
        let (mut state, ids) = with_tabs(1);
        run(&mut state, Command::OpenFavorite(0));
        let tab = state.active_id().unwrap();
        loaded(&mut state, tab);
        state.update(Event::Heard(tab));
        // Bien d'autres onglets que la limite n'arrêtent pas la musique.
        for i in 0..5 {
            run(
                &mut state,
                Command::OpenInNewTab(format!("https://autre{i}.fr/")),
            );
            let id = state.active_id().unwrap();
            loaded(&mut state, id);
        }
        assert_eq!(state.tab(tab).unwrap().life, Life::Live);
        assert_eq!(state.tab(ids[0]).unwrap().life, Life::Parked);

        let (none, song) = (Spot::default(), "https://www.youtube.com/watch?v=a");
        let ask = [Effect::Probe {
            tab,
            leaving: false,
        }];
        pass(&mut state, tab, 4 * SILENCE);
        assert_eq!(state.update(tick(true)), [], "elle joue");
        pass(&mut state, tab, SILENCE);
        assert_eq!(state.update(tick(true)), ask);
        assert_eq!(state.update(say(tab, Hold::Playing, true, none)), []);
        pass(&mut state, tab, SILENCE);
        assert_eq!(state.update(tick(false)), ask, "plus rien ne s'entend");
        // Le blanc entre deux morceaux : la limite ne la choisit pas non plus.
        assert_eq!(state.update(say(tab, Hold::Free, true, none)), []);
        assert_eq!(state.update(tick(false)), []);
        let new = "https://encore.fr/".to_string();
        let fx = run(&mut state, Command::OpenInNewTab(new));
        assert!(!fx.contains(&Effect::Park(tab)), "{fx:?}");
        pass(&mut state, tab, SILENCE);
        assert_eq!(state.update(tick(false)), ask);
        // Un second silence : c'est fini, et son délai commence.
        state.warm_limit = MAX_WARM_TABS;
        assert_eq!(state.update(say(tab, Hold::Free, true, none)), []);
        assert_eq!(state.tab(tab).unwrap().hold, Hold::Free);
        assert_eq!(state.update(tick(false)), []);
        // En pause : elle attend plus longtemps, puis revient à la bonne seconde.
        let spot = Spot {
            seconds: 75,
            ..none
        };
        state.tab_mut(tab).unwrap().url = song.to_string();
        assert_eq!(state.update(say(tab, Hold::Paused, true, spot)), []);
        pass(&mut state, tab, 5 * 60);
        assert_eq!(state.update(tick(false)), []);
        pass(&mut state, tab, 25 * 60);
        assert_eq!(
            state.update(tick(false)),
            [Effect::Probe { tab, leaving: true }]
        );
        let fx = state.update(say(tab, Hold::Paused, true, spot));
        assert_eq!(fx, [Effect::Park(tab)]);
        let fx = run(&mut state, Command::OpenFavorite(0));
        assert_eq!(created(&fx), format!("{song}&t=75s"));
    }

    #[test]
    fn a_sound_without_a_player_lasts_until_windows_hears_nothing() {
        let (mut state, ids) = with_tabs(1);
        let tab = ids[0];
        let silent = || say(tab, Hold::Free, false, Spot::default());
        state.update(Event::Heard(tab));
        run(&mut state, Command::NewTab);
        // Une radio dans un cadre : la page ne la voit pas, et rien ne redit qu'elle joue.
        for _ in 0..3 * 60 {
            pass(&mut state, tab, 60);
            if !state.update(tick(true)).is_empty() {
                assert_eq!(state.update(silent()), []);
            }
        }
        assert_eq!(state.tab(tab).unwrap().hold, Hold::Playing);
        // Un lecteur qu'on voit ailleurs explique ce qu'on entend : elle a une heure.
        run(&mut state, Command::OpenFavorite(0));
        let other = state.active_id().unwrap();
        loaded(&mut state, other);
        state.update(Event::Heard(other));
        state.update(say(other, Hold::Playing, true, Spot::default()));
        state.update(silent());
        assert!(state.tab(tab).unwrap().quiet > 0);
        // Tout se tait : elle part, après son délai.
        for _ in 0..33 {
            pass(&mut state, tab, 60);
            if !state.update(tick(false)).is_empty() {
                state.update(silent());
            }
        }
        assert_eq!(state.tab(tab).unwrap().life, Life::Parked);
    }

    #[test]
    fn a_page_that_would_lose_something_stays_and_another_goes() {
        let mut state = State::new(MAX_WARM_TABS);
        let ids: Vec<TabId> = (0..3)
            .map(|index| {
                run(&mut state, Command::OpenFavorite(index));
                let id = state.active_id().unwrap();
                loaded(&mut state, id);
                id
            })
            .collect();
        let probe = |tab| Effect::Probe { tab, leaving: true };
        let fx = state.update(Event::Command(Command::OpenFavorite(3)));
        assert!(fx.contains(&probe(ids[0])), "{fx:?}");
        // Un envoi est en cours : elle s'y oppose. Deux autres favoris, c'est permis.
        let fx = state.update(say(ids[0], Hold::Typed, false, Spot::default()));
        assert_eq!(fx, []);
        let last = state.active_id().unwrap();
        loaded(&mut state, last);
        let fx = state.update(Event::Command(Command::OpenFavorite(4)));
        assert!(fx.contains(&probe(ids[1])), "{fx:?}");
        // Un texte commencé dans un cadre retient la page, même si elle ne le voit pas.
        state.update(Event::Draft(ids[1]));
        state.update(say(ids[1], Hold::Free, false, Spot::default()));
        let kept = state.tab(ids[1]).unwrap();
        assert_eq!((kept.hold, kept.life), (Hold::Typed, Life::Live));
        // La revoir remet la question à plus tard.
        run(&mut state, Command::Activate(ids[1]));
        assert!(!state.tab(ids[1]).unwrap().draft);
    }

    #[test]
    fn a_page_returns_where_it_was_and_no_other_does() {
        let (mut state, ids) = with_tabs(2);
        let tab = ids[0];
        let spot = Spot {
            scroll: 5000,
            seconds: 600,
            player: 0,
        };
        let sleep = |state: &mut State| {
            state.tab_mut(tab).unwrap().due = true;
            let fx = state.update(say(tab, Hold::Paused, true, spot));
            assert_eq!(fx, [Effect::Park(tab)]);
            run(state, Command::Activate(tab));
        };
        // L'adresse change en route sans changer de page.
        sleep(&mut state);
        for url in ["https://site0.fr/", "https://site0.fr/#a"] {
            let url = url.to_string();
            state.update(Event::Address { tab, url });
        }
        assert_eq!(loaded(&mut state, tab), [Effect::Return { tab, spot }]);
        // Le site demande de se connecter : cette page-là s'ouvre en haut.
        run(&mut state, Command::Activate(ids[1]));
        sleep(&mut state);
        let url = "https://site0.fr/connexion".to_string();
        state.update(Event::Address { tab, url });
        assert_eq!(loaded(&mut state, tab), []);
    }

    #[test]
    fn a_clock_set_back_does_not_keep_pages_in_memory() {
        let (mut state, ids) = with_tabs(1);
        run(&mut state, Command::NewTab);
        pass(&mut state, ids[0], -7200);
        assert_eq!(state.update(tick(false)), []);
        pass(&mut state, ids[0], 30 * 60);
        assert_eq!(state.update(tick(false)).len(), 1);
    }

    #[test]
    fn few_favorites_keep_their_page() {
        let mut state = State::new(MAX_WARM_TABS);
        for index in 0..6 {
            run(&mut state, Command::OpenFavorite(index));
            let id = state.active_id().unwrap();
            loaded(&mut state, id);
        }
        assert_eq!(state.live_count(), 1 + WARM_FAVORITES);
        assert_eq!(state.space().rows(), []);
    }

    #[test]
    fn a_page_answer_is_read_and_a_strange_one_keeps_the_page() {
        let read =
            |value: &str| Report::read(&format!("{{\"result\":{{\"value\": \"{value}\"}}}}"));
        let paused = read("paused 1 640 75");
        assert_eq!((paused.hold, paused.player), (Hold::Paused, true));
        assert_eq!((paused.spot.scroll, paused.spot.seconds), (640, 75));
        assert_eq!(read("free 0 0 0"), Report::default());
        for strange in ["", "{}", "{\"result\":{\"value\":true}}"] {
            assert_eq!(Report::read(strange).hold, Hold::Typed);
        }
    }

    #[test]
    fn a_moved_tab_takes_the_place_and_the_group_of_its_drop() {
        let (mut state, ids) = with_tabs(4);
        let order = |state: &State| state.space().order();
        run(&mut state, Command::NewGroup(ids[1]));
        let group = state.space().groups[0].id;
        run(&mut state, Command::SetGroup(ids[3], Some(group)));
        assert_eq!(order(&state), [ids[0], ids[1], ids[3], ids[2]]);
        // Toute place rendue par `place` remet l'onglet où il était.
        for id in order(&state) {
            let place = state.space().place(id).unwrap();
            run(&mut state, Command::PlaceTab(id, place));
            assert_eq!(order(&state), [ids[0], ids[1], ids[3], ids[2]]);
        }
        let place = Place {
            after: Some(ids[1]),
            pinned: false,
            group: Some(group),
        };
        run(&mut state, Command::PlaceTab(ids[0], place));
        assert_eq!(state.space().members(group), [ids[1], ids[0], ids[3]]);
        run(&mut state, Command::SetGroup(ids[1], None));
        assert_eq!(order(&state), [ids[0], ids[3], ids[1], ids[2]]);
        // Au clavier, l'onglet traverse le groupe puis en sort.
        run(&mut state, Command::Activate(ids[1]));
        run(&mut state, Command::ShiftTab { back: true });
        assert_eq!(state.space().members(group), [ids[0], ids[1], ids[3]]);

        run(
            &mut state,
            Command::Rename(Named::Group(group), "  Voyage ".into()),
        );
        run(&mut state, Command::Rename(Named::Group(group), " ".into()));
        assert_eq!(state.name_of(Named::Group(group)), Some("Voyage"));
        run(&mut state, Command::Ungroup(group));
        assert!(state.space().groups.is_empty() && state.space().tabs.len() == 4);
    }

    #[test]
    fn favorites_are_sorted_renamed_readdressed_and_sent() {
        let (mut state, ids) = with_tabs(2);
        let titles = |state: &State, space: usize| -> Vec<String> {
            let favorites = state.spaces[space].favorites.iter();
            favorites.take(3).map(|f| f.title.clone()).collect()
        };
        let first = || "https://www.youtube.com/".to_string();
        run(&mut state, Command::MoveFavorite(first(), 2));
        assert_eq!(titles(&state, 0), ["Gmail", "Figma", "YouTube"]);
        run(&mut state, Command::MoveFavorite(first(), 0));
        run(
            &mut state,
            Command::Rename(Named::Favorite(0), " Code ".into()),
        );
        run(&mut state, Command::Rename(Named::Favorite(0), "  ".into()));
        assert_eq!(titles(&state, 0), ["Code", "Gmail", "Figma"]);

        // Une recherche, une page interne ou un doublon ne remplacent pas l'adresse.
        for refused in ["deux mots", "aero://history", "www.figma.com/files/", ""] {
            let fx = run(
                &mut state,
                Command::Rename(Named::Address(0), refused.into()),
            );
            let kept = state.space().favorites[0].url == first();
            assert!(kept && matches!(fx[..], [Effect::Toast(_)]), "{refused}");
        }
        let secret = "https://moi:secret@exemple.fr/a".to_string();
        run(&mut state, Command::Rename(Named::Address(0), secret));
        assert_eq!(state.space().favorites[0].url, "https://exemple.fr/a");

        // Un onglet lâché sur la grille y entre une seule fois, à la place visée.
        run(&mut state, Command::DropFavorite(ids[1], 1));
        run(&mut state, Command::DropFavorite(ids[1], 0));
        let same = |f: &&Favorite| f.url == "https://site1.fr/";
        assert_eq!(state.space().favorites.iter().filter(same).count(), 1);
        assert_eq!(state.space().favorites[0].url, "https://site1.fr/");

        run(&mut state, Command::NewSpace);
        run(&mut state, Command::SelectSpace(0));
        let sent = || Command::SendFavorite("https://exemple.fr/a".into(), 1);
        run(&mut state, sent());
        run(&mut state, sent());
        assert_eq!(titles(&state, 1), ["Code"]);
        let sent = |f: &Favorite| f.url == "https://exemple.fr/a";
        assert!(!state.space().favorites.iter().any(sent));
    }

    #[test]
    fn removing_a_space_keeps_its_tabs_and_favorites() {
        let (mut state, ids) = with_tabs(2);
        let favorites = state.space().favorites.len();
        run(&mut state, Command::NewSpace);
        run(&mut state, Command::Navigate("https://neuf.fr/".into()));
        let neuf = state.active_id();
        run(&mut state, Command::RemoveSpace(1));
        assert_eq!((state.spaces.len(), state.current), (1, 0));
        assert_eq!(state.active_id(), neuf);
        assert!(ids.iter().all(|&id| state.space().index(id).is_some()));
        assert_eq!(state.space().favorites.len(), favorites);
        run(&mut state, Command::RemoveSpace(0));
        assert_eq!(state.spaces.len(), 1, "le dernier espace reste");
    }

    #[test]
    fn a_running_download_is_announced_once_and_delays_the_exit() {
        let (mut state, ids) = with_tabs(1);
        let item = |state| Download {
            id: 1,
            url: "https://a.fr/f.zip".into(),
            path: "C:\\t\\f.zip".into(),
            received: 1,
            total: 2,
            speed: 1,
            state,
        };
        let send = |state: &mut State, fetch| {
            let item = item(fetch);
            state.update(Event::Download {
                tab: Some(ids[0]),
                item,
            })
        };
        assert_eq!(send(&mut state, Fetch::Stopped), []);
        let started = [Effect::Toast("Download started")];
        assert_eq!(send(&mut state, Fetch::Running), started);
        assert_eq!(send(&mut state, Fetch::Running), []);
        run(&mut state, Command::ClearDownloads);
        assert_eq!(state.downloads.len(), 1);
        let first = run(&mut state, Command::Quit);
        assert!(matches!(first[..], [Effect::Toast(_)]));
        assert!(matches!(
            run(&mut state, Command::Quit)[..],
            [Effect::Close { .. }]
        ));
        send(&mut state, Fetch::Done);
        run(&mut state, Command::ClearDownloads);
        assert!(state.downloads.is_empty());
    }

    /// `n` favoris dans l'espace affiché.
    fn with_favorites(state: &mut State, n: usize) {
        let favorite = |i| Favorite::new(&format!("F{i}"), &format!("https://fav{i}.fr/"));
        state.spaces[0].favorites = (0..n).map(favorite).collect();
    }

    fn urls(state: &State) -> Vec<&str> {
        let order = state.space().order();
        let url = |id: &TabId| state.tab(*id).unwrap().url.as_str();
        order.iter().map(url).collect()
    }

    fn created(fx: &[Effect]) -> &str {
        for e in fx {
            if let Effect::Create { url, .. } = e {
                return url;
            }
        }
        panic!("{fx:?}")
    }

    #[test]
    fn what_a_favourite_opened_closes_back_to_it() {
        let (mut state, _) = with_tabs(1);
        run(&mut state, Command::OpenFavorite(1));
        let gmail = state.active_id().unwrap();
        loaded(&mut state, gmail);
        state.update(Event::OpenedByPage {
            tab: gmail,
            url: "https://lien.fr/".into(),
            background: false,
            browser: None,
        });
        let link = state.active_id().unwrap();
        assert_ne!(link, gmail);
        state.update(Event::Closed(link));
        assert_eq!(state.active_id(), Some(gmail));
        // La liste vidée, on revient au favori ouvert plutôt qu'à une page neuve.
        let (mut state, ids) = with_tabs(1);
        run(&mut state, Command::OpenFavorite(1));
        let gmail = state.active_id().unwrap();
        run(&mut state, Command::Activate(ids[0]));
        state.update(Event::Closed(ids[0]));
        assert_eq!((state.active_id(), urls(&state).len()), (Some(gmail), 0));
    }

    #[test]
    fn a_favourite_beyond_the_grid_keeps_no_tab() {
        let (mut state, ids) = with_tabs(1);
        with_favorites(&mut state, 13);
        run(&mut state, Command::OpenFavorite(12));
        let tab = state.active_id().unwrap();
        assert_eq!(state.space().order(), [tab, ids[0]]);
        run(&mut state, Command::NewGroup(ids[0]));
        let group = state.space().groups[0].id;
        run(&mut state, Command::SetGroup(tab, Some(group)));
        // Il entre dans la grille : son ancien onglet reste une ligne, et une seule.
        run(
            &mut state,
            Command::RemoveFavorite("https://fav0.fr/".into()),
        );
        assert_eq!(
            (state.space().kept(tab), state.space().ring().len()),
            (None, 2)
        );
        // Un favori poussé hors de la grille rend le sien.
        with_favorites(&mut state, 13);
        run(&mut state, Command::OpenFavorite(11));
        let tab = state.active_id().unwrap();
        assert_eq!(state.space().kept(tab), Some(11));
        run(
            &mut state,
            Command::MoveFavorite("https://fav11.fr/".into(), 12),
        );
        assert_eq!(state.space().favorites[12].tab, None);
        assert!(state.space().order().contains(&tab));
        // L'étoile ne promet pas une tuile qui ne viendra pas.
        let url = state.space().favorites[12].url.clone();
        state.update(Event::Address { tab, url });
        let full = Effect::Toast("Favourites are full: remove one first");
        assert_eq!(run(&mut state, Command::ToggleFavorite), [full]);
    }

    #[test]
    fn a_favourite_that_redirects_keeps_the_addresses_of_its_site() {
        let mut state = State::new(WARM_TABS);
        state.spaces[0].favorites = vec![Favorite::new("Twitter", "https://twitter.com/")];
        run(&mut state, Command::OpenFavorite(0));
        let tab = state.active_id().unwrap();
        let url = "https://x.com/home".to_string();
        state.update(Event::Address { tab, url });
        run(&mut state, Command::Navigate("https://x.com/moi".into()));
        run(&mut state, Command::Navigate("https://twitter.com/".into()));
        assert_eq!((state.active_id(), urls(&state).len()), (Some(tab), 0));
        run(&mut state, Command::Navigate("https://autre.fr/".into()));
        assert_eq!(urls(&state), ["https://autre.fr/"]);
    }

    #[test]
    fn a_closed_tab_comes_back_to_its_row_whatever_favourites_did() {
        let sites = |ids: &[u32]| {
            ids.iter()
                .map(|i| format!("https://site{i}.fr/"))
                .collect::<Vec<_>>()
        };
        let (mut state, ids) = with_tabs(3);
        state.update(Event::Closed(ids[1]));
        run(&mut state, Command::OpenFavorite(0));
        run(&mut state, Command::ReopenClosed);
        assert_eq!(urls(&state), sites(&[0, 1, 2]));
        let favorite = state.space().favorites[0].tab.unwrap();
        let last = *state.space().order().last().unwrap();
        state.update(Event::Closed(last));
        state.update(Event::Closed(favorite));
        run(&mut state, Command::ReopenClosed);
        assert_eq!(urls(&state), sites(&[0, 1, 2]));
    }

    #[test]
    fn a_new_page_does_not_inherit_the_sound_or_the_scroll_of_the_last() {
        let (mut state, ids) = with_tabs(2);
        let tab = ids[0];
        ids.iter().for_each(|&id| drop(loaded(&mut state, id)));
        run(&mut state, Command::Activate(tab));
        state.update(Event::Heard(tab));
        run(&mut state, Command::Activate(ids[1]));
        run(&mut state, Command::Activate(tab));
        // La réponse arrive après le retour, puis on suit un lien.
        let spot = Spot {
            scroll: 900,
            ..Spot::default()
        };
        let report = Report {
            spot,
            leaving: true,
            ..Report::default()
        };
        state.update(Event::Probed { tab, report });
        assert_eq!(state.tab(tab).unwrap().hold, Hold::Playing);
        let url = "https://texte.fr/".to_string();
        state.update(Event::Address { tab, url });
        assert_eq!(loaded(&mut state, tab), []);
        run(&mut state, Command::Activate(ids[1]));
        let report = Report::default();
        state.update(Event::Probed { tab, report });
        assert_eq!(state.tab(tab).unwrap().hold, Hold::Free);
        // Une page rechargée n'a encore rien joué.
        state.update(Event::Heard(tab));
        state.tab_mut(tab).unwrap().unload(Life::Parked);
        assert_eq!(state.tab(tab).unwrap().heard, 0);
    }

    #[test]
    fn the_second_a_video_resumes_at_stays_out_of_its_address() {
        let mut state = State::new(WARM_TABS);
        run(&mut state, Command::OpenFavorite(0));
        let tab = state.active_id().unwrap();
        let url = "https://www.youtube.com/watch?v=a".to_string();
        state.update(Event::Address { tab, url });
        for (seconds, asked) in [(75, "&t=75s"), (640, "&t=640s"), (0, "")] {
            let t = state.tab_mut(tab).unwrap();
            t.unload(Life::Parked);
            t.spot.seconds = seconds;
            let fx = run(&mut state, Command::OpenFavorite(0));
            let url = created(&fx).to_string();
            assert_eq!(url, format!("https://www.youtube.com/watch?v=a{asked}"));
            state.update(Event::Address { tab, url });
        }
        assert_eq!(state.history.len(), 1);
    }

    #[test]
    fn the_last_tab_can_be_a_favourite() {
        let mut state = State::new(WARM_TABS);
        run(&mut state, Command::OpenFavorite(1));
        let last = state.active_id();
        run(&mut state, Command::OpenFavorite(0));
        run(&mut state, Command::ActivateLast);
        assert_eq!(state.active_id(), last);
    }

    /// Joue `minutes` de minuteries (15 s) ; chaque page interrogée répond `says`. Vrai si l'une est
    /// partie.
    fn live_on(
        state: &mut State,
        minutes: i64,
        sounding: bool,
        says: &dyn Fn(TabId) -> Event,
    ) -> bool {
        for _ in 0..minutes * 4 {
            let ids: Vec<TabId> = state.all_tabs().map(|t| t.id).collect();
            ids.into_iter().for_each(|id| pass(state, id, 15));
            for effect in state.update(tick(sounding)) {
                if let Effect::Probe { tab, .. } = effect {
                    let fx = state.update(says(tab));
                    if fx.iter().any(|e| matches!(e, Effect::Park(_))) {
                        return true;
                    }
                }
            }
        }
        false
    }

    #[test]
    fn a_paused_video_on_screen_does_not_explain_a_hidden_radio() {
        let (mut state, ids) = with_tabs(2);
        let (radio, video) = (ids[0], ids[1]);
        // La radio joue sans lecteur visible ; la vidéo, déjà vue, a le sien.
        let says = |tab| match tab == radio {
            true => say(tab, Hold::Free, false, Spot::default()),
            false => say(tab, Hold::Paused, true, Spot::default()),
        };
        run(&mut state, Command::Activate(radio));
        state.update(Event::Heard(radio));
        run(&mut state, Command::Activate(video));
        assert!(!live_on(&mut state, 65, true, &says));
        // Dix secondes de vidéo, puis une pause : l'onglet reste à l'écran.
        state.update(Event::Heard(video));
        assert!(!live_on(&mut state, 120, true, &says));
    }

    #[test]
    fn a_page_that_stays_does_not_hear_that_it_leaves() {
        let (mut state, ids) = with_tabs(1);
        let tab = ids[0];
        run(&mut state, Command::NewTab);
        state.update(Event::Draft(tab));
        pass(&mut state, tab, 30 * 60);
        let ask = [Effect::Probe {
            tab,
            leaving: false,
        }];
        assert_eq!(state.update(tick(false)), ask);
    }

    #[test]
    fn a_window_back_on_screen_forgets_the_draft_and_keeps_its_page() {
        let (mut state, _) = with_tabs(1);
        let tab = state.active_id().unwrap();
        let free = |tab| say(tab, Hold::Free, false, Spot::default());
        // Réduite, la page dit qu'elle retient un texte ; de retour, il est envoyé.
        state.update(Event::Draft(tab));
        state.update(tick(false));
        assert!(!state.tab(tab).unwrap().draft);
        // En Glide, la question part, la fenêtre revient, puis la réponse arrive.
        state.options.flight = Flight::Glide;
        pass(&mut state, tab, 61);
        let away = Event::Tick {
            tight: false,
            away: true,
            sounding: false,
        };
        assert_eq!(state.update(away), [Effect::Probe { tab, leaving: true }]);
        state.update(tick(false));
        assert_eq!(state.update(free(tab)), []);
    }

    #[test]
    fn an_error_page_does_not_use_up_the_place() {
        let (mut state, ids) = with_tabs(2);
        let tab = ids[0];
        let spot = Spot {
            scroll: 5000,
            seconds: 600,
            player: 2,
        };
        state.tab_mut(tab).unwrap().due = true;
        state.update(say(tab, Hold::Free, true, spot));
        run(&mut state, Command::Activate(tab));
        let url = "https://site0.fr/".to_string();
        let failed = Event::LoadFailed {
            tab,
            code: -106,
            url: url.clone(),
        };
        let fx = state.update(failed);
        let Some(Effect::Load { url: error, .. }) = fx.first().cloned() else {
            panic!("{fx:?}")
        };
        state.update(Event::Address { tab, url: error });
        assert_eq!(loaded(&mut state, tab), []);
        run(&mut state, Command::Reload { hard: false });
        state.update(Event::Address { tab, url });
        assert_eq!(loaded(&mut state, tab), [Effect::Return { tab, spot }]);
    }
}

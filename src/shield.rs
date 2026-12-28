//! Bloqueur : publicités, traqueurs et sites dangereux (ADR-049).
//!
//! Module pur : il lit les listes et dit quoi faire d'une adresse. `engine::guard` lui soumet chaque
//! requête, sur le thread réseau de CEF ; rien ne quitte l'ordinateur.

use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions, RuleTypes};
use adblock::request::Request;
use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;

use crate::navigation::{host_of, without_credentials};

/// Dossier des listes, à côté du programme. `scripts/filters.py` les prépare.
pub const FOLDER: &str = "filters";
/// Le moteur déjà construit, à côté des préférences. Jetable : il se refait des listes.
pub const CACHE: &str = "shield.dat";
const LISTS: [&str; 4] = [
    "easylist.list",
    "easyprivacy.list",
    "ublock.list",
    "liste-fr.list",
];
/// Sites connus pour voler ou tromper.
const DANGEROUS: &str = "danger.list";
/// Fichiers sans effet donnés à la place d'un script bloqué que la page attend.
const NEUTRAL: &str = "neutral.list";

/// Paramètres qui suivent une personne d'un site à l'autre, ajoutés aux liens par les régies. Ceux
/// d'une campagne (`utm_…`) ne désignent personne.
const TAGS: [&str; 11] = [
    "fbclid", "gclid", "gclsrc", "gbraid", "wbraid", "dclid", "msclkid", "yclid", "twclid",
    "ttclid", "mc_eid",
];

/// Réglages du bloqueur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Publicités et traqueurs.
    pub ads: bool,
    /// Avertir avant un site dangereux.
    pub danger: bool,
    /// Sites où rien n'est retiré.
    pub spared: Vec<String>,
    /// Pages signalées, ouvertes quand même jusqu'à la fermeture d'AERO.
    pub risked: Vec<String>,
}

impl Rules {
    pub const NONE: Rules = Rules {
        ads: false,
        danger: false,
        spared: Vec::new(),
        risked: Vec::new(),
    };

    pub fn spares(&self, url: &str) -> bool {
        covers(&self.spared, url)
    }

    /// Une page de ce site a été ouverte malgré l'avertissement.
    pub fn risks(&self, url: &str) -> bool {
        self.risked.iter().any(|page| host_of(page) == host_of(url))
    }

    /// L'avertissement a déjà reçu sa réponse. Elle vaut pour tout le site s'il est signalé en
    /// entier ; pour une page d'un hébergeur, comme Google Sites, elle ne vaut que pour elle.
    pub fn accepts(&self, url: &str, danger: &Danger) -> bool {
        let page = |url: &str| url.split('#').next().unwrap_or_default().to_string();
        self.risked.iter().any(|risked| page(risked) == page(url))
            || self.risks(url) && danger.knows(&format!("https://{}/", host_of(url)))
    }
}

/// Cette adresse est sur l'un de ces sites, ou sur une de leurs parties : `m.exemple.fr`.
pub fn covers(sites: &[String], url: &str) -> bool {
    let host = host_of(url);
    let within = |site: &String| {
        let rest = host.strip_suffix(site.as_str());
        !site.is_empty() && rest.is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    };
    sites.iter().any(within)
}

/// Sort d'une requête.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Block,
    /// Bloquée, mais la page reçoit ce contenu sans effet : son type, puis ses octets.
    Stand(String, Vec<u8>),
}

/// Ce que les pages demandent, et ce qu'elles montrent.
pub struct Shield(Engine);

/// Les sites à ne pas ouvrir sans avertir. À part : cette liste, petite, est prête tout de suite.
pub struct Danger(Engine);

impl Danger {
    pub fn load(folder: &Path) -> Option<Self> {
        let list = fs::read_to_string(folder.join(DANGEROUS)).ok()?;
        Some(Self(engine([list], RuleTypes::NetworkOnly)))
    }

    /// Une liste publique dit ce site dangereux.
    pub fn knows(&self, url: &str) -> bool {
        self.sends(url, url, "document")
    }

    /// Cette demande, faite par une page quelconque, va à l'un d'eux.
    pub fn sends(&self, url: &str, source: &str, kind: &str) -> bool {
        // Un identifiant très long devant l'adresse cacherait le site au moteur.
        Request::new(&without_credentials(url), source, kind, "GET")
            .is_ok_and(|request| self.0.check_network_request(&request).should_block())
    }
}

impl Shield {
    /// Lit les listes de ce dossier. `cache` : où prendre le moteur tout fait, et `keep` pour l'y
    /// ranger. Rien sans les listes : AERO ouvre alors les pages telles quelles.
    pub fn load(folder: &Path, cache: &Path, keep: bool) -> Option<Self> {
        let mark = mark(folder)?;
        let read = |name: &str| fs::read_to_string(folder.join(name)).ok();
        let mut ads = Self::ready(cache, mark);
        if ads.is_none() {
            let lists: Vec<_> = LISTS.into_iter().filter_map(read).collect();
            let built = engine(lists, RuleTypes::All);
            if keep {
                let bytes = [&mark.to_le_bytes()[..], &built.serialize()].concat();
                // Sans lui, le prochain démarrage refait simplement le travail.
                let _ = crate::app::prefs::write(cache, bytes);
            }
            ads = Some(built);
        }
        let mut ads = ads?;
        ads.use_resources(stand_ins(&read(NEUTRAL).unwrap_or_default()));
        Some(Self(ads))
    }

    /// Le moteur rangé, s'il vient bien de ces listes.
    fn ready(cache: &Path, mark: u64) -> Option<Engine> {
        let bytes = fs::read(cache).ok()?;
        let (key, engine) = bytes.split_at_checked(8)?;
        let mut ads = Engine::default();
        (key == mark.to_le_bytes() && ads.deserialize(engine).is_ok()).then_some(ads)
    }

    /// `source` : adresse de la page qui demande ; `kind` : ce qu'elle demande, comme dans les
    /// listes ; `method` : GET, POST…
    pub fn judge(&self, url: &str, source: &str, kind: &str, method: &str) -> Verdict {
        let Ok(request) = Request::new(url, source, kind, method) else {
            return Verdict::Pass;
        };
        let result = self.0.check_network_request(&request);
        if !result.should_block() {
            return Verdict::Pass;
        }
        // « data:type;base64,contenu ».
        let stand = result.redirect.as_deref().and_then(|data| {
            let (mime, body) = data.strip_prefix("data:")?.split_once(";base64,")?;
            Some((mime.to_string(), BASE64_STANDARD.decode(body).ok()?))
        });
        stand.map_or(Verdict::Block, |(mime, body)| Verdict::Stand(mime, body))
    }

    /// Ce qu'il faut cacher dans une page, en sélecteurs CSS. Certains sont invalides : la page les
    /// ajoute un par un et passe outre.
    pub fn hidden(&self, url: &str) -> Vec<String> {
        let found = self.0.url_cosmetic_resources(url);
        found.hide_selectors.into_iter().collect()
    }

    /// Même chose pour les noms qu'elle donne à ses éléments, un par ligne : `.classe` ou `#nom`.
    pub fn hidden_names(&self, url: &str, names: &str) -> Vec<String> {
        let page = self.0.url_cosmetic_resources(url);
        if page.generichide {
            return Vec::new();
        }
        let named = |mark: char| {
            names
                .lines()
                .filter_map(move |name| name.strip_prefix(mark))
        };
        self.0
            .hidden_class_id_selectors(named('.'), named('#'), &page.exceptions)
    }
}

/// Ce qui change quand les listes, ou le format du moteur, changent.
fn mark(folder: &Path) -> Option<u64> {
    let mut hash = DefaultHasher::new();
    env!("CARGO_PKG_VERSION").hash(&mut hash);
    for name in LISTS {
        let info = fs::metadata(folder.join(name)).ok()?;
        (info.len(), info.modified().ok()).hash(&mut hash);
    }
    Some(hash.finish())
}

fn engine(lists: impl IntoIterator<Item = String>, rule_types: RuleTypes) -> Engine {
    let mut set = FilterSet::new(false);
    for list in lists {
        let options = ParseOptions {
            rule_types,
            ..ParseOptions::default()
        };
        set.add_filter_list(list, options);
    }
    Engine::new_with_filter_set(set)
}

/// Une ligne par fichier : `nom[,autre nom]`, une tabulation, son contenu en base 64.
fn stand_ins(text: &str) -> Vec<Resource> {
    let read = |line: &str| {
        let (names, content) = line.split_once('\t')?;
        let mut names = names.split(',').map(String::from);
        let name = names.next()?;
        Some(Resource {
            kind: ResourceType::Mime(MimeType::from_extension(&name)),
            name,
            aliases: names.collect(),
            content: content.to_string(),
            dependencies: Vec::new(),
            permission: PermissionMask::default(),
        })
    };
    text.lines().filter_map(read).collect()
}

/// L'adresse sans ses paramètres de suivi, si elle en porte.
pub fn untagged(url: &str) -> Option<String> {
    let (url, end) = url.split_at(url.find('#').unwrap_or(url.len()));
    let (page, query) = url.split_once('?')?;
    let tag = |pair: &&str| TAGS.contains(&pair.split('=').next().unwrap_or_default());
    if !query.split('&').any(|pair| tag(&pair)) {
        return None;
    }
    let kept: Vec<_> = query.split('&').filter(|pair| !tag(pair)).collect();
    let mark = if kept.is_empty() { "" } else { "?" };
    Some(format!("{page}{mark}{}{end}", kept.join("&")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shield() -> Shield {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/filters");
        Shield::load(&folder, Path::new("/nowhere"), false).expect("listes")
    }

    fn danger() -> Danger {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/filters");
        Danger::load(&folder).expect("liste")
    }

    #[test]
    fn a_warning_answered_for_a_page_is_not_for_its_whole_host() {
        let danger = danger();
        let accepted = |risked: &str, url| {
            let rules = Rules {
                risked: vec![risked.into()],
                ..Rules::NONE
            };
            rules.accepts(url, &danger)
        };
        assert!(danger.knows("https://audacity.de/") && !danger.knows("https://sites.google.com/"));
        assert!(accepted(
            "https://audacity.de/",
            "https://audacity.de/telecharger"
        ));
        let hidden = format!("https://{}@audacity.de/", "aa.".repeat(254));
        assert!(danger.knows(&hidden));
        let page = "https://sites.google.com/view/hubgames";
        assert!(accepted(page, "https://sites.google.com/view/hubgames#top"));
        assert!(!accepted(page, "https://sites.google.com/view/autre"));
    }

    #[test]
    fn rules_follow_the_method_and_every_ending_of_a_site() {
        let shield = shield();
        let collect = "https://www.perplexity.ai/rest/metrics/collect";
        let judge = |method| shield.judge(collect, "https://www.perplexity.ai/", "xhr", method);
        assert_eq!(
            (judge("POST"), judge("GET")),
            (Verdict::Block, Verdict::Pass)
        );
        let barrier = "https://static.ziffdavis.com/sitenotice/evidon-barrier.js";
        let judge = |from| shield.judge(barrier, from, "script", "GET");
        assert_eq!(judge("https://downdetector.fr/"), Verdict::Pass);
        assert_eq!(judge("https://www.example.org/"), Verdict::Block);
    }

    #[test]
    fn an_exception_covers_its_site_and_no_other() {
        let sites = ["exemple.fr".to_string()];
        for url in [
            "https://exemple.fr/",
            "http://www.exemple.fr/a",
            "https://m.exemple.fr:8080/",
        ] {
            assert!(covers(&sites, url), "{url}");
        }
        for url in [
            "https://autre-exemple.fr/",
            "https://exemple.fr.autre.com/",
            "aero://newtab/",
            "",
        ] {
            assert!(!covers(&sites, url), "{url}");
        }
        assert!(!covers(&[String::new()], ""));
    }

    #[test]
    fn ads_go_and_sites_stay() {
        let shield = shield();
        // Chromium ne donne que l'origine de la page.
        let news = "https://www.lemonde.fr";
        let judge = |url, kind| shield.judge(url, news, kind, "GET");
        assert_eq!(
            judge("https://bidder.criteo.com/cdb", "xhr"),
            Verdict::Block
        );
        assert_eq!(
            judge("https://ad.doubleclick.net/ddm/adi/x", "sub_frame"),
            Verdict::Block
        );
        for (url, kind) in [
            ("https://www.lemonde.fr/dist/main.js", "script"),
            ("https://img.lemde.fr/2026/12/20/photo.jpg", "image"),
            (
                "https://cdn.jsdelivr.net/npm/vue@3/dist/vue.global.js",
                "script",
            ),
            ("https://fonts.gstatic.com/s/inter/v13/a.woff2", "font"),
            ("https://js.stripe.com/v3/", "script"),
            (
                "https://challenges.cloudflare.com/turnstile/v0/api.js",
                "script",
            ),
            ("https://accounts.google.com/gsi/client", "script"),
        ] {
            assert_eq!(judge(url, kind), Verdict::Pass, "{url}");
        }
    }

    #[test]
    fn a_page_waiting_for_a_blocked_script_gets_a_harmless_one() {
        let url = "https://securepubads.g.doubleclick.net/tag/js/gpt.js";
        let verdict = shield().judge(url, "https://www.example.org/", "script", "GET");
        let Verdict::Stand(mime, body) = verdict else {
            panic!("{verdict:?}");
        };
        assert_eq!(mime, "application/javascript");
        assert!(String::from_utf8(body).unwrap().contains("googletag"));
    }

    #[test]
    fn what_people_visit_is_never_called_dangerous() {
        let danger = danger();
        for url in [
            "https://www.google.com/search?q=aero",
            "https://duckduckgo.com/?q=aero",
            "https://www.bing.com/",
            "https://fr.wikipedia.org/wiki/Paris",
            "https://github.com/NelWenn/aero-browser",
            "https://www.youtube.com/",
            "https://www.impots.gouv.fr/",
            "https://www.amazon.fr/",
            "https://chatgpt.com/",
            "https://openrouter.ai/",
        ] {
            assert!(!danger.knows(url), "{url}");
        }
    }

    #[test]
    fn a_page_hides_its_empty_places() {
        let shield = shield();
        assert!(shield.hidden("https://www.example.org/").len() > 100);
        let names = ".ad-slot\n.article\n#content";
        let found = shield.hidden_names("https://www.example.org/", names);
        assert!(found.iter().any(|s| s.contains(".ad-slot")), "{found:?}");
        assert!(found.iter().all(|s| !s.contains("article")), "{found:?}");
    }

    #[test]
    fn links_lose_what_follows_people_and_nothing_else() {
        assert_eq!(
            untagged("https://a.fr/p?id=3&fbclid=xyz#top").as_deref(),
            Some("https://a.fr/p?id=3#top")
        );
        assert_eq!(
            untagged("https://a.fr/?gclid=1").as_deref(),
            Some("https://a.fr/")
        );
        for url in [
            "https://a.fr/?id=fbclid&utm_source=x",
            "https://a.fr/#?gclid=1",
        ] {
            assert_eq!(untagged(url), None);
        }
    }

    #[test]
    fn the_ready_made_engine_is_used_only_for_its_own_lists() {
        let folder = std::env::temp_dir().join(format!("aero-shield-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for name in LISTS {
            fs::write(folder.join(name), "||pub.example^\n").unwrap();
        }
        let cache = folder.join(CACHE);
        let blocked = |url| {
            let shield = Shield::load(&folder, &cache, true).unwrap();
            shield.judge(url, "https://a.fr/", "image", "GET") == Verdict::Block
        };
        assert!(blocked("https://pub.example/a.gif"));
        assert!(Shield::ready(&cache, mark(&folder).unwrap()).is_some());
        assert!(blocked("https://pub.example/a.gif"));
        fs::write(folder.join(LISTS[0]), "||autre.example^\n").unwrap();
        assert!(Shield::ready(&cache, mark(&folder).unwrap()).is_none());
        assert!(blocked("https://autre.example/a.gif"));
        // Un fichier abîmé se refait.
        fs::write(&cache, b"xx").unwrap();
        assert!(blocked("https://autre.example/a.gif"));
        fs::remove_dir_all(&folder).unwrap();
    }
}

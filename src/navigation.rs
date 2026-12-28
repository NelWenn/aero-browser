//! Saisie de la barre d'adresse, URL affichées et pages internes `aero://`.
//!
//! Module pur, indépendant de CEF et de Win32.

use std::sync::atomic::{AtomicUsize, Ordering};

/// Pages servies par le schéma interne `aero://` (origine exacte = nom d'hôte).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    NewTab,
    Favorites,
    History,
    Downloads,
    Settings,
    Passwords,
    Welcome,
    About,
    /// Réponse d'une IA à une question, avec ses sources.
    Ask,
    /// Contenu du panneau de l'assistant, jamais celui d'un onglet.
    Chat,
    Error,
}

impl Page {
    pub const ALL: [Page; 11] = [
        Page::NewTab,
        Page::Favorites,
        Page::History,
        Page::Downloads,
        Page::Settings,
        Page::Passwords,
        Page::Welcome,
        Page::About,
        Page::Ask,
        Page::Chat,
        Page::Error,
    ];

    pub fn host(self) -> &'static str {
        match self {
            Page::NewTab => "newtab",
            Page::Favorites => "favorites",
            Page::History => "history",
            Page::Downloads => "downloads",
            Page::Settings => "settings",
            Page::Passwords => "passwords",
            Page::Welcome => "welcome",
            Page::About => "about",
            Page::Ask => "ask",
            Page::Chat => "chat",
            Page::Error => "error",
        }
    }

    pub fn url(self) -> String {
        format!("aero://{}/", self.host())
    }

    pub fn title(self) -> &'static str {
        match self {
            Page::NewTab => "New tab",
            Page::Favorites => "Favourites",
            Page::History => "History",
            Page::Downloads => "Downloads",
            Page::Settings => "Settings",
            Page::Passwords => "Passwords",
            Page::Welcome => "Welcome",
            Page::About => "About AERO",
            Page::Ask => "Answer",
            Page::Chat => "Assistant",
            Page::Error => "Page unavailable",
        }
    }
}

/// Longueur maximale d'une URL dans Chromium. Une page d'erreur contient l'adresse en échec.
const MAX_URL: usize = 2 * 1024 * 1024;

/// Analyse stricte `aero://<page>/[?requête]` : hôte en liste blanche, aucun chemin,
/// identifiant, port, fragment ni caractère de contrôle.
pub fn parse_internal(url: &str) -> Option<(Page, Option<&str>)> {
    let forbidden = |b: u8| b <= 0x20 || b == 0x7F || matches!(b, b'\\' | b'@' | b'#');
    // D'abord le schéma : la barre latérale pose la question à chaque image, même pour un long `data:`.
    let rest = url.strip_prefix("aero://")?;
    if url.len() > MAX_URL || rest.bytes().any(forbidden) {
        return None;
    }
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    let host = path.strip_suffix('/').unwrap_or(path);
    let page = Page::ALL.into_iter().find(|page| page.host() == host)?;
    Some((page, query))
}

/// Le schéma, sans tenir compte de la casse : toute URL `aero:` même invalide compte.
pub fn is_internal_scheme(url: &str) -> bool {
    url.as_bytes()
        .get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case(b"aero:"))
}

/// Code d'une page dont le processus s'est arrêté : ceux de Chromium sont négatifs.
pub const CRASHED: i32 = 1;
/// Code d'un site qu'une liste publique dit dangereux : AERO ne l'a pas ouvert.
pub const DANGER: i32 = 2;

/// URL de la page d'erreur ; l'adresse demandée reste celle affichée dans la barre.
pub fn error_page_url(code: i32, failed_url: &str) -> String {
    format!(
        "{}?code={code}&url={}",
        Page::Error.url(),
        percent_encode(failed_url)
    )
}

/// Valeur décodée d'un paramètre `application/x-www-form-urlencoded`.
pub fn query_param(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| percent_decode(value))
    })
}

/// Question que porte l'adresse d'une page de réponse.
pub fn question_in(url: &str) -> Option<String> {
    let (Page::Ask, Some(query)) = parse_internal(url)? else {
        return None;
    };
    query_param(query, "q").filter(|question| !question.trim().is_empty())
}

/// Ce que demande une saisie, avant tout choix de moteur. Une réponse rédigée par une IA serait une
/// intention de plus, pas un moteur : la recherche doit rester là quand elle ne répond pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    Open(String),
    Search(String),
}

/// Transforme une saisie en URL : adresse si elle en a la forme, sinon recherche web.
pub fn normalize_user_input(raw: &str) -> Option<String> {
    Some(match intent(raw)? {
        Intent::Open(url) => url,
        Intent::Search(terms) => search_url(&terms),
    })
}

/// Un schéma inconnu (`javascript:` notamment) n'est jamais exécuté : il est recherché.
pub fn intent(raw: &str) -> Option<Intent> {
    let input = raw.trim();
    if input.is_empty() {
        return None;
    }
    let lower = input.to_ascii_lowercase();
    let spaced = |text: &str| text.contains(char::is_whitespace);
    // Une phrase collée qui commence par une adresse reste une recherche. Un hôte ou un port
    // invalide aussi : Chromium ignore l'adresse sans rien dire et l'onglet chargerait sans fin.
    let web = ["http://", "https://"]
        .iter()
        .find_map(|scheme| lower.strip_prefix(scheme))
        .is_some_and(|rest| {
            let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
            let host = authority.rsplit('@').next().unwrap_or_default();
            let port = host.rsplit_once(':').map_or("", |(_, port)| port);
            !host.is_empty()
                && !host.contains(|c: char| c.is_whitespace() || "<>\"%^|`{}".contains(c))
                && (port.is_empty() || port.ends_with(']') || is_port(port))
        });
    let explicit = web || lower.strip_prefix("file://").is_some_and(|r| !r.is_empty());
    let engine = !spaced(input) && (lower.starts_with("about:") || lower.starts_with("chrome:"));
    if explicit || engine || (lower.starts_with("data:") && input.contains(',')) {
        return Some(Intent::Open(input.to_string()));
    }
    // Le contenu du panneau n'a pas d'adresse : dans un onglet, il ne montrerait aucune réponse.
    if let Some((page, _)) = parse_internal(&lower).filter(|(page, _)| *page != Page::Chat) {
        return Some(Intent::Open(page.url()));
    }
    Some(match implied_scheme(input) {
        Some(scheme) => Intent::Open(format!("{scheme}://{input}")),
        None => Intent::Search(input.to_string()),
    })
}

/// Adresse d'un fichier de cet ordinateur : `C:\\Mes pages\\a.html` devient `file:///C:/Mes%20pages/a.html`.
pub fn file_url(path: &str) -> String {
    let parts: Vec<String> = (path.split(['\\', '/']))
        .map(|part| percent_encode(part).replace('+', "%20"))
        .collect();
    // Le deux-points du lecteur reste lisible ; un partage réseau garde son hôte.
    let joined = parts.join("/").replacen("%3A", ":", 1);
    match joined.strip_prefix("//") {
        Some(share) => format!("file://{share}"),
        None => format!("file:///{joined}"),
    }
}

/// Vrai si la saisie sera ouverte comme une adresse et non recherchée.
pub fn is_address(raw: &str) -> bool {
    matches!(intent(raw), Some(Intent::Open(_)))
}

/// Moteur de recherche de la barre d'adresse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Google,
    DuckDuckGo,
    Bing,
    Brave,
    Ecosia,
    Qwant,
    Startpage,
    Perplexity,
    Yahoo,
}

impl Engine {
    /// Dans l'ordre de la déclaration, dont `set_engine` se sert.
    pub const ALL: [Engine; 9] = [
        Engine::Google,
        Engine::DuckDuckGo,
        Engine::Bing,
        Engine::Brave,
        Engine::Ecosia,
        Engine::Qwant,
        Engine::Startpage,
        Engine::Perplexity,
        Engine::Yahoo,
    ];

    /// Nom affiché, qui sert aussi à enregistrer le choix : il ne se traduit pas.
    pub fn label(self) -> &'static str {
        match self {
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Google => "Google",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave Search",
            Engine::Ecosia => "Ecosia",
            Engine::Qwant => "Qwant",
            Engine::Startpage => "Startpage",
            Engine::Perplexity => "Perplexity",
            Engine::Yahoo => "Yahoo",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Google => "https://www.google.com/search?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
            Engine::Ecosia => "https://www.ecosia.org/search?q=",
            Engine::Qwant => "https://www.qwant.com/?q=",
            Engine::Startpage => "https://www.startpage.com/sp/search?q=",
            Engine::Perplexity => "https://www.perplexity.ai/search?q=",
            Engine::Yahoo => "https://search.yahoo.com/search?p=",
        }
    }
}

/// Réglage unique du programme : la saisie est analysée à plusieurs endroits.
static ENGINE: AtomicUsize = AtomicUsize::new(0);

pub fn set_engine(engine: Engine) {
    ENGINE.store(engine as usize, Ordering::Relaxed);
}

pub fn engine() -> Engine {
    Engine::ALL[ENGINE.load(Ordering::Relaxed)]
}

pub fn search_url(terms: &str) -> String {
    engine().prefix().to_string() + &percent_encode(terms)
}

/// Extensions qui ne sont pas des domaines : « node.js » ou « index.html » se recherchent.
const FILES: [&str; 18] = [
    "js", "ts", "json", "html", "htm", "css", "txt", "pdf", "xml", "yml", "yaml", "toml", "csv",
    "exe", "png", "jpg", "svg", "docx",
];

/// Schéma d'une saisie `hôte[:port][/chemin]`. Comme Chrome : `http` pour une adresse IP, un nom
/// local ou un port particulier, `https` pour les autres sites.
fn implied_scheme(input: &str) -> Option<&'static str> {
    if input.contains(char::is_whitespace) {
        return None;
    }
    let authority = input.split(['/', '?', '#']).next().unwrap_or_default();
    if let Some(v6) = authority.strip_prefix('[') {
        let (address, port) = v6.split_once(']')?;
        let port_ok = port.is_empty() || port.strip_prefix(':').is_some_and(is_port);
        return (address.parse::<std::net::Ipv6Addr>().is_ok() && port_ok).then_some("http");
    }
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) if is_port(port) => (host, port),
        Some(_) => return None,
        None => (authority, "443"),
    };
    if host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::Ipv4Addr>().is_ok() {
        return Some("http");
    }
    let labels: Vec<&str> = host.split('.').collect();
    let tld = labels.last().map_or(String::new(), |l| l.to_lowercase());
    let valid = labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && label
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        })
        && tld.chars().count() >= 2
        && (tld.starts_with("xn--") || !tld.chars().any(|c| c.is_ascii_digit()));
    if !valid || (host == input && FILES.contains(&tld.as_str())) {
        return None;
    }
    let local = port != "443" || ["localhost", "local", "test"].contains(&tld.as_str());
    Some(if local { "http" } else { "https" })
}

fn is_port(port: &str) -> bool {
    port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok()
}

/// Page du web, par opposition aux pages internes et aux fichiers.
pub fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// Hôte sans `www.` ni port ; vide si l'URL n'en a pas.
pub fn host_of(url: &str) -> &str {
    let host = split(url).unwrap_or_default().1;
    let host = if host.starts_with('[') {
        host
    } else {
        host.split(':').next().unwrap_or_default()
    };
    host.strip_prefix("www.").unwrap_or(host)
}

/// Adresse qui reprend une vidéo YouTube à cette seconde. Rien pour les autres pages.
pub fn resume_at(url: &str, seconds: u32) -> Option<String> {
    let query = url.split_once("/watch?")?.1.split('#').next()?;
    if seconds == 0 || host_of(url) != "youtube.com" {
        return None;
    }
    let kept = query
        .split('&')
        .filter(|p| !p.starts_with("t=") && !p.starts_with("start="));
    let query = kept.collect::<Vec<_>>().join("&");
    Some(format!(
        "https://www.youtube.com/watch?{query}&t={seconds}s"
    ))
}

/// À qui appartient l'icône d'une adresse : l'hôte et, sur `docs.google.com` que Docs, Sheets et
/// Slides se partagent, le premier dossier.
pub fn icon_key(url: &str) -> String {
    let host = host_of(url);
    if host != "docs.google.com" {
        return host.to_string();
    }
    let path = split(url).unwrap_or_default().2;
    let app = path.split(['/', '\\', '?', '#']).nth(1).unwrap_or_default();
    format!("{host}/{app}")
}

/// `(schéma, hôte[:port], reste)`. Les identifiants sont écartés : ils feraient passer
/// `https://banque.fr@pirate.fr/` pour la banque, et afficheraient un mot de passe.
fn split(url: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let (authority, path) = rest.split_at(rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len()));
    Some((
        scheme,
        authority.rsplit('@').next().unwrap_or_default(),
        path,
    ))
}

/// Adresse proposée à la modification dans la barre.
pub fn without_credentials(url: &str) -> String {
    match split(url) {
        Some((scheme, host, path)) => format!("{scheme}://{host}{path}"),
        None => url.to_string(),
    }
}

/// Une page choisit son adresse, jusqu'à deux millions de caractères : seul le début s'affiche.
const MAX_SHOWN: usize = 1024;

/// URL au repos : `(domaine, reste)`, sans identifiants, `https://` ni `www.`.
pub fn display_parts(url: &str) -> (String, String) {
    if let Some((page, _)) = parse_internal(url) {
        return (format!("aero://{}", page.host()), String::new());
    }
    let start = |text: &str| text.chars().take(MAX_SHOWN).collect::<String>();
    // `blob:https://site.fr/…` appartient au site qui l'a créée.
    let (blob, web) = match url.strip_prefix("blob:") {
        Some(web) => ("blob:", web),
        None => ("", url),
    };
    let Some((_, host, path)) = split(web).filter(|_| is_web(web)) else {
        // Une page écrit la fin de ces adresses : elle ne doit pas passer pour un domaine.
        let short = url.char_indices().nth(40).map_or(url.len(), |(at, _)| at);
        let end = url.find(['#', '?']).map_or(short, |at| at.min(short));
        return (url[..end].to_string(), start(&url[end..]));
    };
    let host = host.strip_prefix("www.").unwrap_or(host);
    let path = if path == "/" { "" } else { path };
    (
        format!("{blob}{}", keep_end(host, MAX_SHOWN)),
        percent_decode_readable(&start(path)),
    )
}

/// Les `max` derniers caractères, précédés de « … » s'il en manque. La fin d'un nom de domaine
/// dit à qui il appartient : `banque.fr.connexion.pirate.fr` ne doit jamais être coupé après « fr ».
pub fn keep_end(text: &str, max: usize) -> String {
    match text.char_indices().rev().nth(max) {
        Some((at, cut)) => format!("…{}", &text[at + cut.len_utf8()..]),
        None => text.to_string(),
    }
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// Encodage RFC 3986 d'un composant de requête (l'espace devient `+`).
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0x0F) as usize] as char);
            }
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    String::from_utf8_lossy(&decode_bytes(&input.replace('+', " "))).into_owned()
}

/// Rend lisibles les accents d'un chemin (`%C3%A9` → `é`) pour l'affichage seulement. Si le
/// résultat contient un espace, un contrôle ou un caractère invisible, l'URL reste encodée.
fn percent_decode_readable(input: &str) -> String {
    match String::from_utf8(decode_bytes(input)) {
        Ok(text)
            if text
                .chars()
                .all(|c| c.is_alphanumeric() || c.is_ascii_graphic()) =>
        {
            text
        }
        _ => input.to_string(),
    }
}

fn decode_bytes(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |offset: usize| {
            bytes
                .get(i + offset)
                .and_then(|&b| (b as char).to_digit(16))
        };
        if let (b'%', Some(hi), Some(lo)) = (bytes[i], hex(1), hex(2)) {
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

/// Décalages de « Précédent » et « Suivant » dans l'historique d'un navigateur, absents s'ils ne
/// mènent nulle part. `errors` marque les pages d'erreur AERO : chacune suit l'entrée de l'échec
/// et ne compte pas comme une visite.
pub fn history_steps(at: usize, errors: &[bool]) -> (Option<i32>, Option<i32>) {
    let step = |i: usize| if errors.get(i) == Some(&true) { 2 } else { 1 };
    let (back, forward) = (step(at), step(at + 1));
    (
        (at >= back).then_some(-(back as i32)),
        (at + forward < errors.len()).then_some(forward as i32),
    )
}

/// Échappe un texte non fiable avant insertion dans une page interne.
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_resumes_where_it_was_paused() {
        let at = |url: &str| resume_at(url, 75);
        let watch = "https://www.youtube.com/watch?v=abc";
        assert_eq!(at(watch), Some(format!("{watch}&t=75s")));
        assert_eq!(
            at(&format!("{watch}&t=3s&list=x#c")),
            Some(format!("{watch}&list=x&t=75s"))
        );
        assert_eq!(resume_at(watch, 0), None);
        assert_eq!(at("https://www.youtube.com/"), None);
        assert_eq!(at("https://pirate.fr/watch?v=abc"), None);
    }

    #[test]
    fn engines_are_listed_in_their_own_order() {
        assert!(
            Engine::ALL
                .iter()
                .enumerate()
                .all(|(i, e)| *e as usize == i)
        );
        assert!(Engine::ALL.iter().all(|e| e.prefix().ends_with('=')));
    }

    #[test]
    fn an_address_chromium_would_ignore_is_searched() {
        for refused in [
            "http://exemple.fr:99999",
            "https://exemple.fr:abc/x",
            "http://exa<mple.fr/",
            "http://[::1]:99999/",
            "https://ab%zz.fr",
        ] {
            assert_eq!(
                normalize_user_input(refused),
                Some(search_url(refused)),
                "{refused}"
            );
        }
        for kept in [
            "http://exemple.fr:8080/a:b",
            "https://moi:mot@exemple.fr:8443/",
            "http://[::1]:8080/",
            "http://[::1]/",
            r"https://exemple.fr\a",
            "https://élan.fr/a b",
            "file:///C:/Mes documents/a.html",
        ] {
            assert_eq!(normalize_user_input(kept).as_deref(), Some(kept));
        }
    }

    #[test]
    fn a_page_cannot_write_the_visible_part_of_a_blob_or_about_address() {
        let bait = "https://www.mabanque.fr/espace-client/connexion";
        // La barre coupe le début du premier morceau et la fin du second.
        let blob = format!("blob:https://pirate.fr/0f8b1c2d-aaaa-bbbb-cccc-1234567890ab#{bait}");
        let (site, rest) = display_parts(&blob);
        assert_eq!(site, "blob:pirate.fr");
        assert!(rest.starts_with("/0f8b1c2d-"), "{rest}");
        for url in [format!("about:blank#{bait}"), format!("about:blank?{bait}")] {
            let (site, rest) = display_parts(&url);
            assert_eq!(site, "about:blank");
            assert!(rest.ends_with(bait), "{rest}");
        }
        let long = format!("blob:null/{}{bait}", "a".repeat(80));
        assert!(!display_parts(&long).0.contains("banque"));
        assert_eq!(
            display_parts("file:///C:/notes.html"),
            ("file:///C:/notes.html".to_string(), String::new())
        );
    }

    #[test]
    fn normalizes_common_inputs() {
        let cases = [
            ("example.com", "https://example.com"),
            ("http://example.com/a", "http://example.com/a"),
            ("HTTPS://Example.com", "HTTPS://Example.com"),
            ("localhost:8080", "http://localhost:8080"),
            ("127.0.0.1:3000/x", "http://127.0.0.1:3000/x"),
            ("192.168.1.10", "http://192.168.1.10"),
            ("[::1]:8080", "http://[::1]:8080"),
            ("exemple.fr:8080", "http://exemple.fr:8080"),
            ("exemple.fr:443", "https://exemple.fr:443"),
            ("nas.local", "http://nas.local"),
            ("example.xn--p1ai", "https://example.xn--p1ai"),
            ("exemple.fr/index.html", "https://exemple.fr/index.html"),
            ("https://a.fr/mon fichier", "https://a.fr/mon fichier"),
            (
                "rust cef browser",
                "https://www.google.com/search?q=rust+cef+browser",
            ),
            ("aero://newtab", "aero://newtab/"),
            ("about:blank", "about:blank"),
        ];
        for (input, expected) in cases {
            assert_eq!(
                normalize_user_input(input).as_deref(),
                Some(expected),
                "{input}"
            );
        }
        assert_eq!(normalize_user_input("  "), None);
    }

    #[test]
    fn never_turns_unknown_schemes_or_plain_text_into_an_address() {
        for input in [
            "javascript:alert(document.cookie)",
            "javascript:window.open('a.b')",
            "3.14",
            "v1.2",
            "note: penser à a.b",
            "user:secret@example.com",
            "aero://inconnu/",
            "aero://chat/",
            "aero:settings",
            "http://",
            "node.js",
            "index.html",
            "exemple.fr:+80",
            "https://a.fr et la suite du texte collé",
            "chrome: vider le cache",
            "data: définition",
        ] {
            let url = normalize_user_input(input).expect("saisie non vide");
            assert!(
                url.starts_with("https://www.google.com/search?q="),
                "{input} → {url}"
            );
            assert!(!is_address(input));
        }
        assert!(is_address("rust-lang.org/learn"));
    }

    #[test]
    fn internal_urls_are_an_exact_allowlist() {
        assert_eq!(parse_internal("aero://newtab/"), Some((Page::NewTab, None)));
        assert_eq!(
            parse_internal("aero://newtab/?q=a"),
            Some((Page::NewTab, Some("q=a")))
        );
        for bad in [
            "aero://newtab/../settings",
            "aero://newtab:80/",
            "aero://x@newtab/",
            "aero://newtab/#a",
            "aero://newtab.evil.com/",
            "aero://NEWTAB/",
            "aero://assets/secret",
            "https://newtab/",
            "aero://",
        ] {
            assert_eq!(parse_internal(bad), None, "{bad}");
        }
        assert!(is_internal_scheme("AERO:anything") && !is_internal_scheme("https://aero/"));
    }

    #[test]
    fn error_page_round_trips_the_failed_address() {
        let failed = "https://exemple.fr/é?a=1&b=2 #x\"<";
        let url = error_page_url(-105, failed);
        let (page, query) = parse_internal(&url).expect("URL interne valide");
        assert_eq!(page, Page::Error);
        assert_eq!(query_param(query.unwrap(), "url").as_deref(), Some(failed));
        assert_eq!(query_param(query.unwrap(), "code").as_deref(), Some("-105"));
        // Une adresse très longue garde sa page d'erreur au lieu d'une page vide.
        assert!(
            parse_internal(&error_page_url(
                -105,
                &format!("https://a.fr/{}", "é".repeat(9_000))
            ))
            .is_some()
        );
    }

    #[test]
    fn history_buttons_skip_error_pages() {
        // Page, échec, page d'erreur, page.
        let entries = [false, false, true, false];
        assert_eq!(history_steps(0, &entries), (None, Some(1)));
        assert_eq!(history_steps(2, &entries), (Some(-2), Some(1)));
        assert_eq!(history_steps(3, &entries), (Some(-1), None));
        // Nouvel essai réussi : l'ancienne page d'erreur ne fait plus partie du chemin.
        assert_eq!(history_steps(1, &entries), (Some(-1), Some(2)));
        // Première page en échec, puis réussie.
        assert_eq!(history_steps(1, &[false, true]), (None, None));
        assert_eq!(history_steps(0, &[false, true]), (None, None));
        assert_eq!(history_steps(0, &[]), (None, None));
    }

    #[test]
    fn an_icon_belongs_to_a_host_and_google_docs_are_apart() {
        let same = |a: &str, b: &str| icon_key(a) == icon_key(b);
        assert!(same(
            "https://www.youtube.com/",
            "https://youtube.com/watch?v=a"
        ));
        assert!(!same(
            "https://www.youtube.com/",
            "https://music.youtube.com/"
        ));
        let docs = "https://docs.google.com/document/u/0/";
        assert_eq!(icon_key(docs), "docs.google.com/document");
        assert!(same(docs, "https://docs.google.com/document?usp=a#b"));
        assert!(!same(docs, "https://docs.google.com/spreadsheets/d/a"));
        assert!(!same(docs, "https://docs.google.com?/document/"));
        assert_eq!(
            icon_key("https://docs.google.com@pirate.fr/document/"),
            "pirate.fr"
        );
        assert_eq!(icon_key("about:blank"), "");
    }

    #[test]
    fn shows_a_short_address_at_rest() {
        let show = |url: &str| {
            let (domain, rest) = display_parts(url);
            format!("{domain}|{rest}")
        };
        assert_eq!(show("https://www.rust-lang.org/"), "rust-lang.org|");
        assert_eq!(
            show("https://morrow.studio/essais/logiciels-calmes"),
            "morrow.studio|/essais/logiciels-calmes"
        );
        assert_eq!(
            show("https://fr.wikipedia.org/wiki/%C3%89t%C3%A9"),
            "fr.wikipedia.org|/wiki/Été"
        );
        assert_eq!(show("https://a.fr/x%20y%E2%80%AE"), "a.fr|/x%20y%E2%80%AE");
        assert_eq!(show("aero://newtab/"), "aero://newtab|");
        // Le vrai domaine reste lisible, quoi que la page mette dans son adresse.
        assert_eq!(
            show("https://www.banque.fr:secret@pirate.fr/a@b"),
            "pirate.fr|/a@b"
        );
        assert_eq!(
            without_credentials("https://moi:secret@a.fr/b"),
            "https://a.fr/b"
        );
        let endless = format!(
            "https://{}.pirate.fr/{}",
            "a".repeat(5_000),
            "b".repeat(5_000)
        );
        let (domain, rest) = display_parts(&endless);
        assert!(domain.starts_with('…') && domain.ends_with(".pirate.fr"));
        assert_eq!(rest.len(), MAX_SHOWN);
        assert_eq!(
            (keep_end("été", 3), keep_end("été", 2)),
            ("été".into(), "…té".into())
        );
        assert_eq!(host_of("https://u:p@www.example.com:8443/x"), "example.com");
        assert_eq!(
            file_url(r"C:\Mes pages\été+#1.html"),
            "file:///C:/Mes%20pages/%C3%A9t%C3%A9%2B%231.html"
        );
        assert_eq!(file_url(r"\\serveur\a.pdf"), "file://serveur/a.pdf");
    }
}

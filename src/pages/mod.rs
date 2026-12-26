//! Pages internes `aero://` : HTML autonome, sans JavaScript ni ressource externe. Leurs actions
//! sont des liens (`actions`).
//!
//! Module pur : il reçoit une copie des données et renvoie une réponse complète. Le
//! gestionnaire de schéma (`engine::scheme`) l'appelle depuis le thread IO de CEF.

use std::fmt::Write as _;
use std::hash::{BuildHasher, Hasher, RandomState};

use crate::app::state::{Bookmark, Download, Options, SidebarMode, Source, VISIBLE_FAVORITES};
use crate::json::quote;
use crate::lang::{fill_in, word};
use crate::navigation::{
    CRASHED, Page, display_parts, escape_html, host_of, is_web, parse_internal, query_param,
};
use crate::settings::{ENGINE, is_sandbox_enabled, target_arch_label};
use crate::ui::icons::{Icon, logo};
use crate::ui::theme::{ThemeMode, palette};
use crate::ui::tiles::tile_for;
use crate::update;
use crate::vault;

pub mod actions;
pub mod french;
mod manage;
mod passwords;
mod setup;
pub mod welcome;

/// Pages récentes proposées sur la page Nouvel onglet.
pub const VISIBLE_RECENTS: usize = 3;
const NO_FAVORITES: &str = "<p class=\"empty\">Your favourite pages will appear here</p>";

/// Lien affiché dans une page (favori, page visitée).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub title: String,
    pub url: String,
    /// Dernière visite, en secondes depuis 1970 ; 0 pour un favori.
    pub at: i64,
}

/// Données visibles par les pages, copiées juste avant l'ouverture d'une page interne.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub dark: bool,
    /// Les pages sont en français.
    pub french: bool,
    pub favorites: Vec<Link>,
    /// La plus récente d'abord.
    pub history: Vec<Link>,
    pub downloads: Vec<Download>,
    /// Favoris rangés dans des dossiers.
    pub bookmarks: Vec<Bookmark>,
    /// Navigateurs trouvés sur cet ordinateur.
    pub sources: Vec<Source>,
    pub passwords: vault::Overview,
    pub update: update::Status,
    /// AERO ouvre les liens de Windows.
    pub default: bool,
    pub options: Options,
    pub theme: ThemeMode,
    pub sidebar: SidebarMode,
    /// Dossier des téléchargements.
    pub folder: String,
    /// Clé des actions (voir `actions`).
    pub key: String,
    /// Avance de l'heure locale sur l'heure universelle, en secondes.
    pub offset: i64,
}

impl Snapshot {
    /// Phrase dans la langue de la page, ses `{}` remplis par des valeurs déjà échappées. Pour ce qui
    /// porte une donnée de la personne : sa balise prend `translate="no"` et n'est plus relue.
    fn say(&self, en: &'static str, values: &[&str]) -> String {
        fill_in(self.french, en, values)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    pub status: i32,
    pub csp: String,
    pub body: String,
}

struct Rendered {
    page: Page,
    lang: &'static str,
    title: &'static str,
    css: String,
    main: String,
}

fn render(url: &str, data: &Snapshot) -> Option<Rendered> {
    let (page, query) = parse_internal(url)?;
    let mut title = page.title();
    let mut tiles = Vec::new();
    let main = match page {
        Page::NewTab => newtab(data, &mut tiles),
        Page::Favorites => manage::favorites(data, &mut tiles),
        Page::History => manage::history(data, &mut tiles),
        Page::Downloads => manage::downloads(data),
        Page::Settings => setup::settings(data),
        Page::Passwords => passwords::page(data, &mut tiles),
        Page::Welcome => welcome::page(data),
        Page::About => sheet(
            Icon::Info,
            title,
            "A native web browser for Windows.",
            &about(data.french),
        ),
        Page::Error => {
            let (failure, main) = error(query.unwrap_or_default());
            title = failure;
            main
        }
    };
    let (lang, main) = if data.french {
        ("fr", french::page(&main))
    } else {
        ("en", main)
    };

    let mut css = format!(
        "{}:root[data-theme=light]{{color-scheme:light;{}}}:root[data-theme=dark]{{color-scheme:dark;{}}}",
        include_str!("aero.css"),
        palette(false).css_vars(),
        palette(true).css_vars()
    );
    if data.options.flight == crate::app::state::Flight::Glide {
        css += "body::before,body::after{display:none}";
    }
    if page == Page::Welcome {
        css += &welcome::css(data);
    }
    for (index, tile) in tiles.iter().enumerate() {
        let _ = write!(css, ".t{index}{{{tile}}}");
    }
    Some(Rendered {
        page,
        lang,
        title: word(data.french, title),
        css,
        main,
    })
}

/// Pages dont les réglages ou la recherche demandent le script d'AERO.
fn is_live(page: Page) -> bool {
    matches!(page, Page::Settings | Page::Passwords | Page::Welcome)
}

/// Réponse à une requête `aero://`. Toute adresse hors liste blanche reçoit un 404 vide.
pub fn respond(url: &str, data: &Snapshot) -> Response {
    let Some(Rendered {
        page,
        lang,
        title,
        css,
        main,
    }) = render(url, data)
    else {
        return Response {
            status: 404,
            csp: "default-src 'none'".into(),
            body: String::new(),
        };
    };
    let nonce = nonce();
    // La toile de l'accueil est hors du contenu : une mise à jour ne la remplace pas.
    let (scene, extra) = if page == Page::Welcome {
        (
            "<canvas class=\"tide\" aria-hidden=\"true\"></canvas><p class=\"told\" role=\"status\"></p>",
            welcome::script(),
        )
    } else {
        Default::default()
    };
    let (allowed, script) = if is_live(page) {
        (
            format!("script-src 'nonce-{nonce}'; "),
            format!(
                "<script nonce=\"{nonce}\">{}{extra}</script>",
                include_str!("live.js")
            ),
        )
    } else {
        Default::default()
    };
    Response {
        status: 200,
        csp: format!(
            "default-src 'none'; style-src 'nonce-{nonce}'; {allowed}img-src data:; form-action 'self'; \
             base-uri 'none'; frame-ancestors 'none'"
        ),
        body: format!(
            "<!doctype html><html lang=\"{lang}\" data-theme=\"{}\"><head><meta charset=\"utf-8\">\
             <title>{title}</title><style nonce=\"{nonce}\">{css}</style></head>\
             <body class=\"{}\">{scene}<main>{main}</main>{script}</body></html>",
            if data.dark { "dark" } else { "light" },
            page.host()
        ),
    }
}

/// Script qui met une page ouverte à jour sans la recharger : ni éclair, ni défilement perdu, et
/// le focus reste sur le même lien. Un clic, une glissière ou une palette ouverte ne sont pas
/// interrompus : seul le style suit. Les blocs dépliés et la recherche restent tels quels.
pub fn patch(url: &str, data: &Snapshot) -> Option<String> {
    let Rendered {
        lang,
        title,
        css,
        main,
        ..
    } = render(url, data)?;
    Some(format!(
        "(()=>{{if(location.protocol!=='aero:')return;\
         const s=document.querySelector('style'),m=document.querySelector('main');\
         if(!s||!m||m.querySelector('a:active'))return;\
         const css={},html={};document.documentElement.dataset.patched='';\
         if(s.textContent!==css)s.textContent=css;\
         if(document.activeElement?.matches('[data-do]:not([data-done])'))return;\
         document.documentElement.lang='{lang}';document.title={};\
         const links=()=>[...m.querySelectorAll('h1,a,summary,input')],at=links().indexOf(document.activeElement);\
         const lists=()=>[...m.querySelectorAll('.body')],far=lists().map(e=>e.scrollTop);\
         const open=()=>[...m.querySelectorAll('details')],was=open().filter(d=>d.open).map(d=>d.dataset.k);\
         const q=m.querySelector('[data-filter]')?.value;m.innerHTML=html;\
         for(const d of open())if(was.includes(d.dataset.k))d.open=true;\
         lists().forEach((e,i)=>{{e.scrollTop=far[i]}});\
         const f=m.querySelector('[data-filter]');\
         if(f&&q){{f.value=q;f.dispatchEvent(new Event('input',{{bubbles:true}}))}}\
         if(at>=0){{const l=links();l[Math.min(at,l.length-1)]?.focus({{preventScroll:true}})}}}})()",
        quote(&css),
        quote(&main),
        quote(title)
    ))
}

pub fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let word = part.iter().fold(0, |word, &b| word << 8 | u32::from(b)) << (8 * (3 - part.len()));
        for i in 0..4 {
            let digit = DIGITS[(word >> (18 - 6 * i) & 63) as usize];
            out.push(if i > part.len() { '=' } else { digit as char });
        }
    }
    out
}

/// 128 bits imprévisibles : `RandomState` est semé par le système.
pub fn nonce() -> String {
    let word = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", word(), word())
}

/// Pastille d'un site. Son habillage devient une classe : la CSP bloque l'attribut `style`.
fn tile(url: &str, tiles: &mut Vec<String>) -> String {
    let tile = tile_for(url);
    let (class, content, mut css) = match tile.logo {
        Some(logo) => ("tile logo", logo.svg(), String::new()),
        None => ("tile", escape_html(&tile.letter.to_string()), tile.css()),
    };
    if let Some(tint) = tile.tint {
        let _ = write!(css, "--tint:{};", tint.css());
    }
    let index = tiles
        .iter()
        .position(|known| *known == css)
        .unwrap_or_else(|| {
            tiles.push(css);
            tiles.len() - 1
        });
    format!("<span class=\"{class} t{index}\" aria-hidden=\"true\" translate=\"no\">{content}</span>")
}

/// Liste de pages. `class` choisit la présentation : `grid`, `rows`, et `edit` pour des lignes à boutons.
///
/// Seules une adresse http(s) et une page interne sont cliquables ; `javascript:` et les
/// autres schémas restent du texte.
///
/// `tools` : boutons d'une ligne, d'après son rang, son adresse et son titre déjà échappé.
fn links(
    class: &str,
    links: &[Link],
    tiles: &mut Vec<String>,
    tools: impl Fn(usize, &str, &str) -> String,
) -> String {
    let mut out = format!("<ul class=\"{class}\">");
    for (index, Link { title, url, .. }) in links.iter().enumerate() {
        // `host_of` retire les identifiants : `https://banque.fr@pirate.fr/` affiche `pirate.fr`.
        let host = if is_web(url) {
            host_of(url).to_string()
        } else {
            display_parts(url).0
        };
        let host = escape_html(&host);
        let title = if title.trim().is_empty() {
            host.clone()
        } else {
            escape_html(title)
        };
        let (open, close) = if is_web(url) || parse_internal(url).is_some() {
            (
                format!(
                    "<a class=\"item\" translate=\"no\" title=\"{title}\" href=\"{}\">",
                    escape_html(url)
                ),
                "</a>",
            )
        } else {
            ("<span class=\"item\">".to_string(), "</span>")
        };
        let tile = tile(url, tiles);
        let tools = tools(index, url, &title);
        let _ = write!(
            out,
            "<li>{open}{tile}<span class=\"title\" translate=\"no\">{title}</span><span class=\"host\" translate=\"no\">{host}</span>{close}{tools}</li>"
        );
    }
    out + "</ul>"
}

fn no_tools(_: usize, _: &str, _: &str) -> String {
    String::new()
}

fn newtab(data: &Snapshot, tiles: &mut Vec<String>) -> String {
    let favorites = match &data.favorites[..] {
        [] => NO_FAVORITES.to_string(),
        all => links(
            "grid",
            &all[..all.len().min(VISIBLE_FAVORITES)],
            tiles,
            no_tools,
        ),
    };
    let recents = match &data.history[..] {
        [] => String::new(),
        all => format!(
            "<section aria-labelledby=\"recents\"><div class=\"head\"><h2 id=\"recents\">Recent pages</h2></div>{}</section>",
            links(
                "rows",
                &all[..all.len().min(VISIBLE_RECENTS)],
                tiles,
                no_tools
            )
        ),
    };
    format!(
        "<p class=\"brand\">{logo}</p><h1>Where to?</h1>\
         <form role=\"search\" method=\"get\" action=\"{action}\"><label class=\"search\">{search}\
         <input name=\"q\" type=\"text\" placeholder=\"Search or enter an address\" \
         aria-label=\"Search or enter an address\" autocomplete=\"off\" spellcheck=\"false\">\
         <kbd aria-hidden=\"true\">Ctrl+L</kbd></label></form>\
         <section class=\"shortcuts\" aria-labelledby=\"favorites\"><div class=\"head\"><h2 id=\"favorites\">Favourites</h2>\
         <a href=\"{edit}\" aria-label=\"Edit favourites\">{pencil}Edit</a></div>{favorites}</section>{recents}",
        logo = logo(44),
        action = Page::NewTab.url(),
        search = Icon::Search.svg(20),
        edit = Page::Favorites.url(),
        pencil = Icon::Pencil.svg(16),
    )
}

/// Page simple : en-tête, phrase d'introduction, contenu.
fn sheet(icon: Icon, title: &str, intro: &str, content: &str) -> String {
    format!(
        "<header>{}<h1>{title}</h1></header><p class=\"intro\">{intro}</p>{content}",
        icon.svg(24)
    )
}

fn about(french: bool) -> String {
    let facts = [
        ("Version", env!("CARGO_PKG_VERSION")),
        ("Architecture", target_arch_label()),
        ("Engine", ENGINE),
    ]
    .map(|(name, value)| format!("<dt>{name}</dt><dd translate=\"no\">{}</dd>", escape_html(value)))
    .concat();
    // En français, « Off » dit déjà « Jamais » pour les mises à jour : ici, d'autres mots.
    let (class, icon, state) = if is_sandbox_enabled() {
        ("ok", Icon::Shield, if french { "Enabled" } else { "On" })
    } else {
        ("warn", Icon::ShieldAlert, if french { "Disabled" } else { "Off" })
    };
    format!(
        "<dl>{facts}<dt>Sandbox</dt><dd class=\"{class}\">{}{state}</dd></dl>",
        icon.svg(16)
    )
}

/// Page d'erreur : titre d'après le code Chromium, puis contenu.
fn error(query: &str) -> (&'static str, String) {
    let url = query_param(query, "url").unwrap_or_default();
    let code = query_param(query, "code").and_then(|code| code.parse::<i32>().ok());
    let (icon, title, advice) = match code.unwrap_or_default() {
        -105 | -137 => (
            Icon::CloudOff,
            "Address not found",
            "No site was found at this address. Check the spelling and your connection, then try again.",
        ),
        -106 => (
            Icon::CloudOff,
            "You’re offline",
            "Check your Wi-Fi or Ethernet connection, then try again.",
        ),
        -7 | -118 => (
            Icon::CloudOff,
            "The site took too long",
            "It didn’t answer in time. Check your connection, or try again in a moment.",
        ),
        -102 => (
            Icon::CloudOff,
            "Connection refused",
            "The server refused the connection. Check the address, or try again later.",
        ),
        -299..=-200 => (
            Icon::ShieldAlert,
            "Invalid certificate",
            "This site’s identity couldn’t be verified. To protect your data, AERO didn’t load the page.",
        ),
        CRASHED => (
            Icon::CircleAlert,
            "The page stopped",
            "It ran into a problem. Try again to reload it.",
        ),
        _ => (
            Icon::CloudOff,
            Page::Error.title(),
            "AERO couldn’t load this page. Check the address and your connection, then try again.",
        ),
    };
    // L'onglet nomme la cause ; la page l'explique sous un titre commun.
    let heading = if icon == Icon::CloudOff && code != Some(-106) {
        "This page is unavailable"
    } else {
        title
    };
    let mut main = format!(
        "<div class=\"{}\">{}</div><h1>{heading}</h1><p>{advice}</p>",
        if icon == Icon::ShieldAlert {
            "warn"
        } else {
            "mark"
        },
        icon.svg(32)
    );
    let shown = escape_html(&url);
    if !url.is_empty() {
        let _ = write!(main, "<p class=\"address\" translate=\"no\">{shown}</p>");
    }
    main.push_str("<div class=\"actions\">");
    if is_web(&url) || parse_internal(&url).is_some() {
        let _ = write!(
            main,
            "<a class=\"button primary\" href=\"{shown}\">{}Try again</a>",
            Icon::RotateCw.svg(16)
        );
    }
    let _ = write!(
        main,
        "<a class=\"button\" href=\"{}\">{}Home</a></div>",
        Page::NewTab.url(),
        Icon::House.svg(16)
    );
    if let Some(code) = code.filter(|code| *code != CRASHED) {
        let _ = write!(main, "<p class=\"code\" translate=\"no\">{} {code}</p>", error_name(code));
    }
    (title, main)
}

/// Nom Chromium des échecs les plus courants.
fn error_name(code: i32) -> &'static str {
    match code {
        -7 => "ERR_TIMED_OUT",
        -102 => "ERR_CONNECTION_REFUSED",
        -105 => "ERR_NAME_NOT_RESOLVED",
        -106 => "ERR_INTERNET_DISCONNECTED",
        -118 => "ERR_CONNECTION_TIMED_OUT",
        -137 => "ERR_NAME_RESOLUTION_FAILED",
        -200 => "ERR_CERT_COMMON_NAME_INVALID",
        -201 => "ERR_CERT_DATE_INVALID",
        -202 => "ERR_CERT_AUTHORITY_INVALID",
        _ => "Code",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::error_page_url;

    /// Mêmes liens en favoris et en historique.
    fn snapshot(title: &str, url: &str) -> Snapshot {
        let links = vec![Link {
            title: title.into(),
            url: url.into(),
            at: 0,
        }];
        Snapshot {
            bookmarks: vec![Bookmark {
                folder: title.into(),
                link: links[0].clone(),
            }],
            passwords: vault::Overview {
                logins: vec![(1, url.into(), title.into())],
                never: vec![url.into()],
                found: Some(title.into()),
                ..Default::default()
            },
            favorites: links.clone(),
            history: links,
            ..Snapshot::default()
        }
    }

    fn body(url: &str, data: &Snapshot) -> String {
        let response = respond(url, data);
        assert_eq!(response.status, 200, "{url}");
        response.body
    }

    /// Adresses des liens, sans ceux des actions, qui ne mènent nulle part.
    fn hrefs(body: &str) -> Vec<&str> {
        body.split("href=\"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap())
            .filter(|href| !href.starts_with("?do="))
            .collect()
    }

    #[test]
    fn bytes_become_base64() {
        for (bytes, text) in [("", ""), ("M", "TQ=="), ("Ma", "TWE="), ("Man", "TWFu"), ("Many", "TWFueQ==")] {
            assert_eq!(base64(bytes.as_bytes()), text);
        }
    }

    #[test]
    fn hostile_data_never_changes_the_markup() {
        let hostile = "\"><script>alert('1')</script>&";
        let url = format!("https://exemple.fr/?q={hostile}");
        let marks = |body: &str| ['<', '>', '"', '\''].map(|mark| body.matches(mark).count());
        for page in Page::ALL {
            let address = |failed: &str| {
                if page == Page::Error {
                    error_page_url(-105, failed)
                } else {
                    page.url()
                }
            };
            let attacked = body(&address(&url), &snapshot(hostile, &url));
            let ordinary = body(
                &address("https://exemple.fr/"),
                &snapshot("Titre", "https://exemple.fr/"),
            );
            assert_eq!(marks(&attacked), marks(&ordinary), "{page:?}");
            let shows = !matches!(
                page,
                Page::Downloads | Page::Settings | Page::About | Page::Welcome
            );
            if shows {
                assert!(
                    attacked
                        .contains("&quot;&gt;&lt;script&gt;alert(&#39;1&#39;)&lt;/script&gt;&amp;"),
                    "{page:?}"
                );
            }
        }
        // Une adresse sans titre est affichée à sa place : échappée elle aussi.
        assert!(!body("aero://history/", &snapshot("", "x:<script>")).contains("<script"));
    }

    #[test]
    fn only_web_and_internal_addresses_are_clickable() {
        let pages = |url: &str| {
            let data = snapshot("Lien", url);
            [Page::NewTab, Page::Favorites, Page::History].map(|page| body(&page.url(), &data))
        };
        for url in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            " javascript:alert(1)",
            "data:text/html,x",
            "file:///C:/",
            "aero://pirate/",
        ] {
            for body in pages(url)
                .into_iter()
                .chain([body(&error_page_url(-2, url), &Snapshot::default())])
            {
                assert!(
                    hrefs(&body)
                        .iter()
                        .all(|href| ["aero://newtab/", "aero://favorites/"].contains(href)),
                    "{url}"
                );
                assert!(
                    body.contains(&escape_html(url)) && !body.contains("Réessayer"),
                    "{url}"
                );
            }
        }
        for url in [
            "https://exemple.fr/a?b=c",
            "http://localhost:3000/",
            "aero://settings/",
        ] {
            assert!(
                pages(url).iter().all(|body| hrefs(body).contains(&url)),
                "{url}"
            );
        }
        assert!(
            hrefs(&body(
                &error_page_url(-2, "http://exemple.fr/"),
                &Snapshot::default()
            ))
            .contains(&"http://exemple.fr/")
        );
    }

    #[test]
    fn an_update_carries_the_page_as_one_script_string() {
        let data = snapshot("\"\\\u{2028}\n</script>", "https://exemple.fr/");
        let script = patch("aero://history/", &data).unwrap();
        assert!(!script.contains(['\n', '\u{2028}']));
        assert!(script.contains("\\\\\\u2028") && !script.contains("</script>"));
        assert_eq!(patch("https://exemple.fr/", &data), None);
        assert_eq!(quote("a\"b\\"), "\"a\\\"b\\\\\"");
    }

    #[test]
    fn csp_is_exact_and_its_nonce_is_fresh() {
        let nonces = [(); 2].map(|()| {
            let Response { csp, body, .. } = respond("aero://newtab/", &Snapshot::default());
            let nonce = body.split("<style nonce=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
            assert_eq!(
                csp,
                format!(
                    "default-src 'none'; style-src 'nonce-{nonce}'; img-src data:; form-action 'self'; \
                     base-uri 'none'; frame-ancestors 'none'"
                )
            );
            assert!(nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()));
            nonce
        });
        assert_ne!(nonces[0], nonces[1]);
    }

    #[test]
    fn addresses_outside_the_list_get_an_empty_404() {
        for url in [
            "",
            "aero://",
            "aero://inconnu/",
            "aero://newtab.pirate.fr/",
            "aero://newtab/x",
            "https://exemple.fr/",
        ] {
            let response = respond(url, &Snapshot::default());
            assert_eq!(
                (response.status, response.body.as_str()),
                (404, ""),
                "{url}"
            );
        }
    }

    #[test]
    fn every_page_is_inert_themed_and_has_one_heading() {
        for (dark, theme) in [(false, "light"), (true, "dark")] {
            for data in [
                snapshot("Titre", "https://exemple.fr/"),
                Snapshot::default(),
            ] {
                for page in Page::ALL {
                    let body = body(
                        &page.url(),
                        &Snapshot {
                            dark,
                            ..data.clone()
                        },
                    );
                    assert!(body.starts_with(&format!(
                        "<!doctype html><html lang=\"en\" data-theme=\"{theme}\">"
                    )));
                    // Un seul script, celui d'AERO, là où un lien ne suffit pas.
                    let scripts = body.matches("<script nonce=").count();
                    assert_eq!(scripts, usize::from(is_live(page)), "{page:?}");
                    assert_eq!(body.matches("<script").count(), scripts, "{page:?}");
                    assert!(!body.contains("style="), "{page:?}");
                    // L'accueil contient ses six étapes, montrées une à une.
                    let titles = if page == Page::Welcome { 6 } else { 1 };
                    assert_eq!(body.matches("<h1").count(), titles, "{page:?}");
                    assert_eq!(body.matches("<style").count(), 1, "{page:?}");
                }
            }
        }
    }

    #[test]
    fn new_tab_limits_its_lists_and_explains_empty_ones() {
        let link = |n| Link {
            title: format!("Page {n}"),
            url: format!("https://site{n}.fr/"),
            at: 0,
        };
        let links: Vec<Link> = (0..12).map(link).collect();
        let full = body(
            "aero://newtab/",
            &Snapshot {
                favorites: links.clone(),
                history: links,
                ..Default::default()
            },
        );
        assert_eq!(
            full.matches("<li>").count(),
            VISIBLE_FAVORITES + VISIBLE_RECENTS
        );
        let empty = body("aero://newtab/", &Snapshot::default());
        assert!(
            empty.contains("Your favourite pages will appear here") && !empty.contains("Resume")
        );
    }

    #[test]
    fn error_titles_follow_chromium_codes() {
        for (code, title) in [
            (-105, "Address not found"),
            (-137, "Address not found"),
            (-106, "You’re offline"),
            (-7, "The site took too long"),
            (-118, "The site took too long"),
            (-102, "Connection refused"),
            (-199, "Page unavailable"),
            (-200, "Invalid certificate"),
            (-299, "Invalid certificate"),
            (-300, "Page unavailable"),
        ] {
            let body = body(
                &error_page_url(code, "https://exemple.fr/"),
                &Snapshot::default(),
            );
            assert!(body.contains(&format!("<title>{title}</title>")), "{code}");
            let own = matches!(code, -106 | -299..=-200);
            let heading = if own {
                title
            } else {
                "This page is unavailable"
            };
            assert!(
                body.contains(&format!("<h1>{heading}</h1>"))
                    && body.contains(&format!(" {code}</p>")),
                "{code}"
            );
        }
        let crashed = body(
            &error_page_url(CRASHED, "https://exemple.fr/"),
            &Snapshot::default(),
        );
        assert!(crashed.contains("<h1>The page stopped</h1>"));
        assert!(!crashed.contains("class=\"code\""));
        for url in ["aero://error/", "aero://error/?code=<b>&url="] {
            let response = respond(url, &Snapshot::default());
            assert!(
                response.body.contains("<h1>This page is unavailable</h1>")
                    && !response.body.contains("<b>"),
                "{url}"
            );
        }
    }

    /// Écrit quelques pages dans `AERO_PAGES`, pour les voir dans n'importe quel navigateur.
    #[test]
    #[ignore = "écrit des fichiers"]
    fn write_pages_to_look_at() {
        use crate::app::state::{Progress, Source, Summary};
        use crate::import::{Browser, Profile};
        let folder = std::path::PathBuf::from(std::env::var_os("AERO_PAGES").expect("AERO_PAGES"));
        let source = |browser, name: &str, progress| Source {
            profile: Profile {
                browser,
                name: name.into(),
                path: Default::default(),
                icon: String::new(),
            },
            progress,
        };
        let done = Summary { bookmarks: 214, visits: 1830 };
        let login = |id: u32, site: &str| (id, format!("https://{site}"), "someone".into());
        for (theme, dark, french) in [
            ("light", false, false),
            ("dark", true, false),
            ("fr", false, true),
        ] {
            for (name, page) in [
                ("newtab", Page::NewTab),
                ("favorites", Page::Favorites),
                ("history", Page::History),
                ("downloads", Page::Downloads),
                ("welcome", Page::Welcome),
                ("settings", Page::Settings),
                ("passwords", Page::Passwords),
                ("newtab", Page::NewTab),
                ("favorites", Page::Favorites),
                ("history", Page::History),
            ] {
                let data = Snapshot {
                    dark,
                    french,
                    sources: vec![
                        source(Browser::Chrome, "Person 1", Progress::Done(done)),
                        source(Browser::Edge, "Profile 1", Progress::Idle),
                        source(Browser::Zen, "Default", Progress::Running),
                    ],
                    passwords: vault::Overview {
                        logins: if dark || french { vec![login(1, "example.org"), login(2, "github.com")] } else { vec![] },
                        ..Default::default()
                    },
                    favorites: [
                        ("YouTube", "https://www.youtube.com/"),
                        ("Gmail", "https://mail.google.com/"),
                        ("Figma", "https://www.figma.com/"),
                        ("Spotify", "https://open.spotify.com/"),
                        ("Amazon", "https://www.amazon.fr/"),
                        ("Google Docs", "https://docs.google.com/document/"),
                    ]
                    .map(|(title, url)| Link { title: title.into(), url: url.into(), at: 0 })
                    .into(),
                    ..snapshot("Example", "https://example.org/")
                };
                let page = body(&page.url(), &data).replace("aero://welcome/", "");
                std::fs::write(folder.join(format!("{name}-{theme}.html")), page).unwrap();
            }
        }
    }
}

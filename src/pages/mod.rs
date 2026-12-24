//! Pages internes `aero://` : HTML autonome, sans JavaScript ni ressource externe. Leurs actions
//! sont des liens (`actions`).
//!
//! Module pur : il reçoit une copie des données et renvoie une réponse complète. Le
//! gestionnaire de schéma (`engine::scheme`) l'appelle depuis le thread IO de CEF.

use std::fmt::Write as _;
use std::hash::{BuildHasher, Hasher, RandomState};

use crate::app::state::{Download, Options, SidebarMode, VISIBLE_FAVORITES};
use crate::navigation::{
    CRASHED, Page, display_parts, escape_html, host_of, is_web, parse_internal, query_param,
};
use crate::settings::{ENGINE, is_sandbox_enabled, target_arch_label};
use crate::ui::icons::{Icon, logo};
use crate::ui::theme::{DARK, LIGHT, ThemeMode};
use crate::ui::tiles::tile_for;

pub mod actions;
mod manage;

/// Pages récentes proposées sur la page Nouvel onglet.
pub const VISIBLE_RECENTS: usize = 3;
const NO_FAVORITES: &str = "<p class=\"empty\">Vos pages préférées apparaîtront ici</p>";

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
    pub favorites: Vec<Link>,
    /// La plus récente d'abord.
    pub history: Vec<Link>,
    pub downloads: Vec<Download>,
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

#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    pub status: i32,
    pub csp: String,
    pub body: String,
}

struct Rendered {
    page: Page,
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
        Page::Settings => manage::settings(data),
        Page::About => sheet(
            Icon::Info,
            title,
            "Navigateur web natif pour Windows.",
            &about(),
        ),
        Page::Error => {
            let (failure, main) = error(query.unwrap_or_default());
            title = failure;
            main
        }
    };

    let mut css = format!(
        "{}:root[data-theme=light]{{color-scheme:light;{}}}:root[data-theme=dark]{{color-scheme:dark;{}}}",
        include_str!("aero.css"),
        LIGHT.css_vars(),
        DARK.css_vars()
    );
    for (index, tile) in tiles.iter().enumerate() {
        let _ = write!(css, ".t{index}{{{tile}}}");
    }
    Some(Rendered {
        page,
        title,
        css,
        main,
    })
}

/// Réponse à une requête `aero://`. Toute adresse hors liste blanche reçoit un 404 vide.
pub fn respond(url: &str, data: &Snapshot) -> Response {
    let Some(Rendered {
        page,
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
    Response {
        status: 200,
        csp: format!(
            "default-src 'none'; style-src 'nonce-{nonce}'; img-src data:; form-action 'self'; \
             base-uri 'none'; frame-ancestors 'none'"
        ),
        body: format!(
            "<!doctype html><html lang=\"fr\" data-theme=\"{}\"><head><meta charset=\"utf-8\">\
             <title>{title}</title><style nonce=\"{nonce}\">{css}</style></head>\
             <body class=\"{}\"><main>{main}</main></body></html>",
            if data.dark { "dark" } else { "light" },
            page.host()
        ),
    }
}

/// Script qui met une page ouverte à jour sans la recharger : ni éclair, ni défilement perdu, et
/// le focus reste sur le même lien. Un clic en cours n'est pas interrompu.
pub fn patch(url: &str, data: &Snapshot) -> Option<String> {
    let Rendered { css, main, .. } = render(url, data)?;
    Some(format!(
        "(()=>{{if(location.protocol!=='aero:')return;\
         const s=document.querySelector('style'),m=document.querySelector('main');\
         if(!s||!m||m.querySelector('a:active,details[open]:not(:has(a:focus))'))return;\
         const links=()=>[...m.querySelectorAll('a,summary')],at=links().indexOf(document.activeElement);\
         const css={},html={};if(s.textContent!==css)s.textContent=css;m.innerHTML=html;\
         if(at>=0){{const l=links();l[Math.min(at,l.length-1)]?.focus({{preventScroll:true}})}}}})()",
        js_string(&css),
        js_string(&main)
    ))
}

/// Littéral JavaScript.
fn js_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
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
    let css = tile.css();
    let index = tiles
        .iter()
        .position(|known| *known == css)
        .unwrap_or_else(|| {
            tiles.push(css);
            tiles.len() - 1
        });
    let letter = escape_html(&tile.letter.to_string());
    format!("<span class=\"tile t{index}\" aria-hidden=\"true\">{letter}</span>")
}

/// Liste de pages. `class` choisit la présentation : `grid`, `rows` ou `cards`.
///
/// Seules une adresse http(s) et une page interne sont cliquables ; `javascript:` et les
/// autres schémas restent du texte.
///
/// `remove` : clé, action et nom de la liste, pour un bouton qui retire la ligne.
fn links(
    class: &str,
    links: &[Link],
    tiles: &mut Vec<String>,
    remove: Option<(&str, &str, &str)>,
) -> String {
    let mut out = format!("<ul class=\"{class}\">");
    for Link { title, url, .. } in links {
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
                    "<a class=\"item\" title=\"{title}\" href=\"{}\">",
                    escape_html(url)
                ),
                "</a>",
            )
        } else {
            ("<span class=\"item\">".to_string(), "</span>")
        };
        let tile = tile(url, tiles);
        let remove = remove.map_or_else(String::new, |(key, action, list)| {
            format!(
                "<a class=\"remove\" role=\"button\" aria-label=\"Retirer {title} {list}\" href=\"{}\">{}</a>",
                actions::href(key, action, url),
                Icon::X.svg(16)
            )
        });
        let _ = write!(
            out,
            "<li>{open}{tile}<span class=\"title\">{title}</span><span class=\"host\">{host}</span>{close}{remove}</li>"
        );
    }
    out + "</ul>"
}

fn newtab(data: &Snapshot, tiles: &mut Vec<String>) -> String {
    let favorites = match &data.favorites[..] {
        [] => NO_FAVORITES.to_string(),
        all => links(
            "grid",
            &all[..all.len().min(VISIBLE_FAVORITES)],
            tiles,
            None,
        ),
    };
    let recents = match &data.history[..] {
        [] => String::new(),
        all => format!(
            "<section aria-labelledby=\"recents\"><div class=\"head\"><h2 id=\"recents\">Reprendre</h2></div>{}</section>",
            links("rows", &all[..all.len().min(VISIBLE_RECENTS)], tiles, None)
        ),
    };
    format!(
        "<p class=\"brand\">{logo}</p><h1>Où allons-nous&nbsp;?</h1>\
         <form role=\"search\" method=\"get\" action=\"{action}\"><label class=\"search\">{search}\
         <input name=\"q\" type=\"text\" placeholder=\"Rechercher ou saisir une adresse\" \
         aria-label=\"Rechercher ou saisir une adresse\" autocomplete=\"off\" spellcheck=\"false\">\
         <kbd aria-hidden=\"true\">Ctrl+L</kbd></label></form>\
         <section class=\"shortcuts\" aria-labelledby=\"favorites\"><div class=\"head\"><h2 id=\"favorites\">Favoris</h2>\
         <a href=\"{edit}\" aria-label=\"Modifier les favoris\">{pencil}Modifier</a></div>{favorites}</section>{recents}",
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

fn about() -> String {
    let facts = [
        ("Version", env!("CARGO_PKG_VERSION")),
        ("Architecture", target_arch_label()),
        ("Moteur", ENGINE),
    ]
    .map(|(name, value)| format!("<dt>{name}</dt><dd>{}</dd>", escape_html(value)))
    .concat();
    let (class, icon, state) = if is_sandbox_enabled() {
        ("ok", Icon::Shield, "Actif")
    } else {
        ("warn", Icon::ShieldAlert, "Inactif")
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
            "Adresse introuvable",
            "Aucun site n’a été trouvé à cette adresse. Vérifiez son orthographe et votre connexion, puis réessayez.",
        ),
        -106 => (
            Icon::CloudOff,
            "Vous êtes hors ligne",
            "Vérifiez votre connexion Wi-Fi ou Ethernet, puis réessayez.",
        ),
        -7 | -118 => (
            Icon::CloudOff,
            "Délai dépassé",
            "Le site met trop de temps à répondre. Vérifiez votre connexion ou réessayez dans un instant.",
        ),
        -102 => (
            Icon::CloudOff,
            "Connexion refusée",
            "Le serveur a refusé la connexion. Vérifiez l’adresse ou réessayez plus tard.",
        ),
        -299..=-200 => (
            Icon::ShieldAlert,
            "Certificat non valide",
            "L’identité de ce site n’a pas pu être vérifiée. AERO n’a pas chargé la page pour protéger vos données.",
        ),
        CRASHED => (
            Icon::CircleAlert,
            "La page s’est arrêtée",
            "Elle a rencontré un problème. Réessayez pour la recharger.",
        ),
        _ => (
            Icon::CloudOff,
            Page::Error.title(),
            "AERO n’a pas pu charger cette page. Vérifiez l’adresse et votre connexion, puis réessayez.",
        ),
    };
    // L'onglet nomme la cause ; la page l'explique sous un titre commun.
    let heading = if icon == Icon::CloudOff && code != Some(-106) {
        "Cette page est inaccessible"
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
        let _ = write!(main, "<p class=\"address\">{shown}</p>");
    }
    main.push_str("<div class=\"actions\">");
    if is_web(&url) || parse_internal(&url).is_some() {
        let _ = write!(
            main,
            "<a class=\"button primary\" href=\"{shown}\">{}Réessayer</a>",
            Icon::RotateCw.svg(16)
        );
    }
    let _ = write!(
        main,
        "<a class=\"button\" href=\"{}\">{}Retour à l’accueil</a></div>",
        Page::NewTab.url(),
        Icon::House.svg(16)
    );
    if let Some(code) = code.filter(|code| *code != CRASHED) {
        let _ = write!(main, "<p class=\"code\">{} {code}</p>", error_name(code));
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
            if !matches!(page, Page::Downloads | Page::Settings | Page::About) {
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
        assert_eq!(js_string("a\"b\\"), "\"a\\\"b\\\\\"");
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
                        "<!doctype html><html lang=\"fr\" data-theme=\"{theme}\">"
                    )));
                    assert!(
                        !body.contains("<script") && !body.contains("style="),
                        "{page:?}"
                    );
                    assert_eq!(
                        (body.matches("<h1").count(), body.matches("<style").count()),
                        (1, 1),
                        "{page:?}"
                    );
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
            empty.contains("Vos pages préférées apparaîtront ici") && !empty.contains("Reprendre")
        );
    }

    #[test]
    fn error_titles_follow_chromium_codes() {
        for (code, title) in [
            (-105, "Adresse introuvable"),
            (-137, "Adresse introuvable"),
            (-106, "Vous êtes hors ligne"),
            (-7, "Délai dépassé"),
            (-118, "Délai dépassé"),
            (-102, "Connexion refusée"),
            (-199, "Page inaccessible"),
            (-200, "Certificat non valide"),
            (-299, "Certificat non valide"),
            (-300, "Page inaccessible"),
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
                "Cette page est inaccessible"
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
        assert!(crashed.contains("<h1>La page s’est arrêtée</h1>"));
        assert!(!crashed.contains("class=\"code\""));
        for url in ["aero://error/", "aero://error/?code=<b>&url="] {
            let response = respond(url, &Snapshot::default());
            assert!(
                response
                    .body
                    .contains("<h1>Cette page est inaccessible</h1>")
                    && !response.body.contains("<b>"),
                "{url}"
            );
        }
    }
}

//! Pages internes `aero://` : HTML autonome, sans JavaScript ni ressource externe. Leurs actions
//! sont des liens (`actions`).
//!
//! Module pur : il reçoit une copie des données et renvoie une réponse complète. Le
//! gestionnaire de schéma (`engine::scheme`) l'appelle depuis le thread IO de CEF.

use std::fmt::Write as _;
use std::hash::{BuildHasher, Hasher, RandomState};

use crate::ai::{Desk, Finder, finders};
use crate::app::state::{Bookmark, Download, Flight, Options, SidebarMode, Source};
use crate::json::quote;
use crate::lang::{fill_in, word};
use crate::navigation::{
    CRASHED, DANGER, Page, display_parts, escape_html, host_of, is_web, parse_internal, query_param,
};
use crate::settings::{ENGINE, is_sandbox_enabled, target_arch_label};
use crate::ui::icons::{Icon, logo};
use crate::ui::theme::{GLOW, ThemeMode, palette};
use crate::ui::tiles::{self, tile_for};
use crate::update;
use crate::vault;

pub mod actions;
pub mod french;
pub mod home;
mod manage;
mod passwords;
mod setup;
mod talk;
pub mod welcome;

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
    /// Page Nouvel onglet : des sites seulement, rien de `history`.
    pub home: home::Landing,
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
    /// Conversation de l'onglet, pour la page de réponse et le panneau.
    pub desk: Desk,
    /// Une session ChatGPT est ouverte dans AERO.
    pub chatgpt: bool,
    pub theme: ThemeMode,
    pub sidebar: SidebarMode,
    /// Dossier des téléchargements.
    pub folder: String,
    /// Clé des actions (voir `actions`).
    pub key: String,
    /// Sites où le bloqueur ne retire rien.
    pub spared: Vec<String>,
    /// Avance de l'heure locale sur l'heure universelle, en secondes.
    pub offset: i64,
}

impl Snapshot {
    /// Phrase dans la langue de la page, ses `{}` remplis par des valeurs déjà échappées. Pour ce qui
    /// porte une donnée de la personne : sa balise prend `translate="no"` et n'est plus relue.
    fn say(&self, en: &'static str, values: &[&str]) -> String {
        fill_in(self.french, en, values)
    }

    /// Nom d'une destination de recherche, en anglais.
    fn finder(&self, finder: Finder) -> &'static str {
        match finder {
            Finder::Engine => self.options.engine.label(),
            _ => finder.label(),
        }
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
    title: String,
    css: String,
    main: String,
    /// Données de la page Nouvel onglet, en JSON.
    home: String,
}

/// Pages de l'assistant : `talk.js` les tient à jour sur place.
fn talks(page: Page) -> bool {
    matches!(page, Page::Ask | Page::Chat)
}

fn render(url: &str, data: &Snapshot) -> Option<Rendered> {
    let (page, query) = parse_internal(url)?;
    let mut title = page.title();
    let mut tiles = Vec::new();
    let main = match page {
        Page::NewTab => search(data, &mut tiles),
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
        Page::Ask | Page::Chat => {
            talk::parts(page, data, query.unwrap_or_default(), &mut tiles).concat()
        }
        Page::Error => {
            let (failure, main) = error(query.unwrap_or_default(), &data.key);
            title = failure;
            main
        }
    };
    let (lang, main) = match data.french {
        true if talks(page) => ("fr", main),
        true => ("fr", french::page(&main)),
        false => ("en", main),
    };
    let home = match page {
        Page::NewTab => home::data(data, &main, &mut tiles),
        _ => String::new(),
    };
    let asked = (page == Page::Ask).then(|| talk::title(data, query.unwrap_or_default()));

    let mut css = format!(
        "{}:root[data-theme=light]{{color-scheme:light;{}}}:root[data-theme=dark]{{color-scheme:dark;{}}}",
        include_str!("aero.css"),
        palette(false).css_vars(),
        palette(true).css_vars()
    );
    if data.options.flight == Flight::Glide {
        css += "body::before,body::after{display:none}";
    }
    if page == Page::Welcome {
        css += &welcome::css(data);
    }
    if talks(page) {
        css += include_str!("talk.css");
        if data.options.flight == Flight::Glide {
            css += talk::STILL;
        }
    }
    if page == Page::NewTab {
        css += include_str!("home.css");
        css += &field();
    }
    css += &tiles_css(&tiles);
    Some(Rendered {
        page,
        lang,
        title: asked
            .flatten()
            .unwrap_or_else(|| word(data.french, title).into()),
        css,
        main,
        home,
    })
}

/// Pages dont le contenu, les réglages ou la recherche demandent le script d'AERO.
fn is_live(page: Page) -> bool {
    matches!(
        page,
        Page::NewTab | Page::Settings | Page::Passwords | Page::Welcome
    ) || talks(page)
}

/// Réponse à une requête `aero://`. Toute adresse hors liste blanche reçoit un 404 vide.
pub fn respond(url: &str, data: &Snapshot) -> Response {
    let Some(Rendered {
        page,
        lang,
        title,
        css,
        main,
        home,
    }) = render(url, data)
    else {
        return Response {
            status: 404,
            csp: "default-src 'none'".into(),
            body: String::new(),
        };
    };
    let nonce = nonce();
    // Hors du contenu : une mise à jour ne remplace ni la toile de l'accueil, ni le champ d'une
    // conversation.
    let (scene, dock, extra) = match page {
        Page::NewTab => (
            "<canvas class=\"view\" aria-hidden=\"true\"></canvas>",
            format!("<script type=\"application/json\" id=\"data\">{home}</script>"),
            home::script(),
        ),
        Page::Welcome => (
            "<canvas class=\"tide\" aria-hidden=\"true\"></canvas><p class=\"told\" role=\"status\"></p>",
            String::new(),
            welcome::script(),
        ),
        page if talks(page) => (
            talk::SCENE,
            talk::dock(page, data),
            include_str!("talk.js").into(),
        ),
        _ => Default::default(),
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
    // Le paysage est fait d'images d'AERO, lues par son script (`home::image`).
    let images = match page {
        Page::NewTab => "connect-src 'self'; img-src data: 'self'",
        _ => "img-src data:",
    };
    Response {
        status: 200,
        csp: format!(
            "default-src 'none'; style-src 'nonce-{nonce}'; {allowed}{images}; form-action 'self'; \
             base-uri 'none'; frame-ancestors 'none'"
        ),
        body: format!(
            "<!doctype html><html lang=\"{lang}\" data-theme=\"{}\"><head><meta charset=\"utf-8\">\
             <title>{}</title><style nonce=\"{nonce}\">{css}</style></head>\
             <body class=\"{}\">{scene}<main>{main}</main>{dock}{script}</body></html>",
            if data.dark { "dark" } else { "light" },
            escape_html(&title),
            page.host()
        ),
    }
}

/// Script qui met une page ouverte à jour sans la recharger : ni éclair, ni défilement perdu, et
/// le focus reste sur le même lien. Un clic, une glissière ou une palette ouverte ne sont pas
/// interrompus : seul le style suit. Les blocs dépliés et la recherche restent tels quels.
pub fn patch(url: &str, data: &Snapshot) -> Option<String> {
    let Rendered {
        page,
        lang,
        title,
        css,
        main,
        home,
    } = render(url, data)?;
    if page == Page::NewTab {
        // Le paysage est cher à refaire : la page change elle-même ce qui a changé. Elle seule sait si
        // une main y tient quelque chose.
        let theme = if data.dark { "dark" } else { "light" };
        return Some(format!(
            "(()=>{{if(location.protocol!=='aero:')return;\
             const s=document.querySelector('style'),r=document.documentElement,css={};\
             if(s&&s.textContent!==css)s.textContent=css;\
             r.dataset.theme='{theme}';r.lang='{lang}';document.title={};\
             window.home?.update({home})}})()",
            quote(&css),
            quote(&title)
        ));
    }
    if talks(page) {
        // Remplacer le contenu effacerait la question en cours de frappe et rejouerait la réponse.
        return Some(format!("{};{}", restyle(url, data)?, push(page, data)));
    }
    Some(format!(
        "(()=>{{if(location.protocol!=='aero:')return;\
         const s=document.querySelector('style'),m=document.querySelector('main');\
         if(!s||!m||m.querySelector('a:active'))return;\
         const css={},html={};document.documentElement.dataset.patched='';\
         if(s.textContent!==css)s.textContent=css;\
         if(document.activeElement?.matches('[data-do]:not([data-done])'))return;\
         document.documentElement.lang='{lang}';document.title={};\
         const on=document.activeElement??m,steps=()=>[...m.querySelectorAll('.step')],step=steps().indexOf(on.closest('.step'));\
         const links=()=>[...(steps()[step]??m).querySelectorAll('h1,a,summary,input')],old=links(),at=old.indexOf(on);\
         const near=on.closest('.account')?1:on.closest('nav')?at-old.length:at;\
         const lists=()=>[...m.querySelectorAll('.body')],far=lists().map(e=>e.scrollTop);\
         const open=()=>[...m.querySelectorAll('details')],was=open().filter(d=>d.open).map(d=>d.dataset.k);\
         const q=m.querySelector('[data-filter]')?.value;m.innerHTML=html;\
         for(const d of open())if(was.includes(d.dataset.k))d.open=true;\
         lists().forEach((e,i)=>{{e.scrollTop=far[i]}});\
         const f=m.querySelector('[data-filter]');\
         if(f&&q){{f.value=q;f.dispatchEvent(new Event('input',{{bubbles:true}}))}}\
         if(at>=0){{const l=links();(l.at(near)??l.at(-1))?.focus({{preventScroll:true}})}}}})()",
        quote(&css),
        quote(&main),
        quote(&title)
    ))
}

/// Le style seul : le panneau suit la couleur et l'allure d'AERO sans perdre ce qu'on y écrit.
pub fn restyle(url: &str, data: &Snapshot) -> Option<String> {
    let css = quote(&render(url, data)?.css);
    Some(format!(
        "(()=>{{if(location.protocol!=='aero:')return;\
         const s=document.querySelector('style');if(s)s.textContent={css}}})()"
    ))
}

/// Script qui met une conversation affichée à jour pendant qu'elle s'écrit, sans toucher au reste.
/// `page` : `Page::Ask` ou `Page::Chat`.
pub fn push(page: Page, data: &Snapshot) -> String {
    talk::push(page, data)
}

pub fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let word =
            part.iter().fold(0, |word, &b| word << 8 | u32::from(b)) << (8 * (3 - part.len()));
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
    let (class, content, css) = match tile.logo {
        Some(logo) => ("tile logo", logo.svg(), String::new()),
        None if tile == tiles::AERO => ("tile", logo(24), tile.css()),
        None => ("tile", escape_html(&tile.letter.to_string()), tile.css()),
    };
    let name = tile_name(&css);
    if !tiles.contains(&css) {
        tiles.push(css);
    }
    format!("<span class=\"{class} {name}\" aria-hidden=\"true\" translate=\"no\">{content}</span>")
}

/// Classe d'une pastille, tirée de son habillage : la même d'une mise à jour à l'autre.
fn tile_name(css: &str) -> String {
    let mix = |sum: u64, b| (sum ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3);
    format!("t{:x}", css.bytes().fold(0xCBF2_9CE4_8422_2325, mix))
}

fn tiles_css(tiles: &[String]) -> String {
    let rule = |css: &String| format!(".{}{{{css}}}", tile_name(css));
    tiles.iter().map(rule).collect()
}

/// Liste de pages. `class` choisit la présentation : `rows`, et `edit` pour des lignes à boutons.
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

/// Lumière que porte le champ d'un nouvel onglet quand AERO répond : les mêmes cercles que dans la
/// vraie barre, qui a sa forme.
fn field() -> String {
    let mut css = String::new();
    for (night, theme) in ["light", "dark"].into_iter().enumerate() {
        let pools = GLOW.map(|(x, y, reach, color, force)| {
            // Le même fondu que `Canvas::pool`.
            let stops = [0.0f32, 0.2, 0.4, 0.6, 0.8, 1.0].map(|t| {
                let ink = color.fade(force[night] * (1.0 - t * t * (3.0 - 2.0 * t)));
                format!("{} {:.0}%", ink.css(), t * 100.0)
            });
            format!(
                "radial-gradient(circle {reach}px at calc(100% - {}px) {}px,{})",
                x,
                y,
                stops.join(",")
            )
        });
        let _ = write!(
            css,
            "[data-theme={theme}] .lit{{--light:{}}}",
            pools.join(",")
        );
    }
    css
}

/// Le champ de recherche. Ce n'en est pas un : la vraie barre s'ouvre par-dessus, à la même place,
/// sur la destination touchée.
fn search(data: &Snapshot, tiles: &mut Vec<String>) -> String {
    let chosen = data.options.finder;
    let open = |finder: Finder| actions::href(&data.key, "search", finder.key());
    let mut choices = String::new();
    for &finder in finders() {
        let name = data.finder(finder);
        let (mark, does) = match finder {
            Finder::Aero => (tile(&Page::Ask.url(), tiles), "Ask AERO".into()),
            Finder::Engine => (String::new(), format!("Search with {name}")),
            _ => (String::new(), format!("Ask {name}")),
        };
        let current = if finder == chosen {
            " aria-current=\"true\""
        } else {
            ""
        };
        let _ = write!(
            choices,
            "<a draggable=\"false\" aria-label=\"{does}\" href=\"{}\"{current}>{mark}{name}</a>",
            open(finder)
        );
    }
    format!(
        "<div class=\"search{lit}\" role=\"search\"><a class=\"field\" draggable=\"false\" href=\"{}\">{}\
         <span>{}</span></a><div class=\"finders\">{choices}</div></div>",
        open(chosen),
        Icon::Search.svg(20),
        chosen.hint(),
        lit = if chosen == Finder::Aero { " lit" } else { "" },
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
    .map(|(name, value)| {
        format!(
            "<dt>{name}</dt><dd translate=\"no\">{}</dd>",
            escape_html(value)
        )
    })
    .concat();
    // En français, « Off » dit déjà « Jamais » pour les mises à jour : ici, d'autres mots.
    let (class, icon, state) = if is_sandbox_enabled() {
        ("ok", Icon::Shield, if french { "Enabled" } else { "On" })
    } else {
        (
            "warn",
            Icon::ShieldAlert,
            if french { "Disabled" } else { "Off" },
        )
    };
    format!(
        "<dl>{facts}<dt>Sandbox</dt><dd class=\"{class}\">{}{state}</dd></dl>",
        icon.svg(16)
    )
}

/// Page d'erreur : titre d'après le code Chromium, puis contenu.
fn error(query: &str, key: &str) -> (&'static str, String) {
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
        DANGER => (
            Icon::ShieldAlert,
            "Dangerous site",
            "A public list says this site steals passwords or tricks people. AERO didn’t open it.",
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
    if code == Some(DANGER) {
        let _ = write!(
            main,
            "<a class=\"button primary\" href=\"{}\">{}Home</a><a class=\"button\" href=\"{}\">Open anyway</a></div>",
            Page::NewTab.url(),
            Icon::House.svg(16),
            actions::href(key, "risk", &url),
        );
        return (title, main);
    }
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
        let _ = write!(
            main,
            "<p class=\"code\" translate=\"no\">{} {code}</p>",
            error_name(code)
        );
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
    use crate::ai::talk::{Step, Talk, Turn};
    use crate::ai::{Finder, web};
    use crate::app::state::{Favorite, State};
    use crate::navigation::error_page_url;
    use crate::ui::layout::Rect;
    use crate::ui::menu;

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
            home: home::Landing::of(&visited(title, url)),
            favorites: links.clone(),
            history: links,
            desk: Desk {
                talk: Talk {
                    turns: vec![Turn {
                        question: title.into(),
                        answer: format!("{title} [1]"),
                        sources: vec![web::Source {
                            title: title.into(),
                            url: url.into(),
                            text: title.into(),
                        }],
                        searched: Some(title.into()),
                        page: Some((title.into(), url.into())),
                        next: vec![title.into()],
                        step: Step::Done,
                    }],
                    ..Talk::default()
                },
                page: Some((title.into(), url.into())),
                ..Desk::default()
            },
            ..Snapshot::default()
        }
    }

    /// Un navigateur où tout porte ce titre et cette adresse.
    fn visited(title: &str, url: &str) -> State {
        let mut state = State::new(2);
        let link = Link {
            title: title.into(),
            url: url.into(),
            at: crate::app::dates::unix_now(),
        };
        state.history = vec![link.clone()];
        state.bookmarks = vec![Bookmark {
            folder: title.into(),
            link,
        }];
        state.restore_home("");
        state.spaces[0].favorites = vec![Favorite::new(title, url)];
        state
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
        for (bytes, text) in [
            ("", ""),
            ("M", "TQ=="),
            ("Ma", "TWE="),
            ("Man", "TWFu"),
            ("Many", "TWFueQ=="),
        ] {
            assert_eq!(base64(bytes.as_bytes()), text);
        }
    }

    #[test]
    fn hostile_data_never_changes_the_markup() {
        let hostile = "\"><script>alert('1')</script>&";
        let url = format!("https://exemple.fr/?q={hostile}");
        let marks = |body: &str| ['<', '>', '"', '\''].map(|mark| body.matches(mark).count());
        for page in Page::ALL {
            let address = |failed: &str| match page {
                Page::Error => error_page_url(-105, failed),
                Page::Ask => Finder::Aero.url(failed),
                _ => page.url(),
            };
            let attacked = body(&address(&url), &snapshot(hostile, &url));
            let ordinary = body(
                &address("https://exemple.fr/"),
                &snapshot("Titre", "https://exemple.fr/"),
            );
            if page != Page::NewTab {
                assert_eq!(marks(&attacked), marks(&ordinary), "{page:?}");
            }
            // La page Nouvel onglet ne montre aucun titre ; `home` vérifie ses données.
            let shows = !matches!(
                page,
                Page::NewTab | Page::Downloads | Page::Settings | Page::About | Page::Welcome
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
            [Page::Favorites, Page::History].map(|page| body(&page.url(), &data))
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
                    hrefs(&body).iter().all(|href| *href == "aero://newtab/"),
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
        let pages = [
            ("aero://history/", "", "img-src data:"),
            (
                "aero://settings/",
                "script-src 'nonce-{}'; ",
                "img-src data:",
            ),
            (
                "aero://newtab/",
                "script-src 'nonce-{}'; ",
                "connect-src 'self'; img-src data: 'self'",
            ),
            (
                "aero://newtab/",
                "script-src 'nonce-{}'; ",
                "connect-src 'self'; img-src data: 'self'",
            ),
        ];
        let nonces = pages.map(|(url, script, images)| {
            let Response { csp, body, .. } = respond(url, &Snapshot::default());
            let nonce = body.split("<style nonce=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
            let script = script.replace("{}", &nonce);
            assert_eq!(
                csp,
                format!(
                    "default-src 'none'; style-src 'nonce-{nonce}'; {script}{images}; form-action 'self'; \
                     base-uri 'none'; frame-ancestors 'none'"
                )
            );
            assert!(nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()));
            nonce
        });
        assert_ne!(nonces[2], nonces[3]);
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
                    let home = page == Page::NewTab;
                    let given = body.matches("<script type=\"application/json\"").count();
                    assert_eq!(given, usize::from(home), "{page:?}");
                    assert_eq!(body.matches("<script").count(), scripts + given, "{page:?}");
                    assert!(!body.contains("style="), "{page:?}");
                    // L'accueil contient ses sept étapes, montrées une à une.
                    let titles = match page {
                        Page::Welcome => 7,
                        // Un paysage : l'heure, les dossiers et leurs sites se présentent seuls.
                        Page::NewTab => 0,
                        _ => 1,
                    };
                    assert_eq!(body.matches("<h1").count(), titles, "{page:?}");
                    assert_eq!(body.matches("<style").count(), 1, "{page:?}");
                }
            }
        }
    }

    #[test]
    fn the_field_of_a_new_tab_lies_under_the_real_bar() {
        let page = body("aero://newtab/", &Snapshot::default());
        // Les nombres d'une déclaration d'aero.css.
        let numbers = |rule: &str, name: &str| -> Vec<f32> {
            let rule = page.split_once(&format!("\n{rule} {{")).expect(rule).1;
            let rule = rule.split('}').next().unwrap();
            let value = rule.split_once(&format!(" {name}: ")).expect(name).1;
            let value = value.split(';').next().unwrap().replace("px", "");
            value.split(' ').map(|n| n.parse().unwrap()).collect()
        };
        assert_eq!(numbers(".search", "height"), [home::TALL]);
        // La loupe, puis le texte, là où les met la barre : le contrôle Windows a deux DIP de marge.
        let bar = menu::field(Rect::new(0.0, 0.0, 640.0, menu::FIELD_ROW));
        let left = numbers(".search", "padding")[3];
        assert!(page.contains("<svg width=\"20\" height=\"20\""));
        assert_eq!(
            left + 20.0 + numbers(".search .field", "gap")[0],
            bar.x + 2.0
        );
        let text = |name| numbers(".field span", name)[0];
        assert_eq!(text("font-size"), 16.0);
        assert_eq!(text("line-height") + text("padding-bottom"), bar.h);
        assert_eq!(bar.y + bar.h / 2.0, menu::FIELD_ROW / 2.0);
    }

    #[test]
    fn every_search_choice_is_one_link_away() {
        use crate::ai::{Act, CHATGPT, Mind};
        use crate::app::state::Command;
        use crate::navigation::Engine;
        let does = |page: Page, data: &Snapshot| -> Vec<Command> {
            let body = body(&page.url(), data);
            assert!(!body.contains("style="));
            let links = body.split("href=\"?").skip(1);
            let links = links.map(|rest| rest.split('"').next().unwrap().replace("&amp;", "&"));
            links
                .map(|query| actions::command(&query, "abc", data.options).expect(&query))
                .collect()
        };
        let mut data = Snapshot {
            key: "abc".into(),
            ..Snapshot::default()
        };
        let set = |change: fn(&mut Options, usize), n| {
            let mut options = Options::default();
            change(&mut options, n);
            Command::SetOptions(options)
        };
        let settings = does(Page::Settings, &data);
        for n in 0..Finder::ALL.len() {
            assert!(settings.contains(&set(|o, n| o.finder = Finder::ALL[n], n)));
        }
        for n in 0..Engine::ALL.len() {
            assert!(settings.contains(&set(|o, n| o.engine = Engine::ALL[n], n)));
        }
        for n in 0..2 {
            assert!(settings.contains(&set(|o, n| o.predict = n == 1, n)));
        }
        let sign_in = Command::OpenInNewTab(CHATGPT.into());
        assert!(settings.contains(&sign_in));
        data.chatgpt = true;
        assert!(!does(Page::Settings, &data).contains(&sign_in));
        for (mind, act) in [
            (Mind::Missing, Act::Link(true)),
            (Mind::Missing, Act::Link(false)),
            (Mind::Linking, Act::Link(false)),
            (Mind::Ready(None), Act::Unlink),
            (Mind::Ready(Some((0, 50))), Act::Unlink),
        ] {
            data.desk.mind = mind;
            // L'accueil propose de se connecter, jamais de défaire.
            let welcomed = does(Page::Welcome, &data).contains(&Command::Assistant(act.clone()));
            assert_eq!(welcomed, act != Act::Unlink);
            assert!(does(Page::Settings, &data).contains(&Command::Assistant(act)));
        }
        // Le champ mène à la destination par défaut, puis chacune a son bouton.
        for finder in Finder::ALL {
            data.options.finder = finder;
            let all = [finder].into_iter().chain(Finder::ALL);
            assert!(all.map(Command::SearchWith).eq(does(Page::NewTab, &data)));
            let body = body("aero://newtab/", &data);
            let (page, _) = body.split_once("<script").unwrap();
            assert_eq!(page.matches("aria-current=\"").count(), 1);
            assert_eq!(
                body.contains("class=\"search lit\""),
                finder == Finder::Aero
            );
        }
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
        // Ouvrir quand même passe par une action, que seule une page d'AERO peut demander.
        let data = Snapshot {
            key: "clé".into(),
            ..Default::default()
        };
        let danger = body(
            &error_page_url(DANGER, "https://faux.example/?a=1&b"),
            &data,
        );
        assert!(danger.contains("<h1>Dangerous site</h1>") && danger.contains("?do=risk&amp;v="));
        assert!(!danger.contains("href=\"https://faux.example"));
        for url in ["aero://error/", "aero://error/?code=<b>&url="] {
            let response = respond(url, &Snapshot::default());
            assert!(
                response.body.contains("<h1>This page is unavailable</h1>")
                    && !response.body.contains("<b>"),
                "{url}"
            );
        }
    }

    /// Écrit dans `AERO_PAGES` le champ d'un nouvel onglet et les réglages de la recherche.
    #[test]
    #[ignore = "écrit des fichiers"]
    fn write_the_search_to_look_at() {
        use crate::ai::Mind;
        let folder = std::path::PathBuf::from(std::env::var_os("AERO_PAGES").expect("AERO_PAGES"));
        let sites = [
            ("YouTube", "https://www.youtube.com/"),
            ("Gmail", "https://mail.google.com/"),
            ("Figma", "https://www.figma.com/"),
            ("Spotify", "https://open.spotify.com/"),
            ("Amazon", "https://www.amazon.fr/"),
            ("Google Docs", "https://docs.google.com/document/"),
            ("Réglages", "aero://settings/"),
        ];
        let links = sites.map(|(title, url)| Link {
            title: title.into(),
            url: url.into(),
            at: 0,
        });
        let minds = [
            ("missing", Mind::Missing),
            ("linking", Mind::Linking),
            ("ready", Mind::Ready(None)),
            ("left", Mind::Ready(Some((38, 50)))),
        ];
        for (theme, dark) in [("light", false), ("dark", true)] {
            for (language, french) in [("en", false), ("fr", true)] {
                for finder in Finder::ALL {
                    for (known, chatgpt) in [("", false), ("-chatgpt", true)] {
                        for (mind, state) in minds {
                            let mut data = Snapshot {
                                dark,
                                french,
                                chatgpt,
                                key: "essai".into(),
                                favorites: links.to_vec(),
                                history: links[3..].to_vec(),
                                home: home::Landing::of(&State::new(2)),
                                ..Snapshot::default()
                            };
                            data.options.finder = finder;
                            data.desk.mind = state;
                            let key = finder.key();
                            for (page, name) in [
                                (
                                    Page::NewTab,
                                    format!("newtab-{key}{known}-{theme}-{language}"),
                                ),
                                (
                                    Page::Settings,
                                    format!("settings-{key}{known}-{mind}-{theme}-{language}"),
                                ),
                            ] {
                                let page = body(&page.url(), &data);
                                std::fs::write(folder.join(name + ".html"), page).unwrap();
                            }
                        }
                    }
                }
            }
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
        let done = Summary {
            bookmarks: 214,
            visits: 1830,
        };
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
                        logins: if dark || french {
                            vec![login(1, "example.org"), login(2, "github.com")]
                        } else {
                            vec![]
                        },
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
                    .map(|(title, url)| Link {
                        title: title.into(),
                        url: url.into(),
                        at: 0,
                    })
                    .into(),
                    home: home::Landing::of(&State::new(2)),
                    ..snapshot("Example", "https://example.org/")
                };
                let page = body(&page.url(), &data).replace("aero://welcome/", "");
                std::fs::write(folder.join(format!("{name}-{theme}.html")), page).unwrap();
            }
        }
    }
}

//! Logo embarqué d'un site ou, tant qu'aucun favicon réel n'est connu, pastille à son initiale.

use super::icons::{AMAZON, FIGMA, GMAIL, GOOGLE_DOCS, Logo, SPOTIFY, YOUTUBE};
use super::theme::{Rgba, rgb, rgba};
use crate::app::state::Favicon;
use crate::navigation::{Page, host_of, icon_key, parse_internal};

/// Remplissage : couleur unie si `stops` n'a qu'une entrée, sinon dégradé linéaire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub letter: char,
    pub angle: f32,
    pub stops: &'static [(f32, u32)],
    pub ink: Rgba,
    pub border: Option<Rgba>,
    pub serif: bool,
    /// Dessiné à la place de la pastille et du favicon : net à toute taille, même hors ligne.
    pub logo: Option<&'static Logo>,
    /// Couleur du logo ou de la pastille ; aucune si elle est grise.
    pub tint: Option<Rgba>,
}

const fn plain(letter: char, stops: &'static [(f32, u32)]) -> Tile {
    Tile {
        letter,
        angle: 0.0,
        stops,
        ink: rgb(0xFFFFFF),
        border: None,
        serif: false,
        logo: None,
        tint: None,
    }
}

/// Pastille AERO (pages internes, icône de la fenêtre) : le logo y remplace l'initiale.
pub const AERO: Tile = Tile {
    angle: 160.0,
    tint: Some(rgb(0x4F84FF)),
    ..plain('A', &[(0.0, 0x4F84FF), (1.0, 0x1D46C4)])
};

/// Teintes des sites sans pastille dédiée : assez sombres pour une initiale blanche.
const FALLBACK: [&[(f32, u32)]; 6] = [
    &[(0.0, 0x2E5FD0)],
    &[(0.0, 0x2F7657)],
    &[(0.0, 0x8F5305)],
    &[(0.0, 0xB84A3F)],
    &[(0.0, 0x724596)],
    &[(0.0, 0x566273)],
];

/// Boutiques d'Amazon, après `amazon.`.
const SHOPS: [&str; 23] = [
    "ae", "ca", "co.jp", "co.uk", "co.za", "com", "com.au", "com.be", "com.br", "com.mx", "com.tr",
    "de", "eg", "es", "fr", "ie", "in", "it", "nl", "pl", "sa", "se", "sg",
];

/// Logo embarqué d'un site et sa couleur dominante. L'hôte est exact : `music.youtube.com` ou
/// `sites.google.com` ont une autre icône.
fn logo_of(url: &str) -> Option<(&'static Logo, Rgba)> {
    let (logo, tint) = match icon_key(url).as_str() {
        "youtube.com" => (&YOUTUBE, 0xFF0033),
        "mail.google.com" => (&GMAIL, 0xEA4335),
        "figma.com" => (&FIGMA, 0xFF5838),
        "open.spotify.com" => (&SPOTIFY, 0x1ED760),
        "docs.google.com/document" => (&GOOGLE_DOCS, 0x3C90FF),
        host if host
            .strip_prefix("amazon.")
            .is_some_and(|shop| SHOPS.contains(&shop)) =>
        {
            (&AMAZON, 0xFF9900)
        }
        _ => return None,
    };
    Some((logo, rgb(tint)))
}

/// Couleur de l'icône montrée pour cette adresse, comme `Canvas::site` la choisit : logo embarqué,
/// favicon, puis pastille. Aucune si elle est grise : la pastille cachée par un favicon gris
/// donnerait une couleur qu'on ne voit nulle part.
pub fn tint_of(url: &str, favicon: Option<&Favicon>) -> Option<Rgba> {
    let tile = tile_for(url);
    match favicon {
        Some(icon) if tile.logo.is_none() => icon.tint,
        _ => tile.tint,
    }
}

/// Pastille d'une adresse. Les valeurs dédiées viennent des maquettes validées.
pub fn tile_for(url: &str) -> Tile {
    if parse_internal(url).is_some_and(|(page, _)| page != Page::Error) {
        return AERO;
    }
    let host = host_of(url);
    let known = |domain: &str| {
        host == domain || host.strip_suffix(domain).is_some_and(|p| p.ends_with('.'))
    };
    let tile = if known("github.com") {
        plain('G', &[(0.0, 0x24292F)])
    } else if known("rust-lang.org") {
        Tile {
            angle: 145.0,
            ..plain('R', &[(0.0, 0xDE7F3B), (1.0, 0xB95A1D)])
        }
    } else if known("figma.com") {
        let stops = &[
            (0.0, 0xF24E1E),
            (0.32, 0xFF7262),
            (0.64, 0xA259FF),
            (1.0, 0x1ABCFE),
        ];
        Tile {
            angle: 135.0,
            ..plain('F', stops)
        }
    } else if known("notion.com") || known("notion.so") {
        Tile {
            ink: rgb(0x17181A),
            border: Some(rgb(0xD6D2C8)),
            serif: true,
            ..plain('N', &[(0.0, 0xFFFFFF)])
        }
    } else if known("developer.mozilla.org") {
        plain('M', &[(0.0, 0x16181B)])
    } else if known("linear.app") {
        Tile {
            angle: 145.0,
            ..plain('L', &[(0.0, 0x7D89FA), (1.0, 0x4D59D8)])
        }
    } else if known("vercel.com") {
        plain('V', &[(0.0, 0x0B0C0E)])
    } else if known("are.na") {
        Tile {
            ink: rgb(0x1B1B1B),
            serif: true,
            ..plain('A', &[(0.0, 0xE8E3D8)])
        }
    } else {
        let site = site_name(host);
        let letter = site.chars().find(|c| c.is_alphanumeric()).unwrap_or('•');
        let hash = site
            .bytes()
            .fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
        plain(
            letter.to_uppercase().next().unwrap_or(letter),
            FALLBACK[hash % FALLBACK.len()],
        )
    };
    let (logo, tint) = match logo_of(url) {
        Some((logo, tint)) => (Some(logo), Some(tint)),
        None => (None, rgb(tile.stops[0].1).vivid()),
    };
    Tile { logo, tint, ..tile }
}

/// Nom du site dans un domaine : « wikipedia » pour `en.wikipedia.org`.
// ponytail: un suffixe de trois lettres au plus (`co.uk`, `com.br`) est supposé public ; la
// Public Suffix List serait exacte, mais il ne s'agit que d'une initiale.
fn site_name(host: &str) -> &str {
    let labels: Vec<&str> = host.split('.').collect();
    match labels[..] {
        [.., name, second, _] if second.len() <= 3 => name,
        [.., name, _] => name,
        _ => host,
    }
}

impl Tile {
    /// Liseré intérieur discret de 1 px (détache la pastille de la sidebar).
    pub const RING: Rgba = rgba(0x101216, 0.06);

    /// Déclarations CSS équivalentes pour les pages internes.
    pub fn css(&self) -> String {
        let background = match self.stops {
            [(_, color)] => rgb(*color).css(),
            stops => {
                let list: Vec<String> = stops
                    .iter()
                    .map(|(at, c)| format!("{} {}%", rgb(*c).css(), (at * 100.0) as u32))
                    .collect();
                format!("linear-gradient({}deg,{})", self.angle, list.join(","))
            }
        };
        let border = self
            .border
            .map(|c| format!("border:1px solid {};", c.css()))
            .unwrap_or_default();
        let font = if self.serif {
            "font-family:Georgia,serif;"
        } else {
            ""
        };
        format!(
            "background:{background};color:{};{border}{font}",
            self.ink.css()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_domains_not_lookalikes() {
        assert_eq!(tile_for("https://gist.github.com/x").stops[0].1, 0x24292F);
        assert_ne!(tile_for("https://notgithub.com/").stops[0].1, 0x24292F);
        assert_eq!(tile_for("aero://newtab/"), AERO);
        assert_eq!(tile_for("https://www.wikipedia.org/").letter, 'W');
        assert_eq!(tile_for("https://en.wikipedia.org/wiki/Rust").letter, 'W');
        assert_eq!(tile_for("https://www.bbc.co.uk/").letter, 'B');
        assert_eq!(tile_for("https://x.com/").letter, 'X');
        assert_eq!(tile_for("http://localhost:3000/").letter, 'L');
        assert_eq!(tile_for("about:blank").letter, '•');
        assert!(
            tile_for("https://www.figma.com/")
                .css()
                .starts_with("background:linear-gradient(135deg,#F24E1E 0%")
        );
    }

    #[test]
    fn a_built_in_logo_needs_the_exact_site() {
        let logo = |url: &str| tile_for(url).logo;
        for (url, expected) in [
            ("https://www.youtube.com/watch?v=a", &YOUTUBE),
            ("https://mail.google.com/mail/u/0/", &GMAIL),
            ("https://figma.com/files/", &FIGMA),
            ("https://open.spotify.com/intl-fr/", &SPOTIFY),
            ("https://www.amazon.co.uk/dp/1", &AMAZON),
            ("https://docs.google.com/document/d/a/edit", &GOOGLE_DOCS),
        ] {
            assert_eq!(logo(url), Some(expected), "{url}");
        }
        for url in [
            "https://music.youtube.com/",
            "https://www.spotify.com/",
            "https://docs.google.com/spreadsheets/d/a",
            "https://amazon.pirate.fr/",
            "https://www.youtube.com@pirate.fr/",
            "aero://newtab/",
        ] {
            assert_eq!(logo(url), None, "{url}");
        }
    }

    #[test]
    fn the_tint_is_the_one_of_the_icon_shown() {
        let icon = |tint| Favicon {
            id: 1,
            width: 1,
            height: 1,
            bgra: vec![0; 4],
            tint,
            png: Vec::new(),
        };
        let (red, grey) = (icon(Some(rgb(0xFF0000))), icon(None));
        let hex = |url, icon| tint_of(url, icon).map(Rgba::hex);
        assert_eq!(hex("https://www.youtube.com/", Some(&grey)), Some(0xFF0033));
        assert_eq!(hex("https://linear.app/", Some(&red)), Some(0xFF0000));
        assert_eq!(hex("https://linear.app/", Some(&grey)), None);
        assert_eq!(hex("https://linear.app/", None), Some(0x7D89FA));
        assert_eq!(hex("https://github.com/", None), None);
    }
}

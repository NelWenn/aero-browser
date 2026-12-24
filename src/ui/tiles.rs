//! Pastille à l'initiale d'un site, affichée tant qu'aucun favicon réel n'est connu.

use super::theme::{Rgba, rgb, rgba};
use crate::navigation::{Page, host_of, parse_internal};

/// Remplissage : couleur unie si `stops` n'a qu'une entrée, sinon dégradé linéaire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub letter: char,
    pub angle: f32,
    pub stops: &'static [(f32, u32)],
    pub ink: Rgba,
    pub border: Option<Rgba>,
    pub serif: bool,
}

const fn plain(letter: char, stops: &'static [(f32, u32)]) -> Tile {
    Tile {
        letter,
        angle: 0.0,
        stops,
        ink: rgb(0xFFFFFF),
        border: None,
        serif: false,
    }
}

/// Pastille AERO (pages internes, icône de la fenêtre) : le logo y remplace l'initiale.
pub const AERO: Tile = Tile {
    angle: 160.0,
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

/// Pastille d'une adresse. Les valeurs dédiées viennent des maquettes validées.
pub fn tile_for(url: &str) -> Tile {
    if parse_internal(url).is_some_and(|(page, _)| page != Page::Error) {
        return AERO;
    }
    let host = host_of(url);
    let known = |domain: &str| {
        host == domain || host.strip_suffix(domain).is_some_and(|p| p.ends_with('.'))
    };
    if known("github.com") {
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
    }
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
}

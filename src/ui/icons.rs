//! Icônes Lucide 1.94.0, logo AERO et logos des sites, générés par `build.rs` depuis leurs SVG.

/// Commande vectorielle dans le repère 24 × 24 de Lucide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IconCmd {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

#[allow(dead_code)]
mod generated {
    use super::{IconCmd, Logo, stroke_width};
    include!(concat!(env!("OUT_DIR"), "/lucide_icons.rs"));

    impl Icon {
        /// Tracé vectoriel pour la coque Direct2D.
        pub fn shape(self) -> &'static [IconCmd] {
            ICON_SHAPES[self as usize]
        }

        /// Contenu du SVG, sans sa balise.
        pub fn markup(self) -> &'static str {
            ICON_MARKUP[self as usize]
        }

        /// SVG en ligne pour les pages internes (couleur héritée de `currentColor`).
        pub fn svg(self, size: u32) -> String {
            format!(
                "<svg width=\"{size}\" height=\"{size}\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" \
                 stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">{}</svg>",
                stroke_width(size as f32),
                self.markup()
            )
        }
    }
}

pub use generated::{AMAZON, FIGMA, GMAIL, GOOGLE_DOCS, Icon, SPOTIFY, YOUTUBE};

/// Logo d'un site : des couches unies dans le même repère, la première au fond. Les trous suivent
/// la règle pair-impair, celle de Direct2D.
#[derive(Debug, PartialEq)]
pub struct Logo {
    pub layers: &'static [(u32, &'static [IconCmd])],
    /// Contenu du SVG, sans sa balise.
    markup: &'static str,
}

impl Logo {
    /// SVG en ligne pour les pages internes, à la taille de sa pastille.
    pub fn svg(&self) -> String {
        format!(
            "<svg width=\"100%\" height=\"100%\" viewBox=\"0 0 24 24\" fill-rule=\"evenodd\">{}</svg>",
            self.markup
        )
    }
}

/// Seconde aile du logo, dans tous les thèmes.
pub const FLAP: u32 = 0x8FB4FF;
/// Le logo n'a pas de trait : celui-ci ne fait qu'arrondir ses pointes.
pub const LOGO_STROKE: f32 = 0.375;

/// Logo en ligne pour les pages internes ; l'aile principale prend `currentColor`.
pub fn logo(size: u32) -> String {
    let wing = |icon: Icon, color: &str| {
        format!(
            "<g fill=\"{color}\" stroke=\"{color}\">{}</g>",
            icon.markup()
        )
    };
    format!(
        "<svg width=\"{size}\" height=\"{size}\" viewBox=\"3.75 3.5 16.5 16.5\" stroke-width=\"{LOGO_STROKE}\" \
         stroke-linejoin=\"round\" role=\"img\" aria-label=\"AERO\">{}{}</svg>",
        wing(Icon::AeroFlap, &format!("#{FLAP:06X}")),
        wing(Icon::AeroWing, "currentColor"),
    )
}

/// Épaisseur du trait dans le repère 24 × 24 (docs/UI_DESIGN.md A.4.1) : le trait
/// effectif reste entre 1,5 et 2 px à toutes les tailles admises.
pub fn stroke_width(size: f32) -> f32 {
    if size <= 16.0 {
        2.25
    } else if size >= 32.0 {
        1.5
    } else {
        2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_shapes_stay_in_the_lucide_grid() {
        for icon in [
            Icon::Star,
            Icon::Settings,
            Icon::History,
            Icon::Ellipsis,
            Icon::Palette,
            Icon::AeroWing,
            Icon::AeroFlap,
        ] {
            assert!(matches!(icon.shape()[0], IconCmd::Move(..)), "{icon:?}");
            for cmd in icon.shape() {
                let points: &[f32] = &match *cmd {
                    IconCmd::Move(x, y) | IconCmd::Line(x, y) => [x, y, x, y, x, y],
                    IconCmd::Cubic(a, b, c, d, e, f) => [a, b, c, d, e, f],
                    IconCmd::Close => [0.0; 6],
                };
                assert!(
                    points.iter().all(|v| (0.0..=24.0).contains(v)),
                    "{icon:?} {cmd:?}"
                );
            }
        }
        for logo in [&AMAZON, &FIGMA, &GMAIL, &GOOGLE_DOCS, &SPOTIFY, &YOUTUBE] {
            assert!(
                logo.layers
                    .iter()
                    .all(|(_, shape)| matches!(shape[0], IconCmd::Move(..)))
            );
            assert_eq!(
                logo.svg().matches("<path fill=\"#").count(),
                logo.layers.len()
            );
        }
        // `rx` ne doit pas être pris pour `x` : la croix du carré part de 3 + 2.
        assert_eq!(Icon::Square.shape()[0], IconCmd::Move(5.0, 3.0));
        for size in [16.0, 18.0, 20.0, 24.0, 32.0] {
            let effective = stroke_width(size) * size / 24.0;
            assert!((1.5..=2.0).contains(&effective), "{size} px → {effective}");
        }
    }
}

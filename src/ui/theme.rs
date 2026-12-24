//! Tokens visuels AERO (docs/UI_DESIGN.md, ADR-019). Source unique des
//! couleurs : la coque Direct2D les lit directement, les pages internes les reçoivent
//! en variables CSS.

use std::fmt::Write as _;

/// Couleur sRGB, alpha non prémultiplié, composantes 0–1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(hex: u32) -> Rgba {
    rgba(hex, 1.0)
}

pub const fn rgba(hex: u32, a: f32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a,
    }
}

fn byte(v: f32) -> u32 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32
}

impl Rgba {
    pub const CLEAR: Rgba = rgba(0, 0.0);

    pub fn lerp(self, to: Rgba, t: f32) -> Rgba {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Rgba {
            r: mix(self.r, to.r),
            g: mix(self.g, to.g),
            b: mix(self.b, to.b),
            a: mix(self.a, to.a),
        }
    }

    /// Multiplie l'alpha (fondus, état désactivé).
    pub fn fade(self, k: f32) -> Rgba {
        Rgba {
            a: self.a * k,
            ..self
        }
    }

    /// `COLORREF` GDI (0x00BBGGRR), pour le contrôle `EDIT` natif.
    pub fn colorref(self) -> u32 {
        byte(self.b) << 16 | byte(self.g) << 8 | byte(self.r)
    }

    pub fn css(self) -> String {
        if self.a >= 1.0 {
            format!(
                "#{:02X}{:02X}{:02X}",
                byte(self.r),
                byte(self.g),
                byte(self.b)
            )
        } else {
            format!(
                "rgba({},{},{},{:.3})",
                byte(self.r),
                byte(self.g),
                byte(self.b),
                self.a
            )
        }
    }
}

macro_rules! palette {
    ($($name:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Palette { $(pub $name: Rgba),+ }

        impl Palette {
            /// Interpolation de toute la palette (fondu de thème).
            pub fn lerp(&self, to: &Palette, t: f32) -> Palette {
                Palette { $($name: self.$name.lerp(to.$name, t)),+ }
            }

            /// Variables CSS `--nom:valeur;` des pages internes.
            pub fn css_vars(&self) -> String {
                let mut out = String::new();
                $(let _ = write!(out, "--{}:{};", stringify!($name).replace('_', "-"), self.$name.css());)+
                out
            }
        }
    };
}

palette! {
    sidebar, chrome, content, raised, sunken, hover, hover_strong, selected,
    text, secondary, tertiary,
    accent, accent_hover, accent_pressed, accent_subtle, accent_text, on_accent,
    indicator, focus, border_subtle, border_strong, popover_border,
    success, warning, danger, tab_shadow, page_shadow, tile, tile_hover,
}

/// Thème clair. `sidebar` laisse voir le fond flouté de Windows ; `selected`, `tile` et les
/// survols se posent par-dessus.
pub static LIGHT: Palette = Palette {
    sidebar: rgba(0xF4F5FA, 0.74),
    chrome: rgb(0xF5F6FA),
    content: rgb(0xFFFFFF),
    raised: rgb(0xFFFFFF),
    sunken: rgb(0xE9EBF1),
    hover: rgba(0x1A1E24, 0.06),
    hover_strong: rgba(0x1A1E24, 0.10),
    selected: rgba(0xFFFFFF, 0.92),
    text: rgb(0x1A1E24),
    secondary: rgb(0x4B535F),
    tertiary: rgb(0x5B6370),
    accent: rgb(0x2E63E7),
    accent_hover: rgb(0x2553C7),
    accent_pressed: rgb(0x1E45A8),
    accent_subtle: rgb(0xE3EBFC),
    accent_text: rgb(0x2454C4),
    on_accent: rgb(0xFFFFFF),
    indicator: rgb(0x2E63E7),
    focus: rgb(0x2E63E7),
    border_subtle: rgb(0xE3E5EC),
    border_strong: rgb(0xC3C8D4),
    popover_border: rgba(0x1A1E24, 0.08),
    success: rgb(0x0F7046),
    warning: rgb(0x8F5305),
    danger: rgb(0xB5302B),
    tab_shadow: rgba(0x141820, 0.10),
    page_shadow: rgba(0x0E1424, 0.11),
    tile: rgba(0xFFFFFF, 0.50),
    tile_hover: rgba(0xFFFFFF, 0.78),
};

/// Thème sombre.
pub static DARK: Palette = Palette {
    sidebar: rgba(0x14161C, 0.60),
    chrome: rgb(0x15191F),
    content: rgb(0x0C0E12),
    raised: rgb(0x1C212A),
    sunken: rgb(0x0F1319),
    hover: rgba(0xFFFFFF, 0.07),
    hover_strong: rgba(0xFFFFFF, 0.11),
    selected: rgba(0xFFFFFF, 0.15),
    text: rgb(0xECEEF3),
    secondary: rgb(0xB9BFCB),
    tertiary: rgb(0x929BAA),
    accent: rgb(0x3566DA),
    accent_hover: rgb(0x3F6EE4),
    accent_pressed: rgb(0x2F5BC9),
    accent_subtle: rgb(0x1B2A4A),
    accent_text: rgb(0x8FB4FF),
    on_accent: rgb(0xFFFFFF),
    indicator: rgb(0x8FB4FF),
    focus: rgb(0x8FB4FF),
    border_subtle: rgb(0x232934),
    border_strong: rgb(0x333C4C),
    popover_border: rgba(0xFFFFFF, 0.06),
    success: rgb(0x4CC38A),
    warning: rgb(0xE2A857),
    danger: rgb(0xFF7B72),
    tab_shadow: Rgba::CLEAR,
    page_shadow: rgba(0x000000, 0.34),
    tile: rgba(0xFFFFFF, 0.08),
    tile_hover: rgba(0xFFFFFF, 0.14),
};

/// Fond de la fenêtre, de haut en bas : la palette teintée par la couleur de l'espace. Sans fond
/// translucide de Windows, il est opaque.
pub fn backdrop(p: &Palette, hue: Rgba, dark: bool, glass: bool) -> [Rgba; 2] {
    let a = if glass { p.sidebar.a } else { 1.0 };
    // Les teintes du thème sombre sont claires : une petite part suffit.
    let tint = if dark { [0.05, 0.13] } else { [0.10, 0.22] };
    tint.map(|k| Rgba {
        a,
        ..p.sidebar.lerp(hue, k)
    })
}

/// Bouton « Fermer » de Windows 11, survolé puis enfoncé.
pub const CLOSE: [Rgba; 2] = [rgb(0xC42B1C), rgba(0xC42B1C, 0.90)];

/// Infobulles et toasts : graphite dans les deux thèmes.
pub const TOOLTIP_BG: Rgba = rgb(0x1A1E24);
pub const TOOLTIP_TEXT: Rgba = rgb(0xFFFFFF);
pub const TOOLTIP_SUB: Rgba = rgba(0xFFFFFF, 0.64);

pub fn palette(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    pub fn key(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "Système",
            ThemeMode::Light => "Clair",
            ThemeMode::Dark => "Sombre",
        }
    }
}

/// Couleurs d'espace de travail (`workspace.*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceColor {
    Blue,
    Sage,
    Amber,
    Coral,
    Plum,
    Slate,
}

impl WorkspaceColor {
    pub const ALL: [WorkspaceColor; 6] = [
        WorkspaceColor::Blue,
        WorkspaceColor::Sage,
        WorkspaceColor::Amber,
        WorkspaceColor::Coral,
        WorkspaceColor::Plum,
        WorkspaceColor::Slate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            WorkspaceColor::Blue => "Bleu",
            WorkspaceColor::Sage => "Sauge",
            WorkspaceColor::Amber => "Ambre",
            WorkspaceColor::Coral => "Corail",
            WorkspaceColor::Plum => "Prune",
            WorkspaceColor::Slate => "Ardoise",
        }
    }

    pub fn color(self, dark: bool) -> Rgba {
        let (light, night) = match self {
            WorkspaceColor::Blue => (0x2E63E7, 0x8FB4FF),
            WorkspaceColor::Sage => (0x2F7657, 0x7FC8A2),
            WorkspaceColor::Amber => (0x8F5305, 0xE2A857),
            WorkspaceColor::Coral => (0xB84A3F, 0xF08F84),
            WorkspaceColor::Plum => (0x724596, 0xC39BE0),
            WorkspaceColor::Slate => (0x566273, 0xA9B4C4),
        };
        rgb(if dark { night } else { light })
    }
}

/// Une couche d'ombre CSS : décalage vertical, flou, couleur.
pub type Shadow = (f32, f32, Rgba);

const POPOVER_LIGHT: &[Shadow] = &[
    (8.0, 24.0, rgba(0x090C12, 0.14)),
    (1.0, 2.0, rgba(0x090C12, 0.06)),
];
const POPOVER_DARK: &[Shadow] = &[(12.0, 32.0, rgba(0x000000, 0.48))];

pub fn popover_shadow(dark: bool) -> &'static [Shadow] {
    if dark { POPOVER_DARK } else { POPOVER_LIGHT }
}

const DIALOG: &[Shadow] = &[(24.0, 56.0, rgba(0x090C12, 0.22))];

/// La conception ne donne qu'une ombre de dialogue, invisible sur fond sombre.
pub fn dialog_shadow(dark: bool) -> &'static [Shadow] {
    if dark { POPOVER_DARK } else { DIALOG }
}

pub const TOOLTIP_SHADOW: &[Shadow] = &[
    (12.0, 28.0, rgba(0x0A0C10, 0.28)),
    (2.0, 6.0, rgba(0x0A0C10, 0.18)),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Rgba) -> f32 {
        let l = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * l(c.r) + 0.7152 * l(c.g) + 0.0722 * l(c.b)
    }

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn text_tokens_meet_wcag_aa_on_every_shell_surface() {
        let over = |bg: Rgba, c: Rgba| Rgba {
            a: 1.0,
            ..bg.lerp(Rgba { a: 1.0, ..c }, c.a)
        };
        for (p, dark) in [(&LIGHT, false), (&DARK, true)] {
            let hues = WorkspaceColor::ALL.map(|c| backdrop(p, c.color(dark), dark, false));
            let tinted = hues.as_flattened().iter().flat_map(|&bg| {
                let on = |c| over(bg, c);
                [bg, on(p.selected), on(p.tile), on(p.tile_hover)]
            });
            for bg in tinted.chain([p.chrome, p.raised, p.sunken]) {
                for fg in [p.text, p.secondary] {
                    assert!(contrast(fg, bg) >= 4.5, "{} sur {}", fg.css(), bg.css());
                }
            }
            for bg in [p.chrome, p.raised, p.sunken] {
                assert!(contrast(p.tertiary, bg) >= 4.5, "{}", bg.css());
            }
            assert!(contrast(p.on_accent, p.accent) >= 4.5);
        }
    }

    #[test]
    fn formats_match_their_consumers() {
        let c = rgb(0x2E63E7);
        assert_eq!(c.css(), "#2E63E7");
        assert_eq!(c.colorref(), 0x00E7632E);
        assert_eq!(LIGHT.hover.css(), "rgba(26,30,36,0.060)");
        assert!(LIGHT.css_vars().contains("--accent-subtle:#E3EBFC;"));
        assert_eq!(LIGHT.lerp(&DARK, 1.0).sidebar.css(), DARK.sidebar.css());
    }
}

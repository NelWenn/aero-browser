//! Tokens visuels AERO (docs/UI_DESIGN.md, ADR-019). Source unique des
//! couleurs : la coque Direct2D les lit directement, les pages internes les reçoivent
//! en variables CSS.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicU32, Ordering};

/// Couleur `RRGGBB`, avec ou sans dièse.
pub fn parse_hex(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    let hex = digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit());
    hex.then(|| u32::from_str_radix(digits, 16).ok())?
}

/// Couleur sRGB, alpha non prémultiplié, composantes 0–1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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

    /// `0xRRGGBB`, sans l'alpha.
    pub fn hex(self) -> u32 {
        byte(self.r) << 16 | byte(self.g) << 8 | byte(self.b)
    }

    /// Composantes proportionnelles à la lumière.
    fn linear(self) -> [f32; 3] {
        [self.r, self.g, self.b].map(|v| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        })
    }

    fn luminance(self) -> f32 {
        let [r, g, b] = self.linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// OKLab : la clarté, puis deux axes dont la direction est la teinte et la longueur la vivacité.
    fn oklab(self) -> [f32; 3] {
        let [r, g, b] = self.linear();
        let l = (0.412_221_5 * r + 0.536_332_5 * g + 0.051_446 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_397 * b).cbrt();
        let s = (0.088_302_5 * r + 0.281_718_8 * g + 0.629_978_7 * b).cbrt();
        [
            0.210_454_3 * l + 0.793_617_8 * m - 0.004_072 * s,
            1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            0.025_904 * l + 0.782_771_8 * m - 0.808_675_8 * s,
        ]
    }

    /// Teinte tournée de `turn` radians, à cette clarté et avec cette vivacité.
    fn toned(self, light: f32, chroma: f32, turn: f32) -> Rgba {
        let [_, a, b] = self.oklab();
        let k = chroma / a.hypot(b).max(1e-4);
        let (sin, cos) = turn.sin_cos();
        let (a, b) = ((a * cos - b * sin) * k, (a * sin + b * cos) * k);
        let l = (light + 0.396_337_8 * a + 0.215_803_8 * b).powi(3);
        let m = (light - 0.105_561_3 * a - 0.063_854_2 * b).powi(3);
        let s = (light - 0.089_484_2 * a - 1.291_485_5 * b).powi(3);
        let encode = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            if v <= 0.003_130_8 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            }
        };
        Rgba {
            r: encode(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_9 * s),
            g: encode(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s),
            b: encode(-0.004_196_1 * l - 0.703_418_6 * m + 1.707_614_7 * s),
            a: 1.0,
        }
    }

    /// Contraste WCAG entre deux couleurs opaques.
    pub fn contrast(self, other: Rgba) -> f32 {
        let (x, y) = (self.luminance(), other.luminance());
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Avance vers `to` juste assez pour rester lisible sur `on` (WCAG AA).
    fn readable(self, on: Rgba, to: Rgba) -> Rgba {
        let steps = (0..=25).map(|step| self.lerp(to, step as f32 / 25.0));
        let mut steps = steps.skip_while(|c| c.contrast(on) < AA);
        steps.next().unwrap_or(to)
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

const WHITE: Rgba = rgb(0xFFFFFF);
const BLACK: Rgba = rgb(0x000000);
/// Contraste d'un texte courant.
const AA: f32 = 4.5;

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

/// Apparence choisie dans les Paramètres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Couleur de toute l'interface, `0xRRGGBB` ; sans elle, chaque espace a la sienne.
    pub accent: Option<u32>,
    /// Transparence du fond de la fenêtre, de 0 (opaque) à 100.
    pub clarity: u8,
    /// Grain posé sur ce fond, de 0 à 100.
    pub grain: u8,
    /// Lignes de la sidebar resserrées.
    pub compact: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            accent: None,
            clarity: 50,
            grain: 20,
            compact: false,
        }
    }
}

impl Look {
    /// Couleur de l'interface en thème clair, puis en thème sombre.
    pub fn tint(self, space: WorkspaceColor) -> [Rgba; 2] {
        match self.accent.map(rgb) {
            None => [space.color(false), space.color(true)],
            Some(base) => match WorkspaceColor::ALL.iter().find(|c| c.color(false) == base) {
                Some(known) => [base, known.color(true)],
                None => [
                    base.readable(WHITE, BLACK),
                    base.lerp(WHITE, 0.35).readable(DARK.raised, WHITE),
                ],
            },
        }
    }
}

/// Teinte en cours (`Look::tint`), lue aussi par les pages internes depuis un autre thread.
static TINT: [AtomicU32; 2] = [AtomicU32::new(0x2E63E7), AtomicU32::new(0x8FB4FF)];

/// Encre de l'accueil (`ui::tide`) dans une couleur.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub main: Rgba,
    /// Éclat voisin, rare et large.
    pub spark: Rgba,
    /// Pouvoir couvrant.
    pub force: f32,
    /// Volet du logo.
    pub flap: Rgba,
}

/// Les six encres d'AERO sont choisies à l'œil ; toute autre couleur donne la sienne.
pub fn ink(accent: Rgba) -> Ink {
    let known = WorkspaceColor::ALL
        .into_iter()
        .find(|c| c.color(false) == accent);
    let (main, spark, force, flap) = match known {
        Some(WorkspaceColor::Blue) => (0x2E63E7, 0x1FB6F2, 1.0, 0x8FB4FF),
        Some(WorkspaceColor::Sage) => (0x2F7657, 0x2FA6A0, 0.8, 0x7FC8A2),
        Some(WorkspaceColor::Amber) => (0xB06A0C, 0xE0A21A, 0.7, 0xE2A857),
        Some(WorkspaceColor::Coral) => (0xC9503F, 0xE8873C, 0.85, 0xF08F84),
        Some(WorkspaceColor::Plum) => (0x724596, 0x4F63D8, 0.85, 0xC39BE0),
        Some(WorkspaceColor::Slate) => (0x566273, 0x4F86A8, 0.85, 0xA9B4C4),
        None => {
            let [light, a, b] = accent.oklab();
            let chroma = a.hypot(b);
            // Un jaune vif reste clair ; un gris, lui, disparaîtrait dans le papier.
            let light = light.clamp(0.45, 0.70 + chroma.min(0.14));
            // L'éclat va vers la teinte vive la plus proche : le jaune ou le cyan.
            let turn = if (-2.2..0.0).contains(&b.atan2(a)) {
                -0.6
            } else {
                0.5
            };
            return Ink {
                main: accent.toned(light, chroma, 0.0),
                spark: accent.toned(light + 0.10, chroma * 0.9, turn),
                force: 0.85,
                flap: accent.toned((light + 0.06).max(0.79), chroma * 0.6, 0.0),
            };
        }
    };
    Ink {
        main: rgb(main),
        spark: rgb(spark),
        force,
        flap: rgb(flap),
    }
}

/// Teinte en cours, en thème clair.
pub fn current_tint() -> Rgba {
    rgb(TINT[0].load(Ordering::Relaxed))
}

/// Change la teinte. Faux si c'est déjà celle-là.
pub fn set_tint(tint: [Rgba; 2]) -> bool {
    let changed = |(slot, c): (&AtomicU32, Rgba)| slot.swap(c.hex(), Ordering::Relaxed) != c.hex();
    TINT.iter().zip(tint).map(changed).fold(false, |a, b| a | b)
}

/// Fond de la fenêtre, de haut en bas : la palette teintée par `hue`. `clarity` : sa transparence,
/// quand Windows floute ce qui est derrière.
pub fn backdrop(p: &Palette, hue: Rgba, dark: bool, clarity: Option<u8>) -> [Rgba; 2] {
    // Le milieu de la glissière donne l'opacité de la palette.
    let clear = f32::from(clarity.unwrap_or(0)) / 50.0;
    let a = 1.0 - (1.0 - p.sidebar.a) * clear;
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

/// Palette du thème, à la teinte choisie.
pub fn palette(dark: bool) -> Palette {
    let base = if dark { DARK } else { LIGHT };
    let tint = [0, 1].map(|i| rgb(TINT[i].load(Ordering::Relaxed)));
    if tint == [LIGHT.accent, DARK.indicator] {
        return base;
    }
    tinted(base, tint, dark)
}

fn tinted(base: Palette, [wing, flap]: [Rgba; 2], dark: bool) -> Palette {
    if dark {
        let accent = wing.lerp(WHITE, 0.06).readable(WHITE, BLACK);
        let accent_subtle = base.raised.lerp(accent, 0.28);
        let light = flap.readable(accent_subtle, WHITE);
        Palette {
            accent,
            accent_hover: accent.lerp(WHITE, 0.08).readable(WHITE, BLACK),
            accent_pressed: accent.lerp(BLACK, 0.12),
            accent_subtle,
            accent_text: light,
            indicator: light,
            focus: light,
            ..base
        }
    } else {
        let accent = wing.readable(WHITE, BLACK);
        let accent_subtle = WHITE.lerp(accent, 0.13);
        Palette {
            accent,
            accent_hover: accent.lerp(BLACK, 0.16),
            accent_pressed: accent.lerp(BLACK, 0.30),
            accent_subtle,
            accent_text: accent.readable(accent_subtle, BLACK),
            indicator: accent,
            focus: accent,
            ..base
        }
    }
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
            ThemeMode::System => "System",
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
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
            WorkspaceColor::Blue => "Blue",
            WorkspaceColor::Sage => "Sage",
            WorkspaceColor::Amber => "Amber",
            WorkspaceColor::Coral => "Coral",
            WorkspaceColor::Plum => "Plum",
            WorkspaceColor::Slate => "Slate",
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

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        a.contrast(b)
    }

    #[test]
    fn any_colour_gives_an_ink_of_its_hue() {
        assert_eq!(ink(rgb(0x2E63E7)).spark.hex(), 0x1FB6F2);
        for accent in [0xFFE600, 0x00FF88, 0xFF2D78, 0x2E63E8, 0x7A00FF] {
            let Ink {
                main, spark, flap, ..
            } = ink(rgb(accent));
            let hue = |c: Rgba| {
                let [_, a, b] = c.oklab();
                b.atan2(a)
            };
            let apart = |c| (hue(c) - hue(rgb(accent)) + 9.0).rem_euclid(std::f32::consts::TAU);
            let near = |c, most| (apart(c) - 9.0f32.rem_euclid(std::f32::consts::TAU)).abs() < most;
            // Une couleur trop vive pour l'écran s'y range, à une teinte près.
            assert!(
                near(main, 0.35) && near(flap, 0.35) && !near(spark, 0.2),
                "{accent:06X}"
            );
            assert!(flap.luminance() > main.luminance(), "{accent:06X}");
        }
        // Un gris reste gris, le noir et le blanc donnent encore une encre.
        for gray in [0x000000, 0x808080, 0xFFFFFF] {
            let main = ink(rgb(gray)).main;
            assert!(
                (main.r - main.b).abs() < 0.02 && main.contrast(WHITE) > 2.0,
                "{gray:06X}"
            );
        }
    }

    #[test]
    fn text_tokens_meet_wcag_aa_on_every_shell_surface() {
        let over = |bg: Rgba, c: Rgba| Rgba {
            a: 1.0,
            ..bg.lerp(Rgba { a: 1.0, ..c }, c.a)
        };
        for (p, dark) in [(&LIGHT, false), (&DARK, true)] {
            let hues = WorkspaceColor::ALL.map(|c| backdrop(p, c.color(dark), dark, None));
            let tinted = hues.as_flattened().iter().flat_map(|&bg| {
                let on = |c| over(bg, c);
                [bg, on(p.selected), on(p.tile), on(p.tile_hover)]
            });
            for bg in tinted.chain([p.chrome, p.raised, p.sunken]) {
                for fg in [p.text, p.secondary] {
                    assert!(contrast(fg, bg) >= 4.5, "{} of {}", fg.css(), bg.css());
                }
            }
            for bg in [p.chrome, p.raised, p.sunken] {
                assert!(contrast(p.tertiary, bg) >= 4.5, "{}", bg.css());
            }
            assert!(contrast(p.on_accent, p.accent) >= 4.5);
        }
    }

    #[test]
    fn any_accent_stays_readable() {
        for accent in [0xFFE600, 0x000000, 0xFFFFFF, 0x00FF88, 0xFF2D78, 0x2F7657] {
            let look = Look {
                accent: Some(accent),
                ..Look::default()
            };
            let tint = look.tint(WorkspaceColor::Blue);
            for (base, dark) in [(LIGHT, false), (DARK, true)] {
                let p = tinted(base, tint, dark);
                for on in [p.accent, p.accent_hover, p.accent_pressed] {
                    assert!(contrast(p.on_accent, on) >= AA, "{accent:06X} {}", on.css());
                }
                assert!(
                    contrast(p.accent_text, p.accent_subtle) >= AA,
                    "{accent:06X}"
                );
                assert!(contrast(p.indicator, p.raised) >= 3.0, "{accent:06X}");
            }
        }
        // Le milieu de la glissière garde le fond d'origine ; tout à gauche, il est opaque.
        let alpha = |clarity| backdrop(&LIGHT, LIGHT.accent, false, clarity)[0].a;
        assert_eq!(
            (alpha(Some(50)), alpha(Some(0)), alpha(None)),
            (0.74, 1.0, 1.0)
        );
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

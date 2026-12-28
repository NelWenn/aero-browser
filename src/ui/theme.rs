//! Tokens visuels AERO (docs/UI_DESIGN.md, ADR-019). Source unique des
//! couleurs : la coque Direct2D les lit directement, les pages internes les reçoivent
//! en variables CSS.

use std::f32::consts::TAU;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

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

/// Lumière d'AERO dans le verre de la barre de commande et du champ d'un nouvel onglet : distance au
/// bord droit et hauteur de son centre, portée, couleur, force en clair puis en sombre. Elle vient de
/// la droite, où le texte arrive rarement, et s'éteint avant les suggestions.
pub const GLOW: [(f32, f32, f32, Rgba, [f32; 2]); 3] = [
    (90.0, -60.0, 200.0, rgb(0x2E63E7), [0.34, 0.60]),
    (280.0, -90.0, 220.0, rgb(0x8FB4FF), [0.55, 0.30]),
    (450.0, -80.0, 180.0, rgb(0xB06AD8), [0.16, 0.22]),
];

/// Ciel de la page Nouvel onglet, que la barre du haut prolonge : ses couleurs de gauche à droite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    pub tones: [Rgba; 9],
    /// Couleurs de la page dans ses deux coins du bas, que la carte lisse sous elle.
    pub feet: [Rgba; 2],
    /// Le texte posé dessus est blanc.
    pub light: bool,
    /// Verre du champ de recherche : sa couleur derrière le texte, et s'il est sombre. Rien si la page
    /// n'a pas de paysage à montrer au travers.
    pub glass: Option<(Rgba, bool)>,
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
        Rgba::from_oklab(light, a, b)
    }

    /// Elle-même si c'est une vraie couleur, pas un gris.
    pub fn vivid(self) -> Option<Rgba> {
        let [_, a, b] = self.oklab();
        (a.hypot(b) >= GREY).then_some(self)
    }

    /// Couleur la plus proche que l'écran sait montrer.
    fn from_oklab(light: f32, a: f32, b: f32) -> Rgba {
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

    /// Couleur d'un site ramenée à ce que le verre supporte : ni noire, ni blanche, ni criarde.
    pub fn tamed(self, dark: bool) -> Rgba {
        let [light, a, b] = self.oklab();
        // En sombre, plus clair, le titre blanc d'un onglet teinté ne se lirait plus.
        let (least, most, vivid) = if dark {
            (0.45, 0.59, 0.21)
        } else {
            (0.62, 0.74, 0.20)
        };
        self.toned(light.clamp(least, most), a.hypot(b).min(vivid), 0.0)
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

/// Vivacité (OKLab) en deçà de laquelle une couleur se lit comme un gris.
const GREY: f32 = 0.05;

/// Couleur dominante d'une image BGRA prémultipliée ; aucune si elle est grise, noire ou blanche.
/// Chaque pixel vif vote pour sa teinte, le blanc et le noir du dessin ne comptent pas.
pub fn dominant(bgra: &[u8]) -> Option<Rgba> {
    /// Secteurs de 15°.
    const BINS: usize = 24;
    /// Un pixel sur trois suffit pour voter : les icônes gardées sont relues avant la fenêtre.
    const STEP: usize = 3;
    let mut bins = [[0.0f32; 4]; BINS];
    let (mut seen, mut vivid) = (0, 0);
    let pixels = bgra.chunks_exact(4).step_by(STEP);
    for pixel in pixels.filter(|p| p[3] >= 128) {
        seen += 1;
        let part = |at: usize| f32::from(pixel[at]) / f32::from(pixel[3]);
        let (r, g, b) = (part(2), part(1), part(0));
        let [l, a, b] = Rgba { r, g, b, a: 1.0 }.oklab();
        let chroma = a.hypot(b);
        if chroma < GREY {
            continue;
        }
        vivid += 1;
        let weight = chroma.min(0.20);
        let turn = b.atan2(a).rem_euclid(TAU) / TAU;
        let bin = &mut bins[(turn * BINS as f32) as usize % BINS];
        for (sum, v) in bin.iter_mut().zip([1.0, l, a, b]) {
            *sum += weight * v;
        }
    }
    // Moins de 3 % de pixels vifs : un détail, comme une pastille de messages non lus.
    if vivid == 0 || vivid * 100 < seen * 3 {
        return None;
    }
    // Un dégradé déborde sur les secteurs voisins.
    let near = |i: usize| [(i + BINS - 1) % BINS, i, (i + 1) % BINS].map(|i| bins[i]);
    let score = |i: usize| {
        let [before, here, after] = near(i).map(|bin| bin[0]);
        here + (before + after) / 2.0
    };
    let best = (0..BINS).max_by(|&i, &j| score(i).total_cmp(&score(j)))?;
    let sum = |v: usize| near(best).iter().map(|bin| bin[v]).sum::<f32>();
    let weight = sum(0);
    Some(Rgba::from_oklab(
        sum(1) / weight,
        sum(2) / weight,
        sum(3) / weight,
    ))
}

pub const WHITE: Rgba = rgb(0xFFFFFF);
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

            /// Part du thème sombre, de 0 à 1 : entre les deux pendant le fondu.
            pub fn night(&self) -> f32 {
                let [day, night] = [LIGHT.content.r, DARK.content.r];
                ((day - self.content.r) / (day - night)).clamp(0.0, 1.0)
            }
        }
    };
}

palette! {
    sidebar, chrome, content, raised, sunken, hover, hover_strong,
    title, text, secondary, tertiary,
    accent, accent_hover, accent_pressed, accent_subtle, accent_text, on_accent,
    indicator, focus, border_subtle, border_strong, popover_border,
    success, warning, danger, page_shadow,
}

/// Thème clair. `sidebar` laisse voir le fond flouté de Windows ; ce qui se pose dessus est dans
/// `ui::glass`, et `title` est le texte d'un onglet affiché. `popover_border` ne trace rien : seul
/// le contraste élevé lui donne une couleur (`palette`).
pub static LIGHT: Palette = Palette {
    sidebar: rgba(0xF7F9FE, 0.495),
    chrome: rgb(0xF5F6FA),
    content: rgb(0xFFFFFF),
    raised: rgb(0xFFFFFF),
    sunken: rgb(0xE9EBF1),
    hover: rgba(0x1A1E24, 0.06),
    hover_strong: rgba(0x1A1E24, 0.10),
    title: rgb(0x14181F),
    text: rgb(0x14181F),
    secondary: rgb(0x313944),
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
    popover_border: Rgba::CLEAR,
    success: rgb(0x0F7046),
    warning: rgb(0x8F5305),
    danger: rgb(0xB5302B),
    page_shadow: rgba(0x0E1424, 0.11),
};

/// Thème sombre.
pub static DARK: Palette = Palette {
    sidebar: rgba(0x10131A, 0.557),
    chrome: rgb(0x15191F),
    content: rgb(0x0C0E12),
    raised: rgb(0x1C212A),
    sunken: rgb(0x0F1319),
    hover: rgba(0xFFFFFF, 0.07),
    hover_strong: rgba(0xFFFFFF, 0.11),
    title: rgb(0xFFFFFF),
    text: rgb(0xF4F6FA),
    secondary: rgb(0xD6DBE5),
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
    popover_border: Rgba::CLEAR,
    success: rgb(0x4CC38A),
    warning: rgb(0xE2A857),
    danger: rgb(0xFF7B72),
    page_shadow: rgba(0x000000, 0.34),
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

/// Contraste élevé de Windows : des aplats opaques, et les traits qui séparent les surfaces.
/// ponytail: les couleurs restent celles d'AERO, pas celles du thème de contraste choisi ; à lire
/// avec `GetSysColor` si quelqu'un en a besoin.
static CONTRAST: AtomicBool = AtomicBool::new(false);

pub fn high_contrast() -> bool {
    CONTRAST.load(Ordering::Relaxed)
}

/// Suit le réglage de Windows. Vrai s'il vient de changer.
pub fn set_high_contrast(on: bool) -> bool {
    CONTRAST.swap(on, Ordering::Relaxed) != on
}

/// Aplat au fond de la fenêtre. `clarity` : sa transparence, quand Windows floute ce qui est
/// derrière.
pub fn backdrop(p: &Palette, clarity: Option<u8>) -> Rgba {
    // Le milieu de la glissière donne l'opacité de la palette. Au-delà, le verre ne s'allège plus
    // qu'un peu : le texte doit rester lisible devant n'importe quel bureau.
    let clear = f32::from(clarity.unwrap_or(0)) / 50.0;
    let more = 0.10 - 0.02 * p.night();
    let a = 1.0 - (1.0 - p.sidebar.a) * clear.min(1.0) - more * (clear - 1.0).max(0.0);
    Rgba { a, ..p.sidebar }
}

/// Part de la teinte en haut de la fenêtre ; elle est entière en bas.
pub const RISE: f32 = 0.3;

/// Ce qui éclaire cet aplat, d'opacité `base` : la teinte de l'espace, une lumière blanche en haut,
/// un halo de la teinte en bas. Des opacités seulement : tout fondu se fait sans changer de pinceau.
pub fn light(dark: bool, base: f32) -> [f32; 3] {
    let (hue, lamp) = if dark { (0.24, 0.05) } else { (0.30, 0.34) };
    // Posée sur l'aplat, la teinte en garde la même part quelle que soit sa transparence.
    [hue * base / (1.0 - hue * (1.0 - base)), lamp, 0.14]
}

/// Bouton « Fermer » de Windows 11, survolé puis enfoncé.
pub const CLOSE: [Rgba; 2] = [rgb(0xC42B1C), rgba(0xC42B1C, 0.90)];

/// Infobulles et toasts : graphite dans les deux thèmes.
pub const TOOLTIP_BG: Rgba = rgb(0x1A1E24);
pub const TOOLTIP_TEXT: Rgba = rgb(0xFFFFFF);
pub const TOOLTIP_SUB: Rgba = rgba(0xFFFFFF, 0.64);

/// Palette du thème, à la teinte choisie.
/// Ce qui se pose sur le verre de la page Nouvel onglet : mêmes encres et mêmes fonds que `home.css`.
pub fn on_glass(dark: bool) -> Palette {
    let ink = if dark { 0xFFFFFF } else { 0x10151F };
    let [
        secondary,
        tertiary,
        sunken,
        hover,
        hover_strong,
        raised,
        accent_subtle,
    ] = if dark {
        [0.80, 0.74, 0.13, 0.10, 0.16, 0.24, 0.17]
    } else {
        [0.76, 0.70, 0.075, 0.06, 0.10, 0.82, 0.60]
    };
    Palette {
        title: rgb(ink),
        text: rgb(ink),
        secondary: rgba(ink, secondary),
        tertiary: rgba(ink, tertiary),
        sunken: rgba(ink, sunken),
        hover: rgba(ink, hover),
        hover_strong: rgba(ink, hover_strong),
        raised: rgba(0xFFFFFF, raised),
        accent_subtle: rgba(0xFFFFFF, accent_subtle),
        accent_text: rgb(ink),
        ..palette(dark)
    }
}

pub fn palette(dark: bool) -> Palette {
    let mut base = if dark { DARK } else { LIGHT };
    if high_contrast() {
        base.popover_border = base.text;
    }
    let tint = [0, 1].map(|i| rgb(TINT[i].load(Ordering::Relaxed)));
    if tint == [LIGHT.accent, DARK.indicator] {
        return base;
    }
    tinted(base, tint, dark)
}

/// Palette de ce qui est posé sur un ciel, celle du thème sombre si l'encre y est blanche (`light`).
/// Tout prend cette encre, même atténué ou accentué : un bleu se perdrait dans un ciel bleu.
pub fn on_sky(light: bool) -> Palette {
    let p = palette(light);
    let ink = p.title;
    Palette {
        text: ink,
        secondary: ink,
        accent: ink,
        indicator: ink,
        focus: ink,
        ..p
    }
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
    use crate::ui::glass::{Pane, ROW_TINT};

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
    fn a_favicon_gives_its_own_colour_and_a_grey_one_gives_none() {
        // `(couleur, opacité, pixels)`, prémultipliés comme ceux de CEF.
        let tint = |parts: &[(u32, u8, usize)]| {
            let mut bgra = Vec::new();
            for &(hex, a, count) in parts {
                let [b, g, r, _] = hex.to_le_bytes();
                let pixel = [b, g, r, 255].map(|v| (u16::from(v) * u16::from(a) / 255) as u8);
                bgra.extend(pixel.repeat(count * 9));
            }
            dominant(&bgra).map(Rgba::hex)
        };
        let near = |found: Option<u32>, hex: u32| {
            let found = found.unwrap_or_default().to_le_bytes();
            let apart = |(a, b): (u8, u8)| a.abs_diff(b) <= 3;
            found.into_iter().zip(hex.to_le_bytes()).all(apart)
        };
        assert!(near(
            tint(&[(0xFF0033, 255, 60), (0xFFFFFF, 255, 40)]),
            0xFF0033
        ));
        // Un sourire orange sous une lettre noire, puis à demi transparent, puis trop petit.
        assert!(near(
            tint(&[(0x111111, 255, 95), (0xFF9900, 255, 5)]),
            0xFF9900
        ));
        assert!(near(
            tint(&[(0xFF9900, 160, 50), (0x0000FF, 90, 50)]),
            0xFF9900
        ));
        assert_eq!(tint(&[(0x111111, 255, 98), (0xFF9900, 255, 2)]), None);
        for grey in [0x000000, 0x24292F, 0x808080, 0xFFFFFF] {
            assert_eq!(tint(&[(grey, 255, 9)]), None, "{grey:06X}");
        }
        assert_eq!(
            (tint(&[(0xFF0000, 90, 9)]), dominant(&[]), dominant(&[1, 2])),
            (None, None, None)
        );
        // Le rouge et l'orange de Figma sont voisins : ils l'emportent ensemble.
        let figma = [0xFF3737, 0xFF7237, 0x874FFF, 0x00B6FF, 0x24CB71].map(|hex| (hex, 255, 20));
        assert!(near(tint(&figma), 0xFF5838));
        assert!(rgb(0x566273).vivid().is_none() && rgb(0x2E5FD0).vivid().is_some());
    }

    #[test]
    fn text_tokens_meet_wcag_aa_on_every_opaque_surface() {
        for p in [&LIGHT, &DARK] {
            for bg in [p.chrome, p.raised, p.sunken] {
                for fg in [p.text, p.secondary, p.tertiary] {
                    assert!(contrast(fg, bg) >= AA, "{} of {}", fg.css(), bg.css());
                }
            }
            assert!(contrast(p.on_accent, p.accent) >= AA);
        }
    }

    /// Le verre ne se mesure pas : le texte se vérifie devant le pire de ce que Windows renvoie,
    /// un fond blanc derrière le thème sombre, noir derrière le thème clair.
    #[test]
    fn text_stays_readable_on_glass_in_front_of_any_desktop() {
        let over = |bg: Rgba, c: Rgba| Rgba {
            a: 1.0,
            ..bg.lerp(Rgba { a: 1.0, ..c }, c.a)
        };
        let accents = [
            0xFFE600, 0x000000, 0xFFFFFF, 0x00FF88, 0xFF2D78, 0x0000FF, 0x7A00FF,
        ];
        let looks = accents.map(|accent| Look {
            accent: Some(accent),
            ..Look::default()
        });
        let spaces = WorkspaceColor::ALL.map(|c| Look::default().tint(c));
        let hues = spaces.into_iter();
        let hues: Vec<_> = hues
            .chain(looks.map(|l| l.tint(WorkspaceColor::Blue)))
            .collect();
        // Toutes les teintes d'un site, vives et sombres, puis les gris.
        let turn =
            |i: u8| rgb(0xFF0000).toned(0.35 + 0.15 * f32::from(i % 5), 0.3, f32::from(i) * 0.1);
        let sites = (0..63)
            .map(turn)
            .chain([BLACK, WHITE, rgb(0x808080), rgb(0xFFE600)]);
        let sites: Vec<_> = sites.collect();
        for (p, dark, behind) in [(&DARK, true, 0x919191), (&LIGHT, false, 0x7F7F7F)] {
            let mut least = [99.0f32; 5];
            for (clarity, hue) in [None, Some(50), Some(100)].into_iter().flat_map(|c| {
                let hues = hues.iter().map(|h| h[usize::from(!dark)]);
                hues.map(move |h| (c, h))
            }) {
                let base = backdrop(p, clarity);
                let [tint, lamp, halo] = light(dark, base.a);
                let glass = over(rgb(behind), base);
                let places = [
                    (RISE, lamp, 0.0),
                    (0.65, 0.0, 0.0),
                    (1.0, 0.0, 0.0),
                    (1.0, 0.0, halo),
                ];
                for (rise, lamp, halo) in places {
                    let lit = over(over(glass, hue.fade(tint * rise)), WHITE.fade(lamp));
                    let lit = over(lit, hue.fade(halo));
                    let mut check =
                        |at: usize, ink, on| least[at] = least[at].min(contrast(ink, on));
                    check(0, p.secondary, lit);
                    for end in [0, 1] {
                        let body = |pane: Pane| pane.matter(dark).body[end];
                        let hover = over(lit, body(Pane::Hover));
                        check(1, p.text, over(hover, body(Pane::Hover)));
                        check(2, p.text, over(lit, body(Pane::Rest)));
                        let selected = over(lit, body(Pane::Selected));
                        check(3, p.title, selected);
                        for &site in &sites {
                            let wash = body(Pane::Site(site)).fade(ROW_TINT);
                            check(4, p.title, over(selected, wash));
                        }
                    }
                }
            }
            println!("sombre {dark} : nu, survol, tuile, onglet, onglet teinté : {least:.2?}");
            assert!(least.iter().all(|&c| c >= AA), "sombre {dark} : {least:?}");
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
        let alpha = |clarity| backdrop(&LIGHT, clarity).a;
        assert_eq!(
            (alpha(Some(50)), alpha(Some(0)), alpha(None)),
            (LIGHT.sidebar.a, 1.0, 1.0)
        );
        assert_eq!((LIGHT.night(), DARK.night()), (0.0, 1.0));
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

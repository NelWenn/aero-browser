//! Dessin des surfaces flottantes : menus, suggestions, questions, infobulles, notifications.

use super::icons::Icon;
use super::layout::Rect;
use super::menu::{
    self, BAR_RADIUS, Entry, Mark, Menu, MenuLayout, RADIUS, Row, UNSAVED, finder_track, segmented,
};
use super::render::{Align, Canvas, Font, Gfx};
use super::shadow;
use super::theme::{
    GLOW, Palette, Rgba, Shadow, TOOLTIP_BG, TOOLTIP_SHADOW, TOOLTIP_SUB, TOOLTIP_TEXT, ThemeMode,
    dialog_shadow, high_contrast, on_glass, palette, popover_shadow, rgba,
};
use super::tiles;
use super::tips::Tip;
use crate::ai::Finder;
use crate::app::state::Command;
use crate::app::suggest::{Glyph, Kind, Suggestion};
use crate::lang::tr;

const BRAND: Font = Font::new(11.0, 800).tracked(240);
const SECTION: Font = Font::new(11.0, 700).tracked(85);
const ENTRY: Font = Font::new(13.0, 500).tracked(-3);
const COMPACT: Font = Font::new(12.5, 500).tracked(-2);
const HINT: Font = Font::new(11.0, 400).tracked(10);
const SEGMENT: Font = Font::new(11.5, 500);
const SEGMENT_TITLE: Font = Font::new(13.0, 650).tracked(-3);
const TAG: Font = Font::new(11.0, 600).tracked(10);
const TIP_TITLE: Font = Font::new(12.0, 600).tracked(-2);
const TIP_SUB: Font = Font::new(11.0, 400);
const QUESTION: Font = Font::new(15.0, 600).tracked(-5);
const BODY: Font = Font::new(14.0, 400);
const BUTTON: Font = Font::new(12.0, 600);
/// Prédiction : ce qui est déjà tapé, puis ce qu'elle ajoute.
const ECHO: Font = Font::new(13.0, 400).tracked(-3);
const ADDED: Font = Font::new(13.0, 600).tracked(-3);
/// Ce que fera Entrée.
const DOES: Font = Font::new(12.0, 600).tracked(-2);

/// Contenu d'une surface flottante.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Menu {
        menu: Menu,
        layout: MenuLayout,
        /// Ligne désignée au clavier.
        selected: Option<usize>,
        /// Ligne sous la souris, simplement teintée.
        hovered: Option<usize>,
        /// Le bouton de la souris est enfoncé.
        pressed: bool,
        /// Posé sur le verre, sombre ou non, que la page Nouvel onglet étend dessous : pas de panneau.
        glass: Option<bool>,
    },
    Tip(Tip),
    Toast(&'static str),
}

impl Content {
    pub fn menu(menu: Menu, selected: Option<usize>) -> Self {
        let layout = menu.layout();
        Content::Menu {
            menu,
            layout,
            selected,
            hovered: None,
            pressed: false,
            glass: None,
        }
    }

    pub fn on(self, dark: Option<bool>) -> Self {
        match self {
            Content::Menu {
                menu,
                layout,
                selected,
                hovered,
                pressed,
                ..
            } => Content::Menu {
                menu,
                layout,
                selected,
                hovered,
                pressed,
                glass: dark,
            },
            other => other,
        }
    }

    pub fn glass(&self) -> bool {
        matches!(self, Content::Menu { glass: Some(_), .. })
    }

    /// Taille du panneau en DIP, ombre exclue.
    pub fn size(&self, gfx: &Gfx) -> (f32, f32) {
        match self {
            Content::Menu { menu, layout, .. } => (menu.width, layout.height),
            Content::Tip(tip) => {
                let text = gfx
                    .measure(&tip.title, TIP_TITLE)
                    .max(gfx.measure(&tip.sub, TIP_SUB));
                let width = (text + 25.0).min(420.0);
                let height = if tip.sub.is_empty() { 32.0 } else { 50.0 };
                (if tip.side { width.max(190.0) } else { width }, height)
            }
            Content::Toast(text) => (gfx.measure(text, ENTRY) + 16.0 + 14.0 * 2.0 + 10.0, 42.0),
        }
    }

    /// Vrai si la recherche ira à AERO : le champ s'éclaire.
    pub fn lit(&self) -> bool {
        let finder = |row: &Row| matches!(row, Row::Finders(Finder::Aero));
        matches!(self, Content::Menu { menu, .. } if menu.rows.iter().any(finder))
    }

    /// Ligne de saisie, quand la surface est la barre de commande.
    pub fn entry(&self) -> Option<Rect> {
        match self {
            Content::Menu { menu, layout, .. } if menu.is_bar() => layout.rows.first().copied(),
            _ => None,
        }
    }

    /// Place du champ Windows, que la surface encadre.
    pub fn field(&self) -> Option<Rect> {
        self.entry().map(menu::field)
    }

    /// Titre d'une question.
    pub fn question(&self) -> Option<&str> {
        match self {
            Content::Menu { menu, .. } => match menu.rows.first() {
                Some(Row::Question { title, .. }) => Some(title),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn shadows(&self, dark: bool) -> &'static [Shadow] {
        if self.glass() {
            &[]
        } else if matches!(self, Content::Tip(_)) {
            TOOLTIP_SHADOW
        } else if self.question().is_some() {
            dialog_shadow(dark)
        } else {
            popover_shadow(dark)
        }
    }

    fn radius(&self) -> f32 {
        match self {
            Content::Menu { menu, .. } if menu.is_bar() => BAR_RADIUS,
            Content::Menu { .. } => RADIUS,
            Content::Tip(_) => 8.0,
            Content::Toast(_) => 12.0,
        }
    }

    /// Remplit l'image de la surface avec son ombre ; le panneau est à `side` pixels des bords.
    pub fn shadow(
        &self,
        out: &mut [u32],
        (width, height): (u32, u32),
        side: i32,
        scale: f32,
        dark: bool,
    ) {
        if self.shadows(dark).is_empty() {
            return out.fill(0);
        }
        shadow::fill(
            out,
            (width as usize, height as usize),
            side as usize,
            self.radius() * scale,
            scale,
            self.shadows(dark),
        );
    }

    /// Dessine le panneau dont l'origine est déjà placée en (0, 0). Moins haute que `Content::size`, la
    /// barre de commande se déroule encore. `light` : la part de lumière du champ, de 0 à 1.
    pub fn paint(&self, c: &Canvas, size: (f32, f32), dark: bool, theme: ThemeMode, light: f32) {
        let p = &palette(dark);
        let panel = Rect::new(0.0, 0.0, size.0, size.1);
        c.set_glass(f32::from(dark), high_contrast());
        let raised = || {
            c.round(panel, self.radius(), p.raised);
            c.edge(panel, self.radius());
            c.ring(panel, self.radius(), 1.0, p.popover_border);
        };
        match self {
            Content::Menu {
                menu,
                layout,
                selected,
                hovered,
                pressed,
                glass,
            } => {
                let p = &glass.map_or_else(|| palette(dark), on_glass);
                match glass {
                    None => raised(),
                    // Windows donnerait la souris à la page partout où rien n'est peint. Un voile qui ne se
                    // voit pas la retient.
                    Some(_) => c.round(panel, self.radius(), rgba(0x000000, 0.008)),
                }
                let rect = |line: Option<usize>| Some(layout.targets.get(line?)?.rect);
                let marks = Marks {
                    focus: rect(*selected),
                    over: rect(*hovered),
                    pressed: *pressed,
                };
                match self.question() {
                    Some(title) => paint_question(c, p, title, layout, &marks),
                    None => {
                        if let Some(field) = self.field() {
                            // Trou où apparaît le vrai champ, un DIP plus petit que lui : aucun jour
                            // entre les deux, même quand l'échelle arrondit leurs bords différemment.
                            if glass.is_none() {
                                c.clipped(field.inset(1.0, 1.0), |c| c.clear());
                            }
                            // Par-dessus le trou : la même lumière passe sur le champ, sans couture.
                            if light > 0.0 && !high_contrast() {
                                for (x, y, reach, color, force) in GLOW {
                                    let color = color.fade(force[usize::from(dark)] * light);
                                    c.pool(panel, BAR_RADIUS, (panel.w - x, y), reach, color);
                                }
                            }
                        }
                        c.clipped(panel, |c| {
                            paint_menu(c, p, menu, layout, &marks, theme, panel.h)
                        });
                    }
                }
            }
            Content::Tip(tip) => paint_tip(c, tip, panel),
            Content::Toast(text) => {
                raised();
                c.icon(Icon::Check, (22.0, 21.0), 16.0, p.accent_text);
                let label = Rect::new(40.0, 0.0, panel.w - 40.0 - 8.0, panel.h);
                c.text(text, ENTRY, label, p.text, Align::Left);
            }
        }
    }
}

/// Lignes désignées : anneau pour le clavier, teinte pour la souris.
struct Marks {
    focus: Option<Rect>,
    over: Option<Rect>,
    pressed: bool,
}

impl Marks {
    fn tint(&self, p: &Palette, r: Rect) -> Option<Rgba> {
        (self.over == Some(r)).then_some(if self.pressed {
            p.hover_strong
        } else {
            p.hover
        })
    }

    /// Dessine les marques de cette ligne. Vrai si elle est désignée.
    fn show(&self, c: &Canvas, p: &Palette, r: Rect, radius: f32) -> bool {
        let focused = self.focus == Some(r);
        let tint = self.tint(p, r).or(focused.then_some(p.hover));
        if let Some(tint) = tint {
            c.round(r, radius, tint);
        }
        if focused {
            c.ring(r, radius, 2.0, p.focus);
        }
        tint.is_some()
    }
}

fn paint_tip(c: &Canvas, tip: &Tip, panel: Rect) {
    if tip.side {
        c.diamond((0.0, panel.h / 2.0), 5.7, TOOLTIP_BG);
    }
    c.round(panel, 8.0, TOOLTIP_BG);
    let line = |y: f32, h: f32| Rect::new(12.0, y, panel.w - 24.0 + 1.0, h);
    if tip.sub.is_empty() {
        c.text(
            &tip.title,
            TIP_TITLE,
            line(0.0, panel.h),
            TOOLTIP_TEXT,
            Align::Left,
        );
    } else {
        c.text(
            &tip.title,
            TIP_TITLE,
            line(8.0, 17.0),
            TOOLTIP_TEXT,
            Align::Left,
        );
        c.text(
            &tip.sub,
            TIP_SUB,
            line(26.0, 15.0),
            TOOLTIP_SUB,
            Align::Left,
        );
    }
}

fn paint_menu(
    c: &Canvas,
    p: &Palette,
    menu: &Menu,
    layout: &MenuLayout,
    marks: &Marks,
    theme: ThemeMode,
    tall: f32,
) {
    for (row, &r) in menu.rows.iter().zip(&layout.rows) {
        // Une ligne se pose quand le panneau qui se déroule lui a fait sa place.
        let k = (((tall - r.y) / r.h - 0.4) / 0.6).clamp(0.0, 1.0);
        let paint = |c: &Canvas| paint_row(c, p, menu, layout, marks, theme, (row, r));
        if k >= 1.0 || tall >= layout.height {
            paint(c);
        } else if k > 0.0 {
            c.faded(k, |c| c.shifted(0.0, (k - 1.0) * 8.0, paint));
        }
    }
}

fn paint_row(
    c: &Canvas,
    p: &Palette,
    menu: &Menu,
    layout: &MenuLayout,
    marks: &Marks,
    theme: ThemeMode,
    (row, r): (&Row, Rect),
) {
    match row {
        Row::Field(icon) => {
            // Même centre et même taille que dans la page d'un nouvel onglet.
            c.icon(*icon, (r.x + 28.0, r.center().1), 20.0, p.secondary);
        }
        Row::Brand => {
            let line = Rect::new(r.x + 12.6, r.y + 6.0, r.w - 22.6, 16.0);
            c.text("AERO", BRAND, line, p.secondary, Align::Left);
            c.text(
                env!("CARGO_PKG_VERSION"),
                HINT,
                line,
                p.tertiary,
                Align::Right,
            );
        }
        Row::Section(label) => {
            let line = Rect::new(r.x + 10.0, r.y + 8.0, r.w - 20.0, 16.0);
            c.text(
                &label.to_uppercase(),
                SECTION,
                line,
                p.tertiary,
                Align::Left,
            );
        }
        Row::Entry(entry) => {
            marks.show(c, p, r, 8.0);
            paint_entry(c, p, menu.compact, entry, r);
        }
        // Un espace suffit.
        Row::Separator => c.fill(
            Rect::new(r.x + 6.0, r.y + 3.0, r.w - 12.0, 1.0),
            p.popover_border,
        ),
        Row::Appearance => paint_appearance(c, p, layout, r, marks, theme),
        Row::Colors(_, current) => {
            for target in &layout.targets {
                let Command::Recolor(_, color) = target.command else {
                    continue;
                };
                let (center, ink) = (target.rect.center(), color.color(p.text.r > 0.5));
                let over = marks.tint(p, target.rect).is_some();
                c.dot(center, if over { 9.0 } else { 8.0 }, ink);
                if color == *current {
                    c.ring(target.rect.centered(24.0), 12.0, 1.5, ink);
                }
                if marks.focus == Some(target.rect) {
                    c.ring(target.rect, 15.0, 2.0, p.focus);
                }
            }
        }
        Row::Note {
            icon,
            warn,
            title,
            lines,
        } => {
            let ink = if *warn { p.warning } else { p.secondary };
            c.icon(*icon, (r.x + 17.0, r.y + 19.0), 16.0, ink);
            let line = |y: f32, h: f32| Rect::new(r.x + 35.0, r.y + y, r.w - 45.0, h);
            c.text(title, SEGMENT_TITLE, line(9.0, 20.0), p.text, Align::Left);
            for (index, text) in lines.iter().enumerate() {
                let ink = match index {
                    0 if *warn => p.warning,
                    0 => p.text,
                    _ => p.secondary,
                };
                let place = line(30.0 + 17.0 * index as f32, 17.0);
                c.text(text, SEGMENT, place, ink, Align::Left);
            }
        }
        Row::Finders(chosen) => paint_finders(c, p, layout, *chosen, r, marks),
        Row::Suggestion(s) => paint_suggestion(c, p, s, r, marks),
        Row::Question { .. } => {}
    }
}

fn paint_question(c: &Canvas, p: &Palette, title: &str, layout: &MenuLayout, marks: &Marks) {
    let r = layout.rows[0];
    let line = |y: f32, h: f32| Rect::new(r.x + 16.0, r.y + y, r.w - 32.0, h);
    c.text(title, QUESTION, line(15.0, 22.0), p.text, Align::Left);
    for (text, y) in UNSAVED.map(tr).into_iter().zip([44.0, 64.0]) {
        c.text(text, BODY, line(y, 20.0), p.secondary, Align::Left);
    }
    for button in &layout.targets {
        let tint = marks.tint(p, button.rect);
        let ink = if button.command == Command::Answer(true) {
            let fill = match tint {
                Some(_) if marks.pressed => p.accent_pressed,
                Some(_) => p.accent_hover,
                None => p.accent,
            };
            c.round(button.rect, 8.0, fill);
            p.on_accent
        } else {
            c.round(button.rect, 8.0, p.hover);
            c.round(button.rect, 8.0, tint.unwrap_or(Rgba::CLEAR));
            p.text
        };
        c.text(&button.name, BUTTON, button.rect, ink, Align::Center);
        if marks.focus == Some(button.rect) {
            c.ring(button.rect.inset(-3.0, -3.0), 11.0, 2.0, p.focus);
        }
    }
}

fn paint_entry(c: &Canvas, p: &Palette, compact: bool, entry: &Entry, r: Rect) {
    let (pad, size, font) = if compact {
        (9.0, 16.0, COMPACT)
    } else {
        (10.0, 18.0, ENTRY)
    };
    c.faded(if entry.enabled { 1.0 } else { 0.35 }, |c| {
        let (left, y) = (r.x + pad + size / 2.0, r.center().1);
        if let Some(icon) = entry.icon {
            c.icon(icon, (left, y), size, p.secondary);
        } else if let Some(color) = entry.dot {
            c.dot((left, y), 3.5, color.color(p.text.r > 0.5));
        }
        let text = Rect::new(
            r.x + pad + size + 10.0,
            r.y,
            r.w - 2.0 * pad - size - 10.0,
            r.h,
        );
        let hint = if entry.hint.is_empty() {
            0.0
        } else {
            c.measure(entry.hint, HINT) + 10.0
        };
        let mark = if entry.mark == Mark::None { 0.0 } else { 20.0 };
        c.text(
            &entry.label,
            font,
            Rect {
                w: text.w - hint - mark,
                ..text
            },
            p.text,
            Align::Left,
        );
        c.text(entry.hint, HINT, text, p.tertiary, Align::Right);
        let end = (r.right() - pad - 8.0, y);
        match entry.mark {
            Mark::Arrow => c.icon(Icon::ChevronRight, end, 16.0, p.tertiary),
            Mark::Check => c.icon(Icon::Check, end, 16.0, p.accent_text),
            Mark::None => {}
        }
    });
}

fn paint_appearance(
    c: &Canvas,
    p: &Palette,
    layout: &MenuLayout,
    r: Rect,
    marks: &Marks,
    theme: ThemeMode,
) {
    let line = Rect::new(r.x + 10.0, r.y + 5.0, r.w - 20.0, 26.0);
    c.icon(
        Icon::Palette,
        (line.x + 9.0, line.center().1),
        18.0,
        p.secondary,
    );
    c.text(
        tr("Appearance"),
        ENTRY,
        Rect {
            x: line.x + 28.0,
            w: line.w - 28.0,
            ..line
        },
        p.text,
        Align::Left,
    );
    let track = segmented(r);
    c.round(track, 17.0, p.sunken);
    let icons = [Icon::Monitor, Icon::Sun, Icon::Moon];
    let segments = layout
        .targets
        .iter()
        .filter(|t| track.contains(t.rect.x, t.rect.y));
    for ((mode, icon), segment) in ThemeMode::ALL.into_iter().zip(icons).zip(segments) {
        let s = segment.rect;
        let color = paint_segment(c, p, s, mode == theme, marks);
        let width = 16.0 + 5.0 + c.measure(tr(mode.label()), SEGMENT);
        let x = s.center().0 - width / 2.0;
        c.icon(icon, (x + 8.0, s.center().1), 16.0, color);
        c.text(
            tr(mode.label()),
            SEGMENT,
            Rect::new(x + 21.0, s.y, s.right() - x - 21.0, s.h),
            color,
            Align::Left,
        );
    }
}

/// Case d'un sélecteur segmenté : celle qui est choisie se soulève. Renvoie l'encre de son texte.
fn paint_segment(c: &Canvas, p: &Palette, s: Rect, active: bool, marks: &Marks) -> Rgba {
    let radius = s.h / 2.0;
    if active {
        c.soft_shadow(s, radius, 1.0, rgba(0x101216, 0.10));
        c.round(s, radius, p.raised);
        c.edge(s, radius);
        c.ring(s, radius, 1.0, p.popover_border);
    }
    if marks.show(c, p, s, radius) || active {
        p.text
    } else {
        p.secondary
    }
}

fn paint_finders(
    c: &Canvas,
    p: &Palette,
    layout: &MenuLayout,
    chosen: Finder,
    r: Rect,
    marks: &Marks,
) {
    let track = finder_track(r);
    c.round(track, track.h / 2.0, p.sunken);
    for target in &layout.targets {
        let Command::SearchWith(finder) = target.command else {
            continue;
        };
        let s = target.rect;
        let ink = paint_segment(c, p, s, finder == chosen, marks);
        // Seul AERO porte sa marque.
        let mark = if finder == Finder::Aero { 22.0 } else { 0.0 };
        let name = tr(finder.label());
        let width = (mark + c.measure(name, SEGMENT) + 1.0).min(s.w - 4.0);
        let x = s.center().0 - width / 2.0;
        if mark > 0.0 {
            let tile = Rect::new(x, s.center().1 - 8.0, 16.0, 16.0);
            c.site(&tiles::AERO, None, tile, 4.0, 8.0);
        }
        let label = Rect::new(x + mark, s.y, width - mark, s.h);
        c.text(name, SEGMENT, label, ink, Align::Left);
    }
    // « Tab » est gravé sur la touche : il ne se traduit pas.
    let (key, text) = ("Tab", tr("change"));
    let width = c.measure(key, TAG) + 10.0 + 5.0 + c.measure(text, TIP_SUB) + 1.0;
    let x = r.right() - 14.0 - width;
    if x > track.right() + 12.0 {
        paint_key(c, p, (x, track.center().1), key, text);
    }
}

fn paint_suggestion(c: &Canvas, p: &Palette, s: &Suggestion, r: Rect, marks: &Marks) {
    // La suggestion que la touche Entrée ouvrira a son propre fond, comme sur la maquette.
    let chosen = marks.focus == Some(r);
    let fill = chosen.then_some(p.accent_subtle).or(marks.tint(p, r));
    if let Some(fill) = fill {
        c.round(r, r.h / 2.0, fill);
    }
    // Icônes et textes tombent sous ceux du champ.
    let glyph = Rect::new(r.x + 11.0, r.center().1 - 9.0, 18.0, 18.0);
    match &s.glyph {
        Glyph::Icon(icon) => {
            let ink = if chosen { p.accent_text } else { p.tertiary };
            c.icon(*icon, glyph.center(), 16.0, ink);
        }
        Glyph::Site { tile, favicon } => c.site(tile, favicon.as_deref(), glyph, 5.0, 9.0),
    }
    let (x, mut right) = (r.x + 42.0, r.right() - 16.0);
    let line = |x: f32, right: f32| Rect::new(x, r.y, right - x, r.h);
    // Entrée dit ce qu'elle fera ; une prédiction ne le dit qu'une fois désignée.
    if !s.tag.is_empty() && (chosen || !matches!(s.kind, Kind::Guess(_))) {
        let (font, ink) = if chosen {
            (DOES, p.accent_text)
        } else {
            (TIP_SUB, p.tertiary)
        };
        c.text(&s.tag, font, line(x, right), ink, Align::Right);
        right -= c.measure(&s.tag, font) + 16.0;
    }
    if let Kind::Guess(typed @ 1..) = s.kind {
        let (typed, added) = s.title.split_at(typed);
        c.text(typed, ECHO, line(x, right), p.secondary, Align::Left);
        let x = x + c.measure(typed, ECHO);
        c.text(added, ADDED, line(x, right), p.text, Align::Left);
        return;
    }
    // Le titre vient de la page : l'adresse, qui dit où mène la ligne, garde toujours sa place.
    let sub = c.measure(&s.sub, TIP_SUB).min((right - x) * 0.45) + 1.0;
    let gap = if s.sub.is_empty() { 0.0 } else { 10.0 };
    let title = (c.measure(&s.title, ENTRY) + 1.0).min(right - x - sub - gap);
    c.text(&s.title, ENTRY, line(x, x + title), p.text, Align::Left);
    let x = x + title + gap;
    c.text(&s.sub, TIP_SUB, line(x, x + sub), p.tertiary, Align::Left);
}

/// Une touche et ce qu'elle fait. Renvoie le bord droit de son texte.
fn paint_key(c: &Canvas, p: &Palette, (x, y): (f32, f32), key: &str, text: &str) -> f32 {
    let chip = Rect::new(x, y - 9.5, c.measure(key, TAG) + 10.0, 19.0);
    c.round(chip, 5.0, p.sunken);
    c.text(key, TAG, chip, p.secondary, Align::Center);
    paint_deed(c, p, chip, text)
}

/// Ce que fait la touche dessinée en `chip`.
fn paint_deed(c: &Canvas, p: &Palette, chip: Rect, text: &str) -> f32 {
    let line = Rect::new(
        chip.right() + 5.0,
        chip.y,
        c.measure(text, TIP_SUB) + 1.0,
        chip.h,
    );
    c.text(text, TIP_SUB, line, p.tertiary, Align::Left);
    line.right()
}

/// Marge autour du panneau, multiple d'un pixel réel pour garder des bords nets.
pub fn margin(shadows: &[Shadow], scale: f32) -> f32 {
    (shadow::margin(shadows) * scale).ceil() / scale
}

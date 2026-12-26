//! Dessin des surfaces flottantes : menus, suggestions, questions, infobulles, notifications.

use super::icons::Icon;
use super::layout::Rect;
use super::menu::{Entry, Mark, Menu, MenuLayout, RADIUS, Row, UNSAVED, segmented};
use super::render::{Align, Canvas, Font, Gfx};
use super::shadow;
use super::theme::{
    Palette, Rgba, Shadow, TOOLTIP_BG, TOOLTIP_SHADOW, TOOLTIP_SUB, TOOLTIP_TEXT, ThemeMode,
    dialog_shadow, high_contrast, palette, popover_shadow, rgba,
};
use super::tips::Tip;
use crate::app::state::Command;
use crate::app::suggest::{Glyph, Suggestion};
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
        }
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
        if matches!(self, Content::Tip(_)) {
            TOOLTIP_SHADOW
        } else if self.question().is_some() {
            dialog_shadow(dark)
        } else {
            popover_shadow(dark)
        }
    }

    fn radius(&self) -> f32 {
        match self {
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
        shadow::fill(
            out,
            (width as usize, height as usize),
            side as usize,
            self.radius() * scale,
            scale,
            self.shadows(dark),
        );
    }

    /// Dessine le panneau dont l'origine est déjà placée en (0, 0).
    pub fn paint(&self, c: &Canvas, size: (f32, f32), dark: bool, theme: ThemeMode) {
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
            } => {
                raised();
                let rect = |line: Option<usize>| Some(layout.targets.get(line?)?.rect);
                let marks = Marks {
                    focus: rect(*selected),
                    over: rect(*hovered),
                    pressed: *pressed,
                };
                match self.question() {
                    Some(title) => paint_question(c, p, title, layout, &marks),
                    None => paint_menu(c, p, menu, layout, &marks, theme),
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
) {
    for (row, &r) in menu.rows.iter().zip(&layout.rows) {
        match row {
            Row::Field(icon) => {
                c.icon(*icon, (r.x + 22.0, r.center().1), 18.0, p.secondary);
                // Trou où apparaît le vrai champ, un DIP plus petit que lui : aucun jour entre
                // les deux, même quand l'échelle arrondit leurs bords différemment.
                c.clipped(super::menu::field(r).inset(1.0, 1.0), |c| c.clear());
                if menu.rows.len() > 1 {
                    let line = Rect::new(r.x + 6.0, r.bottom() - 1.0, r.w - 12.0, 1.0);
                    c.fill(line, p.popover_border);
                }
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
            Row::Suggestion(s) => paint_suggestion(c, p, s, r, marks),
            Row::Keys => paint_keys(c, p, r),
            Row::Question { .. } => {}
        }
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
        let active = mode == theme;
        if active {
            c.soft_shadow(s, 14.0, 1.0, rgba(0x101216, 0.10));
            c.round(s, 14.0, p.raised);
            c.edge(s, 14.0);
            c.ring(s, 14.0, 1.0, p.popover_border);
        }
        let color = if marks.show(c, p, s, 14.0) || active {
            p.text
        } else {
            p.secondary
        };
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

fn paint_suggestion(c: &Canvas, p: &Palette, s: &Suggestion, r: Rect, marks: &Marks) {
    // La suggestion que la touche Entrée ouvrira a son propre fond, comme sur la maquette.
    let chosen = marks.focus == Some(r);
    let fill = chosen.then_some(p.accent_subtle).or(marks.tint(p, r));
    if let Some(fill) = fill {
        c.round(r, 9.0, fill);
    }
    let glyph = Rect::new(r.x + 10.0, r.y + 10.0, 20.0, 20.0);
    match &s.glyph {
        Glyph::Icon(icon) => {
            let color = if chosen { p.accent_text } else { p.secondary };
            c.icon(*icon, glyph.center(), 18.0, color);
        }
        Glyph::Site { tile, favicon } => c.site(tile, favicon.as_deref(), glyph, 6.0, 9.5),
    }
    let mut right = r.right() - 10.0;
    if !s.tag.is_empty() {
        let width = c.measure(s.tag, TAG) + 14.0;
        let tag = Rect::new(right - width, r.center().1 - 10.5, width, 21.0);
        let (fill, ink) = if chosen {
            (p.raised.lerp(p.accent, 0.10), p.accent_text)
        } else {
            (p.sunken, p.tertiary)
        };
        c.round(tag, 6.0, fill);
        c.text(s.tag, TAG, tag, ink, Align::Center);
        right = tag.x - 11.0;
    }
    let x = r.x + 41.0;
    c.text(
        &s.title,
        ENTRY,
        Rect::new(x, r.y + 4.0, right - x, 17.0),
        p.text,
        Align::Left,
    );
    c.text(
        &s.sub,
        TIP_SUB,
        Rect::new(x, r.y + 22.0, right - x, 14.0),
        p.tertiary,
        Align::Left,
    );
}

fn paint_keys(c: &Canvas, p: &Palette, r: Rect) {
    c.fill(
        Rect::new(r.x + 4.0, r.y + 5.0, r.w - 8.0, 1.0),
        p.popover_border,
    );
    let (mut x, y) = (r.x + 14.0, r.y + 15.0);
    let chip = |x: f32, w: f32| {
        c.round(Rect::new(x, y, w, 19.0), 5.0, p.sunken);
        Rect::new(x, y, w, 19.0)
    };
    let label = |x: &mut f32, text: &str| {
        let w = c.measure(text, TIP_SUB) + 1.0;
        c.text(
            text,
            TIP_SUB,
            Rect::new(*x + 5.0, y, w, 19.0),
            p.tertiary,
            Align::Left,
        );
        *x += 5.0 + w + 14.0;
    };
    let ink: Rgba = p.secondary;
    let arrows = chip(x, 44.0);
    c.icon(
        Icon::ChevronUp,
        (arrows.x + 13.0, arrows.center().1),
        16.0,
        ink,
    );
    c.icon(
        Icon::ChevronDown,
        (arrows.x + 31.0, arrows.center().1),
        16.0,
        ink,
    );
    x = arrows.right();
    label(&mut x, tr("navigate"));
    for (key, text) in [(tr("Enter"), tr("open")), (tr("Esc"), tr("close"))] {
        let w = c.measure(key, TAG) + 10.0;
        let r = chip(x, w);
        c.text(key, TAG, r, ink, Align::Center);
        x = r.right();
        label(&mut x, text);
    }
}

/// Marge autour du panneau, multiple d'un pixel réel pour garder des bords nets.
pub fn margin(shadows: &[Shadow], scale: f32) -> f32 {
    (shadow::margin(shadows) * scale).ceil() / scale
}

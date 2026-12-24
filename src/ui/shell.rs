//! Dessin de la fenêtre principale (ADR-019) : fond translucide teinté, carte de la page,
//! sidebar, bande du haut, boutons de fenêtre.
//!
//! Lit le modèle et la géométrie, ne décide de rien : aucun état n'est modifié ici.

use super::anim::LOADER_TURN;
use super::icons::Icon;
use super::layout::{DIVIDER, Hit, Item, Layout, Rect};
use super::render::{Align, Canvas, Font, Gfx, IconStyle};
use super::theme::{CLOSE, Palette, Rgba, WorkspaceColor, backdrop, rgba};
use super::view::View;
use crate::app::state::{Download, SidebarMode, State, Tab, Trust};
use crate::navigation::{display_parts, keep_end};

const SPACE: Font = Font::new(12.5, 650).tracked(-3);
const GROUP: Font = Font::new(12.5, 600).tracked(-3);
const SMALL: Font = Font::new(12.0, 500);
const TITLE: Font = Font::new(13.0, 500).tracked(-3);
const DOMAIN: Font = Font::new(13.0, 500).tracked(-2);

/// Symboles des boutons de fenêtre.
const GLYPH: Font = Font::symbol(10.0);
const DISABLED: f32 = 0.35;

pub struct Scene<'a> {
    pub state: &'a State,
    pub view: &'a View,
    pub layout: &'a Layout,
    /// Windows floute le bureau derrière la fenêtre.
    pub glass: bool,
    pub now: f64,
}

/// Rayon des surfaces de survol et de focus de chaque zone.
fn radius(hit: Hit, rail: bool) -> f32 {
    match hit {
        Hit::Tab(_) if rail => 13.0,
        Hit::Address | Hit::Tab(_) | Hit::NewTab | Hit::Group(_) => 11.0,
        Hit::Favorite(_) => 13.0,
        Hit::Minimize | Hit::Maximize | Hit::Close => 4.0,
        Hit::Space | Hit::AddTab | Hit::History | Hit::Downloads | Hit::Settings => 10.0,
        _ => 8.0,
    }
}

/// Place du titre dans la ligne d'un onglet, entre l'icône et la croix.
fn title(r: Rect, pinned: bool) -> Rect {
    let trailing = if pinned { 10.0 } else { 34.0 };
    Rect::new(r.x + 37.0, r.y, r.w - 37.0 - trailing, r.h)
}

/// Vrai si le titre d'un onglet est coupé dans sa ligne `r`.
pub fn title_is_cut(gfx: &Gfx, tab: &Tab, r: Rect) -> bool {
    gfx.measure(tab.label(), TITLE) > title(r, tab.pinned).w
}

struct Painter<'a> {
    c: &'a Canvas<'a>,
    s: &'a Scene<'a>,
    p: Palette,
    dark: bool,
    dirty: Rect,
}

/// Dessine toute la fenêtre dans la zone `dirty`.
pub fn paint(c: &Canvas, scene: &Scene, dirty: Rect) {
    let dark = scene.state.dark();
    let painter = Painter {
        c,
        s: scene,
        p: scene.view.palette(dark, scene.now),
        dark,
        dirty,
    };
    let layout = scene.layout;
    painter.page();
    let in_sidebar = |i: &&Item| i.rect.x < layout.sidebar.right();
    let fixed = || {
        let items = layout
            .items
            .iter()
            .filter(|i| !i.scrolls && !i.hit.window_button());
        items.filter(|i| painter.visible(i.rect))
    };
    if painter.visible(layout.sidebar) {
        c.clipped(layout.sidebar, |c| {
            c.faded(scene.view.sidebar_opacity(scene.now), |_| {
                fixed().filter(in_sidebar).for_each(|i| painter.item(i));
                painter.list();
            })
        });
    }
    fixed()
        .filter(|i| !in_sidebar(i))
        .for_each(|i| painter.item(i));
    painter.window_buttons();
    painter.loading_line();
    painter.focus_ring();
}

impl Painter<'_> {
    fn visible(&self, r: Rect) -> bool {
        // Marge de 6 px : ombres et anneaux débordent des rectangles.
        let (r, d) = (r.inset(-6.0, -6.0), self.dirty);
        r.w > 12.0 && r.x < d.right() && r.right() > d.x && r.y < d.bottom() && r.bottom() > d.y
    }

    fn glow(&self, hit: Hit) -> f32 {
        self.s.view.glow(hit, self.s.now)
    }

    fn selection(&self, tab: &Tab) -> f32 {
        self.s.view.selection(tab.id, self.s.now)
    }

    /// Fond teinté de la fenêtre et carte de la page, qui flotte dessus. La page la recouvre dès
    /// qu'elle est dessinée ; ses bords restent ceux, lissés, de la carte.
    fn page(&self) {
        let (c, p, layout, view) = (self.c, &self.p, self.s.layout, self.s.view);
        let (r, radius) = (layout.content, layout.radius);
        if radius <= 0.0 {
            c.fill(r, p.content);
            return;
        }
        let hue = view.hue(self.s.state.space().color.color(self.dark), self.s.now);
        let [top, bottom] = backdrop(p, hue, self.dark, self.s.glass);
        c.gradient(layout.window, 0.0, 160.0, &[(0.0, top), (1.0, bottom)]);
        if !self.visible(r) {
            return;
        }
        // Halo d'un DIP par cercle : bien moins cher qu'un vrai flou sur toute la page.
        for step in 0..7 {
            let (grow, k) = (step as f32 + 1.0, 1.0 - step as f32 / 7.0);
            let halo = Rect { y: r.y + 1.0, ..r }.inset(-grow, -grow);
            c.ring(halo, radius + grow, 1.0, p.page_shadow.fade(k * k));
        }
        c.round(r, radius, p.content);
    }

    /// Couleur d'accent des indicateurs, atténuée quand la fenêtre est inactive.
    fn indicator(&self) -> Rgba {
        let (p, active) = (&self.p, self.s.view.active_window);
        p.indicator.lerp(p.tertiary, if active { 0.0 } else { 0.5 })
    }

    fn rail(&self) -> bool {
        self.s.layout.mode == Some(SidebarMode::Rail)
    }

    /// Fond de survol ; un appui le renforce.
    fn hover(&self, hit: Hit, r: Rect, amount: f32) {
        let pressed = self.s.view.pressed == Some(hit) && self.s.view.hover == Some(hit);
        let color = if pressed {
            self.p.hover_strong
        } else {
            self.p.hover
        };
        self.c
            .round(r, radius(hit, self.rail()), color.fade(amount));
    }

    fn icon_button(&self, item: &Item, icon: Icon, size: f32, rest: Rgba) {
        let glow = self.glow(item.hit);
        self.hover(item.hit, item.rect, glow);
        self.c
            .icon(icon, item.rect.center(), size, rest.lerp(self.p.text, glow));
    }

    fn list(&self) {
        let layout = self.s.layout;
        if self.visible(layout.list) {
            self.c.clipped(layout.list, |c| {
                let held = self.s.view.drag.map(|(tab, _)| Hit::Tab(tab));
                let rows = || layout.items.iter().filter(|i| i.scrolls);
                // L'onglet glissé passe devant les autres, sans sa croix.
                let others = rows().filter(|i| match i.hit {
                    Hit::CloseTab(id) => held != Some(Hit::Tab(id)),
                    hit => held != Some(hit),
                });
                for item in others.chain(rows().filter(|i| held == Some(i.hit))) {
                    let (dy, opacity) = self.s.view.row(item, self.s.now);
                    let mut item = *item;
                    item.rect.y += dy;
                    if self.visible(item.rect) {
                        c.faded(opacity, |_| self.list_item(&item));
                    }
                }
            });
            self.scrollbar();
        }
    }

    fn item(&self, item: &Item) {
        let (c, p, r, state) = (self.c, &self.p, item.rect, self.s.state);
        let glow = self.glow(item.hit);
        let tab = state.active();
        match item.hit {
            Hit::Space => {
                if !self.rail() && state.space().favorites.is_empty() {
                    let hint = self.s.layout.favorites;
                    c.round(hint, 13.0, p.tile);
                    let text = "Vos favoris apparaîtront ici";
                    c.text(text, SMALL, hint, p.secondary, Align::Center);
                }
                self.space(item, glow);
            }
            Hit::SpaceDot(index) => {
                let Some(space) = state.spaces.get(index) else {
                    return;
                };
                let color = space.color.color(self.dark);
                if index == state.current {
                    c.dot(r.center(), 4.0, color);
                } else {
                    let rest = p.tertiary.fade(0.5);
                    c.dot(r.center(), 3.0 + glow, rest.lerp(color, glow));
                }
            }
            Hit::SidebarToggle | Hit::ShowSidebar => {
                self.icon_button(item, Icon::PanelLeft, 17.0, p.secondary)
            }
            Hit::Favorite(index) => self.favorite(item, index, glow),
            Hit::AddTab => self.icon_button(item, Icon::Plus, 17.0, p.secondary),
            Hit::History => self.icon_button(item, Icon::History, 17.0, p.secondary),
            Hit::Downloads => self.downloads(item),
            Hit::Settings => self.icon_button(item, Icon::Settings, 17.0, p.secondary),
            Hit::Back => self.nav_button(item, Icon::ArrowLeft),
            Hit::Forward => self.nav_button(item, Icon::ArrowRight),
            Hit::Reload => self.reload_button(item),
            Hit::Address => self.address(item, tab),
            Hit::Site => self.hover(item.hit, r, glow),
            Hit::Star => self.star(item, tab),
            Hit::Menu => self.icon_button(item, Icon::Ellipsis, 16.0, p.secondary),
            _ => {}
        }
    }

    /// Une barre sous l'icône suit les téléchargements en cours.
    fn downloads(&self, item: &Item) {
        let active = || self.s.state.downloads.iter().filter(|d| d.active());
        let busy = active().next().is_some();
        let rest = if busy {
            self.indicator()
        } else {
            self.p.secondary
        };
        self.icon_button(item, Icon::Download, 17.0, rest);
        if busy {
            let sum = |of: fn(&Download) -> u64| active().map(of).sum::<u64>() as f32;
            let total = sum(|d| d.total.max(d.received));
            let done = if total > 0.0 {
                sum(|d| d.received) / total
            } else {
                0.0
            };
            let (x, y) = (item.rect.center().0 - 8.0, item.rect.bottom() - 5.0);
            self.c
                .round(Rect::new(x, y, 16.0, 2.0), 1.0, self.p.hover_strong);
            self.c
                .round(Rect::new(x, y, 16.0 * done, 2.0), 1.0, self.indicator());
        }
    }

    /// Nom de l'espace ; le chevron n'apparaît qu'au survol.
    fn space(&self, item: &Item, glow: f32) {
        let (c, p, r) = (self.c, &self.p, item.rect);
        let space = self.s.state.space();
        let color = space.color.color(self.dark);
        self.hover(item.hit, r, glow);
        if self.rail() {
            c.dot(r.center(), 5.0, color);
            return;
        }
        let y = r.center().1;
        c.dot((r.x + 18.0, y), 4.0, color);
        let name = Rect::new(r.x + 34.0, r.y, r.w - 34.0 - 32.0, r.h);
        let ink = p.secondary.lerp(p.text, glow);
        c.text(&space.name, SPACE, name, ink, Align::Left);
        let chevron = p.secondary.fade(glow);
        c.icon(Icon::ChevronDown, (r.right() - 18.0, y), 16.0, chevron);
    }

    /// Tuile d'un favori, éclairée quand sa page est affichée.
    fn favorite(&self, item: &Item, index: usize, glow: f32) {
        let (c, p, r, state) = (self.c, &self.p, item.rect, self.s.state);
        let Some(favorite) = state.space().favorites.get(index) else {
            return;
        };
        let radius = radius(item.hit, false);
        let shown = state.active().is_some_and(|t| t.url == favorite.url);
        if shown {
            c.soft_shadow(r, radius, 1.0, p.tab_shadow);
            c.round(r, radius, p.selected);
        } else {
            c.round(r, radius, p.tile.lerp(p.tile_hover, glow));
        }
        let site = super::tiles::tile_for(&favorite.url);
        c.site(
            &site,
            favorite.favicon.as_deref(),
            r.centered(20.0),
            6.0,
            10.0,
        );
    }

    fn list_item(&self, item: &Item) {
        let state = self.s.state;
        match item.hit {
            Hit::Group(id) => {
                let Some(group) = state.space().groups.iter().find(|g| g.id == id) else {
                    return;
                };
                self.group(item, &group.name, group.color, group.collapsed);
            }
            Hit::NewTab => self.new_tab(item),
            Hit::Tab(id) => {
                let Some(tab) = state.tab(id) else { return };
                if self.rail() {
                    self.rail_tab(item, tab)
                } else {
                    self.tab(item, tab)
                }
            }
            Hit::CloseTab(id) => {
                let over = (self.glow(Hit::Tab(id)) + self.glow(item.hit)).min(1.0);
                if over <= 0.0 {
                    return;
                }
                let glow = self.glow(item.hit);
                self.c.faded(over, |c| {
                    if self.rail() {
                        c.round(item.rect, 9.0, self.p.raised);
                        c.ring(item.rect, 9.0, 1.0, self.p.border_strong);
                    }
                    c.round(
                        item.rect,
                        if self.rail() { 9.0 } else { 7.0 },
                        self.p.hover_strong.fade(glow),
                    );
                    let color = self.p.tertiary.lerp(self.p.text, glow);
                    c.icon(Icon::X, item.rect.center(), 16.0, color);
                });
            }
            _ => {}
        }
    }

    /// « Nouvel onglet », sous le filet qui la sépare des onglets épinglés.
    fn new_tab(&self, item: &Item) {
        let (c, p, r) = (self.c, &self.p, item.rect);
        let glow = self.glow(item.hit);
        let first = self.s.layout.items.iter().find(|i| i.scrolls);
        if first.is_none_or(|i| i.hit != Hit::NewTab) {
            let y = r.y - DIVIDER / 2.0 - 1.0;
            c.fill(Rect::new(r.x + 10.0, y, r.w - 20.0, 1.0), p.hover_strong);
        }
        self.hover(item.hit, r, glow);
        let color = p.secondary.lerp(p.text, glow);
        if self.rail() {
            c.icon(Icon::Plus, r.center(), 18.0, color);
        } else {
            c.icon(Icon::Plus, (r.x + 19.0, r.center().1), 16.0, color);
            c.text("Nouvel onglet", TITLE, title(r, true), color, Align::Left);
        }
    }

    fn group(&self, item: &Item, name: &str, color: WorkspaceColor, collapsed: bool) {
        let (c, p, r, y) = (self.c, &self.p, item.rect, item.rect.center().1);
        let glow = self.glow(item.hit);
        self.hover(item.hit, r, glow);
        c.round(
            Rect::new(r.x + 12.0, y - 7.0, 14.0, 14.0),
            4.5,
            color.color(self.dark),
        );
        c.text(name, GROUP, title(r, false), p.text, Align::Left);
        let chevron = if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        };
        let ink = p.secondary.fade(0.6 + 0.4 * glow);
        c.icon(chevron, (r.right() - 18.0, y), 16.0, ink);
    }

    /// Fond d'un onglet : survol, et par-dessus la sélection (0–1) avec son ombre.
    fn tab_surface(&self, r: Rect, hit: Hit, on: f32, over: f32) {
        self.hover(hit, r, over * (1.0 - on));
        if on > 0.0 {
            let radius = radius(hit, self.rail());
            self.c
                .soft_shadow(r, radius, 1.0, self.p.tab_shadow.fade(on));
            self.c.round(r, radius, self.p.selected.fade(on));
        }
    }

    fn dragged(&self, tab: &Tab) -> bool {
        self.s.view.drag.is_some_and(|(id, _)| id == tab.id)
    }

    /// Sélection d'un onglet, 0–1 ; un onglet glissé a le même relief.
    fn raised(&self, tab: &Tab) -> f32 {
        if self.dragged(tab) {
            1.0
        } else {
            self.selection(tab)
        }
    }

    fn tab(&self, item: &Item, tab: &Tab) {
        let (c, p, r) = (self.c, &self.p, item.rect);
        let on = self.raised(tab);
        let over = (self.glow(item.hit) + self.glow(Hit::CloseTab(tab.id))).min(1.0);
        self.tab_surface(r, item.hit, on, over);
        let icon = Rect::new(r.x + 10.0, r.center().1 - 9.0, 18.0, 18.0);
        self.tab_icon(tab, icon, 5.0, 9.0);
        let color = p.secondary.lerp(p.text, over.max(on));
        c.text(tab.label(), TITLE, title(r, tab.pinned), color, Align::Left);
    }

    fn rail_tab(&self, item: &Item, tab: &Tab) {
        let over = (self.glow(item.hit) + self.glow(Hit::CloseTab(tab.id))).min(1.0);
        self.tab_surface(item.rect, item.hit, self.raised(tab), over);
        self.tab_icon(tab, item.rect.centered(22.0), 6.5, 11.0);
    }

    fn tab_icon(&self, tab: &Tab, r: Rect, radius: f32, font: f32) {
        if tab.loading {
            let turn = (self.s.now / LOADER_TURN as f64).fract() as f32;
            let style = IconStyle {
                turn,
                ..IconStyle::default()
            };
            self.c.icon_with(
                Icon::LoaderCircle,
                r.center(),
                16.0,
                self.p.indicator,
                style,
            );
        } else if tab.failed {
            self.c
                .icon(Icon::CircleAlert, r.center(), 16.0, self.p.warning);
        } else {
            self.c
                .site(&tab.tile(), tab.favicon.as_deref(), r, radius, font);
        }
    }

    fn scrollbar(&self) {
        let (list, max) = (self.s.layout.list, self.s.layout.scroll_max);
        let opacity = self.s.view.scrollbar_opacity(self.s.now);
        if max <= 0.0 || opacity <= 0.0 {
            return;
        }
        let height = (list.h * list.h / (list.h + max)).max(24.0);
        let y = list.y + (list.h - height) * self.s.layout.scroll / max;
        let thumb = Rect::new(list.right() - 6.0, y, 3.0, height);
        self.c
            .round(thumb, 1.5, self.p.tertiary.fade(0.5 * opacity));
    }

    fn loading_line(&self) {
        let opacity = self.s.view.line_opacity(self.s.now);
        if opacity > 0.0 {
            let line = self.s.layout.line();
            let (from, to) = self.s.view.line_span(self.s.now);
            let part = Rect::new(line.x + line.w * from, line.y, line.w * (to - from), line.h);
            self.c.round(part, 1.0, self.p.indicator.fade(opacity));
        }
    }

    fn nav_button(&self, item: &Item, icon: Icon) {
        let on = self.s.view.usable(item.hit, self.s.now);
        self.hover(item.hit, item.rect, self.glow(item.hit) * on);
        let ink = self.p.secondary.lerp(self.p.text, self.glow(item.hit));
        let color = ink.fade(DISABLED + (1.0 - DISABLED) * on);
        self.c.icon(icon, item.rect.center(), 17.0, color);
    }

    /// Fondu croisé actualiser ↔ arrêter.
    fn reload_button(&self, item: &Item) {
        let stop = self.s.view.stop_mix(self.s.now);
        let (glow, center) = (self.glow(item.hit), item.rect.center());
        self.hover(item.hit, item.rect, glow);
        let ink = self.p.secondary.lerp(self.p.text, glow);
        self.c
            .icon(Icon::RotateCw, center, 16.0, ink.fade(1.0 - stop));
        self.c.icon(Icon::X, center, 17.0, ink.fade(stop));
    }

    /// Pastille d'adresse : le domaine seul. La saisie se fait dans la barre de commande.
    fn address(&self, item: &Item, tab: Option<&Tab>) {
        let (c, p, r) = (self.c, &self.p, item.rect);
        let fill = p.tile.lerp(p.tile_hover, self.glow(item.hit));
        c.round(r, radius(item.hit, false), fill);
        let tab = tab.filter(|t| !t.is_blank());
        let (icon, color) = match tab.map(Tab::trust) {
            None => (Icon::Search, p.secondary),
            Some(Trust::Internal) => (Icon::Shield, p.secondary),
            Some(Trust::Secure) => (Icon::Lock, p.secondary),
            Some(Trust::Plain) => (Icon::LockOpen, p.warning),
            Some(Trust::Refused) => (Icon::ShieldAlert, p.warning),
            Some(Trust::File) => (Icon::FileText, p.secondary),
            Some(Trust::Unknown) => (Icon::Globe, p.secondary),
        };
        c.icon(icon, (r.x + 17.0, r.center().1), 14.0, color);
        let area = self.s.layout.address_text;
        let Some(tab) = tab else {
            c.text("Rechercher…", DOMAIN, area, p.secondary, Align::Left);
            return;
        };
        let (mut domain, _) = display_parts(tab.shown_url());
        let mut used = c.measure(&domain, DOMAIN);
        // Un domaine trop long perd son début, jamais sa fin.
        let mut kept = domain.chars().count();
        while used > area.w && kept > 0 {
            kept = (kept as f32 * area.w / used).min(kept as f32 - 1.0) as usize;
            domain = keep_end(&domain, kept);
            used = c.measure(&domain, DOMAIN);
        }
        c.text(&domain, DOMAIN, area, p.text, Align::Left);
    }

    fn star(&self, item: &Item, tab: Option<&Tab>) {
        let on = self.s.view.usable(item.hit, self.s.now);
        let (glow, center) = (self.glow(item.hit) * on, item.rect.center());
        self.hover(item.hit, item.rect, glow);
        let filled = tab.is_some_and(|t| self.s.state.is_favorite(&t.url));
        let color = if filled {
            self.indicator()
        } else {
            let color = self.p.secondary.lerp(self.p.text, glow);
            color.fade(DISABLED + (1.0 - DISABLED) * on)
        };
        let style = IconStyle {
            filled,
            scale: self.s.view.star_scale(self.s.now),
            turn: 0.0,
        };
        self.c.icon_with(Icon::Star, center, 15.0, color, style);
    }

    /// Boutons de fenêtre de Windows 11 : symbole seul au repos, fond au survol, rouge pour
    /// « Fermer ». Estompés quand la fenêtre est inactive.
    fn window_buttons(&self) {
        let (p, view) = (&self.p, self.s.view);
        let items = self.s.layout.items.iter();
        for item in items.filter(|i| i.hit.window_button() && self.visible(i.rect)) {
            let (over, pressed) = (self.glow(item.hit), view.pressed == Some(item.hit));
            let rest = p.text.fade(if view.active_window { 1.0 } else { 0.4 });
            let (symbol, fill, ink) = match item.hit {
                Hit::Close => ("\u{E8BB}", CLOSE[usize::from(pressed)], rgba(0xFFFFFF, 1.0)),
                Hit::Minimize => ("\u{E921}", p.hover, p.text),
                _ if view.maximized => ("\u{E923}", p.hover, p.text),
                _ => ("\u{E922}", p.hover, p.text),
            };
            let ink = ink.fade(if pressed { 0.7 } else { 1.0 });
            self.c.fill(item.rect, fill.fade(over));
            let ink = rest.lerp(ink, over);
            self.c.text(symbol, GLYPH, item.rect, ink, Align::Center);
        }
    }

    fn focus_ring(&self) {
        let Some(hit) = self.s.view.focus else { return };
        let Some(item) = self.s.layout.items.iter().find(|i| i.hit == hit) else {
            return;
        };
        let ring = |c: &Canvas| c.ring(item.rect, radius(hit, self.rail()), 2.0, self.p.focus);
        if item.scrolls {
            self.c.clipped(self.s.layout.list, ring)
        } else {
            ring(self.c)
        }
    }
}

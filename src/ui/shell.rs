//! Dessin de la fenêtre principale (ADR-025) : fond translucide teinté, carte de la page et sa
//! barre, sidebar ancrée ou flottante, boutons de fenêtre.
//!
//! Lit le modèle et la géométrie, ne décide de rien : aucun état n'est modifié ici.

use super::icons::Icon;
use super::layout::{DIVIDER, Hit, INDENT, Item, Layout, PAD, PAGE_RADIUS, Rect};
use super::render::{Align, Canvas, Font, Gfx, IconStyle};
use super::theme::{CLOSE, Palette, Rgba, WorkspaceColor, backdrop, rgba};
use super::view::View;
use crate::app::state::{Download, Flight, Life, State, Tab, TabId, Trust};
use crate::navigation::{display_parts, keep_end};

const SPACE: Font = Font::new(12.5, 650).tracked(-3);
const GROUP: Font = Font::new(12.5, 600).tracked(-3);
const SMALL: Font = Font::new(12.0, 500);
const TITLE: Font = Font::new(13.0, 500).tracked(-3);
const DOMAIN: Font = Font::new(13.0, 500).tracked(-2);

/// Symboles des boutons de fenêtre.
const GLYPH: Font = Font::symbol(10.0);
const DISABLED: f32 = 0.35;
/// Opacité du grain quand la glissière est au bout.
const GRAIN: f32 = 0.16;

pub struct Scene<'a> {
    pub state: &'a State,
    pub view: &'a View,
    pub layout: &'a Layout,
    /// Windows floute le bureau derrière la fenêtre.
    pub glass: bool,
    pub now: f64,
}

/// Rayon des surfaces de survol et de focus de chaque zone.
fn radius(hit: Hit) -> f32 {
    match hit {
        Hit::Tab(_) | Hit::NewTab | Hit::Group(_) => 11.0,
        Hit::Favorite(_) => 13.0,
        Hit::Minimize | Hit::Maximize | Hit::Close => 4.0,
        Hit::Space | Hit::AddTab => 10.0,
        Hit::History | Hit::Downloads | Hit::Settings | Hit::Flight => 10.0,
        _ => 9.0,
    }
}

/// Milieu des icônes de la sidebar, depuis le bord de leur zone.
const COLUMN: f32 = 20.0;

/// Place du titre dans la ligne d'un onglet, entre l'icône et la croix.
fn title(r: Rect, pinned: bool) -> Rect {
    let trailing = if pinned { 10.0 } else { 34.0 };
    let width = r.w - COLUMN * 2.0 - trailing;
    Rect::new(r.x + COLUMN * 2.0, r.y, width.max(0.0), r.h)
}

/// Vrai si le titre d'un onglet est coupé dans sa ligne `r`.
pub fn title_is_cut(gfx: &Gfx, tab: &Tab, r: Rect) -> bool {
    gfx.measure(tab.label(), TITLE) > title(r, tab.pinned).w
}

/// Texte de la barre : le domaine seul. La saisie se fait dans la barre de commande.
fn address(state: &State) -> Option<String> {
    let tab = state.active().filter(|t| !t.is_blank())?;
    Some(display_parts(tab.shown_url()).0)
}

const PROMPT: &str = "Search or enter an address";

/// Largeur de ce texte.
pub fn address_width(gfx: &Gfx, state: &State) -> f32 {
    let text = address(state);
    gfx.measure(text.as_deref().unwrap_or(PROMPT), DOMAIN)
        .ceil()
}

/// Indicateurs de chargement du moment, en DIP. Ils ne sont pas dessinés avec le reste : Windows
/// les anime (`window::loading`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loading {
    /// Centre et opacité de l'anneau de chaque onglet qui se charge.
    pub rings: Vec<((f32, f32), f32)>,
    /// Liste des onglets, qui les limite.
    pub list: Rect,
    /// Ligne sous la barre, et son opacité.
    pub line: Option<(Rect, f32)>,
    pub ink: Rgba,
    pub motion: bool,
}

/// Indicateurs de la fenêtre, ou de la sidebar flottante dans le repère de celle-ci.
pub fn loading(scene: &Scene, floating: bool) -> Loading {
    let (state, view, layout) = (scene.state, scene.view, scene.layout);
    let top = if floating { layout.content.y } else { 0.0 };
    let fade = view.sidebar_opacity(scene.now);
    let ring = |item: &Item| {
        let Hit::Tab(id) = item.hit else { return None };
        state.tab(id).filter(|tab| tab.busy())?;
        let (dy, opacity) = view.row(item, scene.now);
        let at = (item.rect.x + COLUMN, item.rect.center().1 + dy - top);
        Some((at, opacity * fade))
    };
    let line = view.line_opacity(scene.now);
    Loading {
        // Les onglets sont dans une seule des deux fenêtres.
        rings: match layout.floating == floating {
            true => layout.items.iter().filter_map(ring).collect(),
            false => Vec::new(),
        },
        list: Rect {
            y: layout.list.y - top,
            ..layout.list
        },
        line: (line > 0.0 && !floating && layout.radius > 0.0).then(|| (layout.line(), line)),
        ink: view.palette(state.dark(), scene.now).indicator,
        motion: view.motion,
    }
}

struct Painter<'a> {
    c: &'a Canvas<'a>,
    s: &'a Scene<'a>,
    p: Palette,
    dark: bool,
    dirty: Rect,
}

impl<'a> Painter<'a> {
    fn new(c: &'a Canvas<'a>, scene: &'a Scene<'a>, dirty: Rect) -> Self {
        let dark = scene.state.dark();
        Self {
            c,
            s: scene,
            p: scene.view.palette(dark, scene.now),
            dark,
            dirty,
        }
    }
}

/// Dessine la fenêtre dans la zone `dirty`, sans la sidebar flottante.
pub fn paint(c: &Canvas, scene: &Scene, dirty: Rect) {
    let painter = Painter::new(c, scene, dirty);
    let layout = scene.layout;
    painter.page();
    if !layout.floating && painter.visible(layout.sidebar) {
        c.clipped(layout.sidebar, |_| painter.sidebar());
    }
    painter.fixed(false);
    painter.window_buttons();
}

/// Dessine la sidebar flottante, dans le repère de la fenêtre.
pub fn paint_floating(c: &Canvas, scene: &Scene, dirty: Rect) {
    let painter = Painter::new(c, scene, dirty);
    let (p, r) = (&painter.p, scene.layout.sidebar);
    painter.halo(r, PAGE_RADIUS, 18, p.page_shadow.fade(1.6));
    // Posée sur la page, elle est opaque.
    let [top, bottom] = painter.backdrop(false);
    c.gradient(r, PAGE_RADIUS, 160.0, &[(0.0, top), (1.0, bottom)]);
    painter.grain(r, PAGE_RADIUS);
    c.ring(r, PAGE_RADIUS, 1.0, p.popover_border);
    painter.sidebar();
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

    /// Zones fixes de la sidebar ou de la barre.
    fn fixed(&self, sidebar: bool) {
        let items = || {
            (self.s.layout.items.iter())
                .filter(|i| !i.scrolls && !i.hit.window_button() && i.hit.in_sidebar() == sidebar)
        };
        // Le favori glissé passe devant les autres.
        let held = |i: &&Item| self.held(i.hit);
        for item in items().filter(|i| !held(i)).chain(items().filter(held)) {
            let (mut item, mut opacity) = (*item, 1.0);
            if let Hit::Favorite(index) = item.hit {
                let ((dx, dy), fade) = self.s.view.tile(index, item.rect, self.s.now);
                (item.rect.x, item.rect.y) = (item.rect.x + dx, item.rect.y + dy);
                opacity = fade;
            }
            if self.visible(item.rect) {
                self.c.faded(opacity, |_| self.item(&item));
            }
        }
        if let Some((tab, at)) = self.s.view.adding.filter(|_| sidebar) {
            self.arriving(tab, at);
        }
        self.focus_ring(sidebar);
    }

    fn sidebar(&self) {
        let fade = self.s.view.sidebar_opacity(self.s.now);
        self.c.faded(fade, |_| {
            self.list();
            self.fixed(true);
        });
    }

    fn held(&self, hit: Hit) -> bool {
        matches!(hit, Hit::Favorite(index) if self.s.view.holds(index))
    }

    /// Onglet sur le point de devenir un favori : sa tuile suit la souris dans la grille.
    fn arriving(&self, tab: TabId, (x, y): (f32, f32)) {
        let (c, p, grid) = (self.c, &self.p, self.s.layout.favorites);
        let Some(tab) = self.s.state.tab(tab) else {
            return;
        };
        c.ring(grid.inset(-3.0, -3.0), 16.0, 2.0, p.accent);
        let (w, h) = (54.0, 46.0);
        let r = Rect::new(
            (x - w / 2.0).min(grid.right() - w).max(grid.x),
            (y - h / 2.0).min(grid.bottom() - h).max(grid.y),
            w,
            h,
        );
        c.soft_shadow(r, 13.0, 2.0, p.tab_shadow);
        c.round(r, 13.0, p.raised);
        c.ring(r, 13.0, 1.0, p.popover_border);
        self.tab_icon(tab, r.centered(20.0), 6.0, 10.0);
    }

    /// Part visible de ce que la sidebar compacte n'a pas : textes, favoris, groupes.
    fn unfolded(&self) -> f32 {
        (1.0 - 2.0 * self.s.layout.fold).max(0.0)
    }

    /// Couleurs du fond, de haut en bas, teintées par l'espace.
    fn backdrop(&self, glass: bool) -> [Rgba; 2] {
        let hue = self.s.state.tint()[usize::from(self.dark)];
        let hue = self.s.view.hue(hue, self.s.now);
        let clarity = self.s.state.options.look.clarity;
        backdrop(&self.p, hue, self.dark, glass.then_some(clarity))
    }

    /// Grain choisi dans les Paramètres, posé sur un fond.
    fn grain(&self, r: Rect, radius: f32) {
        let grain = f32::from(self.s.state.options.look.grain) / 100.0;
        self.c.grain(r, radius, grain * GRAIN);
    }

    /// Ombre d'un DIP par cercle : bien moins chère qu'un vrai flou sur toute la page.
    fn halo(&self, r: Rect, radius: f32, reach: u8, ink: Rgba) {
        for step in 0..reach {
            let (grow, k) = (
                f32::from(step) + 1.0,
                1.0 - f32::from(step) / f32::from(reach),
            );
            let halo = Rect { y: r.y + 1.0, ..r }.inset(-grow, -grow);
            self.c.ring(halo, radius + grow, 1.0, ink.fade(k * k));
        }
    }

    /// Fond teinté de la fenêtre et carte de la page, qui flotte dessus avec sa barre. La page
    /// en recouvre le bas dès qu'elle est dessinée ; ses bords restent ceux, lissés, de la carte.
    fn page(&self) {
        let (c, p, layout) = (self.c, &self.p, self.s.layout);
        let (r, radius) = (layout.card(), layout.radius);
        if radius <= 0.0 {
            c.fill(layout.content, p.content);
            return;
        }
        let [top, bottom] = self.backdrop(self.s.glass);
        c.gradient(layout.window, 0.0, 160.0, &[(0.0, top), (1.0, bottom)]);
        self.grain(layout.window, 0.0);
        if !self.visible(r) {
            return;
        }
        self.halo(r, radius, 7, p.page_shadow);
        c.round(r, radius, p.content);
        if self.visible(layout.bar) {
            // La barre prolonge la page : même blanc en thème clair, un ton au-dessus en sombre.
            let tone = p.content.lerp(p.raised, 0.6);
            c.clipped(layout.bar, |c| c.round(r, radius, tone));
            let line = layout.line();
            c.fill(
                Rect::new(line.x, line.y + 1.0, line.w, 1.0),
                p.border_subtle,
            );
        }
    }

    /// Couleur d'accent des indicateurs, atténuée quand la fenêtre est inactive.
    fn indicator(&self) -> Rgba {
        let (p, active) = (&self.p, self.s.view.active_window);
        p.indicator.lerp(p.tertiary, if active { 0.0 } else { 0.5 })
    }

    /// Fond de survol ; un appui le renforce.
    fn hover(&self, hit: Hit, r: Rect, amount: f32) {
        let pressed = self.s.view.pressed == Some(hit) && self.s.view.hover == Some(hit);
        let color = if pressed {
            self.p.hover_strong
        } else {
            self.p.hover
        };
        self.c.round(r, radius(hit), color.fade(amount));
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
                if state.space().favorites.is_empty() {
                    c.faded(self.unfolded(), |c| {
                        let hint = self.s.layout.favorites;
                        c.round(hint, 13.0, p.tile);
                        let text = "Drop a tab here to keep it";
                        c.text(text, SMALL, hint, p.secondary, Align::Center);
                    });
                }
                self.space(item, glow);
            }
            Hit::SpaceDot(index) => {
                let Some(space) = state.spaces.get(index) else {
                    return;
                };
                let color = space.color.color(self.dark);
                c.faded(self.unfolded(), |c| {
                    if index == state.current {
                        c.dot(r.center(), 4.0, color);
                    } else {
                        let rest = p.tertiary.fade(0.5);
                        c.dot(r.center(), 3.0 + glow, rest.lerp(color, glow));
                    }
                });
            }
            Hit::SidebarToggle => self.icon_button(item, Icon::PanelLeft, 17.0, p.secondary),
            Hit::Favorite(index) => {
                c.faded(self.unfolded(), |_| self.favorite(item, index, glow));
            }
            Hit::AddTab => c.faded(self.unfolded(), |_| {
                self.icon_button(item, Icon::Plus, 17.0, p.secondary);
            }),
            Hit::History => self.icon_button(item, Icon::History, 17.0, p.secondary),
            Hit::Downloads => self.downloads(item),
            Hit::Settings => self.icon_button(item, Icon::Settings, 17.0, p.secondary),
            Hit::Flight => self.flight(item),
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

    /// Planeur, posé sur une pastille quand AERO plane.
    fn flight(&self, item: &Item) {
        let ink = if self.gliding() {
            let r = item.rect;
            self.c.round(r, radius(item.hit), self.p.accent.fade(0.16));
            self.indicator()
        } else {
            self.p.secondary
        };
        self.icon_button(item, Icon::Glider, 17.0, ink);
    }

    fn gliding(&self) -> bool {
        self.s.state.options.flight == Flight::Glide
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
        let y = r.center().1;
        c.dot((r.x + COLUMN, y), 4.0 + self.s.layout.fold, color);
        c.faded(self.unfolded(), |c| {
            let name = Rect::new(r.x + 34.0, r.y, (r.w - 66.0).max(0.0), r.h);
            let ink = p.secondary.lerp(p.text, glow);
            c.text(&space.name, SPACE, name, ink, Align::Left);
            let chevron = p.secondary.fade(glow);
            c.icon(Icon::ChevronDown, (r.right() - 18.0, y), 16.0, chevron);
        });
    }

    /// Tuile d'un favori, éclairée quand sa page est affichée.
    fn favorite(&self, item: &Item, index: usize, glow: f32) {
        let (c, p, r, state) = (self.c, &self.p, item.rect, self.s.state);
        let Some(favorite) = state.space().favorites.get(index) else {
            return;
        };
        let radius = radius(item.hit);
        let shown = state.active().is_some_and(|t| t.url == favorite.url);
        if shown || self.held(item.hit) {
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
                self.tab(item, tab);
            }
            Hit::CloseTab(id) => {
                let over = (self.glow(Hit::Tab(id)) + self.glow(item.hit)).min(1.0);
                if over <= 0.0 {
                    return;
                }
                let glow = self.glow(item.hit);
                // Sidebar compacte : une pastille au coin de la case.
                let badge = self.s.layout.fold >= 1.0;
                let radius = if badge { 9.0 } else { 7.0 };
                self.c.faded(over, |c| {
                    if badge {
                        c.round(item.rect, radius, self.p.raised);
                        c.ring(item.rect, radius, 1.0, self.p.border_strong);
                    }
                    c.round(item.rect, radius, self.p.hover_strong.fade(glow));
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
        let size = 16.0 + 2.0 * self.s.layout.fold;
        c.icon(Icon::Plus, (r.x + COLUMN, r.center().1), size, color);
        self.label("New tab", TITLE, r, (false, true), color);
    }

    fn group(&self, item: &Item, name: &str, color: WorkspaceColor, collapsed: bool) {
        let (c, p, r, y) = (self.c, &self.p, item.rect, item.rect.center().1);
        let glow = self.glow(item.hit);
        self.hover(item.hit, r, glow);
        c.round(
            Rect::new(r.x + COLUMN - 7.0, y - 7.0, 14.0, 14.0),
            4.5,
            color.color(self.dark),
        );
        self.label(name, GROUP, r, (false, false), p.text);
        let chevron = if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        };
        let ink = p.secondary.fade(0.6 + 0.4 * glow);
        c.icon(chevron, (r.right() - 18.0, y), 16.0, ink);
    }

    /// Texte d'une ligne. Quand la sidebar se replie, il garde sa largeur et la ligne le découpe :
    /// DirectWrite n'a rien à recomposer à chaque image.
    fn label(&self, text: &str, font: Font, r: Rect, (grouped, pinned): (bool, bool), ink: Rgba) {
        let (c, visible) = (self.c, self.unfolded());
        if visible <= 0.0 {
            return;
        }
        let indent = if grouped { INDENT } else { 0.0 };
        let row = Rect {
            w: self.s.state.sidebar_width - 2.0 * PAD - indent,
            ..r
        };
        let area = title(row, pinned);
        c.faded(visible, |c| match self.s.layout.fold {
            0.0 => c.text(text, font, area, ink, Align::Left),
            _ => c.clipped(r, |c| c.text(text, font, area, ink, Align::Left)),
        });
    }

    /// Fond d'un onglet : survol, et par-dessus la sélection (0–1) avec son ombre.
    fn tab_surface(&self, r: Rect, hit: Hit, on: f32, over: f32) {
        self.hover(hit, r, over * (1.0 - on));
        if on > 0.0 {
            let radius = radius(hit);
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
        let (p, r) = (&self.p, item.rect);
        let on = self.raised(tab);
        let over = (self.glow(item.hit) + self.glow(Hit::CloseTab(tab.id))).min(1.0);
        self.tab_surface(r, item.hit, on, over);
        // L'icône grandit un peu quand elle reste seule.
        let fold = self.s.layout.fold;
        let icon = Rect::new(r.x, r.y, COLUMN * 2.0, r.h).centered(18.0 + 4.0 * fold);
        if !tab.busy() {
            // En vol plané, on voit quels onglets ne coûtent plus rien.
            let asleep = self.gliding() && tab.life != Life::Live;
            self.c.faded(if asleep { 0.5 } else { 1.0 }, |_| {
                self.tab_icon(tab, icon, 5.0 + 1.5 * fold, 9.0 + 2.0 * fold);
            });
        }
        let color = p.secondary.lerp(p.text, over.max(on));
        let grouped = tab.group.is_some() && !tab.pinned;
        self.label(tab.label(), TITLE, r, (grouped, tab.pinned), color);
    }

    fn tab_icon(&self, tab: &Tab, r: Rect, radius: f32, font: f32) {
        if tab.busy() {
            self.c
                .icon(Icon::LoaderCircle, r.center(), 16.0, self.p.indicator);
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

    /// Adresse : le domaine seul, posé sur la barre ; un fond n'apparaît qu'au survol.
    fn address(&self, item: &Item, tab: Option<&Tab>) {
        let (c, p, r) = (self.c, &self.p, item.rect);
        let glow = self.glow(item.hit);
        self.hover(item.hit, r, glow);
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
        c.icon(icon, (r.x + 14.0, r.center().1), 14.0, color);
        let area = self.s.layout.address_text;
        let Some(mut domain) = address(self.s.state) else {
            let ink = p.secondary.lerp(p.text, glow);
            c.text(PROMPT, DOMAIN, area, ink, Align::Left);
            return;
        };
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
            // « Fermer » épouse le coin de la carte.
            let r = item.rect;
            let corner = Rect::new(r.x - PAGE_RADIUS, r.y, r.w + PAGE_RADIUS, r.h + PAGE_RADIUS);
            self.c.clipped(r, |c| match item.hit {
                Hit::Close => c.round(corner, PAGE_RADIUS, fill.fade(over)),
                _ => c.fill(r, fill.fade(over)),
            });
            let ink = rest.lerp(ink, over);
            self.c.text(symbol, GLYPH, item.rect, ink, Align::Center);
        }
    }

    fn focus_ring(&self, sidebar: bool) {
        let focus = self.s.view.focus.filter(|h| h.in_sidebar() == sidebar);
        let Some(hit) = focus else { return };
        let Some(item) = self.s.layout.items.iter().find(|i| i.hit == hit) else {
            return;
        };
        let ring = |c: &Canvas| c.ring(item.rect, radius(hit), 2.0, self.p.focus);
        if item.scrolls {
            self.c.clipped(self.s.layout.list, ring)
        } else {
            ring(self.c)
        }
    }
}

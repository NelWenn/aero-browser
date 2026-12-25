//! État d'affichage éphémère de la coque : survol, focus, défilement, animations.

use super::anim::{self, Anim};
use super::layout::{Hit, Item, Layout, Rect, folded};
use super::theme::{Palette, Rgba, palette};
use crate::app::state::{Favorite, SidebarMode, State, TabId};

/// Délai avant d'afficher la ligne de chargement : une page rapide ne clignote pas.
pub const LINE_DELAY: f64 = 150.0;
const SCROLLBAR_HOLD: f64 = 800.0;

/// Sidebar qui se replie, se masque ou revient.
struct Panel {
    /// 0 : dépliée, 1 : compacte.
    fold: Anim,
    /// 0 : masquée, 1 : à côté de la page.
    shown: Anim,
    /// Plus petite largeur, au départ ou à l'arrivée.
    low: f32,
}

/// `(repli, présence)` au repos.
fn resting(mode: SidebarMode) -> (f32, f32) {
    match mode {
        SidebarMode::Expanded => (0.0, 1.0),
        SidebarMode::Rail => (1.0, 1.0),
        SidebarMode::Hidden => (0.0, 0.0),
    }
}

/// Transitions indépendantes entre 0 et 1, chacune attachée à une zone.
#[derive(Default)]
struct Fades(Vec<(Hit, Anim)>);

impl Fades {
    fn value(&self, hit: Hit, now: f64) -> f32 {
        let found = self.0.iter().find(|(h, _)| *h == hit);
        found.map_or(0.0, |(_, a)| a.value(now))
    }

    fn set(&mut self, hit: Hit, on: bool, now: f64, duration: f32) {
        match self.0.iter_mut().find(|(h, _)| *h == hit) {
            Some((_, a)) => a.retarget(f32::from(on), now, duration),
            None if on => self.0.push((hit, Anim::new(0.0, 1.0, now, duration))),
            None => {}
        }
    }

    /// Allume cette zone et éteint les autres. Une zone éteinte n'est oubliée qu'après sa
    /// dernière image, calculée à l'instant `drawn`.
    fn only(&mut self, hit: Option<Hit>, now: f64, duration: f32, drawn: f64) {
        self.0
            .retain(|(_, a)| !(a.done(drawn) && a.target() == 0.0));
        for (_, a) in &mut self.0 {
            a.retarget(0.0, now, duration);
        }
        if let Some(hit) = hit {
            self.set(hit, true, now, duration);
        }
    }
}

/// Reste d'un trajet, de 1 à 0.
fn settle(now: f64) -> Anim {
    Anim::new(1.0, 0.0, now, anim::FLOW).along(anim::SPRING)
}

pub struct View {
    pub hover: Option<Hit>,
    pub pressed: Option<Hit>,
    /// Zone de la coque sous le focus clavier.
    pub focus: Option<Hit>,
    /// Bouton qui garde son état actif pendant que son menu est ouvert.
    pub open: Option<Hit>,
    pub scroll: f32,
    pub editing: bool,
    /// Le texte saisi n'est plus l'adresse de la page : aucun indicateur de sécurité.
    pub typed: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    /// La sidebar masquée flotte devant la page, le temps d'un survol.
    pub peek: bool,
    /// Trajet de cette sidebar : 0, hors de la fenêtre ; 1, en place.
    float: Anim,
    /// Elle vient d'être ancrée : elle s'efface sur place au lieu de repartir.
    docked: bool,
    /// Onglet glissé à la souris, et hauteur voulue de sa ligne.
    pub drag: Option<(TabId, f32)>,
    /// Onglet glissé au-dessus des favoris, où le lâcher l'ajoute, et centre de sa tuile.
    pub adding: Option<(TabId, (f32, f32))>,
    /// Favori glissé à la souris : son adresse, et le coin voulu de sa tuile.
    pub held: Option<(String, (f32, f32))>,
    pub active_window: bool,
    /// Animations autorisées par Windows (`SPI_GETCLIENTAREAANIMATION`).
    pub motion: bool,
    glows: Fades,
    /// Onglet affiché, et fondus de sélection.
    selected: Option<TabId>,
    tabs: Fades,
    /// Boutons utilisables sur la page du moment.
    usable: Fades,
    panel: Option<Panel>,
    theme: Option<(Palette, Anim)>,
    stop: Anim,
    star: Anim,
    space: Anim,
    /// Couleur de l'espace quitté, le temps du fondu.
    hue: Option<Rgba>,
    /// Lignes de la liste en route vers leur nouvelle place : écart restant, en DIP.
    moves: Vec<(Hit, Anim)>,
    /// Onglets et favoris qui viennent d'apparaître.
    fresh: Vec<(Hit, Anim)>,
    /// Adresses des favoris affichés : chaque tuile est suivie quand leur ordre change.
    favorites: Vec<String>,
    /// Tuiles en route vers leur place : écart de départ en DIP, et part qui en reste.
    tiles: Vec<(usize, (f32, f32), Anim)>,
    line: Anim,
    loading_since: Option<f64>,
    scrolled_at: f64,
    /// Instant de la dernière image calculée par `frame`.
    drawn: f64,
}

impl View {
    pub fn new(motion: bool) -> Self {
        Self {
            hover: None,
            pressed: None,
            focus: None,
            open: None,
            scroll: 0.0,
            editing: false,
            typed: false,
            maximized: false,
            fullscreen: false,
            peek: false,
            float: Anim::fixed(0.0),
            docked: false,
            drag: None,
            adding: None,
            held: None,
            active_window: true,
            motion,
            glows: Fades::default(),
            selected: None,
            tabs: Fades::default(),
            usable: Fades::default(),
            panel: None,
            theme: None,
            stop: Anim::fixed(0.0),
            star: Anim::fixed(1.0),
            space: Anim::fixed(1.0),
            hue: None,
            moves: Vec::new(),
            fresh: Vec::new(),
            favorites: Vec::new(),
            tiles: Vec::new(),
            line: Anim::fixed(0.0),
            loading_since: None,
            scrolled_at: f64::MIN,
            drawn: 0.0,
        }
    }

    fn ms(&self, duration: f32) -> f32 {
        if self.motion { duration } else { 0.0 }
    }

    /// Renvoie vrai si la zone survolée a changé.
    pub fn set_hover(&mut self, hit: Option<Hit>, now: f64) -> bool {
        if self.hover == hit {
            return false;
        }
        let duration = self.ms(anim::MICRO);
        self.glows.only(hit, now, duration, self.drawn);
        self.hover = hit;
        true
    }

    /// Accorde les fondus à l'onglet affiché et aux boutons utilisables.
    pub fn follow(&mut self, active: Option<TabId>, usable: [(Hit, bool); 3], now: f64) {
        if self.selected != active {
            let duration = self.ms(anim::STATE);
            let hit = active.map(Hit::Tab);
            self.tabs.only(hit, now, duration, self.drawn);
            self.selected = active;
        }
        let duration = self.ms(anim::MICRO);
        for (hit, on) in usable {
            self.usable.set(hit, on, now, duration);
        }
    }

    /// Sélection d'un onglet, 0–1.
    pub fn selection(&self, tab: TabId, now: f64) -> f32 {
        self.tabs.value(Hit::Tab(tab), now)
    }

    /// 0 : bouton désactivé, 1 : utilisable.
    pub fn usable(&self, hit: Hit, now: f64) -> f32 {
        self.usable.value(hit, now)
    }

    fn fades(&self) -> impl Iterator<Item = &(Hit, Anim)> {
        let zones = self.glows.0.iter().chain(&self.tabs.0);
        zones.chain(&self.usable.0)
    }

    /// Intensité du survol d'une zone, 0–1.
    pub fn glow(&self, hit: Hit, now: f64) -> f32 {
        if self.open == Some(hit) {
            return 1.0;
        }
        self.glows.value(hit, now)
    }

    pub fn start_theme(&mut self, from: Palette, now: f64) {
        self.theme = Some((from, Anim::new(0.0, 1.0, now, self.ms(anim::THEME))));
    }

    pub fn palette(&self, dark: bool, now: f64) -> Palette {
        let to = palette(dark);
        match &self.theme {
            Some((from, fade)) if !fade.done(now) => from.lerp(to, fade.value(now)),
            _ => *to,
        }
    }

    pub fn start_panel(&mut self, from: SidebarMode, to: SidebarMode, full: f32, now: f64) {
        if self.peek {
            self.start_peek(false, now);
            self.docked = true;
        }
        let (mut fold, shown) = match &self.panel {
            Some(p) => (p.fold.value(now), p.shown.value(now)),
            None => resting(from),
        };
        let (mut to_fold, to_shown) = resting(to);
        // Une sidebar qui se masque garde sa forme ; absente, elle revient dans la nouvelle.
        if to_shown == 0.0 {
            to_fold = fold;
        } else if shown == 0.0 {
            fold = to_fold;
        }
        let duration = self.ms(anim::PANEL);
        let slide = |from, to| Anim::new(from, to, now, duration).along(anim::SPRING);
        let width = |fold, shown| folded(full, fold) * shown;
        self.panel = Some(Panel {
            fold: slide(fold, to_fold),
            shown: slide(shown, to_shown),
            low: width(fold, shown).min(width(to_fold, to_shown)),
        });
    }

    /// Fait flotter la sidebar masquée devant la page, ou la renvoie.
    pub fn start_peek(&mut self, on: bool, now: f64) {
        let (duration, curve) = match on {
            true => (anim::FLOW, anim::SPRING),
            false => (anim::STATE, anim::STANDARD),
        };
        (self.peek, self.docked) = (on, false);
        let from = self.float.value(now);
        self.float = Anim::new(from, f32::from(on), now, self.ms(duration)).along(curve);
    }

    /// Sidebar flottante : part encore hors de la fenêtre, et opacité.
    pub fn floating(&self, now: f64) -> (f32, f32) {
        let at = self.float.value(now);
        if self.docked {
            (0.0, at)
        } else {
            (1.0 - at, 1.0)
        }
    }

    /// `(repli, largeur visible à côté de la page)` à cet instant.
    pub fn sidebar(&self, state: &State, now: f64) -> (f32, f32) {
        let (fold, shown) = match &self.panel {
            Some(p) if !p.fold.done(now) => (p.fold.value(now), p.shown.value(now)),
            _ => resting(state.sidebar),
        };
        (fold, folded(state.sidebar_width, fold) * shown)
    }

    /// Fondu du contenu de la sidebar quand l'espace change.
    pub fn sidebar_opacity(&self, now: f64) -> f32 {
        self.space.value(now)
    }

    /// Vrai jusqu'à l'image qui suit la fin de l'animation : la page y prend sa taille définitive.
    pub fn panel_moving(&self) -> bool {
        self.panel.is_some()
    }

    /// Largeur de sidebar à réserver pour la page. Pendant l'animation, la page garde la plus
    /// grande de ses deux tailles : elle glisse et ne se recompose qu'une fois.
    pub fn page_side(&self, sidebar_w: f32, now: f64) -> f32 {
        match &self.panel {
            Some(p) if !p.fold.done(now) => p.low,
            _ => sidebar_w,
        }
    }

    /// Change d'espace ; `hue` : couleur de celui qu'on quitte.
    pub fn start_space(&mut self, hue: Rgba, now: f64) {
        self.space = Anim::new(0.0, 1.0, now, self.ms(anim::FLOW));
        self.hue = Some(hue);
        self.scroll = 0.0;
    }

    /// Teinte de la fenêtre : celle de l'espace, en fondu depuis la précédente.
    pub fn hue(&self, to: Rgba, now: f64) -> Rgba {
        self.hue
            .map_or(to, |from| from.lerp(to, self.space.value(now)))
    }

    /// Fait glisser les lignes de la liste vers leur nouvelle place quand un onglet s'ouvre, se
    /// ferme ou se range. Un changement d'espace ou de forme a déjà son propre fondu.
    pub fn flow(&mut self, before: &Layout, after: &Layout, favorites: &[Favorite], now: f64) {
        let shown = || favorites.iter().map(|f| &f.url);
        let sorted = !shown().eq(&self.favorites);
        let old = if sorted {
            std::mem::replace(&mut self.favorites, shown().cloned().collect())
        } else {
            Vec::new()
        };
        let other = (before.floating, before.sidebar.w > 0.0)
            != (after.floating, after.sidebar.w > 0.0)
            || !self.space.done(now)
            || self.panel.is_some();
        if other || !self.motion || before.items.is_empty() {
            self.moves.clear();
            self.fresh.clear();
            self.tiles.clear();
            return;
        }
        if sorted {
            self.flow_tiles(before, after, &old, now);
        }
        // Le défilement ne déplace pas les lignes ; une rangée de favoris en plus ou en moins, si.
        let place = |l: &Layout, y: f32| y + l.scroll - if sorted { 0.0 } else { l.list.y };
        for item in after.items.iter().filter(|i| i.scrolls) {
            if matches!(item.hit, Hit::CloseTab(_)) {
                continue;
            }
            let to = place(after, item.rect.y);
            let Some(old) = before.rect(item.hit) else {
                let fade = Anim::new(0.0, 1.0, now, anim::FLOW);
                self.fresh.push((item.hit, fade));
                continue;
            };
            let from = place(before, old.y);
            if (from - to).abs() > 0.5 {
                let start = from - to + self.shift(item.hit, now);
                let slide = Anim::new(start, 0.0, now, anim::FLOW).along(anim::SPRING);
                self.moves.retain(|(hit, _)| *hit != item.hit);
                self.moves.push((item.hit, slide));
            }
        }
    }

    /// Fait glisser les favoris de leur ancienne place, dans l'ordre `old`, vers la nouvelle.
    fn flow_tiles(&mut self, before: &Layout, after: &Layout, old: &[String], now: f64) {
        let mut tiles = Vec::new();
        for (index, url) in self.favorites.iter().enumerate() {
            let hit = Hit::Favorite(index);
            let Some(to) = after.rect(hit) else { break };
            let at = old.iter().position(|o| o == url);
            let from = at.and_then(|at| Some((at, before.rect(Hit::Favorite(at))?)));
            let Some((at, from)) = from else {
                self.fresh.push((hit, Anim::new(0.0, 1.0, now, anim::FLOW)));
                continue;
            };
            let (dx, dy) = self.offset(at, now);
            let gap = (from.x + dx - to.x, from.y + dy - to.y);
            if gap.0.hypot(gap.1) > 0.5 {
                tiles.push((index, gap, settle(now)));
            }
        }
        self.tiles = tiles;
    }

    fn offset(&self, index: usize, now: f64) -> (f32, f32) {
        let tile = self.tiles.iter().find(|(at, ..)| *at == index);
        tile.map_or((0.0, 0.0), |(_, (x, y), left)| {
            let left = left.value(now);
            (x * left, y * left)
        })
    }

    /// Vrai pour le favori tenu par la souris.
    pub fn holds(&self, index: usize) -> bool {
        let held = self.held.as_ref().map(|(url, _)| url);
        held.is_some() && held == self.favorites.get(index)
    }

    /// Écart d'une tuile avec sa place `r`, et son opacité.
    pub fn tile(&self, index: usize, r: Rect, now: f64) -> ((f32, f32), f32) {
        if let Some((_, (x, y))) = self.held.as_ref().filter(|_| self.holds(index)) {
            return ((x - r.x, y - r.y), 1.0);
        }
        (
            self.offset(index, now),
            self.arrival(Hit::Favorite(index), now),
        )
    }

    /// Le favori glissé est lâché : il rejoint sa place.
    pub fn drop_tile(&mut self, layout: &Layout, now: f64) {
        let index = (0..self.favorites.len()).find(|&index| self.holds(index));
        let (Some((_, (x, y))), Some(index)) = (self.held.take(), index) else {
            return;
        };
        self.tiles.retain(|(at, ..)| *at != index);
        if let Some(r) = layout.rect(Hit::Favorite(index)).filter(|_| self.motion) {
            self.tiles.push((index, (x - r.x, y - r.y), settle(now)));
        }
    }

    /// L'onglet glissé est lâché : il rejoint sa place, à la hauteur `y`.
    pub fn drop_tab(&mut self, y: Option<f32>, now: f64) {
        let (Some((tab, top)), Some(y)) = (self.drag.take(), y) else {
            return;
        };
        let hit = Hit::Tab(tab);
        self.moves.retain(|(h, _)| *h != hit);
        if self.motion {
            let slide = Anim::new(top - y, 0.0, now, anim::FLOW).along(anim::SPRING);
            self.moves.push((hit, slide));
        }
    }

    /// Écart d'une ligne avec sa place, et son opacité.
    pub fn row(&self, item: &Item, now: f64) -> (f32, f32) {
        let hit = match item.hit {
            Hit::CloseTab(id) => Hit::Tab(id),
            hit => hit,
        };
        if let Some((_, top)) = self.drag.filter(|(tab, _)| hit == Hit::Tab(*tab)) {
            return (top - item.rect.y, 1.0);
        }
        (self.shift(hit, now), self.arrival(hit, now))
    }

    /// Opacité d'une zone qui vient d'apparaître.
    fn arrival(&self, hit: Hit, now: f64) -> f32 {
        let fade = self.fresh.iter().find(|(h, _)| *h == hit);
        fade.map_or(1.0, |(_, a)| a.value(now))
    }

    fn shift(&self, hit: Hit, now: f64) -> f32 {
        let slide = self.moves.iter().find(|(h, _)| *h == hit);
        slide.map_or(0.0, |(_, a)| a.value(now))
    }

    pub fn start_star(&mut self, now: f64) {
        self.star = Anim::new(0.0, 1.0, now, self.ms(anim::STATE));
    }

    /// Échelle de l'étoile : 1 → 1,15 → 1.
    pub fn star_scale(&self, now: f64) -> f32 {
        1.0 + 0.15 * (self.star.progress(now) * std::f32::consts::PI).sin()
    }

    pub fn set_loading(&mut self, loading: bool, now: f64) {
        self.stop
            .retarget(f32::from(loading), now, self.ms(anim::MICRO));
        match (loading, self.loading_since) {
            (true, None) => self.loading_since = Some(now),
            (false, Some(_)) => {
                self.loading_since = None;
                self.line.retarget(0.0, now, self.ms(anim::STATE));
            }
            _ => {}
        }
    }

    /// Repart de l'état du nouvel onglet actif, sans rejouer celui du précédent.
    pub fn reset_loading(&mut self, loading: bool) {
        self.stop = Anim::fixed(f32::from(loading));
        (self.line, self.loading_since) = (Anim::fixed(0.0), None);
    }

    /// 0 : actualiser, 1 : arrêter.
    pub fn stop_mix(&self, now: f64) -> f32 {
        self.stop.value(now)
    }

    pub fn line_opacity(&self, now: f64) -> f32 {
        self.line.value(now)
    }

    pub fn wheel(&mut self, scroll: f32, now: f64) {
        self.scroll = scroll;
        self.scrolled_at = now;
    }

    /// Barre de défilement fine, visible pendant le défilement puis estompée.
    pub fn scrollbar_opacity(&self, now: f64) -> f32 {
        let idle = now - self.scrolled_at - SCROLLBAR_HOLD;
        (1.0 - idle.max(0.0) as f32 / anim::PANEL).clamp(0.0, 1.0)
    }

    /// Calcule une image : zones à redessiner, et vrai s'il en faut une autre ensuite.
    /// Les indicateurs de chargement n'en font pas partie : Windows les anime (`window::loading`).
    pub fn frame(&mut self, layout: &Layout, now: f64) -> (Vec<Rect>, bool) {
        // Une transition finie depuis la dernière image doit encore être dessinée une fois.
        let moved = |a: &Anim| !a.done(self.drawn);
        let mut rects = Vec::new();
        if self.panel.is_some() || self.theme.is_some() || moved(&self.space) {
            rects.push(layout.window);
        } else {
            if self.moves.iter().chain(&self.fresh).any(|(_, a)| moved(a)) {
                rects.push(layout.list);
            }
            let tiles = self.tiles.iter().map(|(.., a)| a);
            let new = self
                .fresh
                .iter()
                .filter(|(hit, _)| matches!(hit, Hit::Favorite(_)));
            if tiles.chain(new.map(|(_, a)| a)).any(moved) {
                rects.push(layout.favorites);
            }
            let fading = self
                .fades()
                .filter(|(_, a)| moved(a))
                // La croix éclaire toute la ligne de son onglet.
                .map(|(hit, _)| match *hit {
                    Hit::CloseTab(id) => Hit::Tab(id),
                    hit => hit,
                });
            let hits = fading
                .chain(moved(&self.stop).then_some(Hit::Reload))
                .chain(moved(&self.star).then_some(Hit::Star));
            rects.extend(hits.filter_map(|hit| layout.rect(hit)));
            if self.scrollbar_opacity(self.drawn) > 0.0 {
                rects.push(layout.list);
            }
        }
        self.drawn = now;
        (rects, self.tick(now))
    }

    /// Avance les transitions différées et indique si une image suivante est nécessaire.
    pub fn tick(&mut self, now: f64) -> bool {
        let waited = self.loading_since.map(|since| now - since >= LINE_DELAY);
        if waited == Some(true) {
            self.line.retarget(1.0, now, self.ms(anim::OVERLAY_IN));
        }
        if self.panel.as_ref().is_some_and(|p| p.fold.done(now)) {
            self.panel = None;
        }
        if self.theme.as_ref().is_some_and(|(_, fade)| fade.done(now)) {
            self.theme = None;
        }
        self.moves.retain(|(_, a)| !a.done(now));
        self.fresh.retain(|(_, a)| !a.done(now));
        self.tiles.retain(|(.., a)| !a.done(now));
        self.panel.is_some()
            || self.theme.is_some()
            || waited == Some(false)
            || !self.moves.is_empty()
            || !self.fresh.is_empty()
            || !self.tiles.is_empty()
            || self.fades().any(|(_, a)| !a.done(now))
            || [&self.stop, &self.star, &self.space, &self.line, &self.float]
                .iter()
                .any(|a| !a.done(now))
            || self.scrollbar_opacity(now) > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(hit: Hit) -> Item {
        Item {
            hit,
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            scrolls: true,
        }
    }
    use crate::app::state::WARM_TABS;
    use crate::ui::layout::RAIL;

    #[test]
    fn a_hover_repaints_only_its_own_zone_and_ends_with_a_last_image() {
        let layout = Layout {
            items: vec![super::super::layout::Item {
                hit: Hit::Back,
                rect: Rect::new(274.0, 9.0, 30.0, 30.0),
                scrolls: false,
            }],
            ..Layout::default()
        };
        let mut view = View::new(true);
        view.set_hover(Some(Hit::Back), 1000.0);
        let back = vec![Rect::new(274.0, 9.0, 30.0, 30.0)];
        assert_eq!(view.frame(&layout, 1050.0), (back.clone(), true));
        assert_eq!(
            view.frame(&layout, 1130.0),
            (back, false),
            "image finale à 100 %"
        );
        assert_eq!(view.frame(&layout, 1146.0), (vec![], false));
    }

    #[test]
    fn the_page_is_resized_once_per_sidebar_change() {
        let mut view = View::new(true);
        view.start_panel(SidebarMode::Expanded, SidebarMode::Rail, 264.0, 0.0);
        let mut state = State::new(WARM_TABS);
        let size = |view: &View, state: &State, at| {
            let (_, width) = view.sidebar(state, at);
            view.page_side(width, at)
        };
        assert_eq!(
            (size(&view, &state, 0.0), size(&view, &state, 110.0)),
            (RAIL, RAIL),
            "la page prend d'emblée sa plus grande taille"
        );
        view.start_panel(SidebarMode::Rail, SidebarMode::Expanded, 264.0, 1000.0);
        assert!(
            size(&view, &state, 1100.0) < 264.0,
            "et ne rétrécit qu'à la fin"
        );
        // Même si un onglet qui charge demande d'autres images ensuite.
        assert!(view.panel_moving(), "dernier recalage");
        assert_eq!(size(&view, &state, 1400.0), 264.0);
        view.frame(&Layout::default(), 1400.0);
        assert!(!view.panel_moving());

        // Le survol en mode immersif ne touche jamais à la page.
        state.sidebar = SidebarMode::Hidden;
        view.start_peek(true, 2000.0);
        assert_eq!(view.floating(2000.0), (1.0, 1.0));
        assert_eq!(size(&view, &state, 2100.0), 0.0);
        assert!(view.tick(2100.0) && !view.tick(2400.0));
        assert_eq!(view.floating(2400.0), (0.0, 1.0));
        // Ancrée, elle s'efface sur place pendant que la vraie arrive.
        view.start_panel(SidebarMode::Hidden, SidebarMode::Expanded, 264.0, 3000.0);
        let (out, opacity) = view.floating(3060.0);
        assert!(!view.peek && out == 0.0 && opacity > 0.0 && opacity < 1.0);
    }

    #[test]
    fn stops_requesting_frames_once_everything_settles() {
        let state = State::new(WARM_TABS);
        let mut view = View::new(true);
        assert!(!view.tick(0.0), "au repos, aucune image n'est demandée");

        view.set_hover(Some(Hit::Back), 0.0);
        assert!(view.tick(50.0));
        assert!((0.0..1.0).contains(&view.glow(Hit::Back, 20.0)));
        assert!(!view.tick(120.0) && view.glow(Hit::Back, 120.0) == 1.0);
        view.set_hover(None, 120.0);
        assert!(!view.tick(240.0) && view.glow(Hit::Back, 240.0) == 0.0);

        view.start_panel(SidebarMode::Expanded, SidebarMode::Hidden, 264.0, 1000.0);
        let (fold, width) = view.sidebar(&state, 1050.0);
        assert!(fold == 0.0 && width > 0.0 && width < 264.0);
        assert!(!view.tick(1380.0));
    }

    #[test]
    fn a_fast_page_never_shows_the_loading_line() {
        let mut view = View::new(true);
        view.set_loading(true, 0.0);
        view.tick(120.0);
        view.set_loading(false, 120.0);
        assert_eq!(view.line_opacity(130.0), 0.0);
        view.set_loading(true, 1000.0);
        assert!(view.tick(1100.0) && view.tick(1150.0));
        // Une fois la ligne en place, une page lente ne coûte plus une seule image.
        assert!(!view.tick(1400.0) && view.line_opacity(1400.0) == 1.0);
        view.set_loading(false, 1400.0);
        assert!(!view.tick(1600.0));
    }

    #[test]
    fn the_selection_slides_from_one_tab_to_the_next() {
        let row = |tab, y| super::super::layout::Item {
            hit: Hit::Tab(tab),
            rect: Rect::new(0.0, y, 240.0, 34.0),
            scrolls: true,
        };
        let layout = Layout {
            items: vec![row(1, 0.0), row(2, 36.0)],
            ..Layout::default()
        };
        let buttons = |back| [(Hit::Back, back), (Hit::Forward, false), (Hit::Star, true)];
        let mut view = View::new(true);
        view.follow(Some(1), buttons(false), 0.0);
        view.frame(&layout, 500.0);
        assert_eq!(
            (view.selection(1, 500.0), view.selection(2, 500.0)),
            (1.0, 0.0)
        );
        view.follow(Some(2), buttons(true), 1000.0);
        let (left, reached) = (view.selection(1, 1040.0), view.selection(2, 1040.0));
        assert!(left > 0.0 && left < 1.0 && (left + reached - 1.0).abs() < 1e-4);
        assert!((0.0..1.0).contains(&view.usable(Hit::Back, 1040.0)));
        let (rects, more) = view.frame(&layout, 1180.0);
        assert!(
            rects.len() == 2 && !more,
            "les deux lignes, une dernière fois"
        );
        assert_eq!(
            (view.selection(1, 1180.0), view.selection(2, 1180.0)),
            (0.0, 1.0)
        );
        assert_eq!(view.usable(Hit::Forward, 1180.0), 0.0);
        // Répéter le même état ne relance rien.
        view.follow(Some(2), buttons(true), 2000.0);
        assert_eq!(view.frame(&layout, 2000.0), (vec![], false));
    }

    #[test]
    fn reduced_motion_applies_states_at_once() {
        let layout = Layout {
            items: vec![super::super::layout::Item {
                hit: Hit::Menu,
                rect: Rect::new(0.0, 0.0, 30.0, 30.0),
                scrolls: false,
            }],
            ..Layout::default()
        };
        let mut view = View::new(false);
        // L'état change d'un coup, mais la zone est bien redessinée.
        for (hover, at) in [(Some(Hit::Menu), 5.0), (None, 50.0)] {
            view.set_hover(hover, at);
            assert_eq!(view.glow(Hit::Menu, at), f32::from(hover.is_some()));
            assert_eq!(view.frame(&layout, at + 15.0).0.len(), 1);
            assert_eq!(view.frame(&layout, at + 30.0), (vec![], false));
        }
    }

    #[test]
    fn a_zone_crossed_between_two_images_does_not_stay_lit() {
        let rect = |x| Rect::new(x, 0.0, 30.0, 30.0);
        let item = |hit, x| super::super::layout::Item {
            hit,
            rect: rect(x),
            scrolls: false,
        };
        let layout = Layout {
            items: vec![
                item(Hit::Back, 0.0),
                item(Hit::Star, 40.0),
                item(Hit::Menu, 80.0),
            ],
            ..Layout::default()
        };
        for motion in [false, true] {
            let mut view = View::new(motion);
            view.set_hover(Some(Hit::Back), 1000.0);
            view.frame(&layout, 1200.0);
            // La souris traverse deux zones avant l'image suivante, en retard.
            view.set_hover(Some(Hit::Star), 1210.0);
            view.set_hover(Some(Hit::Menu), 1400.0);
            let (rects, _) = view.frame(&layout, 1600.0);
            assert!(rects.contains(&rect(0.0)), "animations : {motion}");
        }
    }

    #[test]
    fn rows_slide_to_their_new_place_and_a_new_tab_fades_in() {
        let list = |rows: &[(TabId, f32)]| Layout {
            items: rows
                .iter()
                .map(|&(id, y)| super::super::layout::Item {
                    hit: Hit::Tab(id),
                    rect: Rect::new(0.0, y, 240.0, 36.0),
                    scrolls: true,
                })
                .collect(),
            ..Layout::default()
        };
        let (one, two) = (list(&[(1, 0.0)]), list(&[(2, 0.0), (1, 38.0)]));
        let mut view = View::new(true);
        view.flow(&one, &two, &[], 0.0);
        assert_eq!(view.row(&row(Hit::Tab(1)), 0.0), (-38.0, 1.0));
        assert_eq!(view.row(&row(Hit::CloseTab(2)), 0.0), (0.0, 0.0));
        // Refermé en cours de route : la ligne repart d'où elle est, sans saut.
        let midway = 38.0 + view.row(&row(Hit::Tab(1)), 80.0).0;
        view.flow(&two, &one, &[], 80.0);
        assert!((view.row(&row(Hit::Tab(1)), 80.0).0 - midway).abs() < 1e-3);
        assert!(view.tick(200.0) && !view.tick(400.0));
        assert_eq!(view.row(&row(Hit::Tab(1)), 400.0), (0.0, 1.0));
    }
}

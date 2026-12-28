//! État d'affichage éphémère de la coque : survol, focus, défilement, animations.

use super::anim::{self, Anim};
use super::glass::ROW_TINT;
use super::layout::{Hit, Item, Layout, Rect, folded};
use super::theme::{Palette, Rgba, Sky, high_contrast, on_sky, palette};
use crate::app::state::{SidebarMode, State, Tab, TabId};

/// Délai avant d'afficher la ligne de chargement : une page rapide ne clignote pas.
pub const LINE_DELAY: f64 = 150.0;
const SCROLLBAR_HOLD: f64 = 800.0;
/// Avance de la page sur le panneau qui se referme (ms) : deux ou trois images de Chromium.
const LEAD: f64 = 40.0;
/// Allongement du sélecteur en chemin, au plus, en DIP.
const STRETCH: f32 = 26.0;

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
    slide(1.0, 0.0, now)
}

fn slide(from: f32, to: f32, now: f64) -> Anim {
    Anim::new(from, to, now, anim::FLOW).along(anim::SPRING)
}

/// Le contenu d'une ligne n'apparaît que lorsqu'elle est assez ouverte pour lui.
fn legible(open: f32) -> f32 {
    ((open - 0.3) / 0.7).max(0.0)
}

/// Onglet affiché : sa zone, et la couleur de son site.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub tab: TabId,
    pub hit: Hit,
    pub tint: Option<Rgba>,
}

/// Sélecteur à un instant donné.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    pub rect: Rect,
    pub radius: f32,
    pub tint: Rgba,
    /// 0 : neutre, 1 : de la couleur du site.
    pub strength: f32,
    pub opacity: f32,
    /// Zone hors de laquelle il est coupé.
    pub clip: Rect,
}

impl Pane {
    /// Ce qu'il en reste une fois coupé.
    fn seen(&self) -> Rect {
        let y = self.rect.y.max(self.clip.y);
        let h = (self.rect.bottom().min(self.clip.bottom()) - y).max(0.0);
        Rect { y, h, ..self.rect }
    }
}

/// Trajet du sélecteur, depuis l'endroit où il était.
struct Glide {
    from: Option<Pane>,
    lead: Anim,
    tail: Anim,
}

/// Ligne à sa place du moment. Pendant qu'elle s'ouvre ou se referme, `folds` : son contenu
/// dépasse de `rect`, à limiter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub rect: Rect,
    pub opacity: f32,
    pub folds: bool,
}

/// Ligne qui s'ouvre (0 → 1) ou se referme (1 → 0). Celles d'un groupe se déplient ensemble,
/// comme un accordéon : `depth` les sépare de la première.
struct Fold {
    hit: Hit,
    depth: f32,
    open: Anim,
}

impl Fold {
    fn apply(&self, r: Rect, now: f64) -> Placed {
        let open = self.open.value(now);
        let rect = Rect {
            y: r.y - self.depth * (1.0 - open),
            h: r.h * open,
            ..r
        };
        Placed {
            rect,
            opacity: legible(open),
            folds: true,
        }
    }
}

/// Onglet fermé ou rangé, le temps que sa ligne se referme. `rect` : dans le contenu de la liste.
struct Ghost {
    tab: Tab,
    rect: Rect,
    fold: Fold,
}

/// Fond de la barre du haut à un instant donné.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Air {
    tones: [Rgba; 9],
    /// Part du ciel ; le reste est la barre ordinaire.
    part: f32,
    /// Part de l'encre blanche ; le reste est noir.
    light: f32,
}

impl From<Option<Sky>> for Air {
    fn from(sky: Option<Sky>) -> Self {
        // En contraste élevé, la barre reste un aplat.
        let sky = sky.filter(|_| !high_contrast());
        sky.map_or(Self::default(), |sky| Self {
            tones: sky.tones,
            part: 1.0,
            light: f32::from(sky.light),
        })
    }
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
    /// Onglet affiché, trajet de son sélecteur, et encre des titres.
    selected: Option<Shown>,
    glide: Option<Glide>,
    tabs: Fades,
    /// Boutons utilisables sur la page du moment.
    usable: Fades,
    panel: Option<Panel>,
    /// Panneau de l'assistant : 0, fermé ; 1, à côté de la page.
    chat: Anim,
    theme: Option<(Palette, Anim)>,
    /// Ce que la barre du haut montrait quand son ciel a changé, le temps du fondu.
    sky: Option<(Air, Anim)>,
    stop: Anim,
    star: Anim,
    space: Anim,
    /// Couleur de l'espace quitté, le temps du fondu.
    hue: Option<Rgba>,
    /// Lignes de la liste en route vers leur nouvelle place : écart restant, en DIP.
    moves: Vec<(Hit, Anim)>,
    /// Onglets et favoris qui viennent d'apparaître.
    fresh: Vec<Fold>,
    /// Ceux qui viennent de partir.
    ghosts: Vec<Ghost>,
    /// Défilement qui reste à parcourir, en DIP.
    drift: Anim,
    /// La liste suit la main, sans glisser.
    held_scroll: bool,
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
            glide: None,
            tabs: Fades::default(),
            usable: Fades::default(),
            panel: None,
            chat: Anim::fixed(0.0),
            theme: None,
            sky: None,
            stop: Anim::fixed(0.0),
            star: Anim::fixed(1.0),
            space: Anim::fixed(1.0),
            hue: None,
            moves: Vec::new(),
            fresh: Vec::new(),
            ghosts: Vec::new(),
            drift: Anim::fixed(0.0),
            held_scroll: false,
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

    /// Accorde la sélection à l'onglet affiché, et les fondus aux boutons utilisables. `layout` :
    /// la fenêtre telle qu'elle est encore dessinée, d'où part le sélecteur.
    pub fn follow(
        &mut self,
        layout: &Layout,
        active: Option<Shown>,
        usable: impl IntoIterator<Item = (Hit, bool)>,
        now: f64,
    ) {
        let hit = |shown: &Option<Shown>| shown.map(|s| s.hit);
        // Un favori déplacé dans sa grille reste le même : son sélecteur le suit.
        let kind = |shown: &Option<Shown>| {
            shown.map(|s| (s.tab, matches!(s.hit, Hit::Favorite(_)), s.tint))
        };
        let gone = kind(&self.selected) != kind(&active);
        if hit(&self.selected) != hit(&active) {
            let duration = if gone { self.ms(anim::STATE) } else { 0.0 };
            self.tabs.only(hit(&active), now, duration, self.drawn);
        }
        if gone {
            let run = |ms| Anim::new(0.0, 1.0, now, self.ms(ms)).along(anim::SPRING);
            // Caché par le défilement, il ne traverse pas la fenêtre : il apparaît à sa place.
            let seen = |p: &Pane| p.rect.bottom() > p.clip.y && p.rect.y < p.clip.bottom();
            self.glide = Some(Glide {
                from: self.pane(layout, now).filter(seen),
                lead: run(anim::GLIDE.0),
                tail: run(anim::GLIDE.1),
            });
        }
        self.selected = active;
        let duration = self.ms(anim::MICRO);
        for (hit, on) in usable {
            self.usable.set(hit, on, now, duration);
        }
    }

    /// Sélection d'une ligne ou d'une tuile, 0–1.
    pub fn selection(&self, hit: Hit, now: f64) -> f32 {
        self.tabs.value(hit, now)
    }

    /// Sélecteur à cet instant : il va de l'onglet quitté à l'onglet affiché en s'étirant un peu,
    /// et passe de la couleur d'un site à celle de l'autre. Rien si l'onglet n'a pas de ligne.
    pub fn pane(&self, layout: &Layout, now: f64) -> Option<Pane> {
        let shown = self.selected?;
        let item = layout.item(shown.hit)?;
        let placed = self.place(item, now);
        let to = placed.rect;
        let room = layout.room();
        let glide = self.glide.as_ref().filter(|g| !g.tail.done(now));
        let from = glide.and_then(|g| g.from);
        // Entre la grille et la liste, rien ne le coupe en chemin.
        let listed = |p: Pane| p.clip.y >= room.y || p.rect.y >= room.y;
        let inside = item.scrolls && from.is_none_or(listed);
        let top = if inside { room.y } else { layout.sidebar.y };
        let clip = Rect {
            y: top,
            h: room.bottom() - top,
            ..room
        };
        // Derrière un titre, la couleur du site s'adoucit.
        let force = match shown.hit {
            Hit::Favorite(_) => 1.0,
            _ => ROW_TINT,
        };
        let rest = Pane {
            rect: to,
            radius: shown.hit.radius(),
            tint: shown.tint.unwrap_or_default(),
            strength: shown.tint.map_or(0.0, |_| force),
            opacity: 1.0,
            clip,
        };
        let Some(glide) = glide else {
            return Some(rest);
        };
        let (lead, tail) = (glide.lead.value(now), glide.tail.value(now));
        let Some(from) = from else {
            return Some(Pane {
                opacity: lead,
                ..rest
            });
        };
        let mix = |a: f32, b: f32| a + (b - a) * lead;
        // Sur chaque axe, le bord avant mène et l'autre suit, sans jamais trop l'étirer.
        let axis = |a: f32, b: f32, len: f32, to_len: f32| {
            let late = a + (b - a) * tail;
            let (near, size) = (mix(a, b), mix(len, to_len));
            let pull = (near - late).clamp(-STRETCH, STRETCH);
            (near - pull.max(0.0), size + pull.abs())
        };
        let r = from.rect;
        let ((x, w), (y, h)) = (axis(r.x, to.x, r.w, to.w), axis(r.y, to.y, r.h, to.h));
        // Un onglet sans couleur ne ternit pas celle de l'autre.
        let tint = match (from.strength > 0.0, rest.strength > 0.0) {
            (true, true) => from.tint.lerp(rest.tint, lead),
            (true, false) => from.tint,
            (false, _) => rest.tint,
        };
        Some(Pane {
            rect: Rect::new(x, y, w, h),
            radius: mix(from.radius, rest.radius),
            tint,
            strength: mix(from.strength, rest.strength),
            opacity: mix(from.opacity, 1.0),
            clip,
        })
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
            Some((from, fade)) if !fade.done(now) => from.lerp(&to, fade.value(now)),
            _ => to,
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

    /// Ouvre ou ferme le panneau de l'assistant. `glides` : la page lui cède sa place en glissant ;
    /// sinon c'est une autre page qui arrive, et la place est déjà faite.
    pub fn start_chat(&mut self, on: bool, glides: bool, now: f64) {
        let duration = if glides { self.ms(anim::PANEL) } else { 0.0 };
        let from = self.chat.value(now);
        // Pour le refermer, la page prend d'abord sa largeur : Chromium la dessine avant de la montrer.
        let start = if glides && !on { now + LEAD } else { now };
        self.chat = Anim::new(from, f32::from(on), start, duration).along(anim::SPRING);
    }

    /// Part de sa place que la page a cédée au panneau ; rien s'il est fermé.
    pub fn chat(&self, now: f64) -> Option<f32> {
        let shut = self.chat.target() == 0.0 && self.chat.done(now);
        (!shut).then(|| self.chat.value(now))
    }

    /// La même, pour la taille de la page : comme avec la sidebar, elle garde la plus grande des
    /// deux pendant le mouvement et ne se recompose qu'une fois.
    pub fn page_chat(&self, now: f64) -> f32 {
        f32::from(self.chat.target() == 1.0 && self.chat.done(now))
    }

    /// Vrai jusqu'à l'image qui suit la fin du mouvement.
    pub fn chat_moving(&self) -> bool {
        !self.chat.done(self.drawn)
    }

    /// Le ciel que prolonge la barre du haut change ; `from` : celui d'avant.
    pub fn start_sky(&mut self, from: Option<Sky>, now: f64) {
        // Interrompu, le fondu repart de ce qu'il montrait.
        let from = self.air(from, now);
        let fade = Anim::new(0.0, 1.0, now, self.ms(anim::SKY)).along(anim::DRIFT);
        self.sky = Some((from, fade));
    }

    /// Fond de la barre du haut en route vers `to`.
    fn air(&self, to: Option<Sky>, now: f64) -> Air {
        let to = Air::from(to);
        let Some((from, fade)) = &self.sky else {
            return to;
        };
        let t = fade.value(now);
        let part = from.part + (to.part - from.part) * t;
        // La barre ordinaire n'a ni couleur ni encre à mêler à celles d'un ciel.
        let share = if part > 0.0 { to.part * t / part } else { 0.0 };
        Air {
            tones: std::array::from_fn(|i| from.tones[i].lerp(to.tones[i], share)),
            part,
            light: from.light + (to.light - from.light) * share,
        }
    }

    /// Ciels à poser l'un sur l'autre au fond de la barre du haut, chacun avec son opacité. Leurs
    /// couleurs ne changent pas pendant le fondu : aucun pinceau n'est à refaire d'une image à l'autre.
    pub fn skies(&self, to: Option<Sky>, now: f64) -> [([Rgba; 9], f32); 2] {
        let to = Air::from(to);
        let (from, t) = match &self.sky {
            Some((from, fade)) => (*from, fade.value(now)),
            None => (Air::default(), 1.0),
        };
        // Sous un ciel qui arrive, celui qui part reste entier : la barre ne transparaît pas.
        let left = from.part * (1.0 - t * (1.0 - to.part));
        [(from.tones, left), (to.tones, to.part * t)]
    }

    /// Palette de ce qui est posé sur la barre du haut ; `p` : celle du thème.
    pub fn bar(&self, p: &Palette, to: Option<Sky>, now: f64) -> Palette {
        let air = self.air(to, now);
        p.lerp(&on_sky(false).lerp(&on_sky(true), air.light), air.part)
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

    /// Les mêmes couleurs, chacune avec sa part : la fenêtre les superpose, à pinceaux constants.
    pub fn hues(&self, to: Rgba, now: f64) -> [(Rgba, f32); 2] {
        let part = self.space.value(now);
        [(self.hue.unwrap_or(to), 1.0 - part), (to, part)]
    }

    /// Quand un onglet s'ouvre, se ferme ou se range : sa ligne s'ouvre ou se referme, et les
    /// autres glissent vers leur nouvelle place. Un changement d'espace ou de forme a déjà son
    /// propre fondu.
    pub fn flow(&mut self, before: &Layout, after: &Layout, state: &State, now: f64) {
        let shown = || state.space().favorites.iter().map(|f| &f.url);
        let held = std::mem::take(&mut self.held_scroll);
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
            self.ghosts.clear();
            self.tiles.clear();
            self.drift = Anim::fixed(0.0);
            self.glide.take_if(|_| other);
            return;
        }
        // Un défilement voulu par la fenêtre, et non par la main, se voit.
        if !held && before.scroll != after.scroll && before.window == after.window {
            let left = after.scroll - before.scroll + self.drift.value(now);
            self.drift = slide(left, 0.0, now);
        }
        if sorted {
            self.flow_tiles(before, after, &old, now);
        }
        // Le défilement ne déplace pas les lignes ; une rangée de favoris en plus ou en moins, si.
        let place = |l: &Layout, y: f32| y + l.scroll - if sorted { 0.0 } else { l.list.y };
        let rows = |l: &'_ Layout| -> Vec<Item> {
            let row =
                |i: &&Item| i.scrolls && !matches!(i.hit, Hit::CloseTab(_) | Hit::Favorite(_));
            l.items.iter().filter(row).copied().collect()
        };
        // Haut de la suite de lignes nouvelles, ou disparues, où l'on se trouve.
        let mut run = None;
        for item in rows(after) {
            let to = place(after, item.rect.y);
            let Some(old) = before.rect(item.hit) else {
                // Rouverte pendant qu'elle se refermait, elle repart d'où elle en est.
                let ghost = self.ghosts.iter().position(|g| g.fold.hit == item.hit);
                let ghost = ghost.map(|at| self.ghosts.remove(at));
                let open = ghost.map_or(0.0, |g| g.fold.open.value(now));
                self.fresh.push(Fold {
                    hit: item.hit,
                    depth: item.rect.y - *run.get_or_insert(item.rect.y),
                    open: slide(open, 1.0, now),
                });
                continue;
            };
            run = None;
            let from = place(before, old.y);
            if (from - to).abs() > 0.5 {
                let start = from - to + self.shift(item.hit, now);
                self.moves.retain(|(hit, _)| *hit != item.hit);
                self.moves.push((item.hit, slide(start, 0.0, now)));
            }
        }
        run = None;
        for item in rows(before) {
            if after.rect(item.hit).is_some() {
                run = None;
                continue;
            }
            let top = *run.get_or_insert(item.rect.y);
            let Hit::Tab(id) = item.hit else { continue };
            // Monté dans les favoris, il est déjà sur sa tuile.
            let tab = state
                .leaving(id)
                .filter(|_| state.space().kept(id).is_none());
            if let Some(tab) = tab {
                let y = place(before, item.rect.y) - place(after, 0.0) + after.scroll;
                // Elle bougeait ou s'ouvrait peut-être encore.
                let y = y + self.shift(item.hit, now);
                let open = self.fold(item.hit).map_or(1.0, |f| f.open.value(now));
                self.fresh.retain(|f| f.hit != item.hit);
                self.ghosts.push(Ghost {
                    tab: tab.clone(),
                    rect: Rect { y, ..item.rect },
                    fold: Fold {
                        hit: item.hit,
                        depth: item.rect.y - top,
                        open: slide(open, 0.0, now),
                    },
                });
            }
        }
    }

    /// Onglets partis dont la ligne se referme encore.
    pub fn ghosts(&self, layout: &Layout, now: f64) -> impl Iterator<Item = (&Tab, Placed)> {
        let dy = self.drift.value(now) - layout.scroll;
        self.ghosts.iter().map(move |ghost| {
            let r = Rect {
                y: ghost.rect.y + dy,
                ..ghost.rect
            };
            (&ghost.tab, ghost.fold.apply(r, now))
        })
    }

    /// Fait glisser les favoris de leur ancienne place, dans l'ordre `old`, vers la nouvelle.
    fn flow_tiles(&mut self, before: &Layout, after: &Layout, old: &[String], now: f64) {
        let mut tiles = Vec::new();
        for (index, url) in self.favorites.iter().enumerate() {
            let hit = Hit::Favorite(index);
            // Repliée, la sidebar les fait défiler avec la liste, qui glisse déjà.
            let rect = |l: &Layout, hit| {
                let item = l.item(hit)?;
                let y = item.rect.y + if item.scrolls { l.scroll } else { 0.0 };
                Some(Rect { y, ..item.rect })
            };
            let Some(to) = rect(after, hit) else { break };
            let at = old.iter().position(|o| o == url);
            let from = at.and_then(|at| Some((at, rect(before, Hit::Favorite(at))?)));
            let Some((at, from)) = from else {
                self.fresh.push(Fold {
                    hit,
                    depth: 0.0,
                    open: slide(0.0, 1.0, now),
                });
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

    fn tile(&self, index: usize, r: Rect, now: f64) -> Placed {
        let ((x, y), opacity) = match self.held.as_ref().filter(|_| self.holds(index)) {
            Some((_, corner)) => (*corner, 1.0),
            None => {
                let (dx, dy) = self.offset(index, now);
                let new = self.fold(Hit::Favorite(index));
                let opacity = new.map_or(1.0, |f| f.open.value(now));
                ((r.x + dx, r.y + dy), opacity)
            }
        };
        Placed {
            rect: Rect { x, y, ..r },
            opacity,
            folds: false,
        }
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
            self.moves.push((hit, slide(top - y, 0.0, now)));
        }
    }

    /// Une ligne ou une tuile à sa place du moment.
    pub fn place(&self, item: &Item, now: f64) -> Placed {
        let r = item.rect;
        let hit = match item.hit {
            Hit::Favorite(index) => {
                let mut tile = self.tile(index, r, now);
                if item.scrolls && !self.holds(index) {
                    tile.rect.y += self.drift.value(now);
                }
                return tile;
            }
            Hit::CloseTab(id) => Hit::Tab(id),
            hit => hit,
        };
        let at = |y: f32| Rect { y, ..r };
        let still = |rect| Placed {
            rect,
            opacity: 1.0,
            folds: false,
        };
        if !item.scrolls {
            return still(r);
        }
        if let Some((_, top)) = self.drag.filter(|(tab, _)| hit == Hit::Tab(*tab)) {
            return still(at(top));
        }
        let rect = at(r.y + self.shift(hit, now) + self.drift.value(now));
        match self.fold(hit) {
            Some(fold) => fold.apply(rect, now),
            None => still(rect),
        }
    }

    fn fold(&self, hit: Hit) -> Option<&Fold> {
        self.fresh.iter().find(|f| f.hit == hit)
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

    /// Défile vers `scroll`. `held` : la liste suit la main, sans glisser.
    pub fn wheel(&mut self, scroll: f32, held: bool, now: f64) {
        self.scroll = scroll;
        self.scrolled_at = now;
        self.held_scroll = held;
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
            if self.sky.is_some() {
                rects.push(layout.bar);
            }
            if self.chat_moving() {
                // Le panneau est déjà dessiné sous la page : seul ce qu'elle découvre est à refaire.
                let (page, card) = (layout.content, layout.card());
                let w = card.right() - page.right();
                rects.push(Rect {
                    x: page.right(),
                    w,
                    ..page
                });
            }
            let tile = |f: &&Fold| matches!(f.hit, Hit::Favorite(_));
            let rows = self.moves.iter().map(|(_, a)| a);
            let rows = rows.chain(self.fresh.iter().map(|f| &f.open));
            let rows = rows.chain(self.ghosts.iter().map(|g| &g.fold.open));
            if rows.chain([&self.drift]).any(moved) {
                rects.push(layout.list);
            }
            let tiles = self.tiles.iter().map(|(.., a)| a);
            let new = self.fresh.iter().filter(tile).map(|f| &f.open);
            if tiles.chain(new).any(moved) {
                // Repliée, la sidebar les range dans la liste.
                let grid = layout.favorites;
                rects.push(if grid.w > 0.0 { grid } else { layout.list });
            }
            // Le sélecteur ne redessine que son passage depuis l'image précédente.
            if self.glide.as_ref().is_some_and(|g| moved(&g.tail)) {
                let was = self.glide.as_ref().and_then(|g| g.from);
                let was = self.pane(layout, self.drawn).or(was);
                let panes = [was, self.pane(layout, now)].into_iter().flatten();
                let passed = panes.map(|p| p.seen()).reduce(|a, b| a.union(&b));
                rects.extend(passed);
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
        self.sky.take_if(|(_, fade)| fade.done(now));
        self.moves.retain(|(_, a)| !a.done(now));
        self.fresh.retain(|f| !f.open.done(now));
        self.ghosts.retain(|g| !g.fold.open.done(now));
        self.tiles.retain(|(.., a)| !a.done(now));
        self.glide.take_if(|g| g.tail.done(now));
        self.panel.is_some()
            || self.theme.is_some()
            || self.sky.is_some()
            || waited == Some(false)
            || !self.moves.is_empty()
            || !self.fresh.is_empty()
            || !self.ghosts.is_empty()
            || !self.tiles.is_empty()
            || self.glide.is_some()
            || self.fades().any(|(_, a)| !a.done(now))
            || [
                &self.stop,
                &self.star,
                &self.space,
                &self.chat,
                &self.line,
                &self.float,
                &self.drift,
            ]
            .iter()
            .any(|a| !a.done(now))
            || self.scrollbar_opacity(now) > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::app::state::{Command, Event, Favorite, WARM_TABS};
    use crate::ui::layout::{DEFAULT_WINDOW, Input, MIN_WINDOW, RAIL, compute};
    use crate::ui::theme::{LIGHT, rgb};

    /// `favorites` favoris et `tabs` onglets ordinaires.
    fn world(favorites: usize, tabs: usize) -> State {
        let mut state = State::new(WARM_TABS);
        for i in 0..tabs {
            let open = Command::OpenInNewTab(format!("https://s{i}.fr/"));
            state.update(Event::Command(open));
        }
        let favorite = |i| Favorite::new(&format!("F{i}"), &format!("https://f{i}.fr/"));
        state.spaces[0].favorites = (0..favorites).map(favorite).collect();
        state
    }

    fn lay(state: &State, size: (f32, f32), fold: f32, scroll: f32) -> Layout {
        compute(&Input {
            state,
            size,
            fold,
            sidebar_w: folded(state.sidebar_width, fold),
            chat: (0.0, 0.0),
            floating: false,
            scroll,
            fullscreen: false,
            address_w: 80.0,
        })
    }

    /// Une vue au repos devant `layout`.
    fn resting_view(layout: &Layout, state: &State) -> View {
        let mut view = View::new(true);
        view.flow(layout, layout, state, 0.0);
        view.frame(layout, 1000.0);
        view
    }

    fn at(view: &View, layout: &Layout, hit: Hit, now: f64) -> Rect {
        view.place(layout.item(hit).unwrap(), now).rect
    }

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
    fn an_interrupted_sky_starts_again_from_what_the_bar_shows() {
        let sky = |hex, light| {
            Some(Sky {
                tones: [rgb(hex); 9],
                feet: [rgb(hex); 2],
                light,
                glass: None,
            })
        };
        let (night, noon) = (sky(0x0A1230, true), sky(0xBFE0FF, false));
        // Ce que donnent les ciels superposés sur une barre grise, et l'encre posée dessus.
        let shown = |view: &View, to, at| {
            let over = |below: Rgba, (tones, part): ([Rgba; 9], f32)| below.lerp(tones[4], part);
            let back = view.skies(to, at).into_iter().fold(rgb(0x808080), over);
            let ink = view.bar(&LIGHT, to, at).text;
            [back.r, back.g, back.b, ink.r, ink.g, ink.b]
        };
        let near = |a: [f32; 6], b: [f32; 6]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3);
        let layout = Layout {
            bar: Rect::new(264.0, 8.0, 1088.0, 44.0),
            ..Layout::default()
        };

        let mut view = View::new(true);
        let (mut from, mut at) = (None, 1000.0);
        for to in [night, noon, None, noon, night, None, None] {
            let before = shown(&view, from, at);
            view.start_sky(from, at);
            assert!(near(before, shown(&view, to, at)), "{to:?}");
            // Les couleurs des pinceaux restent les mêmes d'une image à l'autre.
            let tones = |at| view.skies(to, at).map(|(tones, _)| tones);
            assert_eq!(tones(at + 10.0), tones(at + 200.0));
            (from, at) = (to, at + 40.0);
        }

        view.start_sky(None, at);
        let end = at + f64::from(anim::SKY);
        assert_eq!(view.frame(&layout, at + 100.0), (vec![layout.bar], true));
        assert_eq!(view.frame(&layout, end), (vec![layout.bar], false));
        assert_eq!(view.frame(&layout, end + 16.0), (vec![], false));
        // Au repos, le ciel est seul et l'encre entière ; sans ciel, la barre est celle du thème.
        let [(_, under), (_, over)] = view.skies(night, end + 16.0);
        assert_eq!((under, over), (0.0, 1.0));
        let ink = |to| view.bar(&LIGHT, to, end + 16.0).text.hex();
        assert_eq!([night, noon, None].map(ink), [0xFFFFFF, 0x14181F, 0x14181F]);
        assert_eq!(view.bar(&LIGHT, None, end + 16.0), LIGHT);

        // Sans animation, il change d'un coup.
        view.motion = false;
        view.start_sky(noon, end + 100.0);
        let [(_, under), (_, over)] = view.skies(None, end + 100.0);
        assert_eq!((under, over), (0.0, 0.0));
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

        // Le panneau de l'assistant suit la même règle, dans les deux sens.
        assert_eq!(view.chat(1500.0), None);
        view.start_chat(true, true, 1500.0);
        assert_eq!(
            (view.chat(1500.0), view.page_chat(1600.0)),
            (Some(0.0), 0.0)
        );
        assert!(!view.panel_moving() && view.chat_moving());
        let (rects, more) = view.frame(&Layout::default(), 1880.0);
        assert!(!rects.is_empty() && !more && !view.chat_moving());
        assert_eq!(
            (view.chat(1880.0), view.page_chat(1880.0)),
            (Some(1.0), 1.0)
        );
        view.start_chat(false, true, 1900.0);
        assert_eq!(
            view.page_chat(1900.0),
            0.0,
            "la page est grande avant de glisser"
        );
        assert!(
            view.chat(2000.0)
                .is_some_and(|open| open > 0.0 && open < 1.0)
        );
        assert_eq!(view.chat(2280.0 + LEAD), None);
        // Avec une autre page, il est déjà là.
        view.start_chat(true, false, 2350.0);
        assert_eq!(
            (view.chat(2350.0), view.page_chat(2350.0)),
            (Some(1.0), 1.0)
        );
        view.start_chat(false, false, 2350.0);
        view.frame(&Layout::default(), 2350.0);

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
        let shown = |tab, tint| {
            let hit = Hit::Tab(tab);
            Some(Shown { tab, hit, tint })
        };
        let buttons = |back| [(Hit::Back, back), (Hit::Forward, false), (Hit::Star, true)];
        let ink = |view: &View, at| {
            (
                view.selection(Hit::Tab(1), at),
                view.selection(Hit::Tab(2), at),
            )
        };
        let mut view = View::new(true);
        view.follow(&layout, shown(1, None), buttons(false), 0.0);
        view.frame(&layout, 500.0);
        assert_eq!(ink(&view, 500.0), (1.0, 0.0));
        let red = Rgba::default();
        view.follow(&layout, shown(2, Some(red)), buttons(true), 1000.0);
        let (left, reached) = ink(&view, 1040.0);
        assert!(left > 0.0 && left < 1.0 && (left + reached - 1.0).abs() < 1e-4);
        assert!((0.0..1.0).contains(&view.usable(Hit::Back, 1040.0)));
        // Il part de la première ligne, s'étire vers la seconde, et prend sa couleur en route.
        let pane = |view: &View, at| view.pane(&layout, at).unwrap();
        assert_eq!(pane(&view, 1000.0).rect, Rect::new(0.0, 0.0, 240.0, 34.0));
        let midway = pane(&view, 1060.0);
        assert!(midway.rect.h > 34.0 && midway.rect.h <= 34.0 + STRETCH);
        assert!(midway.strength > 0.0 && midway.strength < 1.0);
        // Un autre choix en chemin repart de là, sans saut.
        view.follow(&layout, shown(1, None), buttons(true), 1060.0);
        assert_eq!(pane(&view, 1060.0), midway);
        view.follow(&layout, shown(2, None), buttons(true), 1100.0);
        assert!(view.frame(&layout, 1300.0).1);
        let (rects, more) = view.frame(&layout, 1500.0);
        assert!(!rects.is_empty() && !more, "une dernière fois, en place");
        assert_eq!(pane(&view, 1500.0).rect, Rect::new(0.0, 36.0, 240.0, 34.0));
        assert_eq!(ink(&view, 1500.0), (0.0, 1.0));
        assert_eq!(view.usable(Hit::Forward, 1500.0), 0.0);
        // Répéter le même état ne relance rien.
        view.follow(&layout, shown(2, None), buttons(true), 2000.0);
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
    fn a_row_opens_and_closes_while_the_others_make_room() {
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
        let mut state = State::new(WARM_TABS);
        let id = state.active_id().unwrap_or(1);
        let (other, mut view) = (id + 1000, View::new(true));
        let (one, two) = (list(&[(other, 0.0)]), list(&[(id, 0.0), (other, 38.0)]));
        let at = |view: &View, layout: &Layout, tab, now| {
            view.place(layout.item(Hit::Tab(tab)).unwrap(), now)
        };
        view.flow(&two, &two, &state, 0.0);
        view.flow(&one, &two, &state, 0.0);
        assert_eq!(at(&view, &two, other, 0.0).rect.y, 0.0);
        let new = at(&view, &two, id, 0.0);
        assert!(new.folds && new.rect.h == 0.0 && new.opacity == 0.0);
        // La ligne d'en dessous suit exactement le bas de celle qui s'ouvre.
        let gap = |now| at(&view, &two, other, now).rect.y - at(&view, &two, id, now).rect.bottom();
        assert!((0.0..=2.0).contains(&gap(70.0)) && (gap(400.0) - 2.0).abs() < 1e-3);
        // Refermé en cours de route : la ligne repart d'où elle est, sans saut.
        let midway = at(&view, &two, other, 80.0).rect.y;
        state.update(Event::Command(Command::NewTab));
        state.update(Event::Command(Command::CloseTab(id)));
        view.flow(&two, &one, &state, 80.0);
        assert!((at(&view, &one, other, 80.0).rect.y - midway).abs() < 1e-3);
        assert_eq!(
            view.ghosts(&one, 100.0).count(),
            usize::from(state.leaving(id).is_some())
        );
        assert!(view.tick(200.0) && !view.tick(400.0));
        assert_eq!(at(&view, &one, other, 400.0).rect.y, 0.0);
        assert_eq!(view.ghosts(&one, 400.0).count(), 0);
    }

    #[test]
    fn favourites_of_a_folded_sidebar_scroll_with_the_list() {
        let mut state = world(6, 20);
        state.sidebar = SidebarMode::Rail;
        let [top, down] = [0.0, 48.0].map(|scroll| lay(&state, DEFAULT_WINDOW, 1.0, scroll));
        let mut view = resting_view(&top, &state);
        view.wheel(48.0, false, 1000.0);
        view.flow(&top, &down, &state, 1000.0);
        let gap = |view: &View, l: &Layout, now| {
            at(view, l, Hit::NewTab, now).y - at(view, l, Hit::Favorite(5), now).bottom()
        };
        for now in [1000.0, 1040.0, 1400.0] {
            assert_eq!(gap(&view, &down, now), gap(&view, &top, 1.0));
        }
        let start = at(&view, &down, Hit::Favorite(5), 1000.0);
        assert_eq!(Some(start), top.rect(Hit::Favorite(5)));
    }

    #[test]
    fn a_selector_hidden_by_the_scroll_does_not_cross_the_header() {
        let state = world(6, 30);
        let ids = state.space().order();
        let shown = |at: usize| {
            let (tab, tint) = (ids[at], None);
            Some(Shown {
                tab,
                hit: Hit::Tab(tab),
                tint,
            })
        };
        let usable = [(Hit::Back, false), (Hit::Forward, false), (Hit::Star, true)];
        // Le premier onglet est caché, puis à moitié caché.
        for scroll in [150.0, 60.0] {
            let layout = lay(&state, DEFAULT_WINDOW, 0.0, scroll);
            let mut view = resting_view(&layout, &state);
            view.follow(&layout, shown(0), usable, 1000.0);
            view.frame(&layout, 2000.0);
            view.follow(&layout, shown(10), usable, 2000.0);
            for now in (0..400).step_by(16) {
                let pane = view.pane(&layout, 2000.0 + f64::from(now)).unwrap();
                assert!(pane.seen().h == 0.0 || pane.seen().y >= layout.list.y);
            }
        }
    }

    #[test]
    fn a_row_interrupted_while_it_moves_does_not_jump() {
        let mut state = world(0, 4);
        let ids = state.space().order();
        let layout = |state: &State| lay(state, DEFAULT_WINDOW, 0.0, 0.0);
        let before = layout(&state);
        let mut view = resting_view(&before, &state);
        // Deux onglets fermés de suite.
        state.update(Event::Closed(ids[0]));
        let one = layout(&state);
        view.flow(&before, &one, &state, 1000.0);
        let seen = at(&view, &one, Hit::Tab(ids[1]), 1080.0).y;
        state.update(Event::Closed(ids[1]));
        let two = layout(&state);
        view.flow(&one, &two, &state, 1080.0);
        let ghost = |view: &View, layout: &Layout, id, now| {
            let mut ghosts = view.ghosts(layout, now);
            ghosts.find(|(tab, _)| tab.id == id).unwrap().1.rect
        };
        assert!((ghost(&view, &two, ids[1], 1080.0).y - seen).abs() < 0.01);
        // Un groupe replié puis déplié aussitôt.
        state.update(Event::Command(Command::NewGroup(ids[2])));
        state.update(Event::Command(Command::Activate(ids[3])));
        let group = state.space().groups[0].id;
        let open = layout(&state);
        let mut view = resting_view(&open, &state);
        state.update(Event::Command(Command::ToggleGroup(group)));
        let shut = layout(&state);
        view.flow(&open, &shut, &state, 1000.0);
        let left = ghost(&view, &shut, ids[2], 1060.0).h;
        state.update(Event::Command(Command::ToggleGroup(group)));
        view.flow(&shut, &open, &state, 1060.0);
        let again = at(&view, &open, Hit::Tab(ids[2]), 1060.0).h;
        assert!(left > 1.0 && (again - left).abs() < 0.01, "{left} {again}");
    }

    #[test]
    fn the_tools_stay_clickable_while_the_sidebar_folds() {
        let state = world(12, 3);
        for step in 0..=20 {
            let layout = lay(&state, MIN_WINDOW, step as f32 / 20.0, 0.0);
            let tool = layout.rect(Hit::History).unwrap();
            let (x, y) = (tool.x + tool.w / 2.0, tool.y + tool.h / 2.0);
            assert_eq!(layout.hit(x, y), Some(Hit::History));
        }
    }
}

//! Géométrie de la coque en DIP (ADR-025) : une surface continue où flotte la carte de la page,
//! avec sa barre. Une seule liste de zones sert au dessin, au test de clic et au parcours clavier.

use super::menu;
use crate::app::state::{Command, ListRow, Place, State, TabId, VISIBLE_FAVORITES};
use crate::navigation::Page;
use crate::pages::home;

/// Barre en haut de la carte de la page.
pub const BAR: f32 = 44.0;
/// Largeur d'un bouton de fenêtre de Windows 11.
const BUTTON: f32 = 46.0;
/// Marge autour de la carte et de la sidebar flottante.
pub const GAP: f32 = 8.0;
/// Milieu de la barre et de l'en-tête de sidebar, alignés.
const LINE: f32 = GAP + BAR / 2.0;
/// Marge intérieure de la sidebar et côté d'une case. Toutes les icônes tombent au milieu de cette
/// première colonne : repliée, la sidebar ne garde qu'elle.
pub const PAD: f32 = 10.0;
const CELL: f32 = 40.0;
pub const RAIL: f32 = CELL + 2.0 * PAD;
pub const PAGE_RADIUS: f32 = 12.0;
/// Marge entre les onglets épinglés et « Nouvel onglet ».
pub const DIVIDER: f32 = 13.0;
/// Retrait d'un onglet dans son groupe.
pub const INDENT: f32 = 12.0;
/// Débord des ombres autour des surfaces, à redessiner avec elles.
pub const SPILL: f32 = 20.0;
/// Côté vertical d'un favori, et écart entre deux.
const TILE: f32 = 46.0;
const TILE_GAP: f32 = 6.0;
/// Largeur d'une pastille d'espace.
const DOT: f32 = 16.0;
/// Boutons de fenêtre, dans l'ordre de Windows.
const BUTTONS: [Hit; 3] = [Hit::Minimize, Hit::Maximize, Hit::Close];
const TOOLS: [Hit; 4] = [Hit::History, Hit::Downloads, Hit::Settings, Hit::Flight];
pub const MIN_WINDOW: (f32, f32) = (980.0, 640.0);
pub const DEFAULT_WINDOW: (f32, f32) = (1360.0, 860.0);
/// Panneau de l'assistant : largeur la plus petite et la plus grande, et ce qu'il laisse à la page.
const CHAT: (f32, f32) = (280.0, 372.0);
const CHAT_PAGE: f32 = 340.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn inset(&self, dx: f32, dy: f32) -> Self {
        Self::new(
            self.x + dx,
            self.y + dy,
            self.w - 2.0 * dx,
            self.h - 2.0 * dy,
        )
    }

    /// Plus petit rectangle qui contient les deux.
    pub fn union(&self, other: &Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let (right, bottom) = (
            self.right().max(other.right()),
            self.bottom().max(other.bottom()),
        );
        Self::new(x, y, right - x, bottom - y)
    }

    /// Carré de côté `size` centré.
    pub fn centered(&self, size: f32) -> Self {
        let (cx, cy) = self.center();
        Self::new(cx - size / 2.0, cy - size / 2.0, size, size)
    }
}

/// Fenêtre indépendante demandée par une page, en pixels. La page compte en DIP. Sa fenêtre reste
/// entière dans `work`, centrée sur `owner` si la page ne donne pas de position.
pub fn popup_window(
    size: (Option<i32>, Option<i32>),
    at: (Option<i32>, Option<i32>),
    scale: f32,
    owner: Rect,
    work: Rect,
) -> Rect {
    // Cadre que Windows ajoute autour de la page, puis taille par défaut.
    const FRAME: (f32, f32) = (16.0, 39.0);
    const SIZE: (i32, i32) = (1000, 700);
    // Le titre, seule trace du site, doit rester lisible.
    const MIN: (i32, i32) = (360, 100);
    let axis = |size: i32, frame: f32, at: Option<i32>, owner: (f32, f32), work: (f32, f32)| {
        let frame = frame * scale;
        let len = (size as f32 * scale).min(work.1 - frame);
        let start = at.map_or(owner.0 + (owner.1 - len - frame) / 2.0, |at| {
            at as f32 * scale
        });
        (start.min(work.0 + work.1 - len - frame).max(work.0), len)
    };
    let (x, w) = axis(
        size.0.unwrap_or(SIZE.0).max(MIN.0),
        FRAME.0,
        at.0,
        (owner.x, owner.w),
        (work.x, work.w),
    );
    let (y, h) = axis(
        size.1.unwrap_or(SIZE.1).max(MIN.1),
        FRAME.1,
        at.1,
        (owner.y, owner.h),
        (work.y, work.h),
    );
    Rect::new(x, y, w, h)
}

/// Zone interactive de la coque.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hit {
    Space,
    /// Pastille d'un espace, au bas de la sidebar.
    SpaceDot(usize),
    SidebarToggle,
    Favorite(usize),
    AddTab,
    Group(u32),
    Tab(TabId),
    CloseTab(TabId),
    NewTab,
    History,
    Downloads,
    Settings,
    /// Passe de « Cruise » à « Glide », et retour.
    Flight,
    ResizeSidebar,
    Back,
    Forward,
    Reload,
    Address,
    /// Icône de sécurité, au début de l'adresse.
    Site,
    Star,
    /// Ouvre ou ferme le panneau de l'assistant.
    Assistant,
    Menu,
    Minimize,
    Maximize,
    Close,
}

impl Hit {
    /// Tuile d'un onglet permanent, ou ligne de la liste.
    pub fn of(state: &State, tab: TabId) -> Self {
        state.space().kept(tab).map_or(Hit::Tab(tab), Hit::Favorite)
    }

    /// Zone de l'onglet affiché.
    pub fn active(state: &State) -> Option<Self> {
        state.active_id().map(|tab| Self::of(state, tab))
    }

    /// Onglet de cette zone. Un favori fermé n'en a pas.
    pub fn tab(self, state: &State) -> Option<TabId> {
        match self {
            Hit::Tab(id) | Hit::CloseTab(id) => Some(id),
            Hit::Favorite(index) => state.space().favorites.get(index)?.tab,
            _ => None,
        }
    }

    /// Rayon des surfaces de survol, de sélection et de focus.
    pub fn radius(self) -> f32 {
        match self {
            Hit::Tab(_) | Hit::NewTab | Hit::Group(_) => 11.0,
            Hit::Favorite(_) => 13.0,
            Hit::Minimize | Hit::Maximize | Hit::Close => 4.0,
            Hit::Space | Hit::AddTab => 10.0,
            Hit::History | Hit::Downloads | Hit::Settings | Hit::Flight => 10.0,
            _ => 9.0,
        }
    }

    /// Atteignable avec Tab ou les flèches.
    pub fn focusable(self) -> bool {
        !matches!(self, Hit::CloseTab(_) | Hit::ResizeSidebar)
    }

    /// Bouton de fenêtre.
    pub fn window_button(self) -> bool {
        BUTTONS.contains(&self)
    }

    /// Posé sur la sidebar, et non sur la barre. Son bouton reste en place quand elle s'en va.
    pub fn in_sidebar(self) -> bool {
        let bar = matches!(
            self,
            Hit::SidebarToggle
                | Hit::Back
                | Hit::Forward
                | Hit::Reload
                | Hit::Address
                | Hit::Site
                | Hit::Star
                | Hit::Assistant
                | Hit::Menu
        );
        !bar && !self.window_button()
    }

    /// Action d'un clic ou de la touche Entrée.
    pub fn command(self) -> Option<Command> {
        Some(match self {
            Hit::Space => Command::OpenSpaceMenu,
            Hit::SidebarToggle => Command::CycleSidebar,
            Hit::SpaceDot(index) => Command::SelectSpace(index),
            Hit::Favorite(index) => Command::OpenFavorite(index),
            Hit::AddTab | Hit::NewTab => Command::NewTab,
            Hit::Group(id) => Command::ToggleGroup(id),
            Hit::Tab(id) => Command::Activate(id),
            Hit::CloseTab(id) => Command::CloseTab(id),
            Hit::History => Command::OpenPage(Page::History),
            Hit::Downloads => Command::OpenPage(Page::Downloads),
            Hit::Settings => Command::OpenPage(Page::Settings),
            Hit::Flight => Command::ToggleFlight,
            Hit::Back => Command::Back,
            Hit::Forward => Command::Forward,
            Hit::Reload => Command::ReloadOrStop,
            Hit::Address => Command::FocusAddress,
            Hit::Site => Command::OpenSiteMenu,
            Hit::Star => Command::ToggleFavorite,
            Hit::Assistant => Command::ToggleAssistant,
            Hit::Menu => Command::OpenMainMenu,
            Hit::Minimize => Command::Minimize,
            Hit::Maximize => Command::ToggleMaximize,
            Hit::Close => Command::Quit,
            Hit::ResizeSidebar => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub hit: Hit,
    pub rect: Rect,
    /// Dans la liste défilante : à limiter à `Layout::list`.
    pub scrolls: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// Zone client entière.
    pub window: Rect,
    pub sidebar: Rect,
    /// 0 : sidebar dépliée, 1 : compacte ; entre les deux, elle se replie.
    pub fold: f32,
    /// La sidebar est posée devant la page, le temps d'un survol.
    pub floating: bool,
    /// Barre de la carte : navigation, adresse, boutons de fenêtre.
    pub bar: Rect,
    /// Page, sous la barre.
    pub content: Rect,
    /// Panneau de l'assistant, à sa place définitive : la page le découvre en glissant. Vide s'il
    /// est fermé.
    pub chat: Rect,
    /// Rayon de la carte ; nul en plein écran.
    pub radius: f32,
    /// Les trois boutons de fenêtre, jusqu'au coin de l'écran.
    pub buttons: Rect,
    pub address: Rect,
    /// Texte de l'adresse, après l'icône de sécurité.
    pub address_text: Rect,
    /// Rangée des favoris, pour la ligne d'aide quand il n'y en a pas.
    pub favorites: Rect,
    pub list: Rect,
    pub scroll: f32,
    pub scroll_max: f32,
    pub items: Vec<Item>,
}

pub struct Input<'a> {
    pub state: &'a State,
    pub size: (f32, f32),
    /// 0 : dépliée, 1 : compacte, animé.
    pub fold: f32,
    /// Largeur visible à côté de la page, animée.
    pub sidebar_w: f32,
    /// Place du panneau de l'assistant (`chat_room`), nulle s'il est fermé, et part déjà cédée
    /// par la page, animée.
    pub chat: (f32, f32),
    /// La sidebar masquée est revenue devant la page, le temps d'un survol.
    pub floating: bool,
    pub scroll: f32,
    pub fullscreen: bool,
    /// Largeur du texte de l'adresse.
    pub address_w: f32,
}

/// Place de la page, sous la barre, pour cette largeur de sidebar.
pub fn page((width, height): (f32, f32), sidebar_w: f32) -> Rect {
    let (left, top) = (sidebar_w.max(GAP), GAP + BAR);
    let (w, h) = (width - left - GAP, height - top - GAP);
    Rect::new(left, top, w.max(0.0), h.max(0.0))
}

/// Largeur que le panneau de l'assistant prend à une page, marges comprises. Dans une petite
/// fenêtre, c'est lui qui se serre le premier ; dans une minuscule, ils partagent.
pub fn chat_room(page_w: f32) -> f32 {
    let margins = 2.0 * GAP;
    (page_w - CHAT_PAGE)
        .clamp(CHAT.0 + margins, CHAT.1 + margins)
        .min(page_w / 2.0)
}

/// Largeur d'une sidebar plus ou moins repliée.
pub fn folded(full: f32, fold: f32) -> f32 {
    full + (RAIL - full) * fold
}

pub fn compute(input: &Input) -> Layout {
    let (width, height) = input.size;
    let window = Rect::new(0.0, 0.0, width, height);
    // Une liste masquée garde sa position pour son retour.
    let scroll = input.scroll;
    if input.fullscreen {
        return Layout {
            window,
            content: window,
            scroll,
            ..Layout::default()
        };
    }
    let (side, full) = (input.sidebar_w, input.state.sidebar_width);
    let mut out = Layout {
        window,
        sidebar: Rect::new(0.0, 0.0, side, height),
        fold: input.fold,
        floating: input.floating,
        content: page(input.size, side),
        radius: PAGE_RADIUS,
        scroll,
        ..Layout::default()
    };
    // Au même endroit dans tous les modes.
    out.add(
        Hit::SidebarToggle,
        Rect::new(PAD, LINE - CELL / 2.0, CELL, CELL).centered(32.0),
    );
    // Pendant un masquage, le panneau glisse vers la gauche sans se recomposer.
    let panel = folded(full, input.fold);
    let x = (side - panel).min(0.0);
    let unfolded = Rect::new(x, 0.0, full, height);
    if input.floating {
        let page = out.content;
        out.sidebar = Rect::new(GAP, page.y + GAP, full, page.h - 2.0 * GAP);
        let area = out.sidebar;
        expanded(input, &mut out, area);
    } else if side > 0.0 {
        match input.fold {
            0.0 => expanded(input, &mut out, unfolded),
            1.0 => rail(input, &mut out, x),
            fold => {
                let (mut from, mut to) = (Layout::default(), Layout::default());
                expanded(input, &mut from, unfolded);
                rail(input, &mut to, x);
                blend(&mut out, from, &to, fold);
            }
        }
        // La poignée ne couvre pas l'en-tête, réservé au déplacement de la fenêtre.
        if side >= full {
            let top = out.content.y;
            let handle = Rect::new(full - 5.0, top, 5.0, height - top);
            out.add(Hit::ResizeSidebar, handle);
        }
    }
    bar(input, &mut out, 1.0 - side / panel);
    // Après la barre : elle garde toute la carte, et les boutons de Windows leur coin.
    let (room, open) = input.chat;
    if room > 0.0 {
        let page = out.content;
        out.chat = Rect {
            x: page.right() - room,
            w: room,
            ..page
        }
        .inset(GAP, GAP);
        out.content.w -= room * open;
    }
    out
}

/// Sidebar qui se replie : une zone présente dans les deux formes va de l'une à l'autre. Les
/// autres restent en place et s'effacent au dessin.
fn blend(out: &mut Layout, full: Layout, rail: &Layout, fold: f32) {
    let mix = |a: Rect, b: Rect| {
        let at = |a: f32, b: f32| a + (b - a) * fold;
        Rect::new(at(a.x, b.x), at(a.y, b.y), at(a.w, b.w), at(a.h, b.h))
    };
    out.favorites = full.favorites;
    out.list = mix(full.list, rail.list);
    out.scroll = full.scroll.max(rail.scroll);
    out.scroll_max = full.scroll_max.max(rail.scroll_max);
    out.items.extend(full.items.into_iter().map(|item| Item {
        rect: rail
            .rect(item.hit)
            .map_or(item.rect, |to| mix(item.rect, to)),
        ..item
    }));
}

/// Sidebar dépliée dans `area` : espace, favoris, onglets, outils.
fn expanded(input: &Input, out: &mut Layout, area: Rect) {
    let (left, width) = (area.x + PAD, area.w - 2.0 * PAD);
    let (right, state) = (left + width, input.state);

    // À côté du bouton de la sidebar, qui reste sur la barre quand elle flotte.
    let (head, beside) = if input.floating {
        (area.y + PAD, 0.0)
    } else {
        (LINE - 16.0, CELL)
    };
    let space = Rect::new(left + beside, head, width - beside, 32.0);
    out.add(Hit::Space, space);

    let mut y = space.bottom() + GAP;
    let count = state.space().favorites.len().min(VISIBLE_FAVORITES);
    let column = (width - 3.0 * TILE_GAP) / 4.0;
    // Sans favori, une ligne d'aide occupe la place d'une rangée.
    let tile = if state.options.look.compact {
        38.0
    } else {
        TILE
    };
    let rows = count.div_ceil(4).max(1) as f32 * (tile + TILE_GAP);
    out.favorites = Rect::new(left, y, width, rows - TILE_GAP);
    for index in 0..count {
        let (col, row) = ((index % 4) as f32, (index / 4) as f32);
        let x = left + col * (column + TILE_GAP);
        let cell = Rect::new(x, y + row * (tile + TILE_GAP), column, tile);
        out.add(Hit::Favorite(index), cell);
    }
    y += rows + 4.0;

    let foot = area.bottom() - GAP - 32.0;
    list(input, out, Rect::new(left, y, width, foot - y - GAP), false);
    let tool = |i: usize| Rect::new(left + 4.0 + 34.0 * i as f32, foot, 32.0, 32.0);
    for (i, hit) in TOOLS.into_iter().enumerate() {
        out.add(hit, tool(i));
    }
    let add = Rect::new(right - 36.0, foot, 32.0, 32.0);
    // Une pastille par espace, au milieu de la place qui reste ; le menu les donne tous.
    let (from, to) = (tool(TOOLS.len()).x, add.x);
    let dots = state.spaces.len().min(((to - from) / DOT) as usize);
    if dots > 1 {
        let start = (from + to - dots as f32 * DOT) / 2.0;
        for index in 0..dots {
            let x = start + index as f32 * DOT;
            out.add(Hit::SpaceDot(index), Rect::new(x, foot + 4.0, DOT, 24.0));
        }
    }
    out.add(Hit::AddTab, add);
}

/// Sidebar compacte : une colonne de cases égales, dans l'ordre de la sidebar dépliée.
fn rail(input: &Input, out: &mut Layout, x: f32) {
    const STEP: f32 = CELL + 4.0;
    let cell = |y: f32| Rect::new(x + PAD, y, CELL, CELL);
    let space = cell(GAP + BAR + 2.0);
    out.add(Hit::Space, space);
    let foot = input.size.1 - GAP - STEP * TOOLS.len() as f32 + 4.0;
    let y = space.bottom() + GAP;
    let area = Rect {
        h: foot - y - GAP,
        ..cell(y)
    };
    list(input, out, area, true);
    for (i, hit) in TOOLS.into_iter().enumerate() {
        out.add(hit, cell(foot + STEP * i as f32));
    }
}

/// Onglets défilants : épinglés, « Nouvel onglet », puis les autres. Repliée, la sidebar les fait
/// précéder de ses favoris.
fn list(input: &Input, out: &mut Layout, area: Rect, rail: bool) {
    let state = input.state;
    let compact = state.options.look.compact;
    let (tab_h, gap) = match (rail, compact) {
        (true, false) => (CELL, 4.0),
        (true, true) => (CELL, 0.0),
        (false, false) => (36.0, 2.0),
        (false, true) => (30.0, 1.0),
    };
    let mut rows: Vec<(Hit, Rect)> = Vec::new();
    let mut at = 0.0;
    let new_tab = |rows: &mut Vec<(Hit, Rect)>, at: &mut f32| {
        // Le filet qui la sépare des épinglés est dessiné dans cette marge.
        *at += if rows.is_empty() { 0.0 } else { DIVIDER };
        rows.push((Hit::NewTab, Rect::new(area.x, *at, area.w, tab_h)));
        *at += tab_h + gap;
    };
    if rail {
        for index in 0..state.space().favorites.len().min(VISIBLE_FAVORITES) {
            let cell = Rect::new(area.x, at, area.w, tab_h);
            rows.push((Hit::Favorite(index), cell));
            at += tab_h + gap;
        }
        at += if rows.is_empty() { 0.0 } else { GAP };
    }
    let mut placed = false;
    for row in state.space().rows() {
        let tab = match row {
            ListRow::Tab(id) => state.tab(id),
            ListRow::Group(_) => None,
        };
        let pinned = tab.is_some_and(|t| t.pinned);
        if !pinned && !std::mem::replace(&mut placed, true) {
            new_tab(&mut rows, &mut at);
        }
        match row {
            ListRow::Group(_) if rail => {}
            ListRow::Group(id) => {
                let height = if compact { 28.0 } else { 32.0 };
                rows.push((Hit::Group(id), Rect::new(area.x, at, area.w, height)));
                at += height + gap;
            }
            ListRow::Tab(id) => {
                let grouped = !rail && !pinned && tab.is_some_and(|t| t.group.is_some());
                let indent = if grouped { INDENT } else { 0.0 };
                let r = Rect::new(area.x + indent, at, area.w - indent, tab_h);
                rows.push((Hit::Tab(id), r));
                if !pinned && !rail {
                    let cross = Rect::new(r.right() - 30.0, at + (tab_h - 24.0) / 2.0, 24.0, 24.0);
                    rows.push((Hit::CloseTab(id), cross));
                } else if !pinned && state.active_id() == Some(id) {
                    let cross = Rect::new(r.right() - 16.0, at - 2.0, 18.0, 18.0);
                    rows.push((Hit::CloseTab(id), cross));
                }
                at += tab_h + gap;
            }
        }
    }
    if !placed {
        new_tab(&mut rows, &mut at);
    }
    let height = area.h.max(0.0);
    out.scroll_max = (at - gap - height).max(0.0);
    out.scroll = input.scroll.clamp(0.0, out.scroll_max);
    // Marges : l'ombre de l'onglet actif ne doit pas être coupée.
    out.list = Rect::new(area.x - 6.0, area.y - 3.0, area.w + 12.0, height + 6.0);
    let dy = area.y - out.scroll;
    out.items.extend(rows.into_iter().map(|(hit, rect)| Item {
        hit,
        rect: Rect {
            y: rect.y + dy,
            ..rect
        },
        scrolls: true,
    }));
}

/// Barre de la carte : navigation, adresse, actions de la page, boutons de Windows. `hidden` :
/// part de la sidebar qui a disparu ; la navigation laisse alors la place à son bouton.
fn bar(input: &Input, out: &mut Layout, hidden: f32) {
    let page = out.content;
    out.bar = Rect::new(page.x, GAP, page.w, BAR);
    let button = |x: f32| Rect::new(x, LINE - 15.0, 30.0, 30.0);
    let mut x = page.x + 7.0 + 36.0 * hidden;
    for hit in [Hit::Back, Hit::Forward, Hit::Reload] {
        out.add(hit, button(x));
        x += 32.0;
    }
    let edge = page.right() - BUTTON * BUTTONS.len() as f32;
    let menu = button(edge - GAP - 30.0);
    let chat = button(menu.x - 32.0);
    let star = button(chat.x - 32.0);
    // Pas plus large que son texte : le reste de la barre déplace la fenêtre.
    let (start, side) = (x + 4.0, (28.0, 12.0));
    let width = (side.0 + input.address_w + side.1).min(star.x - GAP - start);
    let address = Rect {
        w: width,
        ..button(start)
    };
    out.address = address;
    out.address_text = Rect {
        x: address.x + side.0,
        w: width - side.0 - side.1,
        ..address
    };
    out.add(Hit::Address, address);
    out.add(Hit::Site, Rect { w: 28.0, ..address });
    out.add(Hit::Star, star);
    out.add(Hit::Assistant, chat);
    out.add(Hit::Menu, menu);
    // Derniers au clavier. La souris les atteint jusqu'au coin de la fenêtre.
    for (i, hit) in BUTTONS.into_iter().enumerate() {
        out.add(hit, Rect::new(edge + BUTTON * i as f32, GAP, BUTTON, BAR));
    }
    out.buttons = Rect::new(edge, 0.0, input.size.0 - edge, page.y);
}

impl Layout {
    fn add(&mut self, hit: Hit, rect: Rect) {
        self.items.push(Item {
            hit,
            rect,
            scrolls: false,
        });
    }

    /// Carte de la page, barre comprise.
    pub fn card(&self) -> Rect {
        Rect {
            h: self.bar.h + self.content.h,
            ..self.bar
        }
    }

    /// Ligne de chargement, entre la barre et la page.
    pub fn line(&self) -> Rect {
        Rect {
            y: self.bar.bottom() - 2.0,
            h: 2.0,
            ..self.bar
        }
    }

    /// Coin haut-gauche et largeur de la barre de commande, au-dessus de la page. Sur un nouvel onglet
    /// (`blank`), sa ligne de saisie recouvre exactement le champ de la page.
    pub fn command(&self, blank: bool) -> Rect {
        let page = self.content;
        if blank {
            let field = home::field(page.w, page.h);
            return Rect::new(
                page.x + field.x - menu::PAD,
                page.y + field.y + (field.h - menu::FIELD_ROW) / 2.0 - menu::PAD,
                field.w + 2.0 * menu::PAD,
                0.0,
            );
        }
        let width = (page.w - 48.0).clamp(280.0, 700.0) + 2.0 * menu::PAD;
        let y = (page.h * 0.16).max(24.0);
        Rect::new(page.x + (page.w - width) / 2.0, page.y + y, width, 0.0)
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.items
            .iter()
            .rev()
            .find(|item| item.rect.contains(x, y) && (!item.scrolls || self.list.contains(x, y)))
            .map(|item| item.hit)
    }

    /// Zone où la liste se dessine : les ombres débordent sur les côtés, et au bout de la liste
    /// quand rien n'y est caché.
    pub fn room(&self) -> Rect {
        let above = if self.scroll <= 0.0 { SPILL } else { 0.0 };
        let below = if self.scroll >= self.scroll_max { SPILL } else { 0.0 };
        let (x, w) = (self.sidebar.x, self.sidebar.w);
        Rect::new(x, self.list.y - above, w, self.list.h + above + below)
    }

    pub fn item(&self, hit: Hit) -> Option<&Item> {
        self.items.iter().find(|item| item.hit == hit)
    }

    pub fn rect(&self, hit: Hit) -> Option<Rect> {
        self.item(hit).map(|item| item.rect)
    }

    /// Place de la grille la plus proche d'une tuile glissée, donnée par son coin.
    pub fn favorite_at(&self, (x, y): (f32, f32)) -> Option<usize> {
        let far = |r: Rect| (r.x - x).hypot(r.y - y);
        (self.items.iter())
            .filter_map(|item| match item.hit {
                Hit::Favorite(index) => Some((index, far(item.rect))),
                _ => None,
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }

    /// Place d'un onglet glissé dont le milieu est à la hauteur `y`.
    pub fn drop_at(&self, state: &State, tab: TabId, y: f32) -> Place {
        let space = state.space();
        let rows: Vec<&Item> = (self.items.iter())
            .filter(|i| i.scrolls && !matches!(i.hit, Hit::CloseTab(_) | Hit::Favorite(_)))
            .collect();
        let Some(from) = rows.iter().position(|i| i.hit == Hit::Tab(tab)) else {
            return space.place(tab).unwrap_or_default();
        };
        let half = rows[from].rect.h / 2.0;
        // Une ligne change de côté quand le bord de l'onglet glissé passe son milieu.
        let passed = |at: usize, r: Rect| match at < from {
            true => r.center().1 < y - half,
            false => r.center().1 < y + half,
        };
        let above = (rows.iter().enumerate())
            .filter(|&(at, item)| at != from && passed(at, item.rect))
            .last();
        let pinned = |id: TabId| state.tab(id).is_some_and(|t| t.pinned);
        let loose = |after| Place {
            after,
            ..Place::default()
        };
        // Un groupe replié reste entier : l'onglet passe derrière.
        let within = |group: u32, first: bool, below: f32| {
            let members: Vec<TabId> = space.members(group);
            let others = members.iter().copied().filter(|&id| id != tab);
            let folded = (space.groups.iter()).any(|g| g.id == group && g.collapsed);
            if folded {
                return loose(others.last());
            }
            let order = space.order();
            let after = match above.map(|(_, item)| item.hit) {
                Some(Hit::Tab(id)) if !first => Some(id),
                _ => {
                    let start = order.iter().position(|id| members.contains(id));
                    let mut before = order[..start.unwrap_or(0)].iter().rev();
                    before.find(|&&id| id != tab).copied()
                }
            };
            // Sous le dernier membre, il sort du groupe s'il descend un peu, y reste sinon.
            let last = !first && others.last() == after;
            let slack = if members.contains(&tab) { 10.0 } else { -10.0 };
            let out = last && y > below + half + slack;
            Place {
                after,
                pinned: false,
                group: (!out).then_some(group),
            }
        };
        match above.map(|(_, item)| (item.hit, item.rect.bottom())) {
            Some((Hit::Tab(id), below)) => match state.tab(id).and_then(|t| t.group) {
                _ if pinned(id) => Place {
                    after: Some(id),
                    pinned: true,
                    group: None,
                },
                Some(group) => within(group, false, below),
                None => loose(Some(id)),
            },
            Some((Hit::Group(group), below)) => within(group, true, below),
            Some(_) => {
                let order = space.order();
                let last = order.iter().rfind(|&&id| id != tab && pinned(id));
                loose(last.copied())
            }
            None => Place {
                pinned: true,
                ..Place::default()
            },
        }
    }

    /// Bouton de fenêtre sous le point.
    pub fn caption(&self, x: f32, y: f32) -> Option<Hit> {
        let r = self.buttons;
        let index = ((x - r.x) / BUTTON) as usize;
        r.contains(x, y)
            .then(|| BUTTONS[index.min(BUTTONS.len() - 1)])
    }

    fn focus_order(&self) -> Vec<Hit> {
        let hits = self.items.iter().map(|i| i.hit);
        hits.filter(|h| h.focusable()).collect()
    }

    /// Zone qui reprend le clavier de `hit` : elle-même si elle existe encore, le bouton de la
    /// sidebar si elle vient de se fermer, sinon celle qui a pris sa place. Le dernier
    /// onglet de la liste le laisse au précédent.
    pub fn successor(&self, before: &Layout, hit: Hit) -> Option<Hit> {
        let order = self.focus_order();
        if order.contains(&hit) {
            return Some(hit);
        }
        if self.sidebar.w <= 0.0 && !order.is_empty() {
            return Some(Hit::SidebarToggle);
        }
        let at = before.focus_order().iter().position(|h| *h == hit)?;
        let tab = |h: Option<&Hit>| matches!(h, Some(Hit::Tab(_)));
        let (place, previous) = (order.get(at), order.iter().take(at).next_back());
        let last_tab = tab(Some(&hit)) && !tab(place) && tab(previous);
        if last_tab { previous } else { place }.copied()
    }

    /// Zone suivante au clavier, en boucle, dans l'ordre de lecture.
    pub fn next_focus(&self, from: Option<Hit>, back: bool) -> Option<Hit> {
        let order = self.focus_order();
        let last = order.len().checked_sub(1)?;
        let at = from.and_then(|hit| order.iter().position(|h| *h == hit));
        Some(match (at, back) {
            (None, false) => order[0],
            (None, true) => order[last],
            (Some(i), false) => order[if i == last { 0 } else { i + 1 }],
            (Some(i), true) => order[if i == 0 { last } else { i - 1 }],
        })
    }

    /// Défilement qui rend une ligne entièrement visible.
    pub fn scroll_to(&self, hit: Hit) -> f32 {
        let Some(rect) = self.item(hit).filter(|i| i.scrolls).map(|i| i.rect) else {
            return self.scroll;
        };
        let above = (self.list.y + 3.0 - rect.y).max(0.0);
        let below = (rect.bottom() - (self.list.bottom() - 3.0)).max(0.0);
        (self.scroll - above + below).clamp(0.0, self.scroll_max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_opened_by_a_page_is_scaled_centered_and_kept_on_screen() {
        let owner = Rect::new(200.0, 100.0, 2000.0, 1400.0);
        let work = Rect::new(0.0, 0.0, 3000.0, 1900.0);
        let open = |size, at| popup_window(size, at, 2.0, owner, work);
        assert_eq!(
            open((Some(500), Some(400)), (None, None)),
            Rect::new(684.0, 361.0, 1000.0, 800.0)
        );
        assert_eq!(
            open((Some(500), Some(400)), (Some(10), Some(20))),
            Rect::new(20.0, 40.0, 1000.0, 800.0)
        );
        // Ni immense, ni cachée hors de l'écran.
        for at in [(Some(-9000), Some(-9000)), (Some(9000), Some(9000))] {
            let r = open((Some(90_000), Some(90_000)), at);
            assert_eq!((r.x, r.y), (0.0, 0.0));
            assert_eq!((r.w, r.h), (2968.0, 1822.0));
            let r = open((Some(1), Some(-1)), at);
            assert_eq!((r.w, r.h), (720.0, 200.0));
            assert!(r.x >= 0.0 && r.right() + 32.0 <= 3000.0 && r.bottom() + 78.0 <= 1900.0);
        }
    }

    #[test]
    fn the_keyboard_stays_near_a_zone_that_disappears() {
        let mut state = demo();
        let size = DEFAULT_WINDOW;
        let ids: Vec<TabId> = state.space().tabs.iter().map(|t| t.id).collect();
        let (gone, next) = (Hit::Tab(ids[ids.len() - 2]), Hit::Tab(ids[ids.len() - 1]));
        let full = compute(&input(&state, size));
        assert_eq!(full.successor(&full, gone), Some(gone));
        let Hit::Tab(id) = gone else { unreachable!() };
        state.update(Event::Command(Command::CloseTab(id)));
        let shorter = compute(&input(&state, size));
        assert_eq!(shorter.successor(&full, gone), Some(next));

        // Le dernier de la liste laisse sa place au précédent, pas au bouton qui la suit.
        let (Hit::Tab(last), before) = (next, Hit::Tab(ids[ids.len() - 3])) else {
            unreachable!()
        };
        state.update(Event::Command(Command::CloseTab(last)));
        let shortest = compute(&input(&state, size));
        assert_eq!(shortest.successor(&shorter, next), Some(before));
        for _ in 0..40 {
            state.update(Event::Command(Command::NewTab));
        }
        let many = compute(&input(&state, size));
        let asleep = Hit::Tab(state.space().tabs.iter().rev().nth(5).unwrap().id);
        state.update(Event::Command(Command::CloseOthers(ids[0])));
        let few = compute(&input(&state, size));
        assert_eq!(few.successor(&many, asleep), None);

        state.sidebar = SidebarMode::Hidden;
        let hidden = compute(&input(&state, size));
        for hit in [next, Hit::SidebarToggle] {
            assert_eq!(hidden.successor(&shorter, hit), Some(Hit::SidebarToggle));
        }
    }

    use crate::app::state::{Event, SIDEBAR_DEFAULT, SidebarMode, WARM_TABS};

    fn demo() -> State {
        let mut state = State::new(WARM_TABS);
        state.seed_demo();
        let first = state.space().order()[0];
        state.update(Event::Command(Command::Activate(first)));
        state
    }

    fn input(state: &State, size: (f32, f32)) -> Input<'_> {
        let (fold, sidebar_w) = match state.sidebar {
            SidebarMode::Expanded => (0.0, state.sidebar_width),
            SidebarMode::Rail => (1.0, RAIL),
            SidebarMode::Hidden => (0.0, 0.0),
        };
        Input {
            state,
            size,
            fold,
            sidebar_w,
            chat: (0.0, 0.0),
            floating: false,
            scroll: 0.0,
            fullscreen: false,
            address_w: 80.0,
        }
    }

    #[test]
    fn the_card_holds_the_navigation_and_the_sidebar_everything_else() {
        let mut state = demo();
        let l = compute(&input(&state, DEFAULT_WINDOW));
        let at = |hit| l.rect(hit).unwrap_or_else(|| panic!("{hit:?} absent"));
        assert_eq!(l.card(), Rect::new(264.0, 8.0, 1088.0, 844.0));
        assert_eq!(l.content, Rect::new(264.0, 52.0, 1088.0, 800.0));
        // Épinglés, puis « Nouvel onglet », puis les autres.
        let ids: Vec<_> = state.space().tabs.iter().map(|t| t.id).collect();
        let (pinned, new, other) = (at(Hit::Tab(ids[0])), at(Hit::NewTab), at(Hit::Tab(ids[1])));
        assert!(pinned.bottom() < new.y && new.bottom() < other.y);

        for mode in [
            SidebarMode::Expanded,
            SidebarMode::Rail,
            SidebarMode::Hidden,
        ] {
            state.sidebar = mode;
            let l = compute(&input(&state, MIN_WINDOW));
            let line = |hit| l.rect(hit).unwrap().center().1;
            for item in l.items.iter().filter(|i| i.hit != Hit::ResizeSidebar) {
                let r = item.rect;
                if item.hit.in_sidebar() {
                    let edge = l.sidebar.right() - 6.0;
                    assert!(r.x >= PAD && r.right() <= edge, "{mode:?} {item:?}");
                } else {
                    // La barre est alignée, sans rien qui se recouvre.
                    assert_eq!(line(item.hit), LINE, "{mode:?} {item:?}");
                    let inside = |hit| hit == Hit::Site;
                    let clash = |o: &&Item| {
                        let (a, b) = (r, o.rect);
                        let across = a.x < b.right() && b.x < a.right();
                        o.hit != item.hit && !o.hit.in_sidebar() && !inside(o.hit) && across
                    };
                    if !inside(item.hit) {
                        assert_eq!(l.items.iter().find(clash), None, "{mode:?} {item:?}");
                    }
                }
            }
            assert_eq!(l.rect(Hit::SidebarToggle).unwrap().center().0, 30.0);
            assert_eq!(l.rect(Hit::Close).unwrap().right(), MIN_WINDOW.0 - GAP);
        }
    }

    #[test]
    fn a_folding_sidebar_keeps_its_icons_in_their_column() {
        let mut state = demo();
        let first = Hit::Tab(state.space().tabs[0].id);
        for fold in [0.0, 0.5, 1.0] {
            state.sidebar = SidebarMode::Rail;
            let l = compute(&Input {
                fold,
                sidebar_w: folded(state.sidebar_width, fold),
                ..input(&state, DEFAULT_WINDOW)
            });
            for hit in [first, Hit::NewTab] {
                let r = l.rect(hit).unwrap();
                assert_eq!(r.x + CELL / 2.0, 30.0, "{hit:?} {fold}");
                assert!((r.right() - (l.sidebar.right() - PAD)).abs() < 1e-3);
            }
            assert_eq!(l.rect(Hit::History).unwrap().center().0, 30.0);
        }
        // Repliée, elle garde ses favoris : une case chacun, avant les onglets.
        let l = compute(&input(&state, DEFAULT_WINDOW));
        let tiles: Vec<Rect> = (0..state.space().favorites.len())
            .map(|index| l.rect(Hit::Favorite(index)).unwrap())
            .collect();
        assert!(!tiles.is_empty() && tiles.iter().all(|r| r.center().0 == 30.0));
        assert!(tiles.windows(2).all(|pair| pair[0].bottom() < pair[1].y));
        assert!(tiles.last().unwrap().bottom() < l.rect(first).unwrap().y);
    }

    #[test]
    fn a_floating_sidebar_covers_the_page_without_moving_it() {
        let mut state = demo();
        state.sidebar = SidebarMode::Hidden;
        let rest = compute(&input(&state, MIN_WINDOW));
        let over = compute(&Input {
            floating: true,
            ..input(&state, MIN_WINDOW)
        });
        assert_eq!(rest.content, over.content);
        assert_eq!(rest.rect(Hit::Back), over.rect(Hit::Back));
        for item in over.items.iter().filter(|i| i.hit.in_sidebar()) {
            let (x, y) = item.rect.center();
            assert!(item.scrolls || over.sidebar.contains(x, y), "{item:?}");
        }
        assert!(over.rect(Hit::Space).is_some() && rest.rect(Hit::Space).is_none());
    }

    #[test]
    fn nothing_overlaps_at_the_minimum_size_and_long_lists_scroll() {
        let mut state = demo();
        for i in 0..40 {
            state.update(Event::Command(Command::OpenInNewTab(format!(
                "https://s{i}.fr/"
            ))));
        }
        state.sidebar_width = 320.0;
        let mut inp = input(&state, MIN_WINDOW);
        let l = compute(&inp);
        assert!(l.scroll_max > 0.0);
        assert!(l.list.h > 100.0 && l.list.bottom() <= l.rect(Hit::History).unwrap().y);

        // Une ligne sortie de la zone visible n'est pas cliquable.
        let last = Hit::Tab(state.space().tabs.last().unwrap().id);
        let hidden = l.rect(last).unwrap().center();
        assert_ne!(l.hit(hidden.0, hidden.1), Some(last));
        inp.scroll = l.scroll_to(last);
        let l = compute(&inp);
        let visible = l.rect(last).unwrap().center();
        assert_eq!(l.hit(visible.0, visible.1), Some(last));
        // Un plein écran ne fait pas perdre la position de la liste.
        inp.fullscreen = true;
        assert_eq!(compute(&inp).scroll, inp.scroll);
    }

    #[test]
    fn hit_testing_prefers_the_innermost_zone() {
        let state = demo();
        let l = compute(&input(&state, DEFAULT_WINDOW));
        let id = *state.space().order().last().unwrap();
        let close = l.rect(Hit::CloseTab(id)).unwrap().center();
        assert_eq!(l.hit(close.0, close.1), Some(Hit::CloseTab(id)));
        let star = l.rect(Hit::Star).unwrap().center();
        assert_eq!(l.hit(star.0, star.1), Some(Hit::Star));
        assert_eq!(l.hit(700.0, 500.0), None);
        // Jusqu'au coin de l'écran quand la fenêtre est agrandie.
        assert_eq!(l.caption(1359.0, 0.0), Some(Hit::Close));
        assert_eq!(l.caption(1300.0, 31.0), Some(Hit::Maximize));
        assert_eq!(l.caption(1214.0, 0.0), Some(Hit::Minimize));
        assert_eq!(l.caption(1213.0, 0.0), None);
        assert_eq!(l.caption(1359.0, 52.0), None);
        let first = l.next_focus(None, false).unwrap();
        assert_eq!(first, Hit::SidebarToggle);
        assert_eq!(l.next_focus(Some(first), true), Some(Hit::Close));
        assert_eq!(l.next_focus(Some(Hit::Star), false), Some(Hit::Assistant));
        assert_eq!(l.next_focus(Some(Hit::Assistant), false), Some(Hit::Menu));
    }

    #[test]
    fn the_assistant_takes_its_room_from_the_page_and_nothing_else() {
        let mut state = demo();
        for (mode, wide) in [
            (SidebarMode::Expanded, 320.0),
            (SidebarMode::Expanded, SIDEBAR_DEFAULT),
            (SidebarMode::Rail, SIDEBAR_DEFAULT),
            (SidebarMode::Hidden, SIDEBAR_DEFAULT),
        ] {
            (state.sidebar, state.sidebar_width) = (mode, wide);
            for size in [MIN_WINDOW, DEFAULT_WINDOW] {
                let closed = compute(&input(&state, size));
                let room = chat_room(closed.content.w);
                let at = |open| {
                    compute(&Input {
                        chat: (room, open),
                        ..input(&state, size)
                    })
                };
                let open = at(1.0);
                // La barre et les boutons de Windows ne bougent pas.
                assert_eq!((open.card(), &open.items), (closed.card(), &closed.items));
                assert_eq!(open.rect(Hit::Close).unwrap().right(), size.0 - GAP);
                let (page, chat) = (open.content, open.chat);
                assert!(
                    page.w >= 340.0 && chat.w >= 280.0,
                    "{mode:?} {page:?} {chat:?}"
                );
                assert_eq!(page.right() + GAP, chat.x);
                assert_eq!(chat.right() + GAP, closed.content.right());
                assert_eq!(chat.y, open.bar.bottom() + GAP);
                assert_eq!(chat.bottom() + GAP, closed.content.bottom());
                // En chemin, seul le bord de la page se déplace.
                let half = at(0.5);
                assert_eq!((half.chat, half.content.w), (chat, page.w + room / 2.0));
            }
        }
        let wide = chat_room(1088.0);
        assert_eq!(wide, 372.0 + 2.0 * GAP);
        // Un écran minuscule : chacun sa moitié, jamais rien de nul ni de négatif.
        assert_eq!(chat_room(368.0), 184.0);
        let full = compute(&Input {
            chat: (wide, 1.0),
            fullscreen: true,
            ..input(&state, DEFAULT_WINDOW)
        });
        assert_eq!((full.chat.w, full.content), (0.0, full.window));
    }

    #[test]
    fn a_dragged_tab_lands_where_its_row_shows_it() {
        let mut state = State::new(2);
        state.seed_demo();
        let drop = |state: &State, tab, y| {
            let layout = compute(&input(state, (1360.0, 860.0)));
            layout.drop_at(state, tab, y)
        };
        let middle = |state: &State, hit| {
            let layout = compute(&input(state, (1360.0, 860.0)));
            layout.rect(hit).unwrap().center().1
        };
        let order = state.space().order();
        // Sans bouger, un onglet garde sa place.
        for &tab in &order {
            let y = middle(&state, Hit::Tab(tab));
            assert_eq!(
                Some(drop(&state, tab, y)),
                state.space().place(tab),
                "{tab}"
            );
        }
        let group = state.space().groups[0].id;
        let members = state.space().members(group);
        let last = *order.last().unwrap();
        // Sur l'en-tête du groupe : premier membre ; tout en haut : épinglé.
        let y = middle(&state, Hit::Tab(members[0]));
        assert_eq!(drop(&state, last, y).group, Some(group));
        assert!(drop(&state, last, 0.0).pinned);
        // Le dernier membre sort du groupe quand il descend un peu.
        let end = *members.last().unwrap();
        let y = middle(&state, Hit::Tab(end));
        assert_eq!(drop(&state, end, y + 5.0).group, Some(group));
        assert_eq!(drop(&state, end, y + 14.0).group, None);
    }
}

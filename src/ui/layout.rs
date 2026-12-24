//! Géométrie de la coque en DIP (ADR-019) : une surface continue où la page flotte. Une seule
//! liste de zones sert au dessin, au test de clic et au parcours clavier.

use crate::app::state::{Command, ListRow, Place, SidebarMode, State, TabId, VISIBLE_FAVORITES};
use crate::navigation::Page;

/// Hauteur commune de l'en-tête de sidebar et de la bande du haut.
pub const BAR: f32 = 44.0;
/// Barre de titre de Windows 11 au-dessus de la page, et largeur de chacun de ses boutons.
const TITLE: f32 = 32.0;
const BUTTON: f32 = 46.0;
pub const RAIL: f32 = 72.0;
/// Marge autour de la page flottante et dans la sidebar.
pub const GAP: f32 = 8.0;
pub const PAGE_RADIUS: f32 = 12.0;
/// Marge entre les onglets épinglés et « Nouvel onglet ».
pub const DIVIDER: f32 = 13.0;
/// Côté vertical d'un favori, et écart entre deux.
const TILE: f32 = 46.0;
const TILE_GAP: f32 = 6.0;
/// Largeur d'une pastille d'espace.
const DOT: f32 = 16.0;
/// Boutons de fenêtre, dans l'ordre de Windows.
const BUTTONS: [Hit; 3] = [Hit::Minimize, Hit::Maximize, Hit::Close];
const TOOLS: [Hit; 3] = [Hit::History, Hit::Downloads, Hit::Settings];
pub const MIN_WINDOW: (f32, f32) = (980.0, 640.0);
pub const DEFAULT_WINDOW: (f32, f32) = (1360.0, 860.0);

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
    ResizeSidebar,
    ShowSidebar,
    Back,
    Forward,
    Reload,
    Address,
    /// Icône de sécurité, au début de l'adresse.
    Site,
    Star,
    Menu,
    Minimize,
    Maximize,
    Close,
}

impl Hit {
    /// Atteignable avec Tab ou les flèches.
    pub fn focusable(self) -> bool {
        !matches!(self, Hit::CloseTab(_) | Hit::ResizeSidebar)
    }

    /// Bouton de fenêtre.
    pub fn window_button(self) -> bool {
        BUTTONS.contains(&self)
    }

    /// Action d'un clic ou de la touche Entrée.
    pub fn command(self) -> Option<Command> {
        Some(match self {
            Hit::Space => Command::OpenSpaceMenu,
            Hit::SidebarToggle | Hit::ShowSidebar => Command::CycleSidebar,
            Hit::SpaceDot(index) => Command::SelectSpace(index),
            Hit::Favorite(index) => Command::OpenFavorite(index),
            Hit::AddTab | Hit::NewTab => Command::NewTab,
            Hit::Group(id) => Command::ToggleGroup(id),
            Hit::Tab(id) => Command::Activate(id),
            Hit::CloseTab(id) => Command::CloseTab(id),
            Hit::History => Command::OpenPage(Page::History),
            Hit::Downloads => Command::OpenPage(Page::Downloads),
            Hit::Settings => Command::OpenPage(Page::Settings),
            Hit::Back => Command::Back,
            Hit::Forward => Command::Forward,
            Hit::Reload => Command::ReloadOrStop,
            Hit::Address => Command::FocusAddress,
            Hit::Site => Command::OpenSiteMenu,
            Hit::Star => Command::ToggleFavorite,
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
    /// Contenu de sidebar réellement posé (décalé pendant un masquage).
    pub mode: Option<SidebarMode>,
    /// Navigation et adresse, à redessiner quand la page change d'état.
    pub bar: Rect,
    /// Carte flottante de la page.
    pub content: Rect,
    /// Rayon de cette carte ; nul en plein écran.
    pub radius: f32,
    /// Les trois boutons de fenêtre, dans le coin haut-droit.
    pub buttons: Rect,
    pub address: Rect,
    /// Texte de l'adresse, entre l'icône de sécurité et les actions de droite.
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
    /// Contenu de sidebar à poser ; diffère de `state.sidebar` pendant un masquage.
    pub mode: SidebarMode,
    /// Largeur visible, animée.
    pub sidebar_w: f32,
    /// Part visible de la bande du haut, 0–1, animée.
    pub strip: f32,
    pub scroll: f32,
    pub fullscreen: bool,
    /// La sidebar masquée est revenue le temps d'un survol.
    pub peek: bool,
}

/// Carte de la page pour cette largeur de sidebar et cette part de bande.
pub fn page((width, height): (f32, f32), sidebar_w: f32, strip: f32) -> Rect {
    let (left, top) = (sidebar_w.max(GAP), TITLE + (BAR - TITLE) * strip);
    let (w, h) = (width - left - GAP, height - top - GAP);
    Rect::new(left, top, w.max(0.0), h.max(0.0))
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
    let side = input.sidebar_w;
    let mut out = Layout {
        window,
        sidebar: Rect::new(0.0, 0.0, side, height),
        content: page(input.size, side, input.strip),
        radius: PAGE_RADIUS,
        scroll,
        ..Layout::default()
    };
    if side > 0.0 {
        out.mode = Some(input.mode);
        match input.mode {
            SidebarMode::Rail => rail(input, &mut out),
            _ => expanded(input, &mut out),
        }
    }
    if input.state.sidebar != SidebarMode::Expanded {
        strip(input, &mut out);
    }
    // Collés au coin, de la hauteur de la bande, et derniers au clavier.
    let (x, h) = (buttons_left(width), out.content.y);
    for (i, hit) in BUTTONS.into_iter().enumerate() {
        out.add(hit, Rect::new(x + BUTTON * i as f32, 0.0, BUTTON, h));
    }
    out.buttons = Rect::new(x, 0.0, width - x, h);
    out
}

fn buttons_left(width: f32) -> f32 {
    width - BUTTON * BUTTONS.len() as f32
}

fn expanded(input: &Input, out: &mut Layout) {
    let full = input.state.sidebar_width;
    // Pendant un masquage, le panneau glisse vers la gauche sans se recomposer.
    let x0 = (input.sidebar_w - full).min(0.0);
    let (left, width) = (x0 + GAP, full - 2.0 * GAP);
    let right = left + width;
    let (height, state) = (input.size.1, input.state);

    // Masquée ou revenue au survol, elle laisse son bouton à la bande, à la même place.
    if state.sidebar != SidebarMode::Hidden {
        out.add(Hit::SidebarToggle, Rect::new(left, 8.0, 28.0, 28.0));
    }
    // En se masquant, la sidebar a déjà cédé la navigation et l'adresse à la bande du haut.
    if state.sidebar == SidebarMode::Expanded {
        for (i, hit) in [Hit::Back, Hit::Forward, Hit::Reload]
            .into_iter()
            .enumerate()
        {
            let x = right - 88.0 + 30.0 * i as f32;
            out.add(hit, Rect::new(x, 8.0, 28.0, 28.0));
        }
        pill(out, Rect::new(left, BAR, width, 36.0));
        out.bar = Rect::new(0.0, 0.0, full, BAR + 36.0);
    }

    // Revenue au survol, elle n'a pas l'adresse : ses favoris prennent la place.
    let mut y = BAR + if input.peek { GAP / 2.0 } else { 36.0 + GAP };
    let count = state.space().favorites.len().min(VISIBLE_FAVORITES);
    let column = (width - 3.0 * TILE_GAP) / 4.0;
    out.favorites = Rect::new(left, y, width, TILE);
    for index in 0..count {
        let (col, row) = ((index % 4) as f32, (index / 4) as f32);
        let x = left + col * (column + TILE_GAP);
        let cell = Rect::new(x, y + row * (TILE + TILE_GAP), column, TILE);
        out.add(Hit::Favorite(index), cell);
    }
    // Sans favori, une ligne d'aide occupe la place d'une rangée.
    y += count.div_ceil(4).max(1) as f32 * (TILE + TILE_GAP) + 6.0;
    out.add(Hit::Space, Rect::new(left, y, width, 30.0));
    y += 34.0;

    let foot = height - GAP - 32.0;
    list(input, out, Rect::new(left, y, width, foot - y - 6.0));
    for (i, hit) in TOOLS.into_iter().enumerate() {
        out.add(hit, Rect::new(left + 32.0 * i as f32, foot, 32.0, 32.0));
    }
    // Une pastille par espace, au milieu de la place qui reste ; le menu les donne tous.
    let (from, to) = (left + 96.0, right - 32.0);
    let dots = state.spaces.len().min(((to - from) / DOT) as usize);
    if dots > 1 {
        let start = (from + to - dots as f32 * DOT) / 2.0;
        for index in 0..dots {
            let x = start + index as f32 * DOT;
            out.add(Hit::SpaceDot(index), Rect::new(x, foot + 4.0, DOT, 24.0));
        }
    }
    out.add(Hit::AddTab, Rect::new(right - 32.0, foot, 32.0, 32.0));
    // La poignée ne couvre pas l'en-tête, réservé au déplacement de la fenêtre.
    if x0 == 0.0 && input.sidebar_w >= full && !input.peek {
        let handle = Rect::new(full - 5.0, BAR, 5.0, height - BAR);
        out.add(Hit::ResizeSidebar, handle);
    }
}

fn rail(input: &Input, out: &mut Layout) {
    let x0 = (input.sidebar_w - RAIL).min(0.0);
    let button = |y: f32| Rect::new(x0 + (RAIL - 36.0) / 2.0, y, 36.0, 36.0);
    out.add(Hit::SidebarToggle, button((BAR - 36.0) / 2.0));
    out.add(Hit::Space, button(BAR));
    let (y, foot) = (BAR + 44.0, input.size.1 - GAP - 116.0);
    let area = Rect::new(x0 + (RAIL - 44.0) / 2.0, y, 44.0, foot - y - 8.0);
    list(input, out, area);
    for (i, hit) in TOOLS.into_iter().enumerate() {
        out.add(hit, button(foot + 40.0 * i as f32));
    }
}

/// Onglets défilants : épinglés, « Nouvel onglet », puis les autres.
fn list(input: &Input, out: &mut Layout, area: Rect) {
    let state = input.state;
    let rail = input.mode == SidebarMode::Rail;
    let (tab_h, gap) = if rail { (44.0, 4.0) } else { (36.0, 2.0) };
    let mut rows: Vec<(Hit, Rect)> = Vec::new();
    let mut at = 0.0;
    let new_tab = |rows: &mut Vec<(Hit, Rect)>, at: &mut f32| {
        // Le filet qui la sépare des épinglés est dessiné dans cette marge.
        *at += if rows.is_empty() { 0.0 } else { DIVIDER };
        rows.push((Hit::NewTab, Rect::new(area.x, *at, area.w, 36.0)));
        *at += 36.0 + gap;
    };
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
                rows.push((Hit::Group(id), Rect::new(area.x, at, area.w, 32.0)));
                at += 32.0 + gap;
            }
            ListRow::Tab(id) => {
                let grouped = !rail && !pinned && tab.is_some_and(|t| t.group.is_some());
                let indent = if grouped { 12.0 } else { 0.0 };
                let r = Rect::new(area.x + indent, at, area.w - indent, tab_h);
                rows.push((Hit::Tab(id), r));
                if !pinned && !rail {
                    let cross = Rect::new(r.right() - 30.0, at + 6.0, 24.0, 24.0);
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

/// Bande au-dessus de la page, quand la sidebar n'a pas la place de la navigation.
fn strip(input: &Input, out: &mut Layout) {
    let y = (input.strip - 1.0) * BAR;
    let mut x = input.sidebar_w + GAP;
    if input.state.sidebar == SidebarMode::Hidden {
        out.add(Hit::ShowSidebar, Rect::new(GAP, 8.0, 28.0, 28.0));
        x = x.max(GAP + 30.0);
    }
    for hit in [Hit::Back, Hit::Forward, Hit::Reload] {
        out.add(hit, Rect::new(x, y + 8.0, 28.0, 28.0));
        x += 30.0;
    }
    let (from, to) = (x + GAP, buttons_left(input.size.0) - GAP);
    let width = (to - from).clamp(80.0, 640.0);
    let start = from + (to - from - width) / 2.0;
    pill(out, Rect::new(start, y + 6.0, width, 32.0));
    out.bar = Rect::new(0.0, 0.0, input.size.0, BAR);
}

/// Adresse, étoile et menu dans une même pastille.
fn pill(out: &mut Layout, r: Rect) {
    let y = r.y + (r.h - 26.0) / 2.0;
    let menu = Rect::new(r.right() - 5.0 - 26.0, y, 26.0, 26.0);
    let star = Rect {
        x: menu.x - 26.0,
        ..menu
    };
    out.add(Hit::Address, r);
    out.add(Hit::Site, Rect::new(r.x + 4.0, y, 26.0, 26.0));
    out.add(Hit::Star, star);
    out.add(Hit::Menu, menu);
    out.address = r;
    out.address_text = Rect::new(r.x + 32.0, r.y, star.x - 4.0 - r.x - 32.0, r.h);
}

impl Layout {
    fn add(&mut self, hit: Hit, rect: Rect) {
        self.items.push(Item {
            hit,
            rect,
            scrolls: false,
        });
    }

    /// Ligne de chargement, au bas de la pastille d'adresse.
    pub fn line(&self) -> Rect {
        let r = self.address;
        Rect::new(r.x + 12.0, r.bottom() - 3.0, r.w - 24.0, 2.0)
    }

    /// Coin haut-gauche et largeur de la barre de commande, au-dessus de la page.
    pub fn command(&self) -> Rect {
        let page = self.content;
        let width = (page.w - 48.0).clamp(280.0, 660.0);
        let y = page.y + (page.h * 0.16).max(24.0);
        Rect::new(page.x + (page.w - width) / 2.0, y, width, 0.0)
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.items
            .iter()
            .rev()
            .find(|item| item.rect.contains(x, y) && (!item.scrolls || self.list.contains(x, y)))
            .map(|item| item.hit)
    }

    pub fn rect(&self, hit: Hit) -> Option<Rect> {
        self.items
            .iter()
            .find(|item| item.hit == hit)
            .map(|item| item.rect)
    }

    /// Place d'un onglet glissé dont le milieu est à la hauteur `y`.
    pub fn drop_at(&self, state: &State, tab: TabId, y: f32) -> Place {
        let space = state.space();
        let rows: Vec<&Item> = (self.items.iter())
            .filter(|i| i.scrolls && !matches!(i.hit, Hit::CloseTab(_)))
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
        BUTTONS.get(index).copied().filter(|_| r.contains(x, y))
    }

    fn focus_order(&self) -> Vec<Hit> {
        let hits = self.items.iter().map(|i| i.hit);
        hits.filter(|h| h.focusable()).collect()
    }

    /// Zone qui reprend le clavier de `hit` : elle-même si elle existe encore, le bouton qui
    /// rouvre la sidebar si elle vient de se fermer, sinon celle qui a pris sa place. Le dernier
    /// onglet de la liste le laisse au précédent.
    pub fn successor(&self, before: &Layout, hit: Hit) -> Option<Hit> {
        let order = self.focus_order();
        let twin = match hit {
            Hit::ShowSidebar => Hit::SidebarToggle,
            _ => Hit::ShowSidebar,
        };
        if let Some(found) = [hit, twin].into_iter().find(|h| order.contains(h)) {
            return Some(found);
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
        let Some(rect) = self
            .items
            .iter()
            .find(|i| i.hit == hit && i.scrolls)
            .map(|i| i.rect)
        else {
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
            assert_eq!(hidden.successor(&shorter, hit), Some(Hit::ShowSidebar));
        }
        assert_eq!(
            shorter.successor(&hidden, Hit::ShowSidebar),
            Some(Hit::SidebarToggle)
        );
    }

    use crate::app::state::{Event, WARM_TABS};

    fn demo() -> State {
        let mut state = State::new(WARM_TABS);
        state.seed_demo();
        state.update(Event::Command(Command::ActivateIndex(1)));
        state
    }

    fn input(state: &State, size: (f32, f32)) -> Input<'_> {
        let sidebar_w = match state.sidebar {
            SidebarMode::Expanded => state.sidebar_width,
            SidebarMode::Rail => RAIL,
            SidebarMode::Hidden => 0.0,
        };
        Input {
            state,
            size,
            mode: state.sidebar,
            sidebar_w,
            strip: f32::from(state.sidebar != SidebarMode::Expanded),
            scroll: 0.0,
            fullscreen: false,
            peek: false,
        }
    }

    #[test]
    fn the_page_floats_and_the_sidebar_holds_everything_else() {
        let state = demo();
        let l = compute(&input(&state, DEFAULT_WINDOW));
        let at = |hit| l.rect(hit).unwrap_or_else(|| panic!("{hit:?} absent"));
        assert_eq!(l.content, Rect::new(264.0, 32.0, 1088.0, 820.0));
        assert_eq!(at(Hit::Address), Rect::new(8.0, 44.0, 248.0, 36.0));
        assert_eq!(at(Hit::Reload).right(), 256.0);
        assert_eq!(at(Hit::Favorite(0)), Rect::new(8.0, 88.0, 57.5, 46.0));
        assert_eq!(at(Hit::Favorite(4)).y, 140.0);
        assert_eq!(at(Hit::Settings).bottom(), 852.0);
        // Épinglés, puis « Nouvel onglet », puis les autres.
        let ids: Vec<_> = state.space().tabs.iter().map(|t| t.id).collect();
        let (pinned, new, other) = (at(Hit::Tab(ids[0])), at(Hit::NewTab), at(Hit::Tab(ids[1])));
        assert!(pinned.bottom() < new.y && new.bottom() < other.y);
        // Les boutons de Windows : collés au coin, au ras de la page.
        assert_eq!(at(Hit::Minimize), Rect::new(1222.0, 0.0, 46.0, 32.0));
        assert_eq!(at(Hit::Close), Rect::new(1314.0, 0.0, 46.0, 32.0));
        // Tout le reste tient dans la sidebar, sans recouvrir la page.
        let others = |i: &&Item| i.hit != Hit::ResizeSidebar && !i.hit.window_button();
        for item in l.items.iter().filter(others) {
            assert!(item.rect.x >= 6.0 && item.rect.right() <= 256.0, "{item:?}");
        }
    }

    #[test]
    fn without_a_full_sidebar_a_strip_holds_the_navigation() {
        let mut state = demo();
        for (mode, left) in [(SidebarMode::Rail, RAIL), (SidebarMode::Hidden, GAP)] {
            state.sidebar = mode;
            let l = compute(&input(&state, MIN_WINDOW));
            assert_eq!((l.content.x, l.content.y), (left, BAR));
            assert!(l.address.w >= 280.0 && l.address.bottom() <= BAR);
            let back = l.rect(Hit::Back).unwrap();
            assert!(back.x >= left && back.right() < l.address.x);
            assert!(l.address.right() <= l.buttons.x && l.buttons.h == BAR);
            let first = Hit::Tab(state.space().tabs[0].id);
            assert_eq!(l.rect(first).is_some(), mode == SidebarMode::Rail);
            assert_eq!(
                l.rect(Hit::ShowSidebar).is_some(),
                mode == SidebarMode::Hidden
            );
        }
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
        let id = state.active_id().unwrap();
        let close = l.rect(Hit::CloseTab(id)).unwrap().center();
        assert_eq!(l.hit(close.0, close.1), Some(Hit::CloseTab(id)));
        let star = l.rect(Hit::Star).unwrap().center();
        assert_eq!(l.hit(star.0, star.1), Some(Hit::Star));
        assert_eq!(l.hit(700.0, 500.0), None);
        assert_eq!(l.caption(1359.0, 0.0), Some(Hit::Close));
        assert_eq!(l.caption(1300.0, 31.0), Some(Hit::Maximize));
        assert_eq!(l.caption(1222.0, 0.0), Some(Hit::Minimize));
        assert_eq!(l.caption(1221.0, 0.0), None);
        assert_eq!(l.caption(1359.0, 32.0), None);
        let first = l.next_focus(None, false).unwrap();
        assert_eq!(first, Hit::SidebarToggle);
        assert_eq!(l.next_focus(Some(first), true), Some(Hit::Close));
        assert_eq!(l.next_focus(Some(Hit::Star), false), Some(Hit::Menu));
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

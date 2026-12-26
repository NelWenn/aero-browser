//! Gestes de la souris : glisser un onglet ou un favori, faire flotter la sidebar du mode immersif.

use super::*;

/// Mouvement qui distingue un glisser d'un clic, en DIP.
const DRAG_START: f32 = 5.0;
/// Bord de la liste qui la fait défiler, et sa vitesse par battement, en DIP.
const SCROLL_EDGE: f32 = 20.0;
const SCROLL_STEP: f32 = 6.0;
const SCROLL_BEAT: u32 = 15;
/// Pendant que la sidebar flotte : intervalle entre deux regards à la souris, et temps passé
/// hors d'elle avant qu'elle reparte (ms).
const PEEK_BEAT: u32 = 50;
const PEEK_LEAVE: f64 = 200.0;

/// Onglet ou favori sous le bouton enfoncé.
#[derive(Clone, Copy)]
pub(super) struct Grip {
    hit: Hit,
    from: (f32, f32),
    /// Du coin de la zone au pointeur.
    within: (f32, f32),
    /// Place de l'onglet dans la liste : il la retrouve s'il part vers les favoris.
    home: Option<Place>,
}

pub(super) fn grip(app: &App, hit: Hit, at: (i32, i32)) {
    let w = &app.window;
    let from = w.dip(at);
    let home = match hit {
        Hit::Tab(tab) => app.state.borrow().space().place(tab),
        _ => None,
    };
    // Repliée, la sidebar n'a pas de grille où déplacer un favori.
    let fixed = matches!(hit, Hit::Favorite(_)) && w.layout.borrow().favorites.w <= 0.0;
    let zone = w.layout.borrow().rect(hit).filter(|_| !fixed);
    w.grip.set(zone.map(|r| Grip {
        hit,
        from,
        within: (from.0 - r.x, from.1 - r.y),
        home,
    }));
}

/// Déplace ce que la souris tient. Faux si elle ne tient rien.
pub(super) fn drag(app: &App, at: (i32, i32)) -> bool {
    let w = &app.window;
    let Some(grip) = w.grip.get() else {
        return false;
    };
    let (x, y) = w.dip(at);
    let started = {
        let view = w.view.borrow();
        view.drag.is_some() || view.held.is_some() || view.adding.is_some()
    };
    if !started {
        if (x - grip.from.0).hypot(y - grip.from.1) < DRAG_START {
            return true;
        }
        press(app, None);
    }
    match grip.hit {
        Hit::Tab(tab) => {
            if !started {
                // SAFETY: minuterie de cette fenêtre, arrêtée par `release`.
                unsafe { SetTimer(w.hwnd, TIMER_DRAG, SCROLL_BEAT, None) };
            }
            drag_tab(app, tab, grip, (x, y));
        }
        Hit::Favorite(index) => {
            drag_favorite(app, index, (x - grip.within.0, y - grip.within.1));
        }
        _ => {}
    }
    true
}

fn drag_tab(app: &App, tab: TabId, grip: Grip, (x, y): (f32, f32)) {
    let w = &app.window;
    let (row, over, list, favorites) = {
        let layout = w.layout.borrow();
        let row = layout.rect(Hit::Tab(tab));
        (row, layout.hit(x, y), layout.list, layout.favorites)
    };
    let Some(row) = row else {
        // Fermé par sa page, ou l'espace affiché a changé.
        release(app);
        return;
    };
    let top = (y - grip.within.1).min(list.bottom() - row.h).max(list.y);
    let adding = favorites.contains(x, y);
    let was = {
        let mut view = w.view.borrow_mut();
        let was = view.adding.take().is_some();
        if adding {
            // Sa ligne retourne à sa place, une tuile prend le relais sous la souris.
            view.drop_tab(Some(row.y), w.time());
            view.adding = Some((tab, (x, y)));
        } else {
            view.drag = Some((tab, top));
        }
        was
    };
    if adding || was {
        w.invalidate(favorites);
        w.animate();
    }
    // Au-dessus d'une pastille ou des favoris, l'onglet vise cet endroit et garde sa place ici.
    // Repliée, la sidebar n'a pas de grille où le lâcher : il se range en tête de liste.
    let grid = favorites.w > 0.0;
    let aim = over.filter(|hit| match hit {
        Hit::Favorite(_) => grid,
        hit => matches!(hit, Hit::SpaceDot(_)),
    });
    hover(app, aim);
    let (place, now) = {
        let state = app.state.borrow();
        let now = state.space().place(tab);
        let place = match aim {
            _ if adding => grip.home,
            Some(_) => now,
            None => Some((w.layout.borrow()).drop_at(&state, tab, top + row.h / 2.0)),
        };
        (place, now)
    };
    if let Some(place) = place.filter(|_| place != now) {
        controller::command(Command::PlaceTab(tab, place));
    }
    w.invalidate(list);
}

/// Déplace un favori dans la grille : les autres s'écartent aussitôt.
fn drag_favorite(app: &App, index: usize, (x, y): (f32, f32)) {
    let w = &app.window;
    let held = w.view.borrow().held.as_ref().map(|(url, _)| url.clone());
    let Some(url) = held.or_else(|| favorite_url(app, index)) else {
        return;
    };
    let at = (app.state.borrow().space().favorites.iter()).position(|f| f.url == url);
    let (grid, tile) = {
        let layout = w.layout.borrow();
        let tile = at.and_then(|at| layout.rect(Hit::Favorite(at)));
        (layout.favorites, tile)
    };
    let Some(tile) = tile else {
        release(app);
        return;
    };
    let corner = (
        x.min(grid.right() - tile.w).max(grid.x),
        y.min(grid.bottom() - tile.h).max(grid.y),
    );
    let to = w.layout.borrow().favorite_at(corner);
    w.view.borrow_mut().held = Some((url.clone(), corner));
    hover(app, None);
    if let Some(to) = to.filter(|_| to != at) {
        controller::command(Command::MoveFavorite(url, to));
    }
    w.invalidate(grid);
}

/// Fait défiler la liste quand l'onglet tenu approche de ses bords.
pub(super) fn drag_scroll(app: &App) {
    let w = &app.window;
    let at = w.pointer();
    let y = w.dip(at).1;
    let next = {
        let layout = w.layout.borrow();
        let step = if y < layout.list.y + SCROLL_EDGE {
            -SCROLL_STEP
        } else if y > layout.list.bottom() - SCROLL_EDGE {
            SCROLL_STEP
        } else {
            0.0
        };
        let next = (layout.scroll + step).clamp(0.0, layout.scroll_max);
        (next != layout.scroll).then_some(next)
    };
    if let Some(scroll) = next {
        w.view.borrow_mut().wheel(scroll, true, w.time());
        relayout(app);
        drag(app, at);
        w.animate();
    }
}

/// Lâche ce que la souris tient. Vrai si cela avait bougé : ce n'est donc pas un clic.
pub(super) fn release(app: &App) -> bool {
    let w = &app.window;
    // SAFETY: minuterie de cette fenêtre ; absente, l'appel est sans effet.
    unsafe { KillTimer(w.hwnd, TIMER_DRAG) };
    if w.grip.take().is_none() {
        return false;
    }
    let (list, favorites) = {
        let layout = w.layout.borrow();
        (layout.list, layout.favorites)
    };
    if w.view.borrow().held.is_some() {
        w.view.borrow_mut().drop_tile(&w.layout.borrow(), w.time());
        w.animate();
        w.invalidate(favorites);
        return true;
    }
    let over = w.view.borrow().hover;
    let adding = w.view.borrow_mut().adding.take();
    if let Some((tab, _)) = adding {
        w.invalidate(favorites);
        // À côté des tuiles, il prend la dernière place.
        let to = match over {
            Some(Hit::Favorite(index)) => index,
            _ => usize::MAX,
        };
        controller::command(Command::DropFavorite(tab, to));
        return true;
    }
    let Some((tab, _)) = w.view.borrow().drag else {
        return false;
    };
    let row = w.layout.borrow().rect(Hit::Tab(tab));
    w.view.borrow_mut().drop_tab(row.map(|r| r.y), w.time());
    w.animate();
    w.invalidate(list);
    if let Some(Hit::SpaceDot(index)) = over {
        if index != app.state.borrow().current {
            controller::command(Command::MoveToSpace(tab, index));
        }
    }
    true
}

/// La souris atteint le bord gauche en mode immersif : la sidebar vient aussitôt.
pub(super) fn reach_edge(app: &App, at: (i32, i32)) {
    if at_edge(app, at) {
        peek(app);
    }
}

fn at_edge(app: &App, at: (i32, i32)) -> bool {
    let w = &app.window;
    let hidden = app.state.borrow().sidebar == SidebarMode::Hidden;
    let ((x, y), view, layout) = (w.dip(at), w.view.borrow(), w.layout.borrow());
    let (page, window) = (layout.content, layout.window);
    let inside = y >= page.y && y < window.h && x >= 0.0 && x < page.x;
    hidden && inside && !view.peek && !view.fullscreen && !view.panel_moving()
}

/// Fait flotter la sidebar, ou la renvoie quand la souris l'a quittée.
pub(super) fn peek(app: &App) {
    let w = &app.window;
    let (at, time) = (w.pointer(), w.time());
    let open = w.view.borrow().peek;
    let next = if open {
        let (x, y) = w.dip(at);
        let reach = w.layout.borrow().sidebar;
        let near = reach.inset(-layout::GAP, -layout::GAP).contains(x, y);
        // Un menu, un nom en cours de saisie ou un onglet tenu la gardent ouverte.
        let held = w.menu.borrow().is_some() || w.grip.get().is_some();
        let view = w.view.borrow();
        let used = [view.pressed, view.focus].into_iter().flatten();
        if near || held || used.into_iter().any(Hit::in_sidebar) {
            w.near.set(time);
        }
        !view.fullscreen && time - w.near.get() < PEEK_LEAVE
    } else {
        at_edge(app, at)
    };
    if next {
        // SAFETY: minuterie de cette fenêtre.
        unsafe { SetTimer(w.hwnd, TIMER_PEEK, PEEK_BEAT, None) };
    } else {
        // SAFETY: idem.
        unsafe { KillTimer(w.hwnd, TIMER_PEEK) };
    }
    if next != open {
        w.near.set(time);
        float::prepare(app);
        w.view.borrow_mut().start_peek(next, time);
        // Hors de la fenêtre avant d'être montrée, puis dessinée avant de glisser.
        float::pose(app);
        relayout(app);
        float::invalidate(w, None);
        float::update(app);
        w.animate();
    }
}

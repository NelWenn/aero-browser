//! Gestes de la souris : glisser un onglet, faire flotter la sidebar du mode immersif.

use super::*;

/// Mouvement qui distingue un onglet glissé d'un clic, en DIP.
const DRAG_START: f32 = 5.0;
/// Bord de la liste qui la fait défiler, et sa vitesse par battement, en DIP.
const SCROLL_EDGE: f32 = 20.0;
const SCROLL_STEP: f32 = 6.0;
const SCROLL_BEAT: u32 = 15;
/// Pendant que la sidebar flotte : intervalle entre deux regards à la souris, et temps passé
/// hors d'elle avant qu'elle reparte (ms).
const PEEK_BEAT: u32 = 50;
const PEEK_LEAVE: f64 = 200.0;

/// Onglet sous le bouton enfoncé.
#[derive(Clone, Copy)]
pub(super) struct Grip {
    tab: TabId,
    from: (f32, f32),
    /// Du haut de la ligne au pointeur.
    within: f32,
}

pub(super) fn grip(app: &App, tab: TabId, at: (i32, i32)) {
    let w = &app.window;
    let from = w.dip(at);
    let row = w.layout.borrow().rect(Hit::Tab(tab));
    w.grip.set(row.map(|r| Grip {
        tab,
        from,
        within: from.1 - r.y,
    }));
}

/// Déplace l'onglet tenu. Faux si la souris n'en tient pas.
pub(super) fn drag(app: &App, at: (i32, i32)) -> bool {
    let w = &app.window;
    let Some(Grip { tab, from, within }) = w.grip.get() else {
        return false;
    };
    let (x, y) = w.dip(at);
    if w.view.borrow().drag.is_none() {
        if (x - from.0).hypot(y - from.1) < DRAG_START {
            return true;
        }
        press(app, None);
        // SAFETY: minuterie de cette fenêtre, arrêtée par `drop_tab`.
        unsafe { SetTimer(w.hwnd, TIMER_DRAG, SCROLL_BEAT, None) };
    }
    let (row, over, list) = {
        let layout = w.layout.borrow();
        let over = layout.hit(x, y);
        (layout.rect(Hit::Tab(tab)), over, layout.list)
    };
    let Some(row) = row else {
        // Fermé par sa page, ou l'espace affiché a changé.
        drop_tab(app);
        return true;
    };
    let top = (y - within).min(list.bottom() - row.h).max(list.y);
    w.view.borrow_mut().drag = Some((tab, top));
    // Au-dessus d'une pastille, l'onglet vise cet espace et garde sa place ici.
    let dot = over.filter(|hit| matches!(hit, Hit::SpaceDot(_)));
    hover(app, dot);
    if dot.is_none() {
        let (place, now) = {
            let state = app.state.borrow();
            let place = (w.layout.borrow()).drop_at(&state, tab, top + row.h / 2.0);
            (place, state.space().place(tab))
        };
        if Some(place) != now {
            controller::command(Command::PlaceTab(tab, place));
        }
    }
    w.invalidate(list);
    true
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
        w.view.borrow_mut().wheel(scroll, now());
        relayout(app);
        drag(app, at);
        w.animate();
    }
}

/// Lâche l'onglet tenu. Vrai s'il avait bougé : ce n'est donc pas un clic.
pub(super) fn drop_tab(app: &App) -> bool {
    let w = &app.window;
    // SAFETY: minuterie de cette fenêtre ; absente, l'appel est sans effet.
    unsafe { KillTimer(w.hwnd, TIMER_DRAG) };
    let dragged = w.view.borrow().drag;
    let Some((tab, _)) = dragged.filter(|_| w.grip.take().is_some()) else {
        return false;
    };
    let row = w.layout.borrow().rect(Hit::Tab(tab));
    w.view.borrow_mut().drop_tab(row.map(|r| r.y), now());
    w.animate();
    let (list, over) = (w.layout.borrow().list, w.view.borrow().hover);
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
    let (at, time) = (w.pointer(), now());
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

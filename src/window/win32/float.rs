//! Sidebar flottante du mode immersif (ADR-025) : une fenêtre superposée, posée devant la page,
//! que Windows compose avec son opacité. Elle glisse sans être redessinée et la page ne bouge pas.
//! Une fenêtre enfant serait plus simple, mais Windows découpe la page autour d'elle.
//!
//! Elle partage la géométrie de la fenêtre principale, qui reçoit ses messages de souris.

use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, GetUpdateRect, MapWindowPoints};

use super::*;

const CLASS: &str = "AeroFloat";
/// Place laissée à l'ombre, en DIP.
const SHADE: f32 = 20.0;

pub struct Float {
    pub(super) hwnd: HWND,
    screen: RefCell<Option<Screen>>,
}

impl Float {
    fn new(owner: HWND) -> Option<Self> {
        let class = wide(CLASS);
        // SAFETY: classe enregistrée une fois (les suivantes échouent sans effet) ; fenêtre créée
        // masquée, détruite par `Drop` ou avec sa propriétaire.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(ptr::null());
            RegisterClassW(&WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: Some(float_proc),
                hInstance: instance,
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                lpszClassName: class.as_ptr(),
                ..Default::default()
            });
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                ptr::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                owner,
                ptr::null_mut(),
                instance,
                ptr::null(),
            )
        };
        (!hwnd.is_null()).then(|| Self {
            hwnd,
            screen: RefCell::new(None),
        })
    }
}

impl Drop for Float {
    fn drop(&mut self) {
        // SAFETY: fenêtre créée par `new` ; déjà détruite avec sa propriétaire, l'appel échoue.
        unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Partie de la fenêtre couverte, sous la barre, en DIP.
fn area(layout: &Layout) -> Rect {
    let top = layout.content.y;
    Rect::new(
        0.0,
        top,
        layout.sidebar.right() + SHADE,
        layout.window.h - top,
    )
}

fn current(app: &App) -> Option<Rc<Float>> {
    app.window.float.borrow().clone()
}

/// Fenêtre d'AERO sous ce point client.
pub(super) fn under(app: &App, at: (i32, i32)) -> HWND {
    let w = &app.window;
    let (x, y) = w.dip(at);
    let layout = w.layout.borrow();
    let over = layout.floating && layout.sidebar.contains(x, y);
    match current(app) {
        Some(float) if over => float.hwnd,
        _ => w.hwnd,
    }
}

/// Tient la fenêtre prête en mode immersif : le premier survol ne doit rien attendre. La rend
/// dans les autres modes.
pub(super) fn prepare(app: &App) {
    let w = &app.window;
    let wanted = app.state.borrow().sidebar == SidebarMode::Hidden;
    if wanted == w.float.borrow().is_some() || w.view.borrow().panel_moving() {
        return;
    }
    let float = if wanted { Float::new(w.hwnd) } else { None };
    // La précédente se détruit ici, hors de l'emprunt.
    let _before = w.float.replace(float.map(Rc::new));
}

/// Pose la fenêtre à sa place, devant la page.
pub(super) fn follow(app: &App) {
    let w = &app.window;
    let r = {
        let layout = w.layout.borrow();
        if !layout.floating {
            return;
        }
        w.px(area(&layout))
    };
    if let Some(float) = current(app) {
        let mut at = POINT {
            x: r.left,
            y: r.top,
        };
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER;
        // SAFETY: fenêtres vivantes, thread UI, structure valide.
        unsafe {
            ClientToScreen(w.hwnd, &mut at);
            // Au premier plan en arrivant seulement : un menu ouvert ensuite reste devant.
            let order = match IsWindowVisible(float.hwnd) {
                0 => 0,
                _ => SWP_NOZORDER,
            };
            SetWindowPos(
                float.hwnd,
                HWND_TOP,
                at.x,
                at.y,
                r.right - r.left,
                r.bottom - r.top,
                flags | order,
            )
        };
    }
}

/// Donne à l'image sa position et son opacité du moment ; la masque une fois partie.
pub(super) fn pose(app: &App) {
    let w = &app.window;
    let Some(float) = current(app) else { return };
    show_loading(app, &float.screen, true);
    let ((out, opacity), open) = {
        let view = w.view.borrow();
        (view.floating(w.time()), view.peek)
    };
    let (width, _) = client_size(float.hwnd);
    let posed = match &*float.screen.borrow() {
        Some(screen) => screen.pose(-out * width as f32, opacity),
        None => Ok(()),
    };
    if let Err(error) = posed {
        log_warn!("float_pose_failed", code = error.code().0);
    }
    if !open && (out >= 1.0 || opacity <= 0.0) {
        // SAFETY: fenêtre vivante ; déjà masquée, l'appel est sans effet.
        unsafe { ShowWindow(float.hwnd, SW_HIDE) };
    }
}

/// Redessine la zone `r` de la fenêtre principale, en DIP.
pub(super) fn invalidate(app: &MainWindow, r: Option<Rect>) {
    let Some(float) = app.float.borrow().clone() else {
        return;
    };
    let top = app.layout.borrow().content.y;
    let area = r.map(|r| app.px(Rect { y: r.y - top, ..r }));
    let area = area.as_ref().map_or(ptr::null(), ptr::from_ref);
    // SAFETY: fenêtre vivante, rectangle valide ou nul.
    unsafe { InvalidateRect(float.hwnd, area, 0) };
}

/// Dessine tout de suite ce qui a changé.
pub(super) fn update(app: &App) {
    if let Some(float) = current(app) {
        // SAFETY: fenêtre vivante.
        unsafe { UpdateWindow(float.hwnd) };
    }
}

fn paint(app: &App, float: &Float) {
    let _span = span("float");
    let (mut ps, mut zone) = (PAINTSTRUCT::default(), RECT::default());
    // SAFETY: structures valides, `BeginPaint` et `EndPaint` appariés. Sans surface GDI,
    // `rcPaint` est toujours vide : la zone se lit avant.
    unsafe {
        GetUpdateRect(float.hwnd, &mut zone, 0);
        BeginPaint(float.hwnd, &mut ps);
        EndPaint(float.hwnd, &ps);
    }
    let w = &app.window;
    let floating = w.layout.borrow().floating;
    // Repartie, elle garde sa dernière image jusqu'à sa sortie.
    if !floating {
        return;
    }
    let top = w.layout.borrow().content.y;
    draw(
        app,
        float.hwnd,
        &float.screen,
        &zone,
        |hwnd, size| match &*w.screen.borrow() {
            Some(main) => main.beside(hwnd, size),
            None => Screen::new(&w.gfx, hwnd, size, false),
        },
        |c, scene, dirty| {
            let dirty = Rect {
                y: dirty.y + top,
                ..dirty
            };
            c.shifted(0.0, -top, |c| shell::paint_floating(c, scene, dirty));
        },
    );
    pose(app);
}

unsafe extern "system" fn float_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_ERASEBKGND {
        return 1;
    }
    let answer = controller::app().and_then(|app| answer(&app, hwnd, msg, wparam, lparam));
    // SAFETY: traitement par défaut avec les arguments reçus.
    answer.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) })
}

fn answer(app: &App, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    let (x, y) = point(lparam);
    let mut at = POINT { x, y };
    match msg {
        WM_PAINT => {
            let float = current(app).filter(|f| f.hwnd == hwnd)?;
            paint(app, &float);
            Some(0)
        }
        WM_NCHITTEST => {
            // SAFETY: structure valide.
            unsafe { ScreenToClient(app.window.hwnd, &mut at) };
            // L'ombre laisse la souris à la page.
            let over = under(app, (at.x, at.y)) == hwnd;
            Some(if over {
                HTCLIENT as LRESULT
            } else {
                HTTRANSPARENT as LRESULT
            })
        }
        // Un clic active la fenêtre principale, jamais celle-ci.
        WM_MOUSEACTIVATE => {
            // SAFETY: fenêtre vivante, thread UI.
            unsafe { SetForegroundWindow(app.window.hwnd) };
            Some(MA_NOACTIVATE as LRESULT)
        }
        // La molette est déjà en coordonnées d'écran.
        WM_MOUSELEAVE | WM_MOUSEWHEEL => handle(app, msg, wparam, lparam),
        WM_MOUSEFIRST..=WM_MOUSELAST => {
            // SAFETY: fenêtres vivantes, un seul point.
            unsafe { MapWindowPoints(hwnd, app.window.hwnd, &mut at, 1) };
            let moved = u32::from(at.y as i16 as u16) << 16 | u32::from(at.x as i16 as u16);
            handle(app, msg, wparam, moved as LPARAM)
        }
        _ => None,
    }
}

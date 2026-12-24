//! Prototypes C/D — barre de titre personnalisée Win32/D2D (déplacement,
//! redimensionnement, Snap Layouts, double-clic, Alt+Espace, multi-écrans, DPI)
//! et popover flottant possédé (position, z-ordre au-dessus de CEF, focus,
//! fermeture au clic extérieur, repositionnement avec la fenêtre propriétaire).
//!
//! Variante `--native-titlebar` : barre de titre native pour comparaison et
//! repli. Les tests sont exécutés avec de vraies entrées clavier/souris
//! (`SendInput`, `SetCursorPos`) injectées par un thread ouvrier ; les résultats
//! sont consignés dans un rapport JSON.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use cef::wrapper::message_router::BrowserSideCallback;
use cef::*;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateRoundRectRgn, EndPaint, EnumDisplayMonitors,
    GetMonitorInfoW, InvalidateRect, MonitorFromWindow, ScreenToClient, SetWindowRgn,
    UpdateWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SendInput, SetFocus, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, VK_DOWN, VK_ESCAPE, VK_MENU, VK_RETURN,
    VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetForegroundWindow,
    GetWindowRect, IsWindowVisible, IsZoomed, PostMessageW, SendMessageW, SetCursorPos,
    SetForegroundWindow, SetWindowPos, ShowWindow,
    WindowFromPoint, HWND_TOP, SC_KEYMENU, SC_MAXIMIZE, SC_RESTORE, SM_CXPADDEDBORDER, SM_CXSIZE,
    SM_CXSIZEFRAME, SM_CYCAPTION, SM_CYSIZE, SM_CYSIZEFRAME, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
    SW_SHOWNOACTIVATE, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_ENTERMENULOOP, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSEMOVE,
    WM_NCLBUTTONDBLCLK, WM_PAINT, WM_SIZE, WM_SYSCOMMAND, WM_SYSKEYDOWN, NCCALCSIZE_PARAMS, WS_CLIPCHILDREN, WS_EX_APPWINDOW,
    WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_SYSMENU,
    WS_THICKFRAME, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTCLOSE, HTLEFT,
    HTMAXBUTTON, HTMINBUTTON, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, MINMAXINFO, WM_MOVE, WM_WINDOWPOSCHANGED,
};
use crate::cef_common::{
    self, parse_aero_url, register_window_class, ModeHooks, Options, ProtoClient, Shared,
};
use crate::d2d_win::{light, rect, rgb, Align, Family, WinGfx};
use crate::util::{self, default_local_dir, write_file, Json};

const MAIN_CLASS: &str = "AeroStep0Shell";
const POP_CLASS: &str = "AeroStep0Popover";
const WM_APP_CLOSE_CEF: u32 = WM_APP + 1;
const HEADER_DIP: f32 = 44.0;
const CAPTION_BTN_W_DIP: f32 = 46.0;
const CAPTION_BTN_H_DIP: f32 = 32.0;
const SETTINGS_BTN_DIP: f32 = 36.0;
const POP_W_DIP: f32 = 300.0;
const POP_H_DIP: f32 = 264.0;
const POP_ITEM_TOP_DIP: f32 = 54.0;
const POP_ITEM_H_DIP: f32 = 36.0;

const MENU_ITEMS: [(&str, &str); 5] = [
    ("Nouvel onglet", "plus"),
    ("Rechercher", "search"),
    ("Paramètres", "settings"),
    ("Copier l'adresse", "copy"),
    ("Fermer le menu", "x"),
];

#[inline]
fn lo_word(v: usize) -> u16 {
    (v & 0xFFFF) as u16
}
#[inline]
fn hi_word(v: usize) -> u16 {
    ((v >> 16) & 0xFFFF) as u16
}
#[inline]
fn lparam_xy(lparam: isize) -> (i32, i32) {
    let lo = (lparam & 0xFFFF) as u16 as i16 as i32;
    let hi = ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32;
    (lo, hi)
}
#[inline]
fn make_xy_lparam(x: i32, y: i32) -> isize {
    (((y & 0xFFFF) << 16) | (x & 0xFFFF)) as isize
}

fn dip(px_dip: f32, dpi: u32) -> i32 {
    (px_dip * dpi as f32 / 96.0).round() as i32
}

#[derive(Clone, Debug)]
struct Layout {
    dpi: u32,
    custom: bool,
    dpi_override: Option<u32>,
    maximized: bool,
    win_x: i32,
    win_y: i32,
    win_w: i32,
    win_h: i32,
    client_w: i32,
    client_h: i32,
    client_ox: i32,
    client_oy: i32,
    header_px: i32,
    settings: [i32; 4], // client px
    min_btn: [i32; 4],
    max_btn: [i32; 4],
    close_btn: [i32; 4],
    drag: [i32; 4], // client px
    popover: Option<[i32; 4]>,
}

fn client_rect_screen(hwnd: HWND, r: [i32; 4]) -> [i32; 4] {
    let mut p = POINT { x: 0, y: 0 };
    unsafe {
        ClientToScreen(hwnd, &mut p);
    }
    [p.x + r[0], p.y + r[1], p.x + r[2], p.y + r[3]]
}

struct ShellInner {
    shared: Option<Arc<Shared>>,
    custom: bool,
    hwnd: HWND,
    popover: HWND,
    browser: Option<Browser>,
    child: HWND,
    hinst: windows_sys::Win32::Foundation::HINSTANCE,
    dpi: u32,
    dpi_override: Option<u32>,
    active: bool,
    hover_btn: &'static str,
    popover_open: bool,
    popover_hover: i32,
    popover_focus: i32,
    popover_selected: String,
    last_popover_autoclose: Option<Instant>,
    alt_space_seen: bool,
    menu_loop_count: u32,
    page_ready: bool,
    page_status: String,
    events: Vec<String>,
    tests: Vec<Json>,
    closing: bool,
    finished: bool,
    created_at: Instant,
    window_created_ms: f64,
    first_paint_ms: Option<f64>,
    hold_ms: u64,
    out_path: Option<PathBuf>,
    worker_started: bool,
    worker_done: bool,
    snap_hover: bool,
    popover_open_count: u32,
    settings_click_guard: Option<Instant>,
    dpi_synthetic_events: u32,
}

pub struct ShellState {
    inner: Mutex<ShellInner>,
}

// SAFETY: les handles Win32 (HWND) stockés dans l'état sont des valeurs de
// processus valides sur tous les threads ; les mutations d'interface passent
// par le thread UI sous verrou, le thread ouvrier ne fait que lire l'état et
// injecter des entrées souris/clavier via SendInput.
unsafe impl Send for ShellState {}
unsafe impl Sync for ShellState {}

static SHELL: OnceLock<Arc<ShellState>> = OnceLock::new();

thread_local! {
    static MAIN_GFX: RefCell<Option<WinGfx>> = const { RefCell::new(None) };
    static POP_GFX: RefCell<Option<WinGfx>> = const { RefCell::new(None) };
}

impl ShellInner {
    fn log(&mut self, ev: impl AsRef<str>) {
        if self.events.len() < 500 {
            let ms = self.created_at.elapsed().as_millis();
            self.events.push(format!("{ms} {}", ev.as_ref()));
        }
    }
}

impl ShellState {
    fn new(custom: bool, hold_ms: u64, out_path: Option<PathBuf>, hinst: windows_sys::Win32::Foundation::HINSTANCE) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(ShellInner {
                shared: None,
                custom,
                hwnd: ptr::null_mut(),
                popover: ptr::null_mut(),
                browser: None,
                child: ptr::null_mut(),
                hinst,
                dpi: 96,
                dpi_override: None,
                active: true,
                hover_btn: "",
                popover_open: false,
                popover_hover: -1,
                popover_focus: 0,
                popover_selected: String::new(),
                last_popover_autoclose: None,
                alt_space_seen: false,
                menu_loop_count: 0,
                page_ready: false,
                page_status: "en attente".to_string(),
                events: Vec::new(),
                tests: Vec::new(),
                closing: false,
                finished: false,
                created_at: Instant::now(),
                window_created_ms: 0.0,
                first_paint_ms: None,
                hold_ms,
                out_path,
                worker_started: false,
                worker_done: false,
                snap_hover: false,
                popover_open_count: 0,
                settings_click_guard: None,
                dpi_synthetic_events: 0,
            }),
        })
    }

    fn log(&self, ev: &str) {
        if let Ok(mut st) = self.inner.lock() {
            st.log(ev);
        }
    }

    fn push_test(&self, name: &str, pass: bool, detail: impl Into<String>) {
        let detail = detail.into();
        self.log(&format!("test {name} pass={pass} {detail}"));
        if let Ok(mut st) = self.inner.lock() {
            st.tests.push(
                Json::obj()
                    .set("name", name)
                    .set("pass", pass)
                    .set("detail", detail),
            );
        }
    }

    fn layout(&self) -> Layout {
        let st = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        compute_layout(&st)
    }
}

fn compute_layout(st: &ShellInner) -> Layout {
    let hwnd = st.hwnd;
    let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut cr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        GetWindowRect(hwnd, &mut wr);
        GetClientRect(hwnd, &mut cr);
    }
    let mut origin = POINT { x: 0, y: 0 };
    unsafe {
        ClientToScreen(hwnd, &mut origin);
    }
    let dpi = st.dpi_override.unwrap_or(st.dpi).max(48);
    let cw = (cr.right - cr.left).max(1);
    let ch = (cr.bottom - cr.top).max(1);
    let header_px = if st.custom { dip(HEADER_DIP, dpi) } else { 0 };
    let bw = dip(CAPTION_BTN_W_DIP, dpi);
    let bh = dip(CAPTION_BTN_H_DIP, dpi);
    let close_btn = if st.custom { [cw - bw, 0, cw, bh] } else { [0; 4] };
    let max_btn = if st.custom { [cw - 2 * bw, 0, cw - bw, bh] } else { [0; 4] };
    let min_btn = if st.custom { [cw - 3 * bw, 0, cw - 2 * bw, bh] } else { [0; 4] };
    let sb = dip(SETTINGS_BTN_DIP, dpi);
    let settings = if st.custom {
        let x1 = cw - 3 * bw - dip(4.0, dpi);
        [x1 - sb, dip(4.0, dpi), x1, dip(4.0, dpi) + sb]
    } else {
        [0; 4]
    };
    let drag = [cw / 2 - dip(120.0, dpi), dip(6.0, dpi), cw / 2 - dip(40.0, dpi), (header_px - dip(6.0, dpi)).max(dip(10.0, dpi))];
    let popover = if !st.popover.is_null() && st.popover_open && unsafe { IsWindowVisible(st.popover) } != 0 {
        let mut pr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe {
            GetWindowRect(st.popover, &mut pr);
        }
        Some([pr.left, pr.top, pr.right, pr.bottom])
    } else {
        None
    };
    Layout {
        dpi,
        custom: st.custom,
        dpi_override: st.dpi_override,
        maximized: unsafe { IsZoomed(hwnd) } != 0,
        win_x: wr.left,
        win_y: wr.top,
        win_w: wr.right - wr.left,
        win_h: wr.bottom - wr.top,
        client_w: cw,
        client_h: ch,
        client_ox: origin.x,
        client_oy: origin.y,
        header_px,
        settings,
        min_btn,
        max_btn,
        close_btn,
        drag,
        popover,
    }
}

fn work_area(hwnd: HWND) -> RECT {
    let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        rcMonitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        rcWork: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        dwFlags: 0,
    };
    unsafe {
        GetMonitorInfoW(mon, &mut mi);
    }
    mi.rcWork
}

// ---------------------------------------------------------------------------
// Hooks CEF du mode shell.
// ---------------------------------------------------------------------------

static SHELL_HOOKS: OnceLock<Arc<ShellHooks>> = OnceLock::new();

pub struct ShellHooks {
    state: Arc<ShellState>,
}

pub fn make_hooks() -> Arc<dyn ModeHooks> {
    let opts = Options::from_args();
    let custom = !opts.native_titlebar;
    let hinst = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(ptr::null())
    };
    let state = ShellState::new(custom, opts.hold_ms, opts.out.clone(), hinst);
    // Le hinstance réel est nécessaire pour CreateWindowExW ; récupéré ici sur le thread UI.
    let hooks = Arc::new(ShellHooks {
        state: Arc::clone(&state),
    });
    let _ = SHELL.set(Arc::clone(&state));
    let _ = SHELL_HOOKS.set(Arc::clone(&hooks));
    hooks
}

fn state() -> Option<Arc<ShellState>> {
    SHELL.get().cloned()
}

fn st_hwnd(st: &Arc<ShellState>) -> HWND {
    st.inner.lock().map(|g| g.hwnd).unwrap_or(ptr::null_mut())
}

fn place_cef_raw(hwnd: HWND, child: HWND, custom: bool, dpi: u32) {
    if child.is_null() || hwnd.is_null() {
        return;
    }
    let mut cr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        GetClientRect(hwnd, &mut cr);
    }
    let cw = (cr.right - cr.left).max(1);
    let ch = (cr.bottom - cr.top).max(1);
    let header = if custom { dip(HEADER_DIP, dpi) } else { 0 };
    // Marge de redimensionnement : le bord reste à la fenêtre principale pour
    // que WM_NCHITTEST retourne HTLEFT/HTRIGHT/HTBOTTOM/etc. (l'enfant CEF
    // couvrirait sinon toute la zone client).
    let border = if custom { dip(6.0, dpi).max(4) } else { 0 };
    let h = (ch - header - border).max(1);
    unsafe {
        SetWindowPos(
            child,
            ptr::null_mut(),
            border,
            header,
            (cw - 2 * border).max(1),
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

fn popover_target_size(dpi: u32) -> (i32, i32) {
    (dip(POP_W_DIP, dpi), dip(POP_H_DIP, dpi))
}

/// Calcule la position du popover sous le bouton Paramètres, ancrée à droite,
/// puis la borne à la zone de travail de l'écran courant.
fn popover_position(l: &Layout, hwnd: HWND, pw: i32, ph: i32) -> (i32, i32) {
    let work = work_area(hwnd);
    let (ax, ay) = if l.custom {
        let s = client_rect_screen(hwnd, l.settings);
        (s[2] - pw + dip(4.0, l.dpi), l.client_oy + l.header_px + dip(2.0, l.dpi))
    } else {
        (l.client_ox + l.client_w - pw - dip(8.0, l.dpi), l.client_oy + dip(8.0, l.dpi))
    };
    let x = ax.clamp(work.left + 4, (work.right - pw - 4).max(work.left + 4));
    let y = ay.clamp(work.top + 4, (work.bottom - ph - 4).max(work.top + 4));
    (x, y)
}

fn reposition_popover_if_open() {
    let Some(st) = state() else { return };
    let (hwnd_pop, open, x, y, pw, ph, dpi) = {
        let Ok(g) = st.inner.lock() else { return };
        if !g.popover_open || g.popover.is_null() {
            return;
        }
        let l = compute_layout(&g);
        let dpi = l.dpi;
        let (pw, ph) = popover_target_size(dpi);
        let (x, y) = popover_position(&l, g.hwnd, pw, ph);
        (g.popover, g.popover_open, x, y, pw, ph, dpi)
    };
    let _ = (open, dpi);
    unsafe {
        SetWindowPos(
            hwnd_pop,
            HWND_TOP,
            x,
            y,
            pw,
            ph,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

fn open_popover(trigger: &str) {
    let Some(st) = state() else { return };
    let (pop, hwnd, pw, ph, x, y, dpi) = {
        let Ok(mut g) = st.inner.lock() else { return };
        if g.popover.is_null() || g.hwnd.is_null() || g.popover_open {
            return;
        }
        let l = compute_layout(&g);
        let dpi = l.dpi;
        let (pw, ph) = popover_target_size(dpi);
        let (x, y) = popover_position(&l, g.hwnd, pw, ph);
        g.popover_open = true;
        g.popover_focus = 0;
        g.popover_hover = -1;
        g.popover_open_count += 1;
        let _ = trigger;
        g.log(format!("popover_open trigger={} pos={},{} size={}x{}", trigger, x, y, pw, ph));
        (g.popover, g.hwnd, pw, ph, x, y, dpi)
    };
    let _ = dpi;
    unsafe {
        // Coins arrondis natifs (SetWindowRgn) : la fenêtre popup est sans cadre.
        let scale = dpi as f32 / 96.0;
        let radius = (10.0 * scale) as i32;
        let rgn = CreateRoundRectRgn(0, 0, pw + 1, ph + 1, radius * 2, radius * 2);
        SetWindowRgn(pop, rgn, 1);
        SetWindowPos(pop, HWND_TOP, x, y, pw, ph, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        ShowWindow(pop, SW_SHOWNOACTIVATE);
        SetForegroundWindow(pop);
        SetFocus(pop);
        InvalidateRect(pop, ptr::null(), 0);
        UpdateWindow(pop);
        InvalidateRect(hwnd, ptr::null(), 0);
    }
}

fn close_popover(reason: &str, return_focus: bool) {
    let Some(st) = state() else { return };
    let (pop, hwnd) = {
        let Ok(mut g) = st.inner.lock() else { return };
        if !g.popover_open {
            return;
        }
        g.popover_open = false;
        g.popover_hover = -1;
        g.log(format!("popover_close reason={reason}"));
        (g.popover, g.hwnd)
    };
    if !pop.is_null() {
        unsafe {
            ShowWindow(pop, 0 /* SW_HIDE */);
        }
    }
    if return_focus && !hwnd.is_null() {
        unsafe {
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
        }
    }
    if !hwnd.is_null() {
        unsafe {
            InvalidateRect(hwnd, ptr::null(), 0);
        }
    }
}

fn pick_menu_item(st: &mut ShellInner, item_idx: usize) {
    let (name, _) = MENU_ITEMS[item_idx.min(MENU_ITEMS.len() - 1)];
    st.popover_selected = name.to_string();
    st.log(format!("popover_select item={name} index={item_idx}"));
}

fn popover_item_at(client_x: i32, client_y: i32, dpi: u32) -> Option<usize> {
    let scale = dpi as f32 / 96.0;
    if scale <= 0.0 {
        return None;
    }
    let x_dip = client_x as f32 / scale;
    let y_dip = client_y as f32 / scale;
    let w_dip = POP_W_DIP;
    if x_dip < 8.0 || x_dip > w_dip - 8.0 {
        return None;
    }
    for i in 0..MENU_ITEMS.len() {
        let top = POP_ITEM_TOP_DIP + i as f32 * POP_ITEM_H_DIP;
        if y_dip >= top && y_dip < top + (POP_ITEM_H_DIP - 4.0) {
            return Some(i);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Rendu Direct2D de la barre de titre et du popover.
// ---------------------------------------------------------------------------

fn paint_main(hwnd: HWND) {
    let Some(st) = state() else { return };
    let (inner_ok, dpi, custom, active, hover_btn, popover_open, maximized, settings_btn) = {
        let Ok(g) = st.inner.lock() else { return };
        let l = compute_layout(&g);
        (
            true,
            l.dpi,
            g.custom,
            g.active,
            g.hover_btn,
            g.popover_open,
            l.maximized,
            l.settings,
        )
    };
    if !inner_ok {
        return;
    }
    let mut ps = PAINTSTRUCT {
        hdc: ptr::null_mut(),
        fErase: 0,
        rcPaint: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        fRestore: 0,
        fIncUpdate: 0,
        rgbReserved: [0; 32],
    };
    unsafe {
        BeginPaint(hwnd, &mut ps);
    }
    let (cw, ch) = cef_common::window_client_size(hwnd);
    let res = MAIN_GFX.with(|cell| -> Result<(), String> {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(WinGfx::new()?);
        }
        let g = slot.as_mut().unwrap();
        if !g.is_attached() {
            g.attach(hwnd, cw as u32, ch as u32, dpi)?;
        } else {
            let _ = g.resize(cw as u32, ch as u32);
        }
        g.set_dpi(dpi);
        g.begin_draw()?;
        let scale = dpi as f32 / 96.0;
        let w_dip = cw as f32 / scale;
        let draw_res = (|| -> Result<(), String> {
            g.clear(rgb(light::CONTENT))?;
            if !custom {
                return Ok(());
            }
            let h_dip = HEADER_DIP.min(cw as f32);
            g.fill_rect(&rect(0.0, 0.0, w_dip, h_dip), rgb(light::CHROME))?;
            // Filet inférieur de la barre de titre.
            g.fill_rect(&rect(0.0, h_dip - 1.0, w_dip, h_dip), rgb(light::BORDER_SUBTLE))?;

            // Bouton panneau (décoratif, zone de glissement).
            g.draw_icon("panel-left", 13.0, 13.0, 18.0, rgb(light::TEXT_PRIMARY))?;
            g.text(
                &rect(40.0, 12.0, 88.0, 32.0),
                "AERO",
                14.0,
                600,
                rgb(light::TEXT_PRIMARY),
                Align::Left,
                Family::Display,
                false,
            )?;
            let icon_color = if active { light::TEXT_PRIMARY } else { light::TEXT_TERTIARY };
            g.draw_icon("arrow-left", 94.0, 13.0, 18.0, rgb(icon_color))?;
            g.draw_icon("arrow-right", 128.0, 13.0, 18.0, rgb(icon_color))?;
            g.draw_icon("refresh-cw", 162.0, 13.0, 18.0, rgb(light::TEXT_SECONDARY))?;
            g.draw_icon("plus", 198.0, 13.0, 18.0, rgb(light::TEXT_SECONDARY))?;

            let cap_left_dip = (CAPTION_BTN_W_DIP * 3.0) + 4.0 + SETTINGS_BTN_DIP + 4.0;
            let addr_x = 230.0;
            let addr_right = (w_dip - cap_left_dip - 8.0).max(addr_x + 80.0);
            if addr_right > addr_x + 40.0 {
                let r = rect(addr_x, 7.0, addr_right, 37.0);
                g.fill_round_rect(&r, 10.0, rgb(light::SUNKEN))?;
                g.draw_icon("search", addr_x + 11.0, 15.0, 14.0, rgb(light::TEXT_TERTIARY))?;
                g.text(
                    &rect(addr_x + 32.0, 14.0, addr_right - 12.0, 34.0),
                    "aero://newtab",
                    12.5,
                    400,
                    rgb(light::TEXT_SECONDARY),
                    Align::Left,
                    Family::Text,
                    false,
                )?;
            }

            // Bouton Paramètres (zone client interactive).
            let sb = [
                settings_btn[0] as f32 / scale,
                settings_btn[1] as f32 / scale,
                settings_btn[2] as f32 / scale,
                settings_btn[3] as f32 / scale,
            ];
            if hover_btn == "settings" || popover_open {
                g.fill_round_rect(&rect(sb[0], sb[1], sb[2], sb[3]), 8.0, rgb(light::ACCENT_SUBTLE))?;
            }
            let s_col = if hover_btn == "settings" || popover_open {
                light::ACCENT
            } else {
                icon_color
            };
            g.draw_icon("settings", sb[0] + 9.0, sb[1] + 9.0, 18.0, rgb(s_col))?;

            // Boutons de légende personnalisés (HTMINBUTTON / HTMAXBUTTON / HTCLOSE).
            let draw_cap = |g: &mut WinGfx, name: &str, icon: &str, x0_dip: f32| -> Result<(), String> {
                let bw = CAPTION_BTN_W_DIP;
                let bh = CAPTION_BTN_H_DIP;
                let is_hot = hover_btn == name;
                if is_hot {
                    let bg = if name == "close" {
                        if active { 0xC42B1C } else { 0xE7E4DD }
                    } else if !active {
                        0xE7E4DD
                    } else {
                        light::SUNKEN
                    };
                    g.fill_rect(&rect(x0_dip, 0.0, x0_dip + bw, bh), rgb(bg))?;
                }
                let fg = if is_hot && name == "close" && active {
                    0xFFFFFF
                } else if !active {
                    light::TEXT_TERTIARY
                } else {
                    light::TEXT_PRIMARY
                };
                let ix = x0_dip + (bw - 16.0) / 2.0;
                let iy = (bh - 16.0) / 2.0;
                g.draw_icon(icon, ix, iy, 16.0, rgb(fg))?;
                Ok(())
            };
            let close_x = w_dip - CAPTION_BTN_W_DIP;
            let max_x = w_dip - 2.0 * CAPTION_BTN_W_DIP;
            let min_x = w_dip - 3.0 * CAPTION_BTN_W_DIP;
            draw_cap(g, "min", "minus", min_x)?;
            draw_cap(g, "max", if maximized { "copy" } else { "square" }, max_x)?;
            draw_cap(g, "close", "x", close_x)?;
            Ok(())
        })();
        let end = g.end_draw();
        match (draw_res, end) {
            (Err(e), _) => Err(e),
            (Ok(()), Err(e)) => Err(e),
            (Ok(()), Ok(recreate)) => {
                if recreate {
                    // Prochaine peinture : nouvelle cible.
                    *cell.borrow_mut() = None;
                }
                Ok(())
            }
        }
    });
    unsafe {
        EndPaint(hwnd, &ps);
    }
    if let Err(e) = res {
        st.log(&format!("paint_error {e}"));
    }
    if let Ok(mut g) = st.inner.lock() {
        if g.first_paint_ms.is_none() && custom {
            g.first_paint_ms = Some(g.created_at.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

fn paint_popover(hwnd: HWND) {
    let Some(st) = state() else { return };
    let (dpi, hover, focus) = {
        let Ok(g) = st.inner.lock() else { return };
        (g.dpi_override.unwrap_or(g.dpi), g.popover_hover, g.popover_focus)
    };
    let mut ps = PAINTSTRUCT {
        hdc: ptr::null_mut(),
        fErase: 0,
        rcPaint: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        fRestore: 0,
        fIncUpdate: 0,
        rgbReserved: [0; 32],
    };
    unsafe {
        BeginPaint(hwnd, &mut ps);
    }
    let (cw, ch) = cef_common::window_client_size(hwnd);
    let res = POP_GFX.with(|cell| -> Result<(), String> {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(WinGfx::new()?);
        }
        let g = slot.as_mut().unwrap();
        if !g.is_attached() {
            g.attach(hwnd, cw as u32, ch as u32, dpi)?;
        } else {
            let _ = g.resize(cw as u32, ch as u32);
        }
        g.set_dpi(dpi);
        g.begin_draw()?;
        let scale = dpi as f32 / 96.0;
        let w_dip = cw as f32 / scale;
        let h_dip = ch as f32 / scale;
        let draw_res = (|| -> Result<(), String> {
            g.clear(rgb(light::RAISED))?;
            let frame = rect(0.5, 0.5, w_dip - 0.5, h_dip - 0.5);
            g.stroke_round_rect(&frame, 10.0, rgb(light::BORDER_STRONG), 1.0)?;
            g.text(
                &rect(16.0, 12.0, w_dip - 16.0, 30.0),
                "AERO",
                12.0,
                600,
                rgb(light::TEXT_TERTIARY),
                Align::Left,
                Family::Display,
                false,
            )?;
            g.text(
                &rect(16.0, 30.0, w_dip - 16.0, 46.0),
                "Profil local · Étape 0",
                11.0,
                400,
                rgb(light::TEXT_TERTIARY),
                Align::Left,
                Family::Text,
                false,
            )?;
            for (i, (label, icon)) in MENU_ITEMS.iter().enumerate() {
                let top = POP_ITEM_TOP_DIP + i as f32 * POP_ITEM_H_DIP;
                let r = rect(8.0, top, w_dip - 8.0, top + POP_ITEM_H_DIP - 4.0);
                let is_hot = hover == i as i32;
                let is_focus = focus == i as i32;
                if is_hot || is_focus {
                    let bg = if is_hot && is_focus { light::ACCENT_SUBTLE } else { light::SUNKEN };
                    g.fill_round_rect(&r, 6.0, rgb(bg))?;
                }
                if is_focus {
                    g.stroke_round_rect(&rect(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5), 6.0, rgb(light::ACCENT), 1.5)?;
                }
                let fg = if is_hot || is_focus { light::TEXT_PRIMARY } else { light::TEXT_SECONDARY };
                g.draw_icon(icon, 16.0, top + 8.0, 16.0, rgb(fg))?;
                g.text(
                    &rect(42.0, top + 7.0, w_dip - 16.0, top + 27.0),
                    label,
                    13.0,
                    400,
                    rgb(fg),
                    Align::Left,
                    Family::Text,
                    false,
                )?;
            }
            g.text(
                &rect(16.0, h_dip - 22.0, w_dip - 16.0, h_dip - 8.0),
                "↑ ↓ naviguer · Entrée choisir · Échap fermer",
                10.5,
                400,
                rgb(light::TEXT_TERTIARY),
                Align::Left,
                Family::Text,
                false,
            )?;
            Ok(())
        })();
        let end = g.end_draw();
        match (draw_res, end) {
            (Err(e), _) => Err(e),
            (Ok(()), Err(e)) => Err(e),
            (Ok(()), Ok(recreate)) => {
                if recreate {
                    *cell.borrow_mut() = None;
                }
                Ok(())
            }
        }
    });
    unsafe {
        EndPaint(hwnd, &ps);
    }
    if let Err(e) = res {
        st.log(&format!("popover_paint_error {e}"));
    }
}

// ---------------------------------------------------------------------------
// Procédures de fenêtre.
// ---------------------------------------------------------------------------

fn hit_test_main(l: &Layout, client_x: i32, client_y: i32, custom: bool) -> u32 {
    if !custom {
        return HTCLIENT as u32;
    }
    // Bordures de redimensionnement : uniquement hors mode agrandi.
    if !l.maximized {
        let border = dip(6.0, l.dpi).max(4);
        let corner = border + dip(8.0, l.dpi);
        let on_left = client_x < border;
        let on_right = client_x >= l.client_w - border;
        let on_top = client_y < border;
        let on_bottom = client_y >= l.client_h - border;
        let near_tl = client_x < corner && client_y < corner;
        let near_tr = client_x >= l.client_w - corner && client_y < corner;
        let near_bl = client_x < corner && client_y >= l.client_h - corner;
        let near_br = client_x >= l.client_w - corner && client_y >= l.client_h - corner;
        if near_tl {
            return HTTOPLEFT as u32;
        }
        if near_tr {
            return HTTOPRIGHT as u32;
        }
        if near_bl {
            return HTBOTTOMLEFT as u32;
        }
        if near_br {
            return HTBOTTOMRIGHT as u32;
        }
        if on_left && !on_top && !on_bottom {
            return HTLEFT as u32;
        }
        if on_right && !on_top && !on_bottom {
            return HTRIGHT as u32;
        }
        if on_top && !on_left && !on_right {
            return HTTOP as u32;
        }
        if on_bottom && !on_left && !on_right {
            return HTBOTTOM as u32;
        }
    }
    if client_y >= 0 && client_y < l.header_px {
        // Boutons de légende : zone non cliente standard (flyout Snap Layouts).
        if client_x >= l.close_btn[0] && client_x < l.close_btn[2] && client_y < l.close_btn[3] {
            return HTCLOSE as u32;
        }
        if client_x >= l.max_btn[0] && client_x < l.max_btn[2] && client_y < l.max_btn[3] {
            return HTMAXBUTTON as u32;
        }
        if client_x >= l.min_btn[0] && client_x < l.min_btn[2] && client_y < l.min_btn[3] {
            return HTMINBUTTON as u32;
        }
        if client_x >= l.settings[0] && client_x < l.settings[2] && client_y >= l.settings[1] && client_y < l.settings[3] {
            return HTCLIENT as u32;
        }
        // Reste de la barre (y compris agrandie) : légende déplaçable,
        // double-clic agrandir/restaurer, Alt+Espace.
        return HTCAPTION as u32;
    }
    HTCLIENT as u32
}

fn caption_hover(l: &Layout, client_x: i32, client_y: i32) -> &'static str {
    if !l.custom {
        return "";
    }
    if client_y < l.header_px {
        if client_x >= l.close_btn[0] && client_x < l.close_btn[2] && client_y < l.close_btn[3] {
            return "close";
        }
        if client_x >= l.max_btn[0] && client_x < l.max_btn[2] && client_y < l.max_btn[3] {
            return "max";
        }
        if client_x >= l.min_btn[0] && client_x < l.min_btn[2] && client_y < l.min_btn[3] {
            return "min";
        }
        if client_x >= l.settings[0] && client_x < l.settings[2] && client_y >= l.settings[1] && client_y < l.settings[3] {
            return "settings";
        }
    }
    ""
}

unsafe extern "system" fn main_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state() else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    match msg {
        WM_NCCALCSIZE => {
            let custom = st.inner.lock().map(|g| g.custom).unwrap_or(false);
            if custom && wparam != 0 {
                // Fenêtre agrandie : le rect fenêtre Win32 dépasse la zone de
                // travail (bordure de redimensionnement invisible). On aligne
                // la zone client sur la zone de travail pour que la barre
                // personnalisée et CEF restent entièrement visibles.
                let params = lparam as *mut NCCALCSIZE_PARAMS;
                if !params.is_null() && unsafe { IsZoomed(hwnd) } != 0 {
                    let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                    let mut mi = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        rcMonitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                        rcWork: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                        dwFlags: 0,
                    };
                    unsafe {
                        GetMonitorInfoW(mon, &mut mi);
                        (*params).rgrc[0] = mi.rcWork;
                    }
                }
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_NCHITTEST => {
            let l = st.layout();
            if !l.custom {
                // Barre de titre native : laisser Windows faire le hit-test
                // (légende, bordures de redimensionnement, boutons DWM).
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            }
            let (sx, sy) = lparam_xy(lparam);
            let mut pt = POINT { x: sx, y: sy };
            unsafe {
                ScreenToClient(hwnd, &mut pt);
            }
            let code = hit_test_main(&l, pt.x, pt.y, l.custom);
            // mémorise le survol pour le rendu
            let hover = caption_hover(&l, pt.x, pt.y);
            let mut changed = false;
            if let Ok(mut g) = st.inner.lock() {
                if g.hover_btn != hover {
                    g.hover_btn = hover;
                    changed = true;
                }
            }
            if changed {
                unsafe {
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
            if l.custom && code != HTCLIENT as u32 && code != HTCAPTION as u32 {
                // Les codes non clients standard (HTMINBUTTON, HTMAXBUTTON, HTCLOSE,
                // bords) sont retournés tels quels pour que DWM affiche notamment le
                // flyout Snap Layouts au survol de HTMAXBUTTON.
            }
            code as LRESULT
        }
        WM_NCLBUTTONDOWN => {
            let code = wparam as u32;
            let custom = st.inner.lock().map(|g| g.custom).unwrap_or(false);
            if custom && (code == HTMINBUTTON as u32 || code == HTMAXBUTTON as u32 || code == HTCLOSE as u32) {
                let mut minimize = false;
                let mut toggle_max = false;
                let mut close = false;
                if let Ok(mut g) = st.inner.lock() {
                    match code {
                        x if x == HTMINBUTTON as u32 => {
                            minimize = true;
                            g.log("caption_click min");
                        }
                        x if x == HTMAXBUTTON as u32 => {
                            toggle_max = true;
                            g.log("caption_click max");
                        }
                        _ => {
                            close = true;
                            g.log("caption_click close");
                        }
                    }
                }
                if minimize {
                    unsafe {
                        ShowWindow(hwnd, SW_MINIMIZE);
                    }
                } else if toggle_max {
                    unsafe {
                        if IsZoomed(hwnd) != 0 {
                            ShowWindow(hwnd, SW_RESTORE);
                        } else {
                            ShowWindow(hwnd, SW_MAXIMIZE);
                        }
                        ReleaseCapture();
                    }
                } else if close {
                    unsafe {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                }
                return 0;
            }
            if custom && code == HTCAPTION as u32 {
                // Donne le focus clavier à la fenêtre pour Alt+Espace. La boucle
                // de déplacement de DefWindowProc rend ensuite le focus à
                // l'enfant CEF : on le reprend après.
                unsafe {
                    SetFocus(hwnd);
                    let r = DefWindowProcW(hwnd, msg, wparam, lparam);
                    SetFocus(hwnd);
                    return r;
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_NCLBUTTONDBLCLK => {
            let code = wparam as u32;
            let custom = st.inner.lock().map(|g| g.custom).unwrap_or(false);
            if custom && code == HTCAPTION as u32 {
                // Double-clic légende : agrandir / restaurer.
                unsafe {
                    if IsZoomed(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE);
                    } else {
                        ShowWindow(hwnd, SW_MAXIMIZE);
                    }
                }
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_NCMOUSEMOVE => {
            let l = st.layout();
            let (sx, sy) = lparam_xy(lparam);
            let mut pt = POINT { x: sx, y: sy };
            unsafe {
                ScreenToClient(hwnd, &mut pt);
            }
            let hover = caption_hover(&l, pt.x, pt.y);
            let mut changed = false;
            if let Ok(mut g) = st.inner.lock() {
                if g.hover_btn != hover {
                    g.hover_btn = hover;
                    changed = true;
                }
            }
            if changed {
                unsafe {
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let (cx, cy) = lparam_xy(lparam);
            let l = st.layout();
            let hover = if cy < l.header_px { caption_hover(&l, cx, cy) } else { "" };
            let mut changed = false;
            if let Ok(mut g) = st.inner.lock() {
                if g.hover_btn != hover && (hover == "settings" || g.hover_btn == "settings") {
                    g.hover_btn = hover;
                    changed = true;
                }
                if g.custom && cy < l.header_px && !g.popover_open {
                    if hover == "settings" && g.hover_btn != "settings" {
                        g.hover_btn = "settings";
                        changed = true;
                    }
                }
            }
            if changed {
                unsafe {
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (cx, cy) = lparam_xy(lparam);
            let l = st.layout();
            if l.custom && caption_hover(&l, cx, cy) == "settings" {
                unsafe {
                    SetFocus(hwnd);
                }
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONUP => {
            let (cx, cy) = lparam_xy(lparam);
            let l = st.layout();
            if l.custom && caption_hover(&l, cx, cy) == "settings" {
                let (is_open, recently_autoclosed) = {
                    let Ok(g) = st.inner.lock() else { return 0 };
                    (
                        g.popover_open,
                        g.last_popover_autoclose
                            .map(|t| t.elapsed() < Duration::from_millis(350))
                            .unwrap_or(false),
                    )
                };
                if is_open {
                    close_popover("toggle_settings", false);
                } else if !recently_autoclosed {
                    open_popover("settings_click");
                }
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_ACTIVATE => {
            let active = lo_word(wparam) != WA_INACTIVE as u16;
            if let Ok(mut g) = st.inner.lock() {
                if g.active != active {
                    g.active = active;
                    g.log(format!("activate={active}"));
                }
            }
            unsafe {
                InvalidateRect(hwnd, ptr::null(), 0);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_NCACTIVATE => {
            // Empêche la peinture du cadre natif (barre personnalisée).
            let custom = st.inner.lock().map(|g| g.custom).unwrap_or(false);
            if custom {
                unsafe { InvalidateRect(hwnd, ptr::null(), 0) };
                1
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_SIZE => {
            let work = {
                let Ok(g) = st.inner.lock() else { return 0 };
                (g.child, g.custom, g.dpi_override.unwrap_or(g.dpi))
            };
            // Hors verrou : SetWindowPos sur l'enfant CEF peut renvoyer des
            // messagesWin32 synchrones vers cette même procédure.
            place_cef_raw(hwnd, work.0, work.1, work.2);
            reposition_popover_if_open();
            unsafe {
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_MOVE => {
            reposition_popover_if_open();
            0
        }
        WM_SYSCOMMAND => {
            let cmd = (wparam & 0xFFF0) as u32;
            if cmd == SC_KEYMENU as u32 {
                if let Ok(mut g) = st.inner.lock() {
                    g.log(format!("syscommand_keymenu lparam={lparam}"));
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DPICHANGED => {
            let new_dpi = hi_word(wparam) as u32;
            let suggested = lparam as *const RECT;
            let cef_vals = {
                let Ok(mut g) = st.inner.lock() else { return 0 };
                g.dpi = new_dpi;
                g.dpi_synthetic_events = g.dpi_synthetic_events.saturating_add(1);
                g.log(format!("wm_dpichanged dpi={new_dpi}"));
                g.dpi_override = None;
                (g.child, g.custom)
            };
            place_cef_raw(hwnd, cef_vals.0, cef_vals.1, new_dpi);
            if !suggested.is_null() {
                let r = unsafe { *suggested };
                unsafe {
                    SetWindowPos(
                        hwnd,
                        ptr::null_mut(),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            } else {
                unsafe {
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
            reposition_popover_if_open();
            unsafe {
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_GETMINMAXINFO => {
            let custom = st.inner.lock().map(|g| g.custom).unwrap_or(false);
            if custom {
                let mmi = lparam as *mut MINMAXINFO;
                if !mmi.is_null() {
                    let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                    let mut mi = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        rcMonitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                        rcWork: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                        dwFlags: 0,
                    };
                    unsafe {
                        GetMonitorInfoW(mon, &mut mi);
                    }
                    let dpi = st.inner.lock().map(|g| g.dpi).unwrap_or(96).max(48);
                    let info = unsafe { &mut *mmi };
                    info.ptMaxPosition.x = mi.rcWork.left - mi.rcMonitor.left;
                    info.ptMaxPosition.y = mi.rcWork.top - mi.rcMonitor.top;
                    info.ptMaxSize.x = mi.rcWork.right - mi.rcWork.left;
                    info.ptMaxSize.y = mi.rcWork.bottom - mi.rcWork.top;
                    info.ptMinTrackSize.x = dip(640.0, dpi);
                    info.ptMinTrackSize.y = dip(480.0, dpi);
                    return 0;
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_main(hwnd);
            0
        }
        WM_SYSKEYDOWN => {
            let vk = wparam as u16;
            let alt_down = (lparam & (1 << 29)) != 0 || vk == VK_MENU;
            if vk == VK_SPACE && alt_down {
                if let Ok(mut g) = st.inner.lock() {
                    g.log("alt_space_requested");
                }
                unsafe {
                    PostMessageW(hwnd, WM_SYSCOMMAND, SC_KEYMENU as WPARAM, ' ' as isize);
                }
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_ENTERMENULOOP => {
            if let Ok(mut g) = st.inner.lock() {
                g.menu_loop_count = g.menu_loop_count.saturating_add(1);
                g.alt_space_seen = true;
                let cnt = g.menu_loop_count; g.log(format!("enter_menu_loop count={cnt}"));
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_APP_CLOSE_CEF => {
            let should_close = {
                let Ok(mut g) = st.inner.lock() else { return 0 };
                if g.closing {
                    false
                } else {
                    g.closing = true;
                    true
                }
            };
            if should_close {
                unsafe {
                    DefWindowProcW(hwnd, WM_CLOSE, 0, 0);
                }
            }
            0
        }
        WM_CLOSE => {
            let (pop, browser, already) = {
                let Ok(mut g) = st.inner.lock() else { return 0 };
                let already = g.closing;
                g.closing = true;
                (g.popover, g.browser.clone(), already)
            };
            if already {
                // CEF envoie WM_CLOSE à la fenêtre hôte pendant close_browser :
                // on laisse la destruction standard s'exécuter pour que CEF
                // poursuive vers on_before_close.
                let r = unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
                return r;
            }
            if !pop.is_null() {
                unsafe {
                    ShowWindow(pop, 0);
                }
            }
            if let Some(browser) = browser {
                let host = browser.host();
                if let Some(host) = host {
                    host.close_browser(1);
                } else {
                    unsafe {
                        DestroyWindow(hwnd);
                    }
                    cef::quit_message_loop();
                }
            } else {
                unsafe {
                    DestroyWindow(hwnd);
                }
                cef::quit_message_loop();
            }
            0
        }
        WM_DESTROY => {
            let child = st.inner.lock().map(|g| g.child).unwrap_or(ptr::null_mut());
            let _ = child;
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn popover_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = state() else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_popover(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            let (cx, cy) = lparam_xy(lparam);
            let dpi = st.layout().dpi;
            let idx = popover_item_at(cx, cy, dpi).map(|i| i as i32).unwrap_or(-1);
            let mut changed = false;
            if let Ok(mut g) = st.inner.lock() {
                if g.popover_hover != idx {
                    g.popover_hover = idx;
                    changed = true;
                }
            }
            if changed {
                unsafe {
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let (cx, cy) = lparam_xy(lparam);
            let dpi = st.layout().dpi;
            if let Some(idx) = popover_item_at(cx, cy, dpi) {
                let mut selected = String::new();
                if let Ok(mut g) = st.inner.lock() {
                    pick_menu_item(&mut g, idx);
                    selected = g.popover_selected.clone();
                }
                let _ = selected;
                close_popover("item_selected", true);
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            match vk {
                v if v == VK_ESCAPE => {
                    close_popover("escape", true);
                }
                v if v == VK_DOWN => {
                    if let Ok(mut g) = st.inner.lock() {
                        g.popover_focus = (g.popover_focus + 1).rem_euclid(MENU_ITEMS.len() as i32);
                        g.popover_hover = g.popover_focus;
                    }
                    unsafe {
                        InvalidateRect(hwnd, ptr::null(), 0);
                    }
                }
                v if v == VK_UP => {
                    if let Ok(mut g) = st.inner.lock() {
                        g.popover_focus = (g.popover_focus - 1).rem_euclid(MENU_ITEMS.len() as i32);
                        g.popover_hover = g.popover_focus;
                    }
                    unsafe {
                        InvalidateRect(hwnd, ptr::null(), 0);
                    }
                }
                v if v == VK_RETURN => {
                    let idx = st.inner.lock().map(|g| g.popover_focus).unwrap_or(0);
                    if let Ok(mut g) = st.inner.lock() {
                        pick_menu_item(&mut g, idx as usize);
                    }
                    close_popover("return", true);
                }
                _ => {}
            }
            0
        }
        WM_ACTIVATE => {
            let active = lo_word(wparam) != WA_INACTIVE as u16;
            if !active {
                let open = st.inner.lock().map(|g| g.popover_open).unwrap_or(false);
                if open {
                    if let Ok(mut g) = st.inner.lock() {
                        g.last_popover_autoclose = Some(Instant::now());
                    }
                    close_popover("deactivate", false);
                }
            }
            0
        }
        WM_CLOSE => {
            close_popover("close", true);
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ---------------------------------------------------------------------------
// Hooks CEF.
// ---------------------------------------------------------------------------

impl ModeHooks for ShellHooks {
    fn on_context_initialized(&self, shared: &Arc<Shared>) -> Option<Client> {
        let st = Arc::clone(&self.state);
        unsafe {
            windows_sys::Win32::System::Com::CoInitializeEx(
                ptr::null(),
                windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
            );
        }
        let custom = st.inner.lock().map(|g| g.custom).unwrap_or(true);
        let hinst = st.inner.lock().map(|g| g.hinst).unwrap_or(ptr::null_mut());
        if let Ok(mut g) = st.inner.lock() {
            g.shared = Some(Arc::clone(shared));
        }
        register_window_class(MAIN_CLASS, Some(main_wnd_proc));
        if custom {
            register_window_class(POP_CLASS, Some(popover_wnd_proc));
        }
        let dpi_work = {
            let mon = unsafe { MonitorFromWindow(ptr::null_mut(), MONITOR_DEFAULTTONEAREST) };
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                rcMonitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                rcWork: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                dwFlags: 0,
            };
            unsafe {
                GetMonitorInfoW(mon, &mut mi);
            }
            mi.rcWork
        };
        let width_dip = 1100.0f32.min((dpi_work.right - dpi_work.left) as f32 / 1.6);
        let height_dip = 760.0f32.min((dpi_work.bottom - dpi_work.top) as f32 / 1.6);
        let style = if custom {
            WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MAXIMIZEBOX | WS_MINIMIZEBOX | WS_CLIPCHILDREN
        } else {
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN
        };
        let ex_style = if custom { WS_EX_APPWINDOW } else { 0 };
        let start_x = dpi_work.left + 60;
        let start_y = dpi_work.top + 40;
        let cw = (width_dip * 2.0) as i32;
        let ch = (height_dip * 2.0) as i32;
        // Taille initiale en pixels physiques (le DPI réel est lu après création).
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                util::wide(MAIN_CLASS).as_ptr(),
                util::wide("AERO — Étape 0 — Coque et popover").as_ptr(),
                style,
                start_x,
                start_y,
                cw,
                ch,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            eprintln!("AERO-STEP0 shell: CreateWindowExW a echoue");
            cef::quit_message_loop();
            return None;
        }
        let dpi = {
            let d = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
            if d == 0 { 96 } else { d }
        };
        let target_w = dip(1100.0, dpi).min(dpi_work.right - dpi_work.left - dip(40.0, dpi));
        let target_h = dip(760.0, dpi).min(dpi_work.bottom - dpi_work.top - dip(40.0, dpi));
        if custom {
            // Style POPUP + THICKFRAME : le rectangle fenêtre est le rectangle client.
            unsafe {
                SetWindowPos(
                    hwnd,
                    ptr::null_mut(),
                    dpi_work.left + dip(30.0, dpi),
                    dpi_work.top + dip(20.0, dpi),
                    target_w,
                    target_h,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
            let corner = DWMWCP_ROUND;
            let _ = unsafe {
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                    &corner as *const _ as *const c_void,
                    std::mem::size_of_val(&corner) as u32,
                )
            };
        } else {
            let mut wr = RECT { left: 0, top: 0, right: target_w, bottom: target_h };
            unsafe {
                AdjustWindowRectExForDpi(&mut wr, style, 0, ex_style, dpi);
                SetWindowPos(
                    hwnd,
                    ptr::null_mut(),
                    dpi_work.left + dip(30.0, dpi),
                    dpi_work.top + dip(20.0, dpi),
                    wr.right - wr.left,
                    wr.bottom - wr.top,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
        let dark: i32 = 0;
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &dark as *const _ as *const c_void,
                std::mem::size_of_val(&dark) as u32,
            )
        };

        let mut popover = ptr::null_mut();
        if custom {
            popover = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    util::wide(POP_CLASS).as_ptr(),
                    util::wide("AERO — menu").as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    dip(POP_W_DIP, dpi),
                    dip(POP_H_DIP, dpi),
                    hwnd, // fenêtre propriétaire
                    ptr::null_mut(),
                    hinst,
                    ptr::null(),
                )
            };
            if !popover.is_null() {
                let corner = DWMWCP_ROUND;
                let _ = unsafe {
                    DwmSetWindowAttribute(
                        popover,
                        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                        &corner as *const _ as *const c_void,
                        std::mem::size_of_val(&corner) as u32,
                    )
                };
            }
        }

        let created_ms = st.inner.lock().map(|g| g.created_at.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0);
        {
            let Ok(mut g) = st.inner.lock() else { return None };
            g.hwnd = hwnd;
            g.popover = popover;
            g.dpi = dpi;
            g.window_created_ms = created_ms;
            g.log(format!("window_created variant={} dpi={} rect={}x{}", if custom { "custom" } else { "native" }, dpi, target_w, target_h));
        }
        let client = ProtoClient::new(Arc::clone(shared));
        let (cw, ch) = cef_common::window_client_size(hwnd);
        let header = if custom { dip(HEADER_DIP, dpi) } else { 0 };
        let border = if custom { dip(6.0, dpi).max(4) } else { 0 };
        let window_info = WindowInfo {
            runtime_style: RuntimeStyle::ALLOY,
            ..Default::default()
        }
        .set_as_child(
            cef_common::cef_parent_handle(hwnd),
            &cef_common::cef_bounds(border, header, (cw - 2 * border).max(1), (ch - header - border).max(1)),
        );
        let url = CefString::from("aero://ui/index.html");
        let settings = BrowserSettings::default();
        let mut client_opt = Some(client.clone());
        let created = browser_host_create_browser(
            Some(&window_info),
            client_opt.as_mut(),
            Some(&url),
            Some(&settings),
            None,
            None,
        );
        st.log(&format!("browser_create={created}"));
        // Filet : si CEF n'a pas créé le navigateur, on termine proprement.
        if created != 1 {
            st.log("browser_create_failed");
        }
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
            InvalidateRect(hwnd, ptr::null(), 0);
        }
        let _ = shared;
        Some(client)
    }

    fn on_after_created(&self, _shared: &Arc<Shared>, browser: &mut Browser) {
        let Some(st) = state() else { return };
        let Ok(mut g) = st.inner.lock() else { return };
        if g.browser.is_none() {
            g.browser = Some(browser.clone());
            if let Some(host) = browser.host() {
                let child: HWND = host.window_handle().0.cast();
                g.child = child;
                g.log("browser_child_created");
            }
            let (child, custom, dpi) = (g.child, g.custom, g.dpi_override.unwrap_or(g.dpi));
            drop(g);
            place_cef_raw(st_hwnd(&st), child, custom, dpi);
            if !st.inner.lock().map(|g| g.worker_started).unwrap_or(true) {
                if let Ok(mut g) = st.inner.lock() {
                    g.worker_started = true;
                }
                start_worker(Arc::clone(&st));
            }
        }
    }

    fn on_before_close(&self, _shared: &Arc<Shared>, _browser: &mut Browser) {
        let Some(st) = state() else { return };
        // Destruction des fenêtres sur le thread UI, après la fermeture CEF.
        let (pop, hwnd) = {
            let Ok(mut g) = st.inner.lock() else { return };
            g.browser = None;
            g.child = ptr::null_mut();
            (g.popover, g.hwnd)
        };
        if !pop.is_null() {
            unsafe {
                DestroyWindow(pop);
            }
        }
        if !hwnd.is_null() {
            unsafe {
                DestroyWindow(hwnd);
            }
        }
        cef::quit_message_loop();
    }

    fn on_console(&self, _shared: &Arc<Shared>, _browser: Option<&mut Browser>, message: &str) {
        let Some(st) = state() else { return };
        if message.starts_with("AERO_SHELL_READY") {
            let mut g = match st.inner.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            g.page_ready = true;
            g.page_status = message.to_string();
            let msg = message.to_string(); g.log(format!("shell_page_ready {msg}"));
        }
    }

    fn on_before_browse(
        &self,
        _shared: &Arc<Shared>,
        _browser: Option<&mut Browser>,
        frame: Option<&mut Frame>,
        current_url: &str,
        target_url: &str,
        is_main: bool,
    ) -> bool {
        let _ = frame;
        match parse_aero_url(target_url) {
            Some(("ui", _, _)) => {
                if is_main {
                    parse_aero_url(target_url).map(|(_, p, _)| p == "/index.html").unwrap_or(false)
                        && (current_url.is_empty()
                            || current_url == "about:blank"
                            || parse_aero_url(current_url).map(|(h, _, _)| h == "ui").unwrap_or(false))
                } else {
                    true
                }
            }
            _ => false,
        }
    }

    fn on_query_str(
        &self,
        shared: &Arc<Shared>,
        browser: Option<Browser>,
        frame: Option<Frame>,
        query_id: i64,
        request: &str,
        persistent: bool,
        callback: Arc<Mutex<dyn BrowserSideCallback>>,
    ) -> bool {
        let _ = query_id;
        let _ = persistent;
        crate::bridge_mode::handle_query(shared, browser, frame, request, callback)
    }

    fn on_pre_key_event(
        &self,
        _shared: &Arc<Shared>,
        _browser: Option<&mut Browser>,
        windows_key_code: i32,
        modifiers: u32,
    ) -> bool {
        // Alt+Espace depuis une page CEF : ouvre le menu système de la fenêtre.
        if windows_key_code == VK_SPACE as i32 && (modifiers & 8) != 0 {
            if let Some(st) = state() {
                if let Ok(mut g) = st.inner.lock() {
                    if !g.hwnd.is_null() {
                        let hwnd = g.hwnd;
                        g.log("alt_space_from_cef");
                        drop(g);
                        unsafe {
                            PostMessageW(hwnd, WM_SYSKEYDOWN, VK_SPACE as WPARAM, 1 << 29);
                        }
                        return true;
                    }
                }
            }
        }
        false
    }
}

// ---------------------------------------------------------------------------
// Thread ouvrier : tests avec de vraies entrées souris/clavier (SendInput).
// ---------------------------------------------------------------------------

fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn send_mouse(flags: u32) {
    let inp = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(1, &inp, std::mem::size_of::<INPUT>() as i32);
    }
}

fn send_key(vk: u16, up: bool) {
    let inp = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(1, &inp, std::mem::size_of::<INPUT>() as i32);
    }
}

fn move_cursor(x: i32, y: i32) {
    unsafe {
        SetCursorPos(x, y);
    }
}

fn click_at(x: i32, y: i32) {
    move_cursor(x, y);
    sleep_ms(60);
    send_mouse(MOUSEEVENTF_LEFTDOWN);
    sleep_ms(45);
    send_mouse(MOUSEEVENTF_LEFTUP);
    sleep_ms(90);
}

fn double_click_at(x: i32, y: i32) {
    move_cursor(x, y);
    sleep_ms(60);
    send_mouse(MOUSEEVENTF_LEFTDOWN);
    sleep_ms(35);
    send_mouse(MOUSEEVENTF_LEFTUP);
    sleep_ms(70);
    send_mouse(MOUSEEVENTF_LEFTDOWN);
    sleep_ms(35);
    send_mouse(MOUSEEVENTF_LEFTUP);
    sleep_ms(120);
}

fn drag(x0: i32, y0: i32, dx: i32, dy: i32, steps: i32) {
    move_cursor(x0, y0);
    sleep_ms(70);
    send_mouse(MOUSEEVENTF_LEFTDOWN);
    sleep_ms(80);
    let steps = steps.max(1);
    for i in 1..=steps {
        let nx = x0 + dx * i / steps;
        let ny = y0 + dy * i / steps;
        move_cursor(nx, ny);
        sleep_ms(22);
    }
    sleep_ms(80);
    send_mouse(MOUSEEVENTF_LEFTUP);
    sleep_ms(160);
}

fn hit_test(hwnd: HWND, x: i32, y: i32) -> u32 {
    unsafe { SendMessageW(hwnd, WM_NCHITTEST, 0, make_xy_lparam(x, y)) as u32 }
}

fn center(r: [i32; 4]) -> (i32, i32) {
    ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
}

fn send_dpichanged(hwnd: HWND, new_dpi: u32, r: RECT) {
    let wp = ((new_dpi & 0xFFFF) | ((new_dpi & 0xFFFF) << 16)) as WPARAM;
    unsafe {
        SendMessageW(hwnd, WM_DPICHANGED, wp, &r as *const RECT as isize);
    }
}

struct WorkerCtx {
    st: Arc<ShellState>,
}

impl WorkerCtx {
    fn set_dpi_override(&self, v: Option<u32>) {
        if let Ok(mut g) = self.st.inner.lock() {
            g.dpi_override = v;
        }
    }

    fn window_rect(&self) -> [i32; 4] {
        let l = self.st.layout();
        [l.win_x, l.win_y, l.win_x + l.win_w, l.win_y + l.win_h]
    }
}

fn test_hit_map(ctx: &WorkerCtx, hwnd: HWND) -> (bool, String) {
    let l = ctx.st.layout();
    let mut probes: Vec<(&str, i32, i32, u32)> = Vec::new();
    let drag_c = center(client_rect_screen(hwnd, l.drag));
    probes.push(("caption", drag_c.0, drag_c.1, HTCAPTION as u32));
    let set_c = center(client_rect_screen(hwnd, l.settings));
    probes.push(("settings", set_c.0, set_c.1, HTCLIENT as u32));
    let min_c = center(client_rect_screen(hwnd, l.min_btn));
    probes.push(("min", min_c.0, min_c.1, HTMINBUTTON as u32));
    let max_c = center(client_rect_screen(hwnd, l.max_btn));
    probes.push(("max", max_c.0, max_c.1, HTMAXBUTTON as u32));
    let close_c = center(client_rect_screen(hwnd, l.close_btn));
    probes.push(("close", close_c.0, close_c.1, HTCLOSE as u32));
    if !l.maximized {
        let edges: [(&str, i32, i32, u32); 6] = [
            ("left", l.client_ox + 2, l.client_oy + l.client_h / 2, HTLEFT as u32),
            ("right", l.client_ox + l.client_w - 2, l.client_oy + l.client_h / 2, HTRIGHT as u32),
            ("top", l.client_ox + l.client_w / 2, l.client_oy + 2, HTTOP as u32),
            ("bottom", l.client_ox + l.client_w / 2, l.client_oy + l.client_h - 2, HTBOTTOM as u32),
            ("topleft", l.client_ox + 2, l.client_oy + 2, HTTOPLEFT as u32),
            ("bottomright", l.client_ox + l.client_w - 2, l.client_oy + l.client_h - 2, HTBOTTOMRIGHT as u32),
        ];
        probes.extend(edges);
        let body = (l.client_ox + l.client_w / 2, l.client_oy + l.header_px + (l.client_h - l.header_px) / 2);
        probes.push(("body", body.0, body.1, HTCLIENT as u32));
    }
    let mut all_ok = true;
    let mut detail_parts: Vec<String> = Vec::new();
    for (name, x, y, expect) in &probes {
        let got = hit_test(hwnd, *x, *y);
        let ok = got == *expect;
        if !ok {
            all_ok = false;
        }
        detail_parts.push(format!("{name}:{got}/{}", *expect));
    }
    (all_ok, detail_parts.join(" "))
}

fn write_shell_report(st: &Arc<ShellState>, variant: &str) {
    let (l, tests, events, snap_hover, custom, dpi_events, first_paint_ms, window_created_ms, popover_open_count, selected, page_status, alt_space) = {
        let g = match st.inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let l = compute_layout(&g);
        (
            l,
            g.tests.clone(),
            g.events.clone(),
            g.snap_hover,
            g.custom,
            g.dpi,
            g.first_paint_ms,
            g.window_created_ms,
            g.popover_open_count,
            g.popover_selected.clone(),
            g.page_status.clone(),
            g.alt_space_seen,
        )
    };
    let hwnd = st.inner.lock().map(|g| g.hwnd).unwrap_or(ptr::null_mut());
    let _ = hwnd;
    let mut monitors: Vec<Json> = Vec::new();
    unsafe extern "system" fn enum_cb(
        mon: windows_sys::Win32::Graphics::Gdi::HMONITOR,
        _hdc: windows_sys::Win32::Graphics::Gdi::HDC,
        _clip: *mut RECT,
        data: LPARAM,
    ) -> i32 {
        let list = &mut *(data as *mut Vec<Json>);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            rcWork: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            dwFlags: 0,
        };
        unsafe {
            GetMonitorInfoW(mon, &mut mi);
        }
        list.push(
            Json::obj()
                .set("monitor", Json::obj().set("l", mi.rcMonitor.left as i64).set("t", mi.rcMonitor.top as i64).set("r", mi.rcMonitor.right as i64).set("b", mi.rcMonitor.bottom as i64))
                .set("work", Json::obj().set("l", mi.rcWork.left as i64).set("t", mi.rcWork.top as i64).set("r", mi.rcWork.right as i64).set("b", mi.rcWork.bottom as i64))
                .set("primary", (mi.dwFlags & 1) != 0),
        );
        1
    }
    unsafe {
        EnumDisplayMonitors(ptr::null_mut(), ptr::null(), Some(enum_cb), &mut monitors as *mut _ as LPARAM);
    }
    let passed = tests.iter().filter(|t| t.get("pass").and_then(Json::as_bool) == Some(true)).count();
    let total = tests.len();
    let style_desc = if custom {
        "WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MAXIMIZEBOX | WS_MINIMIZEBOX | WS_CLIPCHILDREN, WS_EX_APPWINDOW ; WM_NCCALCSIZE=0 ; boutons HTMINBUTTON/HTMAXBUTTON/HTCLOSE"
    } else {
        "WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN (barre de titre native DWM)"
    };
    let native_caption_px = if !custom {
        let dpi = l.dpi;
        unsafe {
            GetSystemMetricsForDpi(SM_CYCAPTION, dpi)
                + GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
        }
    } else {
        0
    };
    let native_caption_w = if !custom {
        unsafe { GetSystemMetricsForDpi(SM_CXSIZE, l.dpi) }
    } else {
        0
    };
    let native_caption_h = if !custom {
        unsafe { GetSystemMetricsForDpi(SM_CYSIZE, l.dpi) }
    } else {
        0
    };
    let report = Json::obj()
        .set("prototype", "CD-barre-titre-popover")
        .set("variant", variant)
        .set("arch", std::env::consts::ARCH)
        .set("os", std::env::consts::OS)
        .set("titlebar_style", style_desc)
        .set("custom_titlebar", custom)
        .set("dpi", l.dpi as i64)
        .set("dpi_events", dpi_events as i64)
        .set("dpi_synthetic_events", st.inner.lock().map(|g| g.dpi_synthetic_events).unwrap_or(0) as i64)
        .set("header_dip", if custom { HEADER_DIP as f64 } else { 0.0 })
        .set("header_px", l.header_px as i64)
        .set("client_size_px", Json::obj().set("w", l.client_w as i64).set("h", l.client_h as i64))
        .set("window_rect_px", Json::obj().set("l", l.win_x as i64).set("t", l.win_y as i64).set("w", l.win_w as i64).set("h", l.win_h as i64))
        .set("maximized", l.maximized)
        .set("caption_buttons_px", Json::obj()
            .set("min", Json::Arr(l.min_btn.iter().map(|v| Json::from(*v as i64)).collect()))
            .set("max", Json::Arr(l.max_btn.iter().map(|v| Json::from(*v as i64)).collect()))
            .set("close", Json::Arr(l.close_btn.iter().map(|v| Json::from(*v as i64)).collect())))
        .set("popover", Json::obj()
            .set("owner_variant", "WS_POPUP possédée (parent=HWND principal), WS_EX_TOOLWINDOW, région arrondie")
            .set("open_count", popover_open_count as i64)
            .set("last_selected", selected)
            .set("size_dip", Json::obj().set("w", POP_W_DIP as f64).set("h", POP_H_DIP as f64))
            .set("above_cef_method", "WindowFromPoint au centre du popover"))
        .set("native_caption_metrics_px", Json::obj()
            .set("caption_height", native_caption_px as i64)
            .set("button_width", native_caption_w as i64)
            .set("button_height", native_caption_h as i64))
        .set("monitors", Json::Arr(monitors))
        .set("timings_ms", Json::obj()
            .set("window_created_from_start", window_created_ms)
            .set("first_header_paint", first_paint_ms.unwrap_or(-1.0)))
        .set("accessibility", Json::obj()
            .set("caption_buttons_uia", !custom)
            .set("caption_buttons_tab_focus", !custom)
            .set("alt_space_system_menu", alt_space)
            .set("keyboard_popover_navigation", custom)
            .set("note", if custom {
                "Boutons de légende dessinés D2D : exposés ni à UIA ni au focus Tab ; le menu système (Alt+Espace) reste accessible. Repli natif disponible (--native-titlebar)."
            } else {
                "Barre de titre native : boutons et menu système fournis par DWM/UIA."
            }))
        .set("snap_layouts", Json::obj()
            .set("hit_test_htmaxbutton", custom)
            .set("hover_cursor_left_on_max_button", snap_hover)
            .set("verification", "Capture d'écran du flyout DWM au survol (non observable par message Win32)."))
        .set("tests_passed", passed as i64)
        .set("tests_total", total as i64)
        .set("tests", Json::Arr(tests.clone()))
        .set("events", Json::Arr(events.iter().map(|e| Json::from(e.clone())).collect()))
        .set("page_status", page_status);
    let path = st
        .inner
        .lock()
        .ok()
        .and_then(|g| g.out_path.clone())
        .unwrap_or_else(|| default_local_dir("reports").join(format!("shell-{variant}.json")));
    match write_file(&path, &report.to_pretty()) {
        Ok(()) => println!(
            "AERO-STEP0 shell variant={} arch={} tests={}/{} dpi={} titlebar={} out={}",
            variant,
            std::env::consts::ARCH,
            passed,
            total,
            l.dpi,
            if custom { "custom" } else { "native" },
            path.display()
        ),
        Err(e) => eprintln!("AERO-STEP0 shell: rapport non ecrit: {e}"),
    }
}

fn start_worker(st: Arc<ShellState>) {
    let ctx = WorkerCtx { st: Arc::clone(&st) };
    std::thread::spawn(move || {
        let st = ctx.st.clone();
        // Attente de la page CEF (ui.ready) et de la peinture initiale.
        let mut waited = 0u64;
        loop {
            let (ready, painted, closing) = {
                let Ok(g) = st.inner.lock() else { return };
                (g.page_ready, g.first_paint_ms.is_some(), g.closing)
            };
            if closing {
                return;
            }
            if ready || waited >= 4500 {
                if painted || waited >= 4500 {
                    break;
                }
            }
            sleep_ms(100);
            waited += 100;
        }
        sleep_ms(450);
        let (hwnd, custom, hold_ms, dpi0) = {
            let Ok(g) = st.inner.lock() else { return };
            let l = compute_layout(&g);
            (g.hwnd, g.custom, g.hold_ms, l.dpi)
        };
        if hwnd.is_null() {
            return;
        }
        let l0 = st.layout();
        let page_ready = st.inner.lock().map(|g| g.page_ready).unwrap_or(false);
        let page_status = st.inner.lock().map(|g| g.page_status.clone()).unwrap_or_default();
        st.push_test(
            "page_bridge_ready",
            page_ready,
            format!("{page_status} ; dpi={} header_px={}", l0.dpi, l0.header_px),
        );
        let child_ok = {
            let (child, header) = st.inner.lock().map(|g| (g.child, compute_layout(&g).header_px)).unwrap_or((ptr::null_mut(), 0));
            if child.is_null() {
                (false, "enfant CEF absent".to_string())
            } else {
                let mut cr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                unsafe {
                    GetWindowRect(child, &mut cr);
                }
                let l = st.layout();
                let border = if custom { dip(6.0, l.dpi).max(4) } else { 0 };
                // Zone client en coordonnées écran (tient compte du cadre natif
                // ou de la barre personnalisée).
                let cl = l.client_ox;
                let ct = l.client_oy;
                let (wl, wt, wr_, wb) = if custom {
                    (cl + border, ct + header, cl + l.client_w - border, ct + l.client_h - border)
                } else {
                    (cl, ct, cl + l.client_w, ct + l.client_h)
                };
                let ok = (cr.left - wl).abs() <= 2
                    && (cr.top - wt).abs() <= 2
                    && (cr.right - wr_).abs() <= 2
                    && (cr.bottom - wb).abs() <= 2
                    && (cr.bottom - cr.top) > 0;
                (
                    ok,
                    format!(
                        "child=({},{},{},{}) attendu=({wl},{wt},{wr_},{wb}) client=({cl},{ct},{}x{}) header_px={header} border_px={border}",
                        cr.left, cr.top, cr.right, cr.bottom, l.client_w, l.client_h
                    ),
                )
            }
        };
        st.push_test("cef_child_below_header", child_ok.0, child_ok.1);

        if custom {
            let (ok, detail) = test_hit_map(&ctx, hwnd);
            st.push_test("hit_test_map", ok, detail);

            // --- Popover : ouverture par clic réel sur Paramètres ---
            let l = st.layout();
            let (sx, sy) = center(client_rect_screen(hwnd, l.settings));
            click_at(sx, sy);
            sleep_ms(450);
            let (open, pop, visible, fg, pop_rect, pid_ok) = {
                let g = st.inner.lock().unwrap();
                let pop = g.popover;
                let mut pr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                if !pop.is_null() {
                    unsafe {
                        GetWindowRect(pop, &mut pr);
                    }
                }
                let visible = !pop.is_null() && unsafe { IsWindowVisible(pop) } != 0;
                let fg = unsafe { GetForegroundWindow() };
                let fg_ok = !pop.is_null() && (fg == pop || unsafe { GetForegroundWindow() } == g.hwnd);
                (g.popover_open, pop, visible, fg == pop, [pr.left, pr.top, pr.right, pr.bottom], fg_ok)
            };
            let work = work_area(hwnd);
            let geom_ok = pop_rect[1] >= l.client_oy + l.header_px - 2
                && pop_rect[2] <= work.right
                && pop_rect[3] <= work.bottom
                && pop_rect[0] >= work.left;
            st.push_test(
                "popover_open_focus",
                open && visible && geom_ok,
                format!("open={open} visible={visible} foreground_popover={fg} rect={:?} work=({},{},{},{})", pop_rect, work.left, work.top, work.right, work.bottom),
            );
            let (z_ok, z_detail) = {
                let (cx, cy) = center(pop_rect);
                let hit = unsafe { WindowFromPoint(POINT { x: cx, y: cy }) };
                (hit == pop && !pop.is_null(), format!("cursor_point=({cx},{cy}) window_from_point_is_popover={} popover={pop:?}", hit == pop))
            };
            st.push_test("popover_above_cef", z_ok, z_detail);

            // Clavier : flèche bas puis Échap.
            send_key(VK_DOWN, false);
            send_key(VK_DOWN, true);
            sleep_ms(200);
            let focus_after = st.inner.lock().map(|g| g.popover_focus).unwrap_or(-1);
            send_key(VK_ESCAPE, false);
            send_key(VK_ESCAPE, true);
            sleep_ms(350);
            let (open_after_esc, fg_main) = {
                let g = st.inner.lock().unwrap();
                (g.popover_open, unsafe { GetForegroundWindow() } == g.hwnd)
            };
            st.push_test(
                "popover_keyboard_nav_escape",
                focus_after == 1 && !open_after_esc && fg_main,
                format!("focus_after_down={focus_after} open_after_esc={open_after_esc} foreground_main={fg_main}"),
            );

            // Fermeture au clic extérieur (dans la page CEF).
            let l = st.layout();
            let (sx, sy) = center(client_rect_screen(hwnd, l.settings));
            click_at(sx, sy);
            sleep_ms(420);
            let reopened = st.inner.lock().map(|g| g.popover_open).unwrap_or(false);
            let body_x = l.client_ox + l.client_w / 2;
            let body_y = l.client_oy + l.header_px + (l.client_h - l.header_px) / 2;
            click_at(body_x, body_y);
            sleep_ms(450);
            let (closed_after_outside, selected_still) = {
                let g = st.inner.lock().unwrap();
                (g.popover_open, g.popover_selected.clone())
            };
            st.push_test(
                "popover_outside_click_closes",
                reopened && !closed_after_outside,
                format!("reopened={reopened} open_after_outside_click={closed_after_outside} last_selected='{selected_still}'"),
            );

            // Repositionnement quand le propriétaire se déplace.
            let (sx, sy) = center(client_rect_screen(hwnd, l.settings));
            click_at(sx, sy);
            sleep_ms(400);
            let before = st.layout().popover;
            let wr = ctx.window_rect();
            unsafe {
                SetWindowPos(hwnd, ptr::null_mut(), wr[0] - 60, wr[1] + 15, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            sleep_ms(350);
            let after = st.layout().popover;
            let moved_ok = match (before, after) {
                (Some(b), Some(a)) => {
                    let dx = a[0] - b[0];
                    let dy = a[1] - b[1];
                    // Le déplacement suit celui de la fenêtre, sauf borne d'écran.
                    ((dx + 60).abs() <= 2 || a[0] <= work.left + 4) && (dy - 15).abs() <= 2
                }
                _ => false,
            };
            st.push_test(
                "popover_reposition_on_owner_move",
                moved_ok,
                format!("before={before:?} after={after:?} owner_moved=(-60,+15)"),
            );
            send_key(VK_ESCAPE, false);
            send_key(VK_ESCAPE, true);
            sleep_ms(300);
            // Remet la fenêtre à sa position d'origine pour la suite.
            let wr = ctx.window_rect();
            unsafe {
                SetWindowPos(hwnd, ptr::null_mut(), wr[0] + 60, wr[1] - 15, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            sleep_ms(250);
        }

        // --- Déplacement par glissement de la barre de titre ---
        {
            let l = st.layout();
            let before = ctx.window_rect();
            let r = l.drag;
            let drag_pt = if custom {
                center(client_rect_screen(hwnd, [r[0], r[1], r[2], r[3]]))
            } else {
                let cap_h = unsafe { GetSystemMetricsForDpi(SM_CYCAPTION, l.dpi) };
                (before[0] + (before[2] - before[0]) / 2, before[1] + cap_h / 2)
            };
            drag(drag_pt.0, drag_pt.1, 70, 45, 10);
            sleep_ms(300);
            let after = ctx.window_rect();
            let dx = after[0] - before[0];
            let dy = after[1] - before[1];
            st.push_test(
                "drag_move",
                (dx - 70).abs() <= 3 && (dy - 45).abs() <= 3,
                format!("before={before:?} after={after:?} delta=({dx},{dy}) attendu=(70,45)"),
            );
        }

        // --- Redimensionnement par la bordure ---
        {
            let before = ctx.window_rect();
            // Cadre personnalisé : 6 DIP de marge côté client. Cadre natif :
            // la zone de redimensionnement est dans la bordure Win32 (épaisse
            // de ~2-4 DIP à 100 %, ~5-7 px ici), pas dans les 2 px externes.
            let inset = if custom { 2 } else { dip(3.0, st.layout().dpi) };
            let x0 = before[2] - inset;
            let y0 = before[3] - inset;
            drag(x0, y0, -100, -60, 10);
            sleep_ms(300);
            let after = ctx.window_rect();
            let dw = (after[2] - after[0]) - (before[2] - before[0]);
            let dh = (after[3] - after[1]) - (before[3] - before[1]);
            st.push_test(
                "resize_border",
                (dw + 100).abs() <= 6 && (dh + 60).abs() <= 6,
                format!("before={before:?} after={after:?} delta_size=({dw},{dh}) attendu=(-100,-60)"),
            );
        }

        // --- Agrandir : clic bouton (personnalisé) ou double-clic légende ---
        let l = st.layout();
        let maximized_ok;
        if custom {
            let (mx, my) = center(client_rect_screen(hwnd, l.max_btn));
            click_at(mx, my);
            sleep_ms(480);
            let (zoomed, wr_now, l2, child_top) = {
                let g = st.inner.lock().unwrap();
                let l2 = compute_layout(&g);
                let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                unsafe {
                    GetWindowRect(hwnd, &mut wr);
                }
                let child_top = if g.child.is_null() {
                    i32::MIN / 2
                } else {
                    let mut cr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    unsafe {
                        GetWindowRect(g.child, &mut cr);
                    }
                    cr.top
                };
                (unsafe { IsZoomed(hwnd) } != 0, [wr.left, wr.top, wr.right, wr.bottom], l2, child_top)
            };
            // Hors verrou : hit_test envoie WM_NCHITTEST (SendMessage) au thread UI,
            // qui prend lui-même le verrou -> deadlock sinon.
            let (hx, hy) = center(client_rect_screen(hwnd, l2.max_btn));
            let hit_max = hit_test(hwnd, hx, hy) == HTMAXBUTTON as u32;
            let work = work_area(hwnd);
            // Le rect fenêtre Win32 d'une fenêtre agrandie déborde de la zone
            // de travail (bordure invisible). On vérifie donc la zone CLIENT
            // (celle qui contient la barre personnalisée et CEF).
            let mut cpt = POINT { x: 0, y: 0 };
            unsafe {
                ClientToScreen(hwnd, &mut cpt);
            }
            let (cw_now, ch_now) = cef_common::window_client_size(hwnd);
            let fits = (cpt.x - work.left).abs() <= 2
                && (cpt.y - work.top).abs() <= 2
                && (cw_now - (work.right - work.left)).abs() <= 2
                && (ch_now - (work.bottom - work.top)).abs() <= 2;
            let child_ok = (child_top - (cpt.y + l2.header_px)).abs() <= 2;
            maximized_ok = zoomed && fits && hit_max && child_ok;
            st.push_test(
                "maximize_click_layout",
                maximized_ok,
                format!("zoomed={zoomed} rect_fenetre={wr_now:?} client_origine=({},{}) client_taille={cw_now}x{ch_now} work=({},{},{},{}) fits={fits} hit_max_after={hit_max} child_below_header={child_ok}", cpt.x, cpt.y, work.left, work.top, work.right, work.bottom),
            );
            // Double-clic légende -> restaurer.
            let l2 = st.layout();
            let drag_pt = center(client_rect_screen(hwnd, l2.drag));
            double_click_at(drag_pt.0, drag_pt.1);
            sleep_ms(500);
            let restored = unsafe { IsZoomed(hwnd) } == 0;
            st.push_test(
                "double_click_caption_restores",
                restored,
                format!("is_zoomed_after_double_click={}", !restored),
            );
        } else {
            let cap_h = unsafe { GetSystemMetricsForDpi(SM_CYCAPTION, l.dpi) };
            let wr0 = ctx.window_rect();
            let (cx, cy) = (wr0[0] + (wr0[2] - wr0[0]) / 2, wr0[1] + cap_h / 2);
            double_click_at(cx, cy);
            sleep_ms(500);
            let zoomed = unsafe { IsZoomed(hwnd) } != 0;
            let work = work_area(hwnd);
            let wr_now = ctx.window_rect();
            // Fenêtre native agrandie : le rect fenêtre déborde de la zone de
            // travail (bordure invisible DWM) ; la zone client, elle, est collée
            // à gauche/droite/bas de la zone de travail, sous la légende native.
            let mut cpt = POINT { x: 0, y: 0 };
            unsafe {
                ClientToScreen(hwnd, &mut cpt);
            }
            let (cw_now, ch_now) = cef_common::window_client_size(hwnd);
            let fits = (cpt.x - work.left).abs() <= 2
                && ((cpt.x + cw_now) - work.right).abs() <= 2
                && ((cpt.y + ch_now) - work.bottom).abs() <= 2
                && cpt.y >= work.top
                && cpt.y <= work.top + dip(80.0, l.dpi);
            st.push_test(
                "native_double_click_caption_maximizes",
                zoomed && fits,
                format!("zoomed={zoomed} rect_fenetre={wr_now:?} client_origine=({},{}) client_taille={cw_now}x{ch_now} work=({},{},{},{}) fits={fits}", cpt.x, cpt.y, work.left, work.top, work.right, work.bottom),
            );
            let wr1 = ctx.window_rect();
            let (cx, cy) = (wr1[0] + (wr1[2] - wr1[0]) / 2, wr1[1] + cap_h / 2);
            double_click_at(cx, cy);
            sleep_ms(500);
            let restored = unsafe { IsZoomed(hwnd) } == 0;
            st.push_test(
                "native_double_click_caption_restores",
                restored,
                format!("is_zoomed_after_second_double_click={}", !restored),
            );
            maximized_ok = zoomed && fits;
        }
        let _ = maximized_ok;

        // --- Alt+Espace : menu système ---
        {
            // Un clic sur la légende (sans déplacement) donne le focus clavier à la fenêtre.
            let l = st.layout();
            let wr0 = ctx.window_rect();
            let (cx, cy) = if custom {
                let r = l.drag;
                center(client_rect_screen(hwnd, [r[0], r[1], r[2], r[3]]))
            } else {
                let cap_h = unsafe { GetSystemMetricsForDpi(SM_CYCAPTION, l.dpi) };
                (wr0[0] + (wr0[2] - wr0[0]) / 2, wr0[1] + cap_h / 2)
            };
            click_at(cx, cy);
            sleep_ms(220);
            let before = st.inner.lock().map(|g| g.menu_loop_count).unwrap_or(0);
            send_key(VK_MENU, false);
            sleep_ms(40);
            send_key(VK_SPACE, false);
            sleep_ms(40);
            send_key(VK_SPACE, true);
            sleep_ms(40);
            send_key(VK_MENU, true);
            sleep_ms(450);
            let (seen, loops_after) = {
                let g = st.inner.lock().unwrap();
                (g.alt_space_seen, g.menu_loop_count)
            };
            send_key(VK_ESCAPE, false);
            send_key(VK_ESCAPE, true);
            sleep_ms(350);
            st.push_test(
                "alt_space_system_menu",
                seen && loops_after > before,
                format!("alt_space_seen={seen} menu_loops_before={before} after={loops_after}"),
            );
        }

        // --- DPI : message WM_DPICHANGED synthétique (pas de changement d'écran physique) ---
        if custom {
            let l = st.layout();
            let before = ctx.window_rect();
            let (sx, sy) = center(client_rect_screen(hwnd, l.settings));
            click_at(sx, sy);
            sleep_ms(380);
            let pop_before = st.layout().popover;
            let dpi_sim = 144u32;
            let sim_rect = RECT {
                left: before[0],
                top: before[1],
                right: before[0] + ((before[2] - before[0]) * 9 / 10).max(300),
                bottom: before[1] + ((before[3] - before[1]) * 9 / 10).max(240),
            };
            send_dpichanged(hwnd, dpi_sim, sim_rect);
            sleep_ms(400);
            let l1 = st.layout();
            let dpi_state = st.inner.lock().map(|g| g.dpi).unwrap_or(0);
            let pop1 = st.layout().popover;
            let max_hit = {
                let (hx, hy) = center(client_rect_screen(hwnd, l1.max_btn));
                hit_test(hwnd, hx, hy)
            };
            let header_ok = l1.header_px == dip(HEADER_DIP, dpi_sim);
            let pop_scaled_ok = match pop1 {
                Some(p) => {
                    let w = p[2] - p[0];
                    let h = p[3] - p[1];
                    (w - dip(POP_W_DIP, dpi_sim)).abs() <= 2 && (h - dip(POP_H_DIP, dpi_sim)).abs() <= 2
                }
                None => false,
            };
            // Restaure le DPI réel et la taille d'origine.
            let real_rect = RECT {
                left: before[0],
                top: before[1],
                right: before[2],
                bottom: before[3],
            };
            send_dpichanged(hwnd, dpi0, real_rect);
            sleep_ms(400);
            let l2 = st.layout();
            let restored_ok = st.inner.lock().map(|g| g.dpi).unwrap_or(0) == dpi0
                && l2.header_px == dip(HEADER_DIP, dpi0);
            send_key(VK_ESCAPE, false);
            send_key(VK_ESCAPE, true);
            sleep_ms(300);
            st.push_test(
                "dpi_message_layout_scale",
                dpi_state == dpi_sim
                    && header_ok
                    && pop_scaled_ok
                    && max_hit == HTMAXBUTTON as u32
                    && restored_ok,
                format!(
                    "SYNTHETIQUE (WM_DPICHANGED, pas de changement d'ecran physique): dpi={dpi_state} header_px={} pop_before={pop_before:?} pop_after={pop1:?} max_hit={max_hit} restauré={restored_ok}",
                    l1.header_px
                ),
            );
        }

        // --- Survol du bouton Agrandir pour le flyout Snap Layouts ---
        {
            let l = st.layout();
            let (mx, my) = if custom {
                center(client_rect_screen(hwnd, l.max_btn))
            } else {
                let wr = ctx.window_rect();
                let bw = unsafe { GetSystemMetricsForDpi(SM_CXSIZE, l.dpi) };
                let bh = unsafe { GetSystemMetricsForDpi(SM_CYSIZE, l.dpi) };
                (wr[2] - bw * 3 / 2, wr[1] + bh / 2)
            };
            move_cursor(mx, my);
            sleep_ms(150);
            if let Ok(mut g) = st.inner.lock() {
                g.snap_hover = true;
                g.log(format!("snap_hover_cursor_at={mx},{my}"));
            }
        }
        sleep_ms(1200);
        {
            let mut g = match st.inner.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            g.worker_done = true;
        }
        let variant = if custom { "custom" } else { "native" };
        write_shell_report(&st, variant);
        sleep_ms(hold_ms.max(600));
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    });
}

/// Ouvre le menu système (Alt+Espace) depuis le handler clavier CEF.
pub fn open_system_menu() {
    if let Some(st) = state() {
        let hwnd = st.inner.lock().map(|g| g.hwnd).unwrap_or(ptr::null_mut());
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_SYSCOMMAND, SC_KEYMENU as WPARAM, ' ' as isize);
            }
        }
    }
}


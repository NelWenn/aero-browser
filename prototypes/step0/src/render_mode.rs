//! Prototype A — rendu natif Direct2D/DirectWrite : `windows` vs `windows-sys`.
//!
//! Fenêtre Win32 sans CEF, scène identique dessinée par les deux backends,
//! mesures de création, de trames (rafale + cadencées), de redimensionnement,
//! gestion DPI et repeinture sans effacement GDI (pas de scintillement).

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr;
use std::rc::Rc;
use std::time::Instant;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, UpdateWindow, PAINTSTRUCT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClientRect, GetMessageW, GetWindowLongPtrW, KillTimer, LoadCursorW, PostQuitMessage,
    RegisterClassW, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_NCDESTROY, WM_PAINT, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
    CW_USEDEFAULT, IDC_ARROW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SW_SHOW,
};

use crate::d2d_sys::SysGfx;
use crate::d2d_win::{dark, light, rgb, rect, Align, Family, WinGfx};
use crate::util::{self, arg_f32, arg_usize, arg_value, has_flag, write_file, Json};

const CLASS_NAME: &str = "AeroStep0Render";
const LOGICAL_W: f32 = 1100.0;
const LOGICAL_H: f32 = 720.0;
const BURST_FRAMES: usize = 300;
const PACED_FRAMES: usize = 90;
const RESIZE_ITERS: usize = 24;
const WARMUP_FRAMES: usize = 8;

enum Gfx {
    Win(WinGfx),
    Sys(SysGfx),
}

impl Gfx {
    fn attach(&mut self, hwnd: HWND, px_w: u32, px_h: u32, dpi: u32) -> Result<(), String> {
        match self {
            Gfx::Win(g) => g.attach(hwnd, px_w, px_h, dpi),
            Gfx::Sys(g) => g.attach(hwnd as *mut c_void, px_w, px_h, dpi),
        }
    }
    fn resize(&mut self, px_w: u32, px_h: u32) -> Result<(), String> {
        match self {
            Gfx::Win(g) => g.resize(px_w, px_h),
            Gfx::Sys(g) => g.resize(px_w, px_h),
        }
    }
    fn set_dpi(&mut self, dpi: u32) {
        match self {
            Gfx::Win(g) => g.set_dpi(dpi),
            Gfx::Sys(g) => g.set_dpi(dpi),
        }
    }
    fn is_attached(&self) -> bool {
        match self {
            Gfx::Win(g) => g.is_attached(),
            Gfx::Sys(g) => g.is_attached(),
        }
    }
    fn begin_draw(&self) -> Result<(), String> {
        match self {
            Gfx::Win(g) => g.begin_draw(),
            Gfx::Sys(g) => {
                g.begin_draw();
                Ok(())
            }
        }
    }
    fn end_draw(&mut self) -> Result<bool, String> {
        match self {
            Gfx::Win(g) => g.end_draw(),
            Gfx::Sys(g) => g.end_draw(),
        }
    }
    fn recreate_count(&self) -> u32 {
        match self {
            Gfx::Win(g) => g.recreate_count,
            Gfx::Sys(g) => g.recreate_count,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Hold,
    Warmup(usize),
    Burst(usize),
    Resize(usize),
    Paced,
    Done,
}

struct RenderApp {
    hwnd: HWND,
    backend: &'static str,
    gfx: Option<Gfx>,
    out_path: Option<PathBuf>,
    demo: bool,
    hold_ms: usize,
    auto_exit_ms: usize,
    started: Instant,
    phase: Phase,
    burst_times: Vec<f64>,
    paced_times: Vec<f64>,
    resize_times: Vec<f64>,
    warmup_done: usize,
    frame_counter: u32,
    pending_paced: bool,
    insecure_paint: bool,
    dpi_actual: u32,
    dpi_scale: f32,
    target_dpi: u32,
    orig_px: (u32, u32),
    dpi_changed_events: u32,
    erase_calls: u32,
    factory_ms: f64,
    target_ms: f64,
    first_frame_ms: f64,
    window_created_ms: f64,
    benchmark_started: bool,
    error: Option<String>,
    exit_code: i32,
    finished: bool,
}

pub fn run() -> i32 {
    // SAFETY: initialisation COM sur le thread UI.
    let hr = unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(
            ptr::null(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
        )
    };
    if hr < 0 {
        eprintln!("AERO-STEP0 render: CoInitializeEx 0x{:08X}", hr as u32);
    }

    let result = run_inner();

    // SAFETY: équilibre CoInitializeEx.
    unsafe { windows_sys::Win32::System::Com::CoUninitialize() };
    result
}

fn run_inner() -> i32 {
    let backend_arg = arg_value("backend").unwrap_or_else(|| "win".to_string());
    let backend: &'static str = match backend_arg.as_str() {
        "sys" => "sys",
        "win" => "win",
        other => {
            eprintln!("backend inconnu : {other} (attendu: win|sys)");
            return 2;
        }
    };
    let dpi_scale = arg_f32("dpi-scale", 1.0).clamp(0.5, 4.0);
    let demo = has_flag("demo");
    let hold_ms = arg_usize("hold-ms", 0);
    let auto_exit_ms = arg_usize("auto-exit-ms", 0);
    let out_path = arg_value("out").map(PathBuf::from);

    let hinstance = unsafe { GetModuleHandleW(ptr::null()) };
    let class_w = util::wide(CLASS_NAME);
    let title_w = util::wide("AERO Étape 0 — Rendu natif Direct2D/DirectWrite");
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: ptr::null_mut(),
        hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
        // Aucun pinceau de fond : WM_ERASEBKGND est neutralisé pour éviter tout flash.
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: class_w.as_ptr(),
    };
    unsafe { RegisterClassW(&wc) };

    let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
    let create_start = Instant::now();
    // Taille initiale approximative ; le client est ajusté après création.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_w.as_ptr(),
            title_w.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            900,
            600,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        eprintln!("AERO-STEP0 render: CreateWindowExW a échoué");
        return 1;
    }

    let dpi_actual = {
        let d = unsafe { GetDpiForWindow(hwnd) };
        if d == 0 { 96 } else { d }
    };
    let target_dpi = ((96.0 * dpi_scale).round() as u32).max(48);
    let px_w = (LOGICAL_W * target_dpi as f32 / 96.0).round() as i32;
    let px_h = (LOGICAL_H * target_dpi as f32 / 96.0).round() as i32;
    let mut wr = RECT { left: 0, top: 0, right: px_w, bottom: px_h };
    unsafe { AdjustWindowRectEx(&mut wr, style, 0, 0) };
    unsafe {
        SetWindowPos(
            hwnd,
            ptr::null_mut(),
            40,
            40,
            wr.right - wr.left,
            wr.bottom - wr.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }

    let mut app = RenderApp {
        hwnd,
        backend,
        gfx: None,
        out_path,
        demo,
        hold_ms,
        auto_exit_ms,
        started: Instant::now(),
        phase: Phase::Hold,
        burst_times: Vec::new(),
        paced_times: Vec::new(),
        resize_times: Vec::new(),
        warmup_done: 0,
        frame_counter: 0,
        pending_paced: false,
        insecure_paint: false,
        dpi_actual,
        dpi_scale,
        target_dpi,
        orig_px: (px_w.max(1) as u32, px_h.max(1) as u32),
        dpi_changed_events: 0,
        erase_calls: 0,
        factory_ms: 0.0,
        target_ms: 0.0,
        first_frame_ms: 0.0,
        window_created_ms: create_start.elapsed().as_secs_f64() * 1000.0,
        benchmark_started: false,
        error: None,
        exit_code: 0,
        finished: false,
    };

    // Initialisation du backend de rendu (mesurée séparément factory / cible).
    let t0 = Instant::now();
    let gfx_res = match backend {
        "win" => WinGfx::new().map(Gfx::Win),
        _ => SysGfx::new().map(Gfx::Sys),
    };
    app.factory_ms = t0.elapsed().as_secs_f64() * 1000.0;
    match gfx_res {
        Ok(mut g) => {
            let (cw, ch) = client_size(hwnd);
            let t1 = Instant::now();
            let attach = g.attach(hwnd, cw, ch, target_dpi);
            app.target_ms = t1.elapsed().as_secs_f64() * 1000.0;
            if let Err(e) = attach {
                app.error = Some(e);
                app.exit_code = 1;
                app.phase = Phase::Done;
            } else {
                app.gfx = Some(g);
            }
        }
        Err(e) => {
            app.error = Some(e);
            app.exit_code = 1;
            app.phase = Phase::Done;
        }
    }

    let app = Rc::new(RefCell::new(app));
    unsafe {
        SetWindowLongPtrW(hwnd, windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA, Rc::as_ptr(&app) as isize);
    }

    if app.borrow().error.is_none() {
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
        }
        // Première image mesurée depuis la création de la fenêtre.
        let render_res = render_frame(&app);
        app.borrow_mut().first_frame_ms =
            create_start.elapsed().as_secs_f64() * 1000.0;
        if let Some(err) = render_res.err() {
            app.borrow_mut().error = Some(err);
            app.borrow_mut().exit_code = 1;
        }
        unsafe { InvalidateRect(hwnd, ptr::null(), 0) };
        unsafe {
            SetTimer(hwnd, 1, 15, None);
        }
        if demo && app.borrow().auto_exit_ms == 0 {
            app.borrow_mut().auto_exit_ms = 6000;
        }
        app.borrow_mut().started = Instant::now();
    } else {
        // Rien à afficher : écriture immédiate du rapport d'erreur.
        finalize(&app);
        unsafe { DestroyWindow(hwnd) };
    }

    let mut msg = unsafe { std::mem::zeroed() };
    // SAFETY: boucle de messages Win32 classique sur le thread UI.
    while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    let code = app.borrow().exit_code;
    code
}

fn client_size(hwnd: HWND) -> (u32, u32) {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetClientRect(hwnd, &mut r) };
    ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32)
}

fn render_frame(app: &Rc<RefCell<RenderApp>>) -> Result<(), String> {
    let (hwnd, dpi, frame) = {
        let mut a = app.borrow_mut();
        let frame = a.frame_counter;
        a.frame_counter = a.frame_counter.wrapping_add(1);
        (a.hwnd, a.target_dpi, frame)
    };
    let (cw, ch) = client_size(hwnd);
    let scale = dpi as f32 / 96.0;
    let w_dip = cw as f32 / scale;
    let h_dip = ch as f32 / scale;
    let mut a = app.borrow_mut();
    let Some(gfx) = a.gfx.as_mut() else {
        return Ok(());
    };
    if !gfx.is_attached() {
        gfx.attach(hwnd, cw, ch, dpi)?;
    }
    gfx.begin_draw()?;
    let res = match gfx {
        Gfx::Win(g) => draw_scene_win(g, w_dip, h_dip, frame),
        Gfx::Sys(g) => draw_scene_sys(g, w_dip, h_dip, frame),
    };
    let end = gfx.end_draw();
    if let Err(e) = res {
        let _ = end;
        return Err(e);
    }
    let recreate = end?;
    if recreate {
        gfx.attach(hwnd, cw, ch, dpi)?;
    }
    Ok(())
}

fn render_measured(app: &Rc<RefCell<RenderApp>>) -> f64 {
    let start = Instant::now();
    let err = render_frame(app);
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    if let Err(e) = err {
        let mut a = app.borrow_mut();
        if a.error.is_none() {
            a.error = Some(e);
            a.exit_code = 1;
            a.phase = Phase::Done;
        }
    }
    ms
}

// ---------------------------------------------------------------------------
// Scène commune (mêmes primitives et mêmes coordonnées dans les deux backends)
// ---------------------------------------------------------------------------

fn draw_scene_win(g: &mut WinGfx, w: f32, h: f32, frame: u32) -> Result<(), String> {
    g.clear(rgb(light::CHROME))?;
    let sidebar_w = 260.0f32.min(w * 0.32);
    let card_x = sidebar_w + 32.0;
    let card_w = (w - card_x - 32.0).max(120.0);

    // Barre d'en-tête + barre d'adresse.
    g.fill_rect(&rect(0.0, 0.0, w, 48.0), rgb(light::CHROME))?;
    let addr_x = (sidebar_w + 12.0).min(w - 120.0);
    let addr_r = rect(addr_x, 8.0, (w - 16.0).max(addr_x + 80.0), 40.0);
    g.fill_round_rect(&addr_r, 10.0, rgb(light::SUNKEN))?;
    g.text(
        &rect(addr_x + 14.0, 15.0, w - 24.0, 38.0),
        "aero://newtab",
        13.0,
        400,
        rgb(light::TEXT_SECONDARY),
        Align::Left,
        Family::Text,
        false,
    )?;

    // Sidebar.
    g.fill_rect(&rect(0.0, 0.0, sidebar_w, h), rgb(light::SIDEBAR))?;
    g.text(
        &rect(20.0, 14.0, sidebar_w - 20.0, 40.0),
        "AERO",
        15.0,
        600,
        rgb(light::TEXT_PRIMARY),
        Align::Left,
        Family::Display,
        false,
    )?;
    g.text(
        &rect(20.0, 66.0, sidebar_w - 20.0, 84.0),
        "FAVORIS",
        11.0,
        600,
        rgb(light::TEXT_TERTIARY),
        Align::Left,
        Family::Text,
        false,
    )?;
    for i in 0..4 {
        let x = 20.0 + i as f32 * 56.0;
        if x + 36.0 < sidebar_w {
            g.fill_round_rect(&rect(x, 88.0, x + 36.0, 124.0), 8.0, rgb(light::SUNKEN))?;
            g.fill_ellipse(x + 18.0, 106.0, 7.0, 7.0, rgb(light::TEXT_TERTIARY))?;
        }
    }
    g.text(
        &rect(20.0, 142.0, sidebar_w - 20.0, 160.0),
        "ONGLETS",
        11.0,
        600,
        rgb(light::TEXT_TERTIARY),
        Align::Left,
        Family::Text,
        false,
    )?;
    if sidebar_w > 180.0 {
        g.fill_round_rect(&rect(10.0, 166.0, sidebar_w - 10.0, 202.0), 8.0, rgb(light::SELECTED))?;
        g.fill_round_rect(&rect(10.0, 172.0, 13.0, 196.0), 1.5, rgb(light::ACCENT))?;
        g.text(
            &rect(24.0, 174.0, sidebar_w - 18.0, 194.0),
            "AERO — Nouvel onglet",
            13.0,
            600,
            rgb(light::TEXT_PRIMARY),
            Align::Left,
            Family::Text,
            false,
        )?;
        let rows = ["Documentation Rust", "Rust Blog", "GitHub — Aero", "Historique", "Paramètres"];
        for (i, label) in rows.iter().enumerate() {
            let y = 210.0 + i as f32 * 36.0;
            if y + 30.0 < h - 16.0 {
                g.fill_ellipse(28.0, y + 13.0, 4.5, 4.5, rgb(light::TEXT_TERTIARY))?;
                g.text(
                    &rect(42.0, y + 3.0, sidebar_w - 12.0, y + 25.0),
                    label,
                    13.0,
                    400,
                    rgb(light::TEXT_SECONDARY),
                    Align::Left,
                    Family::Text,
                    false,
                )?;
            }
        }
        let plus_y = (h - 58.0).max(202.0);
        g.draw_line(sidebar_w - 46.0, plus_y + 16.0, sidebar_w - 34.0, plus_y + 16.0, rgb(light::ACCENT), 2.0)?;
        g.draw_line(sidebar_w - 40.0, plus_y + 10.0, sidebar_w - 40.0, plus_y + 22.0, rgb(light::ACCENT), 2.0)?;
        g.text(
            &rect(20.0, plus_y + 6.0, sidebar_w - 48.0, plus_y + 28.0),
            "Nouvel onglet",
            13.0,
            600,
            rgb(light::TEXT_PRIMARY),
            Align::Left,
            Family::Text,
            false,
        )?;
    }

    // Contenu.
    g.fill_rect(&rect(sidebar_w, 48.0, w, h), rgb(light::CONTENT))?;
    let card_h = 214.0f32.min((h - 110.0).max(150.0));
    let card = rect(card_x, 76.0, card_x + card_w, 76.0 + card_h);
    g.fill_round_rect(&card, 12.0, rgb(light::CHROME))?;
    g.stroke_round_rect(&card, 12.0, rgb(light::BORDER_SUBTLE), 1.0)?;
    g.fill_round_rect(&rect(card_x + 24.0, 100.0, card_x + 28.0, 128.0), 2.0, rgb(light::ACCENT))?;
    g.text(
        &rect(card_x + 40.0, 96.0, card_x + card_w - 24.0, 132.0),
        "Rendu natif Direct2D + DirectWrite",
        26.0,
        600,
        rgb(light::TEXT_PRIMARY),
        Align::Left,
        Family::Display,
        false,
    )?;
    g.text(
        &rect(card_x + 40.0, 132.0, card_x + card_w - 24.0, 154.0),
        "Même scène, deux backends : crate windows (COM typé) et windows-sys (FFI brute)",
        13.0,
        400,
        rgb(light::TEXT_SECONDARY),
        Align::Left,
        Family::Text,
        false,
    )?;
    g.text(
        &rect(card_x + 24.0, 160.0, card_x + card_w - 24.0, 220.0),
        "La coque AERO est dessinée en natif : surfaces, formes arrondies, texte Segoe UI Variable et icônes vectorielles. Aucun cadre web n'est utilisé pour l'interface.",
        14.0,
        400,
        rgb(light::TEXT_PRIMARY),
        Align::Left,
        Family::Text,
        true,
    )?;
    let btn = rect(card_x + 24.0, 76.0 + card_h - 48.0, card_x + 196.0, 76.0 + card_h - 12.0);
    g.fill_round_rect(&btn, 8.0, rgb(light::ACCENT))?;
    g.draw_line(card_x + 40.0, 76.0 + card_h - 30.0, card_x + 52.0, 76.0 + card_h - 30.0, rgb(0xFFFFFF), 2.0)?;
    g.draw_line(card_x + 46.0, 76.0 + card_h - 36.0, card_x + 46.0, 76.0 + card_h - 24.0, rgb(0xFFFFFF), 2.0)?;
    g.text(
        &rect(card_x + 62.0, 76.0 + card_h - 37.0, card_x + 196.0, 76.0 + card_h - 14.0),
        "Nouvel onglet",
        12.0,
        600,
        rgb(0xFFFFFF),
        Align::Left,
        Family::Text,
        false,
    )?;
    g.fill_ellipse(card_x + card_w - 44.0, 76.0 + card_h - 30.0, 14.0, 14.0, rgb(light::ACCENT_SUBTLE))?;
    g.fill_ellipse(card_x + card_w - 44.0, 76.0 + card_h - 30.0, 5.0, 5.0, rgb(light::ACCENT))?;

    // Pastille animée (contenu changeant à chaque trame, mesure de fluidité).
    let pill_x = card_x + card_w - 180.0 + ((frame * 5) % 140) as f32;
    g.fill_round_rect(
        &rect(pill_x, 76.0 + card_h - 36.0, pill_x + 52.0, 76.0 + card_h - 26.0),
        5.0,
        rgb(light::ACCENT_SUBTLE),
    )?;
    g.fill_round_rect(
        &rect(pill_x, 76.0 + card_h - 36.0, pill_x + 18.0 + ((frame * 2) % 34) as f32, 76.0 + card_h - 26.0),
        5.0,
        rgb(light::ACCENT),
    )?;

    // Liste virtuelle simple sous la carte.
    let list_y = 76.0 + card_h + 20.0;
    let rows_visible = (((h - list_y - 16.0) / 38.0).floor() as i32).clamp(0, 12) as usize;
    for i in 0..rows_visible {
        let y = list_y + i as f32 * 38.0;
        let row = rect(card_x, y, card_x + card_w, y + 34.0);
        let fill = if i % 2 == 0 { light::CHROME } else { light::SUNKEN };
        g.fill_round_rect(&row, 8.0, rgb(fill))?;
        g.fill_ellipse(card_x + 20.0, y + 17.0, 5.0, 5.0, rgb(light::ACCENT))?;
        g.text(
            &rect(card_x + 36.0, y + 8.0, card_x + card_w - 16.0, y + 28.0),
            &format!("Ligne {} — élément de liste virtualisée", i + 1),
            13.0,
            400,
            rgb(light::TEXT_PRIMARY),
            Align::Left,
            Family::Text,
            false,
        )?;
        g.text(
            &rect(card_x + card_w - 120.0, y + 8.0, card_x + card_w - 14.0, y + 28.0),
            "Ctrl+1",
            11.5,
            400,
            rgb(light::TEXT_TERTIARY),
            Align::Right,
            Family::Text,
            false,
        )?;
    }

    // Pied de barre : thème sombre en rappel (vérifie les couleurs des deux thèmes).
    if h > 60.0 {
        g.fill_round_rect(&rect(0.0, h - 2.0, w, h), 0.0, rgb(dark::CHROME))?;
    }
    Ok(())
}

fn draw_scene_sys(g: &mut SysGfx, w: f32, h: f32, frame: u32) -> Result<(), String> {
    use crate::d2d_sys::{rect as srect, rgb as srgb, rgba as srgba};
    g.clear(srgb(light::CHROME))?;
    let sidebar_w = 260.0f32.min(w * 0.32);
    let card_x = sidebar_w + 32.0;
    let card_w = (w - card_x - 32.0).max(120.0);

    g.fill_rect(&srect(0.0, 0.0, w, 48.0), srgb(light::CHROME))?;
    let addr_x = (sidebar_w + 12.0).min(w - 120.0);
    g.fill_round_rect(&srect(addr_x, 8.0, (w - 16.0).max(addr_x + 80.0), 40.0), 10.0, srgb(light::SUNKEN))?;
    g.text(
        &srect(addr_x + 14.0, 15.0, w - 24.0, 38.0),
        "aero://newtab",
        13.0,
        400,
        srgb(light::TEXT_SECONDARY),
        Align::Left,
        Family::Text,
    )?;

    g.fill_rect(&srect(0.0, 0.0, sidebar_w, h), srgb(light::SIDEBAR))?;
    g.text(
        &srect(20.0, 14.0, sidebar_w - 20.0, 40.0),
        "AERO",
        15.0,
        600,
        srgb(light::TEXT_PRIMARY),
        Align::Left,
        Family::Display,
    )?;
    g.text(
        &srect(20.0, 66.0, sidebar_w - 20.0, 84.0),
        "FAVORIS",
        11.0,
        600,
        srgb(light::TEXT_TERTIARY),
        Align::Left,
        Family::Text,
    )?;
    for i in 0..4 {
        let x = 20.0 + i as f32 * 56.0;
        if x + 36.0 < sidebar_w {
            g.fill_round_rect(&srect(x, 88.0, x + 36.0, 124.0), 8.0, srgb(light::SUNKEN))?;
            g.fill_ellipse(x + 18.0, 106.0, 7.0, 7.0, srgb(light::TEXT_TERTIARY))?;
        }
    }
    g.text(
        &srect(20.0, 142.0, sidebar_w - 20.0, 160.0),
        "ONGLETS",
        11.0,
        600,
        srgb(light::TEXT_TERTIARY),
        Align::Left,
        Family::Text,
    )?;
    if sidebar_w > 180.0 {
        g.fill_round_rect(&srect(10.0, 166.0, sidebar_w - 10.0, 202.0), 8.0, srgb(light::SELECTED))?;
        g.fill_round_rect(&srect(10.0, 172.0, 13.0, 196.0), 1.5, srgb(light::ACCENT))?;
        g.text(
            &srect(24.0, 174.0, sidebar_w - 18.0, 194.0),
            "AERO — Nouvel onglet",
            13.0,
            600,
            srgb(light::TEXT_PRIMARY),
            Align::Left,
            Family::Text,
        )?;
        let rows = ["Documentation Rust", "Rust Blog", "GitHub — Aero", "Historique", "Paramètres"];
        for (i, label) in rows.iter().enumerate() {
            let y = 210.0 + i as f32 * 36.0;
            if y + 30.0 < h - 16.0 {
                g.fill_ellipse(28.0, y + 13.0, 4.5, 4.5, srgb(light::TEXT_TERTIARY))?;
                g.text(
                    &srect(42.0, y + 3.0, sidebar_w - 12.0, y + 25.0),
                    label,
                    13.0,
                    400,
                    srgb(light::TEXT_SECONDARY),
                    Align::Left,
                    Family::Text,
                )?;
            }
        }
        let plus_y = (h - 58.0).max(202.0);
        g.draw_line(sidebar_w - 46.0, plus_y + 16.0, sidebar_w - 34.0, plus_y + 16.0, srgb(light::ACCENT), 2.0)?;
        g.draw_line(sidebar_w - 40.0, plus_y + 10.0, sidebar_w - 40.0, plus_y + 22.0, srgb(light::ACCENT), 2.0)?;
        g.text(
            &srect(20.0, plus_y + 6.0, sidebar_w - 48.0, plus_y + 28.0),
            "Nouvel onglet",
            13.0,
            600,
            srgb(light::TEXT_PRIMARY),
            Align::Left,
            Family::Text,
        )?;
    }

    g.fill_rect(&srect(sidebar_w, 48.0, w, h), srgb(light::CONTENT))?;
    let card_h = 214.0f32.min((h - 110.0).max(150.0));
    let card = srect(card_x, 76.0, card_x + card_w, 76.0 + card_h);
    g.fill_round_rect(&card, 12.0, srgb(light::CHROME))?;
    g.stroke_round_rect(&card, 12.0, srgb(light::BORDER_SUBTLE), 1.0)?;
    g.fill_round_rect(&srect(card_x + 24.0, 100.0, card_x + 28.0, 128.0), 2.0, srgb(light::ACCENT))?;
    g.text(
        &srect(card_x + 40.0, 96.0, card_x + card_w - 24.0, 132.0),
        "Rendu natif Direct2D + DirectWrite",
        26.0,
        600,
        srgb(light::TEXT_PRIMARY),
        Align::Left,
        Family::Display,
    )?;
    g.text(
        &srect(card_x + 40.0, 132.0, card_x + card_w - 24.0, 154.0),
        "Même scène, deux backends : crate windows (COM typé) et windows-sys (FFI brute)",
        13.0,
        400,
        srgb(light::TEXT_SECONDARY),
        Align::Left,
        Family::Text,
    )?;
    // Le backend brut n'expose pas le retour à la ligne automatique : lignes explicites.
    g.text(
        &srect(card_x + 24.0, 160.0, card_x + card_w - 24.0, 180.0),
        "La coque AERO est dessinée en natif : surfaces, formes arrondies, texte Segoe UI Variable",
        14.0,
        400,
        srgb(light::TEXT_PRIMARY),
        Align::Left,
        Family::Text,
    )?;
    g.text(
        &srect(card_x + 24.0, 180.0, card_x + card_w - 24.0, 200.0),
        "et icônes vectorielles. Aucun cadre web n'est utilisé pour l'interface.",
        14.0,
        400,
        srgb(light::TEXT_PRIMARY),
        Align::Left,
        Family::Text,
    )?;
    g.fill_round_rect(&srect(card_x + 24.0, 76.0 + card_h - 48.0, card_x + 196.0, 76.0 + card_h - 12.0), 8.0, srgb(light::ACCENT))?;
    g.draw_line(card_x + 40.0, 76.0 + card_h - 30.0, card_x + 52.0, 76.0 + card_h - 30.0, srgb(0xFFFFFF), 2.0)?;
    g.draw_line(card_x + 46.0, 76.0 + card_h - 36.0, card_x + 46.0, 76.0 + card_h - 24.0, srgb(0xFFFFFF), 2.0)?;
    g.text(
        &srect(card_x + 62.0, 76.0 + card_h - 37.0, card_x + 196.0, 76.0 + card_h - 14.0),
        "Nouvel onglet",
        12.0,
        600,
        srgb(0xFFFFFF),
        Align::Left,
        Family::Text,
    )?;
    g.fill_ellipse(card_x + card_w - 44.0, 76.0 + card_h - 30.0, 14.0, 14.0, srgb(light::ACCENT_SUBTLE))?;
    g.fill_ellipse(card_x + card_w - 44.0, 76.0 + card_h - 30.0, 5.0, 5.0, srgb(light::ACCENT))?;
    let pill_x = card_x + card_w - 180.0 + ((frame * 5) % 140) as f32;
    g.fill_round_rect(&srect(pill_x, 76.0 + card_h - 36.0, pill_x + 52.0, 76.0 + card_h - 26.0), 5.0, srgb(light::ACCENT_SUBTLE))?;
    g.fill_round_rect(
        &srect(pill_x, 76.0 + card_h - 36.0, pill_x + 18.0 + ((frame * 2) % 34) as f32, 76.0 + card_h - 26.0),
        5.0,
        srgba(light::ACCENT, 1.0),
    )?;
    let list_y = 76.0 + card_h + 20.0;
    let rows_visible = (((h - list_y - 16.0) / 38.0).floor() as i32).clamp(0, 12) as usize;
    for i in 0..rows_visible {
        let y = list_y + i as f32 * 38.0;
        let fill = if i % 2 == 0 { light::CHROME } else { light::SUNKEN };
        g.fill_round_rect(&srect(card_x, y, card_x + card_w, y + 34.0), 8.0, srgb(fill))?;
        g.fill_ellipse(card_x + 20.0, y + 17.0, 5.0, 5.0, srgb(light::ACCENT))?;
        g.text(
            &srect(card_x + 36.0, y + 8.0, card_x + card_w - 134.0, y + 28.0),
            &format!("Ligne {} — élément de liste virtualisée", i + 1),
            13.0,
            400,
            srgb(light::TEXT_PRIMARY),
            Align::Left,
            Family::Text,
        )?;
        g.text(
            &srect(card_x + card_w - 124.0, y + 8.0, card_x + card_w - 14.0, y + 28.0),
            "Ctrl+1",
            11.5,
            400,
            srgb(light::TEXT_TERTIARY),
            Align::Right,
            Family::Text,
        )?;
    }
    if h > 60.0 {
        g.fill_round_rect(&srect(0.0, h - 2.0, w, h), 0.0, srgb(dark::CHROME))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Machine à états (timer 15 ms)
// ---------------------------------------------------------------------------

fn on_tick(app: &Rc<RefCell<RenderApp>>) {
    let (phase, hwnd, elapsed_ms) = {
        let a = app.borrow();
        (a.phase, a.hwnd, a.started.elapsed().as_secs_f64() * 1000.0)
    };
    match phase {
        Phase::Done => {}
        Phase::Hold => {
            let (demo, hold_ms, auto_exit_ms) = {
                let a = app.borrow();
                (a.demo, a.hold_ms, a.auto_exit_ms)
            };
            if demo {
                if elapsed_ms >= auto_exit_ms as f64 {
                    finalize(app);
                    unsafe {
                        KillTimer(hwnd, 1);
                        DestroyWindow(hwnd);
                    }
                }
            } else if elapsed_ms >= hold_ms as f64 {
                let mut a = app.borrow_mut();
                a.benchmark_started = true;
                a.phase = Phase::Warmup(0);
                a.warmup_done = 0;
            }
        }
        Phase::Warmup(done) => {
            if done < WARMUP_FRAMES {
                render_measured(app);
                let mut a = app.borrow_mut();
                if a.error.is_some() {
                    return;
                }
                a.phase = Phase::Warmup(done + 1);
            } else {
                app.borrow_mut().phase = Phase::Burst(0);
            }
        }
        Phase::Burst(done) => {
            if done < BURST_FRAMES {
                let ms = render_measured(app);
                let mut a = app.borrow_mut();
                if a.error.is_some() {
                    return;
                }
                a.burst_times.push(ms);
                a.phase = Phase::Burst(done + 1);
            } else {
                app.borrow_mut().phase = Phase::Resize(0);
            }
        }
        Phase::Resize(iter) => {
            if iter < RESIZE_ITERS {
                let started = Instant::now();
                let (target_px_w, target_px_h, _orig_px) = {
                    let a = app.borrow();
                    let (ow, oh) = a.orig_px;
                    let (cur_w, _) = client_size(a.hwnd);
                    let mut new_client_w = if iter % 2 == 0 { ow * 82 / 100 } else { ow };
                    if new_client_w < 420 {
                        new_client_w = 420;
                    }
                    let _ = cur_w;
                    (new_client_w, oh, (ow, oh))
                };
                // Ajuste la taille externe pour obtenir la largeur client voulue.
                let (cur_cw, _) = client_size(hwnd);
                let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wr) };
                let cur_ow = (wr.right - wr.left).max(1) as u32;
                let cur_oh = (wr.bottom - wr.top).max(1) as u32;
                let delta_w = cur_ow as i32 - cur_cw as i32;
                let (_, cur_ch) = client_size(hwnd);
                let delta_h = cur_oh as i32 - cur_ch as i32;
                unsafe {
                    SetWindowPos(
                        hwnd,
                        ptr::null_mut(),
                        0,
                        0,
                        target_px_w as i32 + delta_w,
                        target_px_h as i32 + delta_h,
                        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                // Peinture synchrone après redimensionnement.
                let _ = render_measured(app);
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                let mut a = app.borrow_mut();
                if a.error.is_some() {
                    return;
                }
                a.resize_times.push(ms);
                a.phase = Phase::Resize(iter + 1);
            } else {
                // Restaure la taille d'origine.
                let (ow, oh) = app.borrow().orig_px;
                let (cur_cw, cur_ch) = client_size(hwnd);
                let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wr) };
                let delta_w = ((wr.right - wr.left) - cur_cw as i32).max(0);
                let delta_h = ((wr.bottom - wr.top) - cur_ch as i32).max(0);
                unsafe {
                    SetWindowPos(
                        hwnd,
                        ptr::null_mut(),
                        0,
                        0,
                        ow as i32 + delta_w,
                        oh as i32 + delta_h,
                        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                let mut a = app.borrow_mut();
                a.phase = Phase::Paced;
                a.pending_paced = false;
            }
        }
        Phase::Paced => {
            let action = {
                let mut a = app.borrow_mut();
                if a.pending_paced {
                    0
                } else if a.paced_times.len() >= PACED_FRAMES {
                    a.phase = Phase::Done;
                    2
                } else {
                    a.pending_paced = true;
                    1
                }
            };
            if action == 1 {
                unsafe { InvalidateRect(hwnd, ptr::null(), 0) };
            } else if action == 2 {
                finalize(app);
                unsafe {
                    KillTimer(hwnd, 1);
                    DestroyWindow(hwnd);
                }
                return;
            }
        }
    }
    if app.borrow().phase == Phase::Done && !app.borrow().finished {
        finalize(app);
        unsafe {
            KillTimer(hwnd, 1);
            DestroyWindow(hwnd);
        }
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn stats(values: &[f64]) -> (f64, f64, f64, f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0, 0.0, 0.0, 0.0);
    }
    let mut s = values.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let avg = s.iter().sum::<f64>() / s.len() as f64;
    (avg, percentile(&s, 0.50), percentile(&s, 0.95), percentile(&s, 0.99), *s.last().unwrap_or(&0.0))
}

fn finalize(app: &Rc<RefCell<RenderApp>>) {
    let mut a = app.borrow_mut();
    if a.finished {
        return;
    }
    a.finished = true;
    let (b_avg, b_p50, b_p95, b_p99, b_max) = stats(&a.burst_times);
    let (p_avg, p_p50, p_p95, p_p99, p_max) = stats(&a.paced_times);
    let (r_avg, _, _, r_p95, r_max) = stats(&a.resize_times);
    let stdout_summary = format!(
        "AERO-STEP0 render backend={} arch={} frames={} avg_ms={:.3} p95_ms={:.3} resize_avg_ms={:.3} dpi={} target_dpi={} error={}",
        a.backend,
        std::env::consts::ARCH,
        a.burst_times.len(),
        b_avg,
        b_p95,
        r_avg,
        a.dpi_actual,
        a.target_dpi,
        a.error.clone().unwrap_or_default(),
    );
    println!("{stdout_summary}");
    let report = Json::obj()
        .set("prototype", "A-rendu-natif")
        .set("backend", a.backend)
        .set(
            "backend_description",
            if a.backend == "win" {
                "crate windows 0.61 (COM Direct2D/DirectWrite typé) + windows-sys pour Win32"
            } else {
                "windows-sys 0.61 + FFI COM brute (tables de fonctions virtuelles manuelles)"
            },
        )
        .set("arch", std::env::consts::ARCH)
        .set("os", std::env::consts::OS)
        .set("dpi_actual", a.dpi_actual)
        .set("dpi_scale", a.dpi_scale)
        .set("dpi_simulated", (a.dpi_scale - 1.0).abs() > 0.001)
        .set("target_dpi", a.target_dpi)
        .set("dpi_changed_events", a.dpi_changed_events)
        .set("gdi_erase_calls", a.erase_calls)
        .set("window_logical_dip", Json::Arr(vec![LOGICAL_W.into(), LOGICAL_H.into()]))
        .set("window_pixel_at_start", Json::Arr(vec![a.orig_px.0.into(), a.orig_px.1.into()]))
        .set("window_create_ms", a.window_created_ms)
        .set("factory_create_ms", a.factory_ms)
        .set("render_target_create_ms", a.target_ms)
        .set("first_frame_ms", a.first_frame_ms)
        .set("recreate_target_count", a.gfx.as_ref().map(Gfx::recreate_count).unwrap_or(0))
        .set(
            "burst",
            Json::obj()
                .set("frames", a.burst_times.len())
                .set("avg_ms", b_avg)
                .set("p50_ms", b_p50)
                .set("p95_ms", b_p95)
                .set("p99_ms", b_p99)
                .set("max_ms", b_max)
                .set("fps_equivalent_avg", if b_avg > 0.0 { 1000.0 / b_avg } else { 0.0 }),
        )
        .set(
            "paced",
            Json::obj()
                .set("target_interval_ms", 15.0)
                .set("frames", a.paced_times.len())
                .set("avg_ms", p_avg)
                .set("p50_ms", p_p50)
                .set("p95_ms", p_p95)
                .set("p99_ms", p_p99)
                .set("max_ms", p_max),
        )
        .set(
            "resize",
            Json::obj()
                .set("iterations", a.resize_times.len())
                .set("avg_ms_including_render", r_avg)
                .set("p95_ms", r_p95)
                .set("max_ms", r_max),
        )
        .set("error", a.error.clone().unwrap_or_default());
    if let Some(path) = a.out_path.clone() {
        if let Err(e) = write_file(&path, &report.to_pretty()) {
            eprintln!("AERO-STEP0 render: {e}");
            a.exit_code = 1;
        }
    }
    if a.error.is_some() {
        eprintln!("AERO-STEP0 render erreur: {}", a.error.clone().unwrap_or_default());
    }
}

// ---------------------------------------------------------------------------
// Procédure de fenêtre
// ---------------------------------------------------------------------------

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let state_ptr = unsafe {
        GetWindowLongPtrW(
            hwnd,
            windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
        ) as *const RefCell<RenderApp>
    };
    if msg == WM_NCDESTROY {
        if !state_ptr.is_null() {
            unsafe {
                SetWindowLongPtrW(
                    hwnd,
                    windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                    0,
                );
                drop(Rc::from_raw(state_ptr as *const std::cell::RefCell<RenderApp>));
            }
        }
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    if state_ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let cell = unsafe { &*state_ptr };
    match msg {
        WM_ERASEBKGND => {
            if let Ok(mut a) = cell.try_borrow_mut() {
                a.erase_calls = a.erase_calls.saturating_add(1);
            }
            1 // pas d'effacement GDI : évite le scintillement
        }
        WM_SIZE => {
            let (cw, ch) = (
                (lparam & 0xFFFF) as u32,
                ((lparam >> 16) & 0xFFFF) as u32,
            );
            if let Ok(mut a) = cell.try_borrow_mut() {
                if let Some(gfx) = a.gfx.as_mut() {
                    if gfx.is_attached() {
                        let _ = gfx.resize(cw.max(1), ch.max(1));
                    }
                }
            }
            0
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam >> 16) & 0xFFFF) as u32;
            let suggested = lparam as *const RECT;
            if let Ok(mut a) = cell.try_borrow_mut() {
                a.dpi_changed_events = a.dpi_changed_events.saturating_add(1);
                a.dpi_actual = new_dpi;
                let new_target = ((new_dpi as f32 * a.dpi_scale).round() as u32).max(48);
                a.target_dpi = new_target;
                if let Some(gfx) = a.gfx.as_mut() {
                    gfx.set_dpi(new_target);
                }
            }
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
            }
            unsafe { InvalidateRect(hwnd, ptr::null(), 0) };
            0
        }
        WM_PAINT => {
            let mut ps = unsafe { std::mem::zeroed::<PAINTSTRUCT>() };
            let _hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let should_draw = cell
                .try_borrow()
                .map(|a| a.error.is_none() && a.gfx.is_some())
                .unwrap_or(false);
            if should_draw {
                let paced = cell
                    .try_borrow()
                    .map(|a| a.phase == Phase::Paced && a.pending_paced)
                    .unwrap_or(false);
                let start = Instant::now();
                let res = render_frame_from_cell(cell);
                let ms = start.elapsed().as_secs_f64() * 1000.0;
                if let Ok(mut a) = cell.try_borrow_mut() {
                    if let Err(e) = res {
                        if a.error.is_none() {
                            a.error = Some(e);
                            a.exit_code = 1;
                            a.phase = Phase::Done;
                        }
                    } else if paced {
                        a.paced_times.push(ms);
                        a.pending_paced = false;
                    }
                }
            }
            unsafe { EndPaint(hwnd, &ps) };
            0
        }
        WM_TIMER => {
            if wparam == 1 {
                // SAFETY: le Rc vivant est stocké dans GWLP_USERDATA jusqu'à WM_NCDESTROY.
                let rc = unsafe { Rc::from_raw(state_ptr as *const RefCell<RenderApp>) };
                on_tick(&rc);
                std::mem::forget(rc);
            }
            0
        }
        WM_CLOSE => {
            let done = cell
                .try_borrow()
                .map(|a| a.phase == Phase::Done || a.demo)
                .unwrap_or(true);
            if done {
                let rc = unsafe { Rc::from_raw(state_ptr as *const RefCell<RenderApp>) };
                finalize(&rc);
                std::mem::forget(rc);
                unsafe { DestroyWindow(hwnd) };
            } else {
                unsafe {
                    KillTimer(hwnd, 1);
                    DestroyWindow(hwnd);
                }
            }
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn render_frame_from_cell(cell: &RefCell<RenderApp>) -> Result<(), String> {
    let (hwnd, dpi, frame, w_dip, h_dip) = {
        let mut a = cell.borrow_mut();
        let hwnd = a.hwnd;
        let dpi = a.target_dpi;
        let frame = a.frame_counter;
        a.frame_counter = a.frame_counter.wrapping_add(1);
        let (cw, ch) = client_size(hwnd);
        let scale = dpi as f32 / 96.0;
        (hwnd, dpi, frame, cw as f32 / scale, ch as f32 / scale)
    };
    let mut a = cell.borrow_mut();
    let Some(gfx) = a.gfx.as_mut() else {
        return Ok(());
    };
    if !gfx.is_attached() {
        let (cw, ch) = client_size(hwnd);
        gfx.attach(hwnd, cw, ch, dpi)?;
    }
    gfx.begin_draw()?;
    let res = match gfx {
        Gfx::Win(g) => draw_scene_win(g, w_dip, h_dip, frame),
        Gfx::Sys(g) => draw_scene_sys(g, w_dip, h_dip, frame),
    };
    let end = gfx.end_draw();
    if let Err(e) = res {
        let _ = end;
        return Err(e);
    }
    let recreate = end?;
    if recreate {
        let (cw, ch) = client_size(hwnd);
        gfx.attach(hwnd, cw, ch, dpi)?;
    }
    Ok(())
}

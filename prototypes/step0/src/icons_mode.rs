//! Prototype B — icônes Lucide officielles converties au build en géométries
//! Direct2D vectorielles, testées à plusieurs tailles, couleurs et DPI.

use std::cell::RefCell;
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
    RegisterClassW, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage,
    WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_NCDESTROY, WM_PAINT, WM_SIZE, WM_TIMER,
    WNDCLASSW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, IDC_ARROW, SWP_NOACTIVATE,
    SWP_NOZORDER, SW_SHOW,
};

use crate::d2d_win::{Align, Family, WinGfx, dark, icon_command_counts, light, rect, rgb};
use crate::icons::REQUIRED_ICONS;
use crate::util::{self, arg_f32, arg_usize, arg_value, write_file, Json};

const CLASS_NAME: &str = "AeroStep0Icons";
const LOGICAL_W: f32 = 1200.0;
const LOGICAL_H: f32 = 820.0;
const SIZES: [f32; 5] = [16.0, 20.0, 24.0, 32.0, 48.0];

struct IconApp {
    hwnd: HWND,
    gfx: Option<WinGfx>,
    out_path: Option<PathBuf>,
    auto_exit_ms: usize,
    dpi_actual: u32,
    dpi_scale: f32,
    target_dpi: u32,
    started: Instant,
    factory_ms: f64,
    target_ms: f64,
    first_frame_ms: f64,
    created: Instant,
    error: Option<String>,
    exit_code: i32,
    finished: bool,
    frame_counter: u32,
}

pub fn run() -> i32 {
    let hr = unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(
            ptr::null(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
        )
    };
    if hr < 0 {
        eprintln!("AERO-STEP0 icons: CoInitializeEx 0x{:08X}", hr as u32);
    }
    let result = run_inner();
    unsafe { windows_sys::Win32::System::Com::CoUninitialize() };
    result
}

fn run_inner() -> i32 {
    let dpi_scale = arg_f32("dpi-scale", 1.0).clamp(0.5, 4.0);
    let out_path = arg_value("out").map(PathBuf::from);
    let auto_exit_ms = arg_usize("auto-exit-ms", 0);

    let hinstance = unsafe { GetModuleHandleW(ptr::null()) };
    let class_w = util::wide(CLASS_NAME);
    let title_w = util::wide("AERO Étape 0 — Icônes Lucide natives");
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: ptr::null_mut(),
        hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: class_w.as_ptr(),
    };
    unsafe { RegisterClassW(&wc) };
    let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
    let create_start = Instant::now();
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_w.as_ptr(),
            title_w.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            800,
            600,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        eprintln!("AERO-STEP0 icons: CreateWindowExW a échoué");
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
            30,
            30,
            wr.right - wr.left,
            wr.bottom - wr.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }

    let mut app = IconApp {
        hwnd,
        gfx: None,
        out_path,
        auto_exit_ms: if auto_exit_ms == 0 && arg_value("out").is_some() { 1800 } else { auto_exit_ms },
        dpi_actual,
        dpi_scale,
        target_dpi,
        started: Instant::now(),
        factory_ms: 0.0,
        target_ms: 0.0,
        first_frame_ms: 0.0,
        created: create_start,
        error: None,
        exit_code: 0,
        finished: false,
        frame_counter: 0,
    };
    let t0 = Instant::now();
    match WinGfx::new() {
        Ok(mut g) => {
            app.factory_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let (cw, ch) = client_size(hwnd);
            let t1 = Instant::now();
            let res = g.attach(hwnd, cw, ch, target_dpi);
            app.target_ms = t1.elapsed().as_secs_f64() * 1000.0;
            match res {
                Ok(()) => app.gfx = Some(g),
                Err(e) => {
                    app.error = Some(e);
                    app.exit_code = 1;
                }
            }
        }
        Err(e) => {
            app.error = Some(e);
            app.exit_code = 1;
        }
    }

    let app = Rc::new(RefCell::new(app));
    unsafe {
        SetWindowLongPtrW(
            hwnd,
            windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            Rc::as_ptr(&app) as isize,
        );
    }
    if app.borrow().error.is_none() {
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
        }
        let _ = paint(&app);
        app.borrow_mut().first_frame_ms = create_start.elapsed().as_secs_f64() * 1000.0;
        app.borrow_mut().started = Instant::now();
        if app.borrow().auto_exit_ms == 0 {
            // Sans --auto-exit-ms, la fenêtre reste ouverte jusqu'à fermeture manuelle.
        }
        unsafe { SetTimer(hwnd, 1, 50, None) };
    } else {
        finalize(&app);
        unsafe { DestroyWindow(hwnd) };
    }

    let mut msg = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    app.borrow().exit_code
}

fn client_size(hwnd: HWND) -> (u32, u32) {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetClientRect(hwnd, &mut r) };
    ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32)
}

fn paint(app: &Rc<RefCell<IconApp>>) -> Result<(), String> {
    let start = Instant::now();
    let mut a = app.borrow_mut();
    let hwnd = a.hwnd;
    let target_dpi = a.target_dpi;
    let cw_ch = client_size(hwnd);
    let cw = cw_ch.0;
    let ch = cw_ch.1;
    let scale = target_dpi as f32 / 96.0;
    let w = cw as f32 / scale;
    let h = ch as f32 / scale;
    let frame = a.frame_counter;
    a.frame_counter = a.frame_counter.wrapping_add(1);
    let Some(gfx) = a.gfx.as_mut() else {
        return Ok(());
    };
    gfx.begin_draw()?;
    let res = draw_icons_scene(gfx, w, h, target_dpi, frame);
    let end = gfx.end_draw();
    let res = res.and_then(|_| end.map(|_| ()));
    let _ms = start.elapsed().as_secs_f64() * 1000.0;
    match res {
        Ok(()) => Ok(()),
        Err(e) => {
            if a.error.is_none() {
                a.error = Some(e.clone());
                a.exit_code = 1;
            }
            Err(e)
        }
    }
}

fn draw_icons_scene(
    g: &mut WinGfx,
    w: f32,
    h: f32,
    target_dpi: u32,
    _frame: u32,
) -> Result<(), String> {
    g.clear(rgb(light::SIDEBAR))?;
    g.text(
        &rect(32.0, 18.0, w - 32.0, 52.0),
        "Icônes Lucide 1.94.0 — rendu natif Direct2D",
        24.0,
        600,
        rgb(light::TEXT_PRIMARY),
        Align::Left,
        Family::Display,
        false,
    )?;
    let subtitle = format!(
        "8 icônes demandées · SVG officiels convertis au build en géométries vectorielles · tailles 16/20/24/32/48 px · cible {} DPI ({} %)",
        target_dpi,
        (target_dpi as f32 / 96.0 * 100.0).round() as u32
    );
    g.text(
        &rect(32.0, 54.0, w - 32.0, 76.0),
        &subtitle,
        13.0,
        400,
        rgb(light::TEXT_SECONDARY),
        Align::Left,
        Family::Text,
        false,
    )?;

    let panel_y = 92.0;
    let panel_h = (h - panel_y - 24.0).max(420.0);
    let gap = 20.0;
    let panel_w = ((w - 64.0 - gap) / 2.0).min(574.0);
    let left_x = 32.0;
    let right_x = left_x + panel_w + gap;
    let light_panel = rect(left_x, panel_y, left_x + panel_w, panel_y + panel_h);
    let dark_panel = rect(right_x, panel_y, right_x + panel_w, panel_y + panel_h);
    g.fill_round_rect(&light_panel, 14.0, rgb(light::RAISED))?;
    g.stroke_round_rect(&light_panel, 14.0, rgb(light::BORDER_SUBTLE), 1.0)?;
    g.fill_round_rect(&dark_panel, 14.0, rgb(dark::RAISED))?;

    // En-têtes des deux panneaux.
    let col_sizes_x = [132.0f32, 174.0, 220.0, 274.0, 336.0];
    let accent_x = 444.0;
    for (panel_x, bg, fg, fg_secondary, fg_accent, title, accent_label) in [
        (
            left_x,
            light::RAISED,
            light::TEXT_PRIMARY,
            light::TEXT_SECONDARY,
            light::ACCENT,
            "Thème clair — Papier",
            "accent",
        ),
        (
            right_x,
            dark::RAISED,
            dark::TEXT_PRIMARY,
            dark::TEXT_SECONDARY,
            dark::ACCENT_TEXT,
            "Thème sombre — Nuit",
            "accent.text",
        ),
    ] {
        let _ = bg;
        g.text(
            &rect(panel_x + 20.0, panel_y + 16.0, panel_x + panel_w - 20.0, panel_y + 40.0),
            title,
            15.0,
            600,
            rgb(fg),
            Align::Left,
            Family::Text,
            false,
        )?;
        g.text(
            &rect(panel_x + 20.0, panel_y + 46.0, panel_x + 120.0, panel_y + 62.0),
            "ICÔNE",
            11.0,
            600,
            rgb(fg_secondary),
            Align::Left,
            Family::Text,
            false,
        )?;
        for (i, size) in SIZES.iter().enumerate() {
            g.text(
                &rect(panel_x + col_sizes_x[i], panel_y + 46.0, panel_x + col_sizes_x[i] + 40.0, panel_y + 62.0),
                &format!("{size:.0}"),
                11.0,
                600,
                rgb(fg_secondary),
                Align::Left,
                Family::Text,
                false,
            )?;
        }
        g.text(
            &rect(panel_x + accent_x, panel_y + 46.0, panel_x + panel_w - 12.0, panel_y + 62.0),
            &format!("{accent_label} 24"),
            11.0,
            600,
            rgb(fg_secondary),
            Align::Left,
            Family::Text,
            false,
        )?;

        let row_start = panel_y + 78.0;
        let row_h = 54.0f32.min(((panel_h - 126.0) / 8.0).max(42.0));
        for (row, name) in REQUIRED_ICONS.iter().enumerate() {
            let y = row_start + row as f32 * row_h;
            g.text(
                &rect(panel_x + 20.0, y + row_h / 2.0 - 9.0, panel_x + 124.0, y + row_h / 2.0 + 11.0),
                name,
                13.0,
                400,
                rgb(fg),
                Align::Left,
                Family::Text,
                false,
            )?;
            for (col, size) in SIZES.iter().enumerate() {
                let x = panel_x + col_sizes_x[col];
                let iy = y + (row_h - *size) / 2.0;
                g.draw_icon(name, x, iy, *size, rgb(fg))?;
            }
            let iy = y + (row_h - 24.0) / 2.0;
            g.draw_icon(name, panel_x + accent_x, iy, 24.0, rgb(fg_accent))?;
            if row + 1 < REQUIRED_ICONS.len() {
                let sep = y + row_h - 1.0;
                g.fill_rect(
                    &rect(panel_x + 20.0, sep, panel_x + panel_w - 20.0, sep + 1.0),
                    rgb(if fg == light::TEXT_PRIMARY { 0xEEECE7 } else { 0x232934 }),
                )?;
            }
        }

        // Contrôles de fenêtre (16 px) : vérifie aussi les icônes non demandées.
        let cap_y = (panel_y + panel_h - 44.0).max(row_start + 8.0 * row_h + 4.0);
        if cap_y + 26.0 < panel_y + panel_h {
            g.text(
                &rect(panel_x + 20.0, cap_y + 3.0, panel_x + 220.0, cap_y + 23.0),
                "Contrôles de fenêtre 16 px",
                11.5,
                400,
                rgb(fg_secondary),
                Align::Left,
                Family::Text,
                false,
            )?;
            for (i, name) in ["minus", "square", "copy", "x"].iter().enumerate() {
                g.draw_icon(name, panel_x + 210.0 + i as f32 * 30.0, cap_y, 16.0, rgb(fg_secondary))?;
            }
        }
    }
    Ok(())
}

fn on_tick(app: &Rc<RefCell<IconApp>>) {
    let (elapsed_ms, auto_exit, hwnd) = {
        let a = app.borrow();
        (a.started.elapsed().as_secs_f64() * 1000.0, a.auto_exit_ms, a.hwnd)
    };
    if auto_exit > 0 && elapsed_ms >= auto_exit as f64 {
        finalize(app);
        unsafe {
            KillTimer(hwnd, 1);
            DestroyWindow(hwnd);
        }
    }
}

fn finalize(app: &Rc<RefCell<IconApp>>) {
    let mut a = app.borrow_mut();
    if a.finished {
        return;
    }
    a.finished = true;
    let (builds, cache_hits, recreate, builds_ms_sum) = match a.gfx.as_ref() {
        Some(g) => {
            let sum = g.icon_builds.iter().map(|m| m.build_ms).sum::<f64>();
            (g.icon_builds.len(), g.icon_cache_hits, g.recreate_count, sum)
        }
        None => (0, 0, 0, 0.0),
    };
    let build_items: Vec<Json> = a
        .gfx
        .as_ref()
        .map(|g| {
            g.icon_builds
                .iter()
                .map(|m| {
                    Json::obj()
                        .set("name", m.name.clone())
                        .set("size_px", m.size)
                        .set("build_ms", m.build_ms)
                })
                .collect()
        })
        .unwrap_or_default();
    let cmd_items: Vec<Json> = icon_command_counts()
        .into_iter()
        .map(|(name, count)| {
            Json::obj()
                .set("name", name)
                .set("commands", count)
                .set("required", REQUIRED_ICONS.contains(&name))
        })
        .collect();
    let report = Json::obj()
        .set("prototype", "B-icones-lucide")
        .set("lucide_version", "1.94.0")
        .set("arch", std::env::consts::ARCH)
        .set("dpi_actual", a.dpi_actual)
        .set("dpi_scale", a.dpi_scale)
        .set("dpi_simulated", (a.dpi_scale - 1.0).abs() > 0.001)
        .set("target_dpi", a.target_dpi)
        .set("sizes_px", Json::Arr(SIZES.iter().map(|s| Json::from(*s)).collect()))
        .set("required_icons", Json::Arr(REQUIRED_ICONS.iter().map(|n| Json::from(*n)).collect()))
        .set("icon_command_counts", Json::Arr(cmd_items))
        .set("geometry_builds", builds)
        .set("geometry_build_total_ms", builds_ms_sum)
        .set(
            "geometry_build_avg_ms",
            if builds > 0 { builds_ms_sum / builds as f64 } else { 0.0 },
        )
        .set("geometry_cache_hits", cache_hits as i64)
        .set("recreate_target_count", recreate)
        .set("factory_create_ms", a.factory_ms)
        .set("render_target_create_ms", a.target_ms)
        .set("first_frame_ms", a.first_frame_ms)
        .set("window_logical_dip", Json::Arr(vec![LOGICAL_W.into(), LOGICAL_H.into()]))
        .set("geometry_first_builds", Json::Arr(build_items))
        .set("error", a.error.clone().unwrap_or_default());
    if let Some(path) = a.out_path.clone() {
        if let Err(e) = write_file(&path, &report.to_pretty()) {
            eprintln!("AERO-STEP0 icons: {e}");
            a.exit_code = 1;
        }
    }
    println!(
        "AERO-STEP0 icons arch={} target_dpi={} builds={} build_avg_ms={:.4} cache_hits={} error={}",
        std::env::consts::ARCH,
        a.target_dpi,
        builds,
        if builds > 0 { builds_ms_sum / builds as f64 } else { 0.0 },
        cache_hits,
        a.error.clone().unwrap_or_default()
    );
    if let Some(e) = &a.error {
        eprintln!("AERO-STEP0 icons erreur: {e}");
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let state_ptr = unsafe {
        GetWindowLongPtrW(hwnd, windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA)
            as *const RefCell<IconApp>
    };
    if msg == WM_NCDESTROY {
        if !state_ptr.is_null() {
            unsafe {
                SetWindowLongPtrW(hwnd, windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA, 0);
                drop(Rc::from_raw(state_ptr));
            }
        }
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    if state_ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let cell = unsafe { &*state_ptr };
    match msg {
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            let cw = (lparam & 0xFFFF) as u32;
            let ch = ((lparam >> 16) & 0xFFFF) as u32;
            if let Ok(mut a) = cell.try_borrow_mut() {
                if let Some(g) = a.gfx.as_mut() {
                    if g.is_attached() {
                        let _ = g.resize(cw.max(1), ch.max(1));
                    }
                }
            }
            unsafe { InvalidateRect(hwnd, ptr::null(), 0) };
            0
        }
        WM_PAINT => {
            let mut ps = unsafe { std::mem::zeroed::<PAINTSTRUCT>() };
            let _hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let rc = unsafe { Rc::from_raw(state_ptr) };
            let result = if rc.borrow().error.is_none() {
                paint(&rc)
            } else {
                Ok(())
            };
            std::mem::forget(rc);
            if let Err(e) = result {
                if let Ok(mut a) = cell.try_borrow_mut() {
                    if a.error.is_none() {
                        a.error = Some(e);
                        a.exit_code = 1;
                    }
                }
            }
            unsafe { EndPaint(hwnd, &ps) };
            0
        }
        WM_TIMER => {
            if wparam == 1 {
                let rc = unsafe { Rc::from_raw(state_ptr) };
                on_tick(&rc);
                std::mem::forget(rc);
            }
            0
        }
        WM_CLOSE => {
            let rc = unsafe { Rc::from_raw(state_ptr) };
            finalize(&rc);
            std::mem::forget(rc);
            unsafe {
                KillTimer(hwnd, 1);
                DestroyWindow(hwnd);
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

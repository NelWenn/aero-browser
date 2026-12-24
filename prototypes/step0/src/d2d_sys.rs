//! Backend Direct2D + DirectWrite en `windows-sys` + FFI COM brute.
//!
//! Constat de l'étape 0 : `windows-sys 0.61` n'expose ni Direct2D ni DirectWrite.
//! Ce module déclare donc les GUID, structures et tables de fonctions virtuelles
//! à la main (indices vérifiés dans les en-têtes Windows SDK / la crate `windows`).
//! Il sert uniquement de témoin de comparaison pour le prototype A.

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr;

use crate::d2d_win::{Align, Family};

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const IID_ID2D1_FACTORY: Guid = Guid {
    data1: 0x0615_2247,
    data2: 0x6F50,
    data3: 0x465A,
    data4: [0x92, 0x45, 0x11, 0x8B, 0xFD, 0x3B, 0x60, 0x07],
};

const IID_IDWRITE_FACTORY: Guid = Guid {
    data1: 0xB859_EE5A,
    data2: 0xD838,
    data3: 0x4B5B,
    data4: [0xA2, 0xE8, 0x1A, 0xDC, 0x7D, 0x93, 0xDB, 0x48],
};

const D2DERR_RECREATE_TARGET: u32 = 0x8899_000C;

#[repr(C)]
#[derive(Clone, Copy)]
struct Point2F {
    x: f32,
    y: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RectF {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ColorF {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PixelFormat {
    format: u32,
    alpha_mode: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RenderTargetProps {
    typ: u32,
    pixel_format: PixelFormat,
    dpi_x: f32,
    dpi_y: f32,
    usage: u32,
    min_level: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SizeU {
    width: u32,
    height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct HwndRenderTargetProps {
    hwnd: *mut c_void,
    pixel_size: SizeU,
    present_options: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RoundedRect {
    rect: RectF,
    radius_x: f32,
    radius_y: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Ellipse {
    point: Point2F,
    rx: f32,
    ry: f32,
}

#[link(name = "d2d1")]
unsafe extern "system" {
    fn D2D1CreateFactory(
        factory_type: u32,
        riid: *const Guid,
        options: *const c_void,
        factory: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "dwrite")]
unsafe extern "system" {
    fn DWriteCreateFactory(factory_type: u32, iid: *const Guid, factory: *mut *mut c_void) -> i32;
}

pub fn rgb(hex: u32) -> ColorF {
    rgba(hex, 1.0)
}

pub fn rgba(hex: u32, a: f32) -> ColorF {
    ColorF {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a,
    }
}

pub fn rect(left: f32, top: f32, right: f32, bottom: f32) -> RectF {
    RectF { left, top, right, bottom }
}

fn color_key(c: &ColorF) -> u32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (q(c.r) << 24) | (q(c.g) << 16) | (q(c.b) << 8) | q(c.a)
}

fn hr_text(hr: i32) -> String {
    format!("HRESULT 0x{:08X}", hr as u32)
}

unsafe fn release(obj: *mut c_void) {
    if !obj.is_null() {
        // SAFETY: tout objet COM démarre par un pointeur de table virtuelle.
        unsafe {
            let vtbl = *(obj as *const *const usize);
            let f: extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
            f(obj);
        }
    }
}

unsafe fn create_hwnd_target(
    factory: *mut c_void,
    rt: *const RenderTargetProps,
    hw: *const HwndRenderTargetProps,
    out: *mut *mut c_void,
) -> i32 {
    // SAFETY: slot 14 = ID2D1Factory::CreateHwndRenderTarget (3 IUnknown + 11 méthodes).
    unsafe {
        let vtbl = *(factory as *const *const usize);
        let f: extern "system" fn(
            *mut c_void,
            *const RenderTargetProps,
            *const HwndRenderTargetProps,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(*vtbl.add(14));
        f(factory, rt, hw, out)
    }
}

unsafe fn target_resize(target: *mut c_void, size: *const SizeU) -> i32 {
    // SAFETY: slot 58 = ID2D1HwndRenderTarget::Resize (ID2D1RenderTarget = 57 slots).
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(*mut c_void, *const SizeU) -> i32 =
            std::mem::transmute(*vtbl.add(58));
        f(target, size)
    }
}

unsafe fn target_begin_draw(target: *mut c_void) {
    // SAFETY: slot 48 = ID2D1RenderTarget::BeginDraw.
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(*mut c_void) = std::mem::transmute(*vtbl.add(48));
        f(target);
    }
}

unsafe fn target_end_draw(target: *mut c_void) -> i32 {
    // SAFETY: slot 49 = ID2D1RenderTarget::EndDraw.
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(*mut c_void, *mut u64, *mut u64) -> i32 =
            std::mem::transmute(*vtbl.add(49));
        f(target, ptr::null_mut(), ptr::null_mut())
    }
}

unsafe fn target_clear(target: *mut c_void, color: *const ColorF) {
    // SAFETY: slot 47 = ID2D1RenderTarget::Clear.
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(*mut c_void, *const ColorF) = std::mem::transmute(*vtbl.add(47));
        f(target, color);
    }
}

unsafe fn brush_create(
    target: *mut c_void,
    color: *const ColorF,
    out: *mut *mut c_void,
) -> i32 {
    // SAFETY: slot 8 = ID2D1RenderTarget::CreateSolidColorBrush.
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(
            *mut c_void,
            *const ColorF,
            *const c_void,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(*vtbl.add(8));
        f(target, color, ptr::null(), out)
    }
}

unsafe fn fill_rect(target: *mut c_void, r: *const RectF, brush: *mut c_void) {
    // SAFETY: slot 17 = ID2D1RenderTarget::FillRectangle.
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(*mut c_void, *const RectF, *mut c_void) =
            std::mem::transmute(*vtbl.add(17));
        f(target, r, brush);
    }
}

unsafe fn fill_round_rect(target: *mut c_void, r: *const RoundedRect, brush: *mut c_void) {
    // SAFETY: slot 19 = ID2D1RenderTarget::FillRoundedRectangle.
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(*mut c_void, *const RoundedRect, *mut c_void) =
            std::mem::transmute(*vtbl.add(19));
        f(target, r, brush);
    }
}

unsafe fn draw_round_rect(
    target: *mut c_void,
    r: *const RoundedRect,
    brush: *mut c_void,
    width: f32,
) {
    // SAFETY: slot 18 = ID2D1RenderTarget::DrawRoundedRectangle (stroke style nul).
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(*mut c_void, *const RoundedRect, *mut c_void, f32, *mut c_void) =
            std::mem::transmute(*vtbl.add(18));
        f(target, r, brush, width, ptr::null_mut());
    }
}

unsafe fn draw_line(
    target: *mut c_void,
    p0: Point2F,
    p1: Point2F,
    brush: *mut c_void,
    width: f32,
) {
    // SAFETY: slot 15 = ID2D1RenderTarget::DrawLine.
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(*mut c_void, Point2F, Point2F, *mut c_void, f32, *mut c_void) =
            std::mem::transmute(*vtbl.add(15));
        f(target, p0, p1, brush, width, ptr::null_mut());
    }
}

unsafe fn fill_ellipse(target: *mut c_void, e: *const Ellipse, brush: *mut c_void) {
    // SAFETY: slot 21 = ID2D1RenderTarget::FillEllipse.
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(*mut c_void, *const Ellipse, *mut c_void) =
            std::mem::transmute(*vtbl.add(21));
        f(target, e, brush);
    }
}

unsafe fn target_set_dpi(target: *mut c_void, dpi_x: f32, dpi_y: f32) {
    // SAFETY: slot 51 = ID2D1RenderTarget::SetDpi.
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(*mut c_void, f32, f32) = std::mem::transmute(*vtbl.add(51));
        f(target, dpi_x, dpi_y);
    }
}

unsafe fn draw_text(
    target: *mut c_void,
    text: *const u16,
    len: u32,
    format: *mut c_void,
    rect: *const RectF,
    brush: *mut c_void,
) {
    // SAFETY: slot 27 = ID2D1RenderTarget::DrawText (options CLIP, measuring NATURAL).
    unsafe {
        let vtbl = *(target as *const *const usize);
        let f: extern "system" fn(
            *mut c_void,
            *const u16,
            u32,
            *mut c_void,
            *const RectF,
            *mut c_void,
            u32,
            u32,
        ) = std::mem::transmute(*vtbl.add(27));
        f(target, text, len, format, rect, brush, 2, 0);
    }
}

unsafe fn create_text_format(
    dwrite: *mut c_void,
    family: &str,
    size: f32,
    weight: u32,
    align: Align,
) -> Result<*mut c_void, String> {
    let family_w = crate::util::wide(family);
    let locale_w = crate::util::wide("fr-FR");
    let mut format: *mut c_void = ptr::null_mut();
    // SAFETY: slot 15 = IDWriteFactory::CreateTextFormat.
    let hr = unsafe {
        let vtbl = *(dwrite as *const *const usize);
        let f: extern "system" fn(
            *mut c_void,
            *const u16,
            *mut c_void,
            u32,
            u32,
            u32,
            f32,
            *const u16,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(*vtbl.add(15));
        f(
            dwrite,
            family_w.as_ptr(),
            ptr::null_mut(),
            weight,
            0,
            5,
            size,
            locale_w.as_ptr(),
            &mut format,
        )
    };
    if hr < 0 || format.is_null() {
        return Err(format!("IDWriteFactory::CreateTextFormat: {}", hr_text(hr)));
    }
    // SAFETY: règle l'alignement et le retour à la ligne du format.
    unsafe {
        let vtbl = *(format as *const *const usize);
        let set_text_align: extern "system" fn(*mut c_void, u32) -> i32 =
            std::mem::transmute(*vtbl.add(3));
        let set_para_align: extern "system" fn(*mut c_void, u32) -> i32 =
            std::mem::transmute(*vtbl.add(4));
        let set_wrap: extern "system" fn(*mut c_void, u32) -> i32 =
            std::mem::transmute(*vtbl.add(5));
        let _ = set_text_align(
            format,
            match align {
                Align::Left => 0,
                Align::Center => 1,
                Align::Right => 2,
            },
        );
        let _ = set_para_align(format, 0);
        let _ = set_wrap(format, 1);
    }
    Ok(format)
}

pub struct SysGfx {
    factory: *mut c_void,
    dwrite: *mut c_void,
    target: *mut c_void,
    brushes: HashMap<u32, *mut c_void>,
    formats: HashMap<(u8, i32, u32, u8), *mut c_void>,
    pub recreate_count: u32,
}

impl SysGfx {
    pub fn new() -> Result<Self, String> {
        let mut factory: *mut c_void = ptr::null_mut();
        // SAFETY: création de la factory Direct2D mono-thread.
        let hr = unsafe {
            D2D1CreateFactory(
                0,
                &IID_ID2D1_FACTORY,
                ptr::null(),
                &mut factory,
            )
        };
        if hr < 0 || factory.is_null() {
            return Err(format!("D2D1CreateFactory: {}", hr_text(hr)));
        }
        let mut dwrite: *mut c_void = ptr::null_mut();
        // SAFETY: création de la factory DirectWrite partagée.
        let hr = unsafe { DWriteCreateFactory(0, &IID_IDWRITE_FACTORY, &mut dwrite) };
        if hr < 0 || dwrite.is_null() {
            if !factory.is_null() {
                // SAFETY: libère la factory partiellement créée.
                unsafe { release(factory) };
            }
            return Err(format!("DWriteCreateFactory: {}", hr_text(hr)));
        }
        Ok(Self {
            factory,
            dwrite,
            target: ptr::null_mut(),
            brushes: HashMap::new(),
            formats: HashMap::new(),
            recreate_count: 0,
        })
    }

    fn release_brushes(&mut self) {
        for (_, brush) in self.brushes.drain() {
            // SAFETY: pinceaux appartenant à la cible précédente.
            unsafe { release(brush) };
        }
    }

    fn drop_target(&mut self) {
        self.release_brushes();
        if !self.target.is_null() {
            // SAFETY: libère la cible et ses ressources.
            unsafe { release(self.target) };
            self.target = ptr::null_mut();
        }
    }

    pub fn attach(
        &mut self,
        hwnd: *mut c_void,
        px_w: u32,
        px_h: u32,
        dpi: u32,
    ) -> Result<(), String> {
        self.drop_target();
        let rt = RenderTargetProps {
            typ: 0,
            pixel_format: PixelFormat {
                format: 87, // DXGI_FORMAT_B8G8R8A8_UNORM
                alpha_mode: 3, // D2D1_ALPHA_MODE_IGNORE
            },
            dpi_x: dpi as f32,
            dpi_y: dpi as f32,
            usage: 0,
            min_level: 0,
        };
        let hw = HwndRenderTargetProps {
            hwnd,
            pixel_size: SizeU {
                width: px_w.max(1),
                height: px_h.max(1),
            },
            present_options: 0,
        };
        let mut target: *mut c_void = ptr::null_mut();
        // SAFETY: `hwnd` valide, propriétés initialisées.
        let hr = unsafe { create_hwnd_target(self.factory, &rt, &hw, &mut target) };
        if hr < 0 || target.is_null() {
            return Err(format!("CreateHwndRenderTarget: {}", hr_text(hr)));
        }
        self.target = target;
        Ok(())
    }

    pub fn is_attached(&self) -> bool {
        !self.target.is_null()
    }

    pub fn resize(&mut self, px_w: u32, px_h: u32) -> Result<(), String> {
        if self.target.is_null() {
            return Ok(());
        }
        let size = SizeU {
            width: px_w.max(1),
            height: px_h.max(1),
        };
        // SAFETY: redimensionnement de la cible active.
        let hr = unsafe { target_resize(self.target, &size) };
        if hr < 0 {
            return Err(format!("Resize: {}", hr_text(hr)));
        }
        Ok(())
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        if !self.target.is_null() {
            // SAFETY: changement de DPI de la cible active.
            unsafe { target_set_dpi(self.target, dpi as f32, dpi as f32) };
        }
    }

    pub fn begin_draw(&self) {
        if !self.target.is_null() {
            // SAFETY: BeginDraw suivi de EndDraw.
            unsafe { target_begin_draw(self.target) };
        }
    }

    /// Retourne `Ok(true)` si la cible doit être recréée.
    pub fn end_draw(&mut self) -> Result<bool, String> {
        if self.target.is_null() {
            return Ok(true);
        }
        // SAFETY: clôture du lot de dessin.
        let hr = unsafe { target_end_draw(self.target) };
        if hr >= 0 {
            Ok(false)
        } else if hr as u32 == D2DERR_RECREATE_TARGET {
            self.drop_target();
            self.recreate_count = self.recreate_count.saturating_add(1);
            Ok(true)
        } else {
            Err(format!("EndDraw: {}", hr_text(hr)))
        }
    }

    fn brush(&mut self, color: ColorF) -> Result<*mut c_void, String> {
        let key = color_key(&color);
        if let Some(b) = self.brushes.get(&key) {
            return Ok(*b);
        }
        let mut brush: *mut c_void = ptr::null_mut();
        // SAFETY: création d'un pinceau uni sur la cible active.
        let hr = unsafe { brush_create(self.target, &color, &mut brush) };
        if hr < 0 || brush.is_null() {
            return Err(format!("CreateSolidColorBrush: {}", hr_text(hr)));
        }
        self.brushes.insert(key, brush);
        Ok(brush)
    }

    pub fn clear(&mut self, color: ColorF) -> Result<(), String> {
        if self.target.is_null() {
            return Ok(());
        }
        // SAFETY: Clear sur la cible active.
        unsafe { target_clear(self.target, &color) };
        Ok(())
    }

    pub fn fill_rect(&mut self, r: &RectF, color: ColorF) -> Result<(), String> {
        let brush = self.brush(color)?;
        // SAFETY: rectangle et pinceau valides.
        unsafe { fill_rect(self.target, r, brush) };
        Ok(())
    }

    pub fn fill_round_rect(
        &mut self,
        r: &RectF,
        radius: f32,
        color: ColorF,
    ) -> Result<(), String> {
        let brush = self.brush(color)?;
        let rr = RoundedRect {
            rect: *r,
            radius_x: radius,
            radius_y: radius,
        };
        // SAFETY: structure et pinceau valides.
        unsafe { fill_round_rect(self.target, &rr, brush) };
        Ok(())
    }

    pub fn stroke_round_rect(
        &mut self,
        r: &RectF,
        radius: f32,
        color: ColorF,
        width: f32,
    ) -> Result<(), String> {
        let brush = self.brush(color)?;
        let rr = RoundedRect {
            rect: *r,
            radius_x: radius,
            radius_y: radius,
        };
        // SAFETY: structure et pinceau valides.
        unsafe { draw_round_rect(self.target, &rr, brush, width) };
        Ok(())
    }

    pub fn draw_line(
        &mut self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: ColorF,
        width: f32,
    ) -> Result<(), String> {
        let brush = self.brush(color)?;
        // SAFETY: coordonnées et pinceau valides.
        unsafe {
            draw_line(
                self.target,
                Point2F { x: x1, y: y1 },
                Point2F { x: x2, y: y2 },
                brush,
                width,
            )
        };
        Ok(())
    }

    pub fn fill_ellipse(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        color: ColorF,
    ) -> Result<(), String> {
        let brush = self.brush(color)?;
        let ellipse = Ellipse {
            point: Point2F { x: cx, y: cy },
            rx,
            ry,
        };
        // SAFETY: ellipse et pinceau valides.
        unsafe { fill_ellipse(self.target, &ellipse, brush) };
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        layout: &RectF,
        text: &str,
        size: f32,
        weight: i32,
        color: ColorF,
        align: Align,
        family: Family,
    ) -> Result<(), String> {
        let fam_key: u8 = match family {
            Family::Display => 0,
            Family::Text => 1,
            Family::Mono => 2,
        };
        let align_key: u8 = match align {
            Align::Left => 0,
            Align::Center => 1,
            Align::Right => 2,
        };
        let key = (fam_key, (size * 100.0).round() as i32, weight as u32, align_key);
        let format = if let Some(fmt) = self.formats.get(&key) {
            *fmt
        } else {
            let family_name = match family {
                Family::Display => "Segoe UI Variable Display",
                Family::Text => "Segoe UI Variable Text",
                Family::Mono => "Cascadia Mono",
            };
            // SAFETY: création d'un format DirectWrite sur la factory active.
            let fmt = unsafe { create_text_format(self.dwrite, family_name, size, weight as u32, align) }?;
            self.formats.insert(key, fmt);
            fmt
        };
        let brush = self.brush(color)?;
        let text_w: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: tampon UTF-16 et format valides.
        unsafe {
            draw_text(
                self.target,
                text_w.as_ptr(),
                text_w.len() as u32,
                format,
                layout,
                brush,
            )
        };
        Ok(())
    }
}

impl Drop for SysGfx {
    fn drop(&mut self) {
        self.drop_target();
        for (_, format) in self.formats.drain() {
            // SAFETY: formats DirectWrite appartenant à cette instance.
            unsafe { release(format) };
        }
        if !self.dwrite.is_null() {
            // SAFETY: libère la factory DirectWrite.
            unsafe { release(self.dwrite) };
        }
        if !self.factory.is_null() {
            // SAFETY: libère la factory Direct2D.
            unsafe { release(self.factory) };
        }
    }
}

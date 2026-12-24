//! Backend Direct2D + DirectWrite via la crate `windows` (comparé à `windows-sys` brut).
//!
//! Toutes les interfaces COM sont typées et libérées par `Drop` (refcounts gérés
//! par windows-core). Les erreurs HRESULT sont propagées en `String`.

use std::collections::HashMap;
use std::time::Instant;

use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_FILL_MODE_WINDING, D2D1_PIXEL_FORMAT,
    D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, D2D1_CAP_STYLE_ROUND,
    D2D1_DASH_STYLE_SOLID, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_ELLIPSE, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1PathGeometry, ID2D1SolidColorBrush,
    ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::PCWSTR;
use windows_numerics::{Matrix3x2, Vector2};

use crate::icons::{ICON_NAMES, LUCIDE_ICONS};
use crate::util::wide;

/// Polices natives AERO (aucune police embarquée).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    Display,
    Text,
    Mono,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Palette « Papier » (thème clair de référence, docs/UI_DESIGN.md A.2).
pub mod light {
    pub const SIDEBAR: u32 = 0xECEAE4;
    pub const CHROME: u32 = 0xF8F7F3;
    pub const CONTENT: u32 = 0xFFFFFF;
    pub const RAISED: u32 = 0xFFFFFF;
    pub const SUNKEN: u32 = 0xE7E4DD;
    pub const SELECTED: u32 = 0xFFFFFF;
    pub const TEXT_PRIMARY: u32 = 0x1A1E24;
    pub const TEXT_SECONDARY: u32 = 0x4B535F;
    pub const TEXT_TERTIARY: u32 = 0x5B6370;
    pub const ACCENT: u32 = 0x2E63E7;
    pub const ACCENT_HOVER: u32 = 0x2553C7;
    pub const ACCENT_SUBTLE: u32 = 0xE3EBFC;
    pub const BORDER_SUBTLE: u32 = 0xDDD9D0;
    pub const BORDER_STRONG: u32 = 0xC6C1B6;
    pub const DANGER: u32 = 0xB5302B;
    pub const DANGER_SOFT: u32 = 0xF6DEDC;
    pub const SUCCESS: u32 = 0x0F7046;
    pub const WARNING: u32 = 0x8F5305;
}

/// Palette « Nuit » (thème sombre de référence, docs/UI_DESIGN.md A.2).
pub mod dark {
    pub const SIDEBAR: u32 = 0x12151A;
    pub const CHROME: u32 = 0x15191F;
    pub const CONTENT: u32 = 0x0C0E12;
    pub const RAISED: u32 = 0x1C212A;
    pub const SUNKEN: u32 = 0x0F1319;
    pub const SELECTED: u32 = 0x252C39;
    pub const TEXT_PRIMARY: u32 = 0xECEEF3;
    pub const TEXT_SECONDARY: u32 = 0xA7AEBB;
    pub const TEXT_TERTIARY: u32 = 0x929BAA;
    pub const ACCENT: u32 = 0x3566DA;
    pub const ACCENT_TEXT: u32 = 0x8FB4FF;
    pub const ACCENT_SUBTLE: u32 = 0x1B2A4A;
    pub const BORDER_SUBTLE: u32 = 0x232934;
    pub const DANGER: u32 = 0xFF7B72;
}

pub fn rgb(hex: u32) -> D2D1_COLOR_F {
    rgba(hex, 1.0)
}

pub fn rgba(hex: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a,
    }
}

pub fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

fn color_key(c: &D2D1_COLOR_F) -> u64 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    ((q(c.r) as u64) << 24)
        | ((q(c.g) as u64) << 16)
        | ((q(c.b) as u64) << 8)
        | q(c.a) as u64
}

pub struct IconBuildMetric {
    pub name: String,
    pub size: f32,
    pub build_ms: f64,
}

pub struct WinGfx {
    factory: ID2D1Factory,
    dwrite: IDWriteFactory,
    target: Option<ID2D1HwndRenderTarget>,
    stroke_round: ID2D1StrokeStyle,
    brushes: HashMap<u64, ID2D1SolidColorBrush>,
    formats: HashMap<(u8, i32, i32, u8), IDWriteTextFormat>,
    geometries: HashMap<(usize, i32), ID2D1PathGeometry>,
    pub icon_builds: Vec<IconBuildMetric>,
    pub icon_cache_hits: u64,
    pub recreate_count: u32,
}

impl WinGfx {
    pub fn new() -> Result<Self, String> {
        // SAFETY: appels COM sur le thread UI, interfaces libérées par Drop.
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .map_err(|e| format!("D2D1CreateFactory: {e}"))?;
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
            .map_err(|e| format!("DWriteCreateFactory: {e}"))?;
        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_SOLID,
            dashOffset: 0.0,
        };
        let stroke_round =
            unsafe { factory.CreateStrokeStyle(&stroke_props, None) }
                .map_err(|e| format!("CreateStrokeStyle: {e}"))?;
        Ok(Self {
            factory,
            dwrite,
            target: None,
            stroke_round,
            brushes: HashMap::new(),
            formats: HashMap::new(),
            geometries: HashMap::new(),
            icon_builds: Vec::new(),
            icon_cache_hits: 0,
            recreate_count: 0,
        })
    }

    pub fn attach(&mut self, hwnd: *mut core::ffi::c_void, px_w: u32, px_h: u32, dpi: u32) -> Result<(), String> {
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: dpi as f32,
            dpiY: dpi as f32,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: HWND(hwnd),
            pixelSize: D2D_SIZE_U {
                width: px_w.max(1),
                height: px_h.max(1),
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        // SAFETY: `hwnd` est un HWND valide du thread UI ; les propriétés sont initialisées.
        let target = unsafe {
            self.factory
                .CreateHwndRenderTarget(&rt_props, &hwnd_props)
        }
        .map_err(|e| format!("CreateHwndRenderTarget: {e}"))?;
        self.target = Some(target);
        self.brushes.clear();
        Ok(())
    }

    pub fn is_attached(&self) -> bool {
        self.target.is_some()
    }

    pub fn resize(&mut self, px_w: u32, px_h: u32) -> Result<(), String> {
        if let Some(target) = &self.target {
            let size = D2D_SIZE_U {
                width: px_w.max(1),
                height: px_h.max(1),
            };
            // SAFETY: redimensionnement de la cible sur le thread UI.
            unsafe { target.Resize(&size) }.map_err(|e| format!("Resize: {e}"))?;
        }
        Ok(())
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        if let Some(target) = &self.target {
            // SAFETY: changement de DPI de la cible de rendu.
            unsafe { target.SetDpi(dpi as f32, dpi as f32) };
        }
    }

    pub fn begin_draw(&self) -> Result<(), String> {
        let target = self.target.as_ref().ok_or("cible D2D absente")?;
        // SAFETY: BeginDraw doit être suivi de EndDraw.
        unsafe { target.BeginDraw() };
        Ok(())
    }

    /// Retourne `Ok(true)` si la cible doit être recréée (D2DERR_RECREATE_TARGET).
    pub fn end_draw(&mut self) -> Result<bool, String> {
        let Some(target) = self.target.as_ref() else {
            return Ok(false);
        };
        // SAFETY: termine le lot de dessin courant.
        match unsafe { target.EndDraw(None, None) } {
            Ok(()) => Ok(false),
            Err(e) if e.code() == D2DERR_RECREATE_TARGET => {
                self.target = None;
                self.brushes.clear();
                self.recreate_count = self.recreate_count.saturating_add(1);
                Ok(true)
            }
            Err(e) => Err(format!("EndDraw: {e}")),
        }
    }

    fn brush(&mut self, color: D2D1_COLOR_F) -> Result<ID2D1SolidColorBrush, String> {
        let key = color_key(&color);
        if let Some(brush) = self.brushes.get(&key) {
            return Ok(brush.clone());
        }
        let target = self.target.as_ref().ok_or("cible D2D absente")?;
        // SAFETY: création d'un pinceau uni sur la cible active.
        let brush = unsafe { target.CreateSolidColorBrush(&color, None) }
            .map_err(|e| format!("CreateSolidColorBrush: {e}"))?;
        self.brushes.insert(key, brush.clone());
        Ok(brush)
    }

    pub fn clear(&mut self, color: D2D1_COLOR_F) -> Result<(), String> {
        let target = self.target.clone().ok_or("cible D2D absente")?;
        // SAFETY: Clear sur la cible active.
        unsafe { target.Clear(Some(&color)) };
        Ok(())
    }

    pub fn fill_rect(&mut self, r: &D2D_RECT_F, color: D2D1_COLOR_F) -> Result<(), String> {
        let target = self.target.clone().ok_or("cible D2D absente")?;
        let brush = self.brush(color)?;
        // SAFETY: rectangle et pinceau valides.
        unsafe { target.FillRectangle(r, &brush) };
        Ok(())
    }

    pub fn fill_round_rect(
        &mut self,
        r: &D2D_RECT_F,
        radius: f32,
        color: D2D1_COLOR_F,
    ) -> Result<(), String> {
        let target = self.target.clone().ok_or("cible D2D absente")?;
        let brush = self.brush(color)?;
        let rr = D2D1_ROUNDED_RECT {
            rect: *r,
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: structure et pinceau valides.
        unsafe { target.FillRoundedRectangle(&rr, &brush) };
        Ok(())
    }

    pub fn stroke_round_rect(
        &mut self,
        r: &D2D_RECT_F,
        radius: f32,
        color: D2D1_COLOR_F,
        width: f32,
    ) -> Result<(), String> {
        let target = self.target.clone().ok_or("cible D2D absente")?;
        let brush = self.brush(color)?;
        let rr = D2D1_ROUNDED_RECT {
            rect: *r,
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: structure et pinceau valides.
        unsafe { target.DrawRoundedRectangle(&rr, &brush, width, None) };
        Ok(())
    }

    pub fn draw_line(
        &mut self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: D2D1_COLOR_F,
        width: f32,
    ) -> Result<(), String> {
        let target = self.target.clone().ok_or("cible D2D absente")?;
        let brush = self.brush(color)?;
        // SAFETY: coordonnées et pinceau valides.
        unsafe {
            target.DrawLine(
                Vector2::new(x1, y1),
                Vector2::new(x2, y2),
                &brush,
                width,
                &self.stroke_round,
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
        color: D2D1_COLOR_F,
    ) -> Result<(), String> {
        let target = self.target.clone().ok_or("cible D2D absente")?;
        let brush = self.brush(color)?;
        let ellipse = D2D1_ELLIPSE {
            point: Vector2::new(cx, cy),
            radiusX: rx,
            radiusY: ry,
        };
        // SAFETY: ellipse et pinceau valides.
        unsafe { target.FillEllipse(&ellipse, &brush) };
        Ok(())
    }

    pub fn stroke_ellipse(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        color: D2D1_COLOR_F,
        width: f32,
    ) -> Result<(), String> {
        let target = self.target.clone().ok_or("cible D2D absente")?;
        let brush = self.brush(color)?;
        let ellipse = D2D1_ELLIPSE {
            point: Vector2::new(cx, cy),
            radiusX: rx,
            radiusY: ry,
        };
        // SAFETY: ellipse et pinceau valides.
        unsafe { target.DrawEllipse(&ellipse, &brush, width, &self.stroke_round) };
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        layout: &D2D_RECT_F,
        text: &str,
        size: f32,
        weight: i32,
        color: D2D1_COLOR_F,
        align: Align,
        family: Family,
        wrap: bool,
    ) -> Result<(), String> {
        let target = self.target.clone().ok_or("cible D2D absente")?;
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
        let key = (
            fam_key,
            (size * 100.0).round() as i32,
            weight,
            align_key | if wrap { 4 } else { 0 },
        );
        let format = if let Some(fmt) = self.formats.get(&key) {
            fmt.clone()
        } else {
            let family_name = match family {
                Family::Display => "Segoe UI Variable Display",
                Family::Text => "Segoe UI Variable Text",
                Family::Mono => "Cascadia Mono",
            };
            let family_w = wide(family_name);
            let locale_w = wide("fr-FR");
            let dw_weight = if weight >= 600 {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            // SAFETY: chaînes UTF-16 terminées par NUL valides pendant l'appel.
            let fmt = unsafe {
                self.dwrite.CreateTextFormat(
                    PCWSTR(family_w.as_ptr()),
                    None,
                    dw_weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    PCWSTR(locale_w.as_ptr()),
                )
            }
            .map_err(|e| format!("CreateTextFormat({family_name}): {e}"))?;
            // SAFETY: réglages de mise en forme sur un format valide.
            unsafe {
                let _ = fmt.SetTextAlignment(match align {
                    Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                    Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                });
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
                let _ = fmt.SetWordWrapping(if wrap {
                    DWRITE_WORD_WRAPPING_WRAP
                } else {
                    DWRITE_WORD_WRAPPING_NO_WRAP
                });
            }
            self.formats.insert(key, fmt.clone());
            fmt
        };
        let brush = self.brush(color)?;
        let text_w: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: tampon UTF-16 et format valides ; DrawText ne conserve pas les pointeurs.
        unsafe {
            target.DrawText(
                &text_w,
                &format,
                layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        };
        Ok(())
    }

    fn build_icon_geometry(&self, icon_idx: usize, size: f32) -> Result<ID2D1PathGeometry, String> {
        let (_, cmds) = LUCIDE_ICONS[icon_idx];
        // SAFETY: création d'une géométrie de chemin vide.
        let geometry = unsafe { self.factory.CreatePathGeometry() }
            .map_err(|e| format!("CreatePathGeometry: {e}"))?;
        // SAFETY: ouverture d'un sink sur une géométrie valide.
        let sink = unsafe { geometry.Open() }.map_err(|e| format!("PathGeometry::Open: {e}"))?;
        // SAFETY: appels séquentiels sur un sink valide.
        unsafe {
            let _ = sink.SetFillMode(D2D1_FILL_MODE_WINDING);
        }
        let scale = size / 24.0;
        let mut figure_open = false;
        for cmd in cmds {
            match *cmd {
                crate::icons::IconCmd::Move(x, y) => {
                    if figure_open {
                        // SAFETY: fermeture de la figure précédente.
                        unsafe {
                            let _ = sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                    }
                    // SAFETY: début d'une nouvelle figure.
                    unsafe {
                        let _ = sink.BeginFigure(
                            Vector2::new(x * scale, y * scale),
                            D2D1_FIGURE_BEGIN_HOLLOW,
                        );
                    }
                    figure_open = true;
                }
                crate::icons::IconCmd::Line(x, y) => {
                    if !figure_open {
                        // SAFETY: figure implicite si un Line suit sans Move.
                        unsafe {
                            let _ = sink.BeginFigure(
                                Vector2::new(x * scale, y * scale),
                                D2D1_FIGURE_BEGIN_HOLLOW,
                            );
                        }
                        figure_open = true;
                    } else {
                        // SAFETY: segment ajouté à la figure ouverte.
                        unsafe { sink.AddLine(Vector2::new(x * scale, y * scale)) };
                    }
                }
                crate::icons::IconCmd::Cubic(x1, y1, x2, y2, x, y) => {
                    if !figure_open {
                        // SAFETY: figure implicite si une courbe suit sans Move.
                        unsafe {
                            let _ = sink.BeginFigure(
                                Vector2::new(x1 * scale, y1 * scale),
                                D2D1_FIGURE_BEGIN_HOLLOW,
                            );
                        }
                        figure_open = true;
                    } else {
                        let seg = D2D1_BEZIER_SEGMENT {
                            point1: Vector2::new(x1 * scale, y1 * scale),
                            point2: Vector2::new(x2 * scale, y2 * scale),
                            point3: Vector2::new(x * scale, y * scale),
                        };
                        // SAFETY: segment de Bézier cubique valide.
                        unsafe { sink.AddBezier(&seg) };
                    }
                }
                crate::icons::IconCmd::Close => {
                    if figure_open {
                        // SAFETY: fermeture de la figure ouverte.
                        unsafe {
                            let _ = sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        }
                        figure_open = false;
                    }
                }
            }
        }
        if figure_open {
            // SAFETY: fermeture de la dernière figure.
            unsafe {
                let _ = sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
        }
        // SAFETY: clôture du sink avant utilisation de la géométrie.
        unsafe { sink.Close() }.map_err(|e| format!("GeometrySink::Close: {e}"))?;
        Ok(geometry)
    }

    /// Dessine une icône Lucide vectorielle. La géométrie est mise en cache par
    /// (nom, taille logique) : les changements de DPI sont pris en charge par la
    /// cible Direct2D sans reconstruire le chemin.
    pub fn draw_icon(
        &mut self,
        name: &str,
        x: f32,
        y: f32,
        size: f32,
        color: D2D1_COLOR_F,
    ) -> Result<(), String> {
        let icon_idx = ICON_NAMES
            .iter()
            .position(|n| *n == name)
            .ok_or_else(|| format!("icône Lucide inconnue : {name}"))?;
        let size_key = (size * 10.0).round() as i32;
        let geometry = if let Some(g) = self.geometries.get(&(icon_idx, size_key)) {
            self.icon_cache_hits = self.icon_cache_hits.saturating_add(1);
            g.clone()
        } else {
            let start = Instant::now();
            let g = self.build_icon_geometry(icon_idx, size)?;
            self.icon_builds.push(IconBuildMetric {
                name: name.to_string(),
                size,
                build_ms: start.elapsed().as_secs_f64() * 1000.0,
            });
            self.geometries.insert((icon_idx, size_key), g.clone());
            g
        };
        let target = self.target.clone().ok_or("cible D2D absente")?;
        let brush = self.brush(color)?;
        // Épaisseur effective du trait selon docs/UI_DESIGN.md A.4.1 :
        // 1,5 px à 16–18 px, 2 px à 24 px et au-delà, interpolation entre les deux.
        let stroke_width = if size <= 18.0 {
            1.5
        } else if size <= 24.0 {
            1.5 + (size - 18.0) / 6.0 * 0.5
        } else {
            2.0
        };
        let transform = Matrix3x2::translation(x, y);
        // SAFETY: géométrie, pinceau et style de trait valides.
        unsafe {
            target.SetTransform(&transform);
            target.DrawGeometry(&geometry, &brush, stroke_width, &self.stroke_round);
            target.SetTransform(&Matrix3x2::identity());
        }
        Ok(())
    }
}

/// Icônes disponibles (générées à partir des SVG officiels par build.rs).
pub fn icon_command_counts() -> Vec<(&'static str, usize)> {
    LUCIDE_ICONS
        .iter()
        .map(|(name, cmds)| (*name, cmds.len()))
        .collect()
}

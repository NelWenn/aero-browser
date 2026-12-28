//! Primitives de dessin Direct2D / DirectWrite, en DIP.
//!
//! Deux cibles partagent ce code : la fenêtre principale est dessinée par la carte graphique
//! (`window::screen`), les surfaces flottantes par le processeur, dans un contexte GDI.
//! Aucun type CEF ni logique métier ici.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::HDC;
use windows::core::{HSTRING, Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use super::glass::{self, Frame, Pane, Rim};
use super::icons::{FLAP, Icon, IconCmd, LOGO_STROKE, Logo, stroke_width};
use super::layout::Rect;
use super::theme::{Rgba, rgb};
use super::tiles::Tile;
use crate::app::state::Favicon;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    Ui,
    Serif,
    /// Symboles des boutons de fenêtre, fournis par Windows.
    Symbol,
}

/// Police : taille en centièmes de DIP, interlettrage en millièmes de cadratin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Font {
    family: Family,
    size: u16,
    weight: u16,
    tracking: i16,
}

impl Font {
    pub const fn new(size: f32, weight: u16) -> Self {
        Self {
            family: Family::Ui,
            size: (size * 100.0) as u16,
            weight,
            tracking: 0,
        }
    }

    pub const fn tracked(self, tracking: i16) -> Self {
        Self { tracking, ..self }
    }

    pub const fn serif(self) -> Self {
        Self {
            family: Family::Serif,
            ..self
        }
    }

    pub const fn symbol(size: f32) -> Self {
        Self {
            family: Family::Symbol,
            ..Self::new(size, 400)
        }
    }

    fn em(self) -> f32 {
        self.size as f32 / 100.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Aspect d'une icône : rotation en tours, échelle autour de son centre, remplissage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconStyle {
    pub turn: f32,
    pub scale: f32,
    pub filled: bool,
}

impl Default for IconStyle {
    fn default() -> Self {
        Self {
            turn: 0.0,
            scale: 1.0,
            filled: false,
        }
    }
}

/// Objets créés par une cible et réutilisés d'une image à l'autre.
pub struct Kit {
    brush: ID2D1SolidColorBrush,
    bitmaps: RefCell<HashMap<u64, ID2D1BitmapBrush>>,
    gradients: RefCell<Vec<(Vec<D2D1_GRADIENT_STOP>, ID2D1LinearGradientBrush)>>,
    /// Nappes de lumière, par couleur.
    pools: RefCell<Vec<(Rgba, ID2D1RadialGradientBrush)>>,
    /// Tours des surfaces de verre, à leur rayon en DIP et à l'échelle de l'écran.
    rims: RefCell<Vec<((Rim, f32, f32), Frame, ID2D1Bitmap)>>,
    /// Grain du thème clair, puis du sombre.
    grain: [OnceCell<ID2D1BitmapBrush>; 2],
}

impl Kit {
    pub fn new(target: &ID2D1RenderTarget) -> Result<Self> {
        // SAFETY: cible valide, thread UI.
        let brush = unsafe {
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.CreateSolidColorBrush(&color(Rgba::CLEAR), None)?
        };
        Ok(Self {
            brush,
            bitmaps: RefCell::default(),
            gradients: RefCell::default(),
            pools: RefCell::default(),
            rims: RefCell::default(),
            grain: Default::default(),
        })
    }
}

struct Device {
    target: ID2D1DCRenderTarget,
    kit: Kit,
}

type Format = (IDWriteTextFormat, IDWriteInlineObject);

/// Police, largeur et hauteur (bits des `f32`), alignement, texte.
type TextKey = (Font, u32, u32, Align, String);

pub struct Gfx {
    pub factory: ID2D1Factory,
    dwrite: IDWriteFactory,
    /// Windows 11 : « Segoe UI Variable » avec graisses continues (500, 450…).
    variable: Option<(IDWriteFactory6, IDWriteFontCollection)>,
    round: ID2D1StrokeStyle,
    device: RefCell<Option<Rc<Device>>>,
    formats: RefCell<HashMap<Font, Format>>,
    /// Une mise en page coûte plus cher que son dessin.
    texts: RefCell<HashMap<TextKey, IDWriteTextLayout>>,
    /// Un tracé embarqué ne change pas d'adresse : elle le désigne.
    icons: RefCell<HashMap<*const [IconCmd], ID2D1PathGeometry>>,
}

/// Nombre de favicons gardés sous forme de bitmap Direct2D.
const MAX_BITMAPS: usize = 256;
const MAX_TEXTS: usize = 512;
const MAX_GRADIENTS: usize = 32;
const MAX_POOLS: usize = 16;
/// Une trentaine sert aux deux thèmes ; le reste, aux couleurs des sites.
const MAX_RIMS: usize = 48;

fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn rect_f(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    D2D1_ROUNDED_RECT {
        rect: rect_f(r),
        radiusX: radius,
        radiusY: radius,
    }
}

impl Gfx {
    pub fn new() -> Result<Self> {
        // SAFETY: appels COM depuis le thread UI ; chaque interface est libérée par Drop.
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;
            Ok(Self {
                variable: variable_fonts(&dwrite),
                factory,
                dwrite,
                round,
                device: RefCell::new(None),
                formats: RefCell::new(HashMap::new()),
                texts: RefCell::new(HashMap::new()),
                icons: RefCell::new(HashMap::new()),
            })
        }
    }

    fn create_device(&self) -> Result<Device> {
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        // SAFETY: propriétés initialisées, thread UI.
        unsafe {
            let target = self.factory.CreateDCRenderTarget(&properties)?;
            let kit = Kit::new(&target)?;
            Ok(Device { target, kit })
        }
    }

    /// Recalcule `area` (pixels) dans `hdc`. `draw` travaille en DIP et doit couvrir toute
    /// la zone. En cas d'échec, la cible est recréée au prochain appel.
    pub fn paint(
        &self,
        hdc: *mut core::ffi::c_void,
        area: RECT,
        scale: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        let device = self.device.borrow().clone();
        let device = match device {
            Some(device) => device,
            None => Rc::new(self.create_device()?),
        };
        *self.device.borrow_mut() = Some(Rc::clone(&device));
        let target = &device.target;
        let origin = (-area.left as f32 / scale, -area.top as f32 / scale);
        // SAFETY: `hdc` est valide pendant l'appel ; BeginDraw et EndDraw sont appariés.
        let result = unsafe {
            target.BindDC(HDC(hdc), &area).and_then(|()| {
                target.BeginDraw();
                self.draw(target, &device.kit, scale, origin, draw);
                target.EndDraw(None, None)
            })
        };
        if result.is_err() {
            *self.device.borrow_mut() = None;
        }
        result
    }

    /// Trace une image entre `BeginDraw` et `EndDraw`. `origin` : décalage, en DIP.
    pub fn draw(
        &self,
        target: &ID2D1RenderTarget,
        kit: &Kit,
        scale: f32,
        origin: (f32, f32),
        draw: impl FnOnce(&Canvas),
    ) {
        let canvas = Canvas {
            gfx: self,
            target,
            kit,
            scale,
            base: Matrix3x2::translation(origin.0, origin.1),
            opacity: Cell::new(1.0),
            night: Cell::new(0.0),
            flat: Cell::new(false),
        };
        // SAFETY: cible valide, entre BeginDraw et EndDraw.
        unsafe {
            target.SetDpi(96.0 * scale, 96.0 * scale);
            target.SetTransform(&canvas.base);
        }
        draw(&canvas);
    }

    fn format(&self, font: Font) -> Result<Format> {
        if let Some(format) = self.formats.borrow().get(&font) {
            return Ok(format.clone());
        }
        // SAFETY: chaînes statiques terminées par zéro, thread UI.
        let format: IDWriteTextFormat = unsafe {
            match (&self.variable, font.family) {
                (Some((factory, fonts)), Family::Ui) => {
                    let axes = [
                        DWRITE_FONT_AXIS_VALUE {
                            axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
                            value: (font.weight as f32).min(700.0),
                        },
                        DWRITE_FONT_AXIS_VALUE {
                            axisTag: DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE,
                            value: (font.em() * 0.75).max(8.0),
                        },
                    ];
                    factory
                        .CreateTextFormat(
                            w!("Segoe UI Variable"),
                            fonts,
                            &axes,
                            font.em(),
                            w!("en-GB"),
                        )?
                        .cast()?
                }
                (_, family) => {
                    let name = match family {
                        Family::Serif => w!("Georgia"),
                        Family::Symbol if self.variable.is_some() => w!("Segoe Fluent Icons"),
                        // Windows 10 : mêmes codes, tracé plus anguleux.
                        Family::Symbol => w!("Segoe MDL2 Assets"),
                        Family::Ui => w!("Segoe UI"),
                    };
                    // Segoe UI statique n'a pas de graisse 500 : la plus proche est 400.
                    let weight = if font.weight < 550 {
                        400
                    } else {
                        font.weight as i32
                    };
                    self.dwrite.CreateTextFormat(
                        name,
                        None,
                        DWRITE_FONT_WEIGHT(weight),
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        font.em(),
                        w!("en-GB"),
                    )?
                }
            }
        };
        // SAFETY: format valide, créé ci-dessus.
        let format = unsafe {
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let ellipsis = self.dwrite.CreateEllipsisTrimmingSign(&format)?;
            (format, ellipsis)
        };
        self.formats.borrow_mut().insert(font, format.clone());
        Ok(format)
    }

    fn layout(
        &self,
        text: &str,
        font: Font,
        (width, height): (f32, f32),
        align: Align,
    ) -> Result<IDWriteTextLayout> {
        let key = (font, width.to_bits(), height.to_bits(), align, text.into());
        if let Some(layout) = self.texts.borrow().get(&key) {
            return Ok(layout.clone());
        }
        let alignment = match align {
            Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let (format, ellipsis) = self.format(font)?;
        // SAFETY: tampon UTF-16 valide pendant l'appel ; DirectWrite en garde une copie.
        unsafe {
            let layout = self
                .dwrite
                .CreateTextLayout(&utf16, &format, width.max(0.0), height)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            layout.SetTrimming(&trimming, &ellipsis)?;
            layout.SetTextAlignment(alignment)?;
            if font.tracking != 0 {
                let range = DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: utf16.len() as u32,
                };
                let spacing = font.em() * font.tracking as f32 / 1000.0;
                layout
                    .cast::<IDWriteTextLayout1>()?
                    .SetCharacterSpacing(0.0, spacing, 0.0, range)?;
            }
            let mut texts = self.texts.borrow_mut();
            // Une largeur animée en laisse une par image.
            if texts.len() >= MAX_TEXTS {
                texts.clear();
            }
            texts.insert(key, layout.clone());
            Ok(layout)
        }
    }

    /// Largeur d'un texte sur une ligne.
    pub fn measure(&self, text: &str, font: Font) -> f32 {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        self.layout(text, font, (1.0e5, 100.0), Align::Left)
            // SAFETY: structure de sortie valide.
            .and_then(|layout| unsafe { layout.GetMetrics(&mut metrics) })
            .map(|()| metrics.widthIncludingTrailingWhitespace)
            .unwrap_or(0.0)
    }

    fn geometry(&self, shape: &'static [IconCmd]) -> Result<ID2D1PathGeometry> {
        if let Some(geometry) = self.icons.borrow().get(&(shape as *const _)) {
            return Ok(geometry.clone());
        }
        // SAFETY: suite d'appels conforme : Open, figures ouvertes puis fermées, Close.
        let geometry = unsafe {
            let geometry = self.factory.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            let mut open = false;
            for command in shape {
                match *command {
                    IconCmd::Move(x, y) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(Vector2::new(x, y), D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                    }
                    IconCmd::Line(x, y) => sink.AddLine(Vector2::new(x, y)),
                    IconCmd::Cubic(x1, y1, x2, y2, x, y) => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: Vector2::new(x1, y1),
                        point2: Vector2::new(x2, y2),
                        point3: Vector2::new(x, y),
                    }),
                    IconCmd::Close => {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        open = false;
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            geometry
        };
        self.icons.borrow_mut().insert(shape, geometry.clone());
        Ok(geometry)
    }
}

fn create_bitmap(
    target: &ID2D1RenderTarget,
    (width, height): (u32, u32),
    bgra: &[u8],
) -> Result<ID2D1Bitmap> {
    if width == 0 || height == 0 || bgra.len() < width as usize * height as usize * 4 {
        return Err(windows::core::Error::empty());
    }
    let properties = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    // SAFETY: `bgra` contient au moins `height` lignes de `width * 4` octets (vérifié).
    unsafe {
        target.CreateBitmap(
            D2D_SIZE_U { width, height },
            Some(bgra.as_ptr().cast()),
            width * 4,
            &properties,
        )
    }
}

/// Collection typographique contenant « Segoe UI Variable », absente avant Windows 11.
fn variable_fonts(dwrite: &IDWriteFactory) -> Option<(IDWriteFactory6, IDWriteFontCollection)> {
    // SAFETY: requêtes COM sur une fabrique valide.
    unsafe {
        let factory: IDWriteFactory6 = dwrite.cast().ok()?;
        let fonts = factory
            .GetSystemFontCollection(false, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)
            .ok()?;
        let fonts: IDWriteFontCollection = fonts.cast().ok()?;
        let (mut index, mut exists) = (0, windows::core::BOOL(0));
        fonts
            .FindFamilyName(&HSTRING::from("Segoe UI Variable"), &mut index, &mut exists)
            .ok()?;
        exists.as_bool().then_some((factory, fonts))
    }
}

/// Surface de dessin d'un appel à `Gfx::paint`. Une primitive en échec est ignorée : le
/// défaut reste visuel et l'image suivante réessaie.
pub struct Canvas<'a> {
    gfx: &'a Gfx,
    target: &'a ID2D1RenderTarget,
    kit: &'a Kit,
    scale: f32,
    base: Matrix3x2,
    opacity: Cell<f32>,
    /// Thème des surfaces de verre : 0, clair ; 1, sombre.
    night: Cell<f32>,
    /// Sans matière : des aplats seulement.
    flat: Cell<bool>,
}

/// Pour l'installateur seul.
#[allow(dead_code)]
impl Canvas<'_> {
    /// Une image de cette carte graphique, au pixel près, dans `area` seulement.
    pub fn picture(&self, bitmap: &ID2D1Bitmap, area: Rect) {
        let px = |v: f32| (v * self.scale).round();
        let edges = [px(area.x), px(area.y), px(area.right()), px(area.bottom())];
        let rect = |k: f32| D2D_RECT_F {
            left: edges[0] / k,
            top: edges[1] / k,
            right: edges[2] / k,
            bottom: edges[3] / k,
        };
        // SAFETY: rectangles valides pendant l'appel.
        unsafe {
            self.target.DrawBitmap(
                bitmap,
                Some(&rect(self.scale)),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                Some(&rect(1.0)),
            );
        }
    }

    /// Un dessin gardé par `Screen::mist`, flou de `radius`, plus ou moins présent.
    pub fn mist(&self, drawing: &ID2D1Effect, radius: f32, opacity: f32) {
        let Ok(context) = self.target.cast::<ID2D1DeviceContext>() else {
            return;
        };
        // SAFETY: effet du même contexte ; PushLayer et PopLayer sont appariés.
        unsafe {
            let sigma = radius.to_ne_bytes();
            let property = D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32;
            let _ = drawing.SetValue(property, D2D1_PROPERTY_TYPE_FLOAT, &sigma);
            let layer = D2D1_LAYER_PARAMETERS1 {
                contentBounds: D2D_RECT_F {
                    left: -1e6,
                    top: -1e6,
                    right: 1e6,
                    bottom: 1e6,
                },
                maskTransform: Matrix3x2::identity(),
                opacity,
                ..Default::default()
            };
            context.PushLayer(&layer, None);
            if let Ok(image) = drawing.GetOutput() {
                let mode = D2D1_INTERPOLATION_MODE_LINEAR;
                context.DrawImage(&image, None, None, mode, D2D1_COMPOSITE_MODE_SOURCE_OVER);
            }
            context.PopLayer();
        }
    }
}

impl Canvas<'_> {
    /// Favicon, dans un pinceau réglé par l'appelant.
    fn favicon(&self, icon: &Favicon) -> Result<ID2D1BitmapBrush> {
        let mut bitmaps = self.kit.bitmaps.borrow_mut();
        if let Some(brush) = bitmaps.get(&icon.id) {
            return Ok(brush.clone());
        }
        if bitmaps.len() >= MAX_BITMAPS {
            bitmaps.clear();
        }
        let bitmap = create_bitmap(self.target, (icon.width, icon.height), &icon.bgra)?;
        let brush = self.bitmap_brush(
            &bitmap,
            D2D1_EXTEND_MODE_CLAMP,
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        )?;
        bitmaps.insert(icon.id, brush.clone());
        Ok(brush)
    }

    fn bitmap_brush(
        &self,
        bitmap: &ID2D1Bitmap,
        edges: D2D1_EXTEND_MODE,
        mode: D2D1_BITMAP_INTERPOLATION_MODE,
    ) -> Result<ID2D1BitmapBrush> {
        let properties = D2D1_BITMAP_BRUSH_PROPERTIES {
            extendModeX: edges,
            extendModeY: edges,
            interpolationMode: mode,
        };
        // SAFETY: bitmap de cette cible, structure valide pendant l'appel.
        unsafe { (self.target).CreateBitmapBrush(bitmap, Some(&properties), None) }
    }

    /// Pinceau dégradé, positionné et réglé par l'appelant. En créer un envoie une texture à la
    /// carte graphique.
    fn gradient_brush(&self, stops: &[(f32, Rgba)]) -> Result<ID2D1LinearGradientBrush> {
        let stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|&(position, c)| D2D1_GRADIENT_STOP {
                position,
                color: color(c),
            })
            .collect();
        let mut known = self.kit.gradients.borrow_mut();
        if let Some((_, brush)) = known.iter().find(|(s, _)| *s == stops) {
            return Ok(brush.clone());
        }
        if known.len() >= MAX_GRADIENTS {
            known.clear();
        }
        let collection = self.collection(&stops)?;
        let axis = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default();
        // SAFETY: structure valide pendant l'appel.
        let brush = unsafe {
            self.target
                .CreateLinearGradientBrush(&axis, None, &collection)?
        };
        known.push((stops, brush.clone()));
        Ok(brush)
    }

    fn collection(&self, stops: &[D2D1_GRADIENT_STOP]) -> Result<ID2D1GradientStopCollection> {
        // SAFETY: tableau d'arrêts valide pendant l'appel.
        unsafe {
            self.target
                .CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        }
    }

    /// Nappe de cette couleur, pleine au centre, éteinte au bord sans que rien n'en marque la fin.
    fn pool_brush(&self, c: Rgba) -> Result<ID2D1RadialGradientBrush> {
        let mut known = self.kit.pools.borrow_mut();
        if let Some((_, brush)) = known.iter().find(|(k, _)| *k == c) {
            return Ok(brush.clone());
        }
        if known.len() >= MAX_POOLS {
            known.clear();
        }
        let stops = [0.0f32, 0.2, 0.4, 0.6, 0.8, 1.0].map(|t| D2D1_GRADIENT_STOP {
            position: t,
            color: color(c.fade(1.0 - t * t * (3.0 - 2.0 * t))),
        });
        let collection = self.collection(&stops)?;
        let circle = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES::default();
        // SAFETY: structure valide pendant l'appel.
        let brush = unsafe {
            self.target
                .CreateRadialGradientBrush(&circle, None, &collection)?
        };
        known.push((c, brush.clone()));
        Ok(brush)
    }

    /// Tour d'une surface, calculé à son premier dessin.
    fn rim_bitmap(&self, rim: Rim, radius: f32) -> Result<(Frame, ID2D1Bitmap)> {
        let mut known = self.kit.rims.borrow_mut();
        let key = (rim, radius, self.scale);
        if let Some((_, frame, bitmap)) = known.iter().find(|(k, ..)| *k == key) {
            return Ok((*frame, bitmap.clone()));
        }
        // La fenêtre a pu changer d'écran.
        known.retain(|((.., scale), ..)| *scale == self.scale);
        if known.len() >= MAX_RIMS {
            known.remove(0);
        }
        let (frame, pixels) = rim.bake(radius, self.scale);
        let bytes: Vec<u8> = pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
        let side = frame.side as u32;
        let bitmap = create_bitmap(self.target, (side, side), &bytes)?;
        known.push((key, frame, bitmap.clone()));
        Ok((frame, bitmap))
    }

    fn ink(&self, c: Rgba) -> &ID2D1SolidColorBrush {
        // SAFETY: pinceau vivant, couleur passée par référence.
        unsafe { self.kit.brush.SetColor(&color(c.fade(self.opacity.get()))) };
        &self.kit.brush
    }

    /// Aligne un rectangle sur la grille de pixels : bords nets à 125 % et 150 %.
    pub fn snap(&self, r: Rect) -> Rect {
        let s = |v: f32| (v * self.scale).round() / self.scale;
        let (x, y) = (s(r.x), s(r.y));
        Rect::new(x, y, s(r.right()) - x, s(r.bottom()) - y)
    }

    pub fn clear(&self) {
        // SAFETY: entre BeginDraw et EndDraw.
        unsafe { self.target.Clear(Some(&color(Rgba::CLEAR))) };
    }

    /// Multiplie l'opacité de tout ce que dessine `draw`.
    pub fn faded(&self, k: f32, draw: impl FnOnce(&Self)) {
        let before = self.opacity.replace(self.opacity.get() * k);
        draw(self);
        self.opacity.set(before);
    }

    /// Thème des surfaces de verre dessinées ensuite, de 0 (clair) à 1 (sombre). `flat` : des
    /// aplats, en vol plané et en contraste élevé.
    pub fn set_glass(&self, night: f32, flat: bool) {
        self.night.set(night);
        self.flat.set(flat);
    }

    /// Dessine le verre de chaque thème à sa part du fondu : un seul, au repos. Rien n'est à refaire
    /// d'une image à l'autre.
    pub fn themes(&self, draw: impl Fn(&Self, bool)) {
        let night = self.night.get();
        for (dark, part) in [(false, 1.0 - night), (true, night)] {
            if part > 0.0 {
                self.faded(part, |c| draw(c, dark));
            }
        }
    }

    /// Surface posée sur le verre : son ombre, son corps, la lumière de ses bords. Sa taille peut
    /// changer à chaque image, tant qu'elle garde la place de ses deux coins.
    pub fn pane(&self, r: Rect, radius: f32, pane: Pane, opacity: f32) {
        if opacity <= 0.0 {
            return;
        }
        // ponytail: au DIP près, pour ne pas recalculer le tour à chaque image d'un rayon animé ; au
        // demi-DIP si le saut se voyait.
        let (r, radius) = (self.snap(r), radius.round());
        self.faded(opacity, |c| {
            c.themes(|c, dark| {
                let matter = pane.matter(dark);
                let [top, bottom] = matter.body;
                if c.flat.get() {
                    c.round(r, radius, top);
                } else {
                    c.gradient(r, radius, 180.0, &[(0.0, top), (1.0, bottom)]);
                    c.rim(r, radius, matter.rim);
                }
            });
        });
    }

    /// Lumière prise par les bords d'une surface opaque, à la place d'un liseré.
    pub fn edge(&self, r: Rect, radius: f32) {
        if !self.flat.get() {
            let r = self.snap(r);
            self.themes(|c, dark| c.rim(r, radius.round(), Pane::Rest.matter(dark).rim));
        }
    }

    /// Tour d'une surface, étiré entre ses quatre coins. `r` est déjà sur la grille de pixels.
    fn rim(&self, r: Rect, radius: f32, rim: Rim) {
        let Ok((frame, bitmap)) = self.rim_bitmap(rim, radius) else {
            return;
        };
        let px = |v: f32| (v * self.scale).round() as i32;
        let (x, y) = (px(r.x), px(r.y));
        let columns = frame.cuts(px(r.right()) - x);
        let rows = frame.cuts(px(r.bottom()) - y);
        let opacity = self.opacity.get();
        for (j, row) in rows.into_iter().enumerate() {
            for (i, column) in columns.into_iter().enumerate() {
                // Le milieu est vide : c'est le corps qui le remplit.
                if (i, j) == (1, 1) || column[2] >= column[3] || row[2] >= row[3] {
                    continue;
                }
                let area = |[left, right]: [i32; 2], [top, bottom]: [i32; 2], k: f32| D2D_RECT_F {
                    left: left as f32 / k,
                    top: top as f32 / k,
                    right: right as f32 / k,
                    bottom: bottom as f32 / k,
                };
                let from = area([column[0], column[1]], [row[0], row[1]], 1.0);
                let to = [[column[2] + x, column[3] + x], [row[2] + y, row[3] + y]];
                let to = area(to[0], to[1], self.scale);
                // SAFETY: bitmap de cette cible, rectangles valides pendant l'appel.
                unsafe {
                    self.target.DrawBitmap(
                        &bitmap,
                        Some(&to),
                        opacity,
                        D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                        Some(&from),
                    );
                }
            }
        }
    }

    pub fn clipped(&self, r: Rect, draw: impl FnOnce(&Self)) {
        // SAFETY: Push et Pop sont appariés.
        unsafe {
            self.target
                .PushAxisAlignedClip(&rect_f(self.snap(r)), D2D1_ANTIALIAS_MODE_ALIASED)
        };
        draw(self);
        unsafe { self.target.PopAxisAlignedClip() };
    }

    pub fn fill(&self, r: Rect, c: Rgba) {
        if c.a > 0.0 {
            // SAFETY: rectangle et pinceau valides.
            unsafe {
                self.target
                    .FillRectangle(&rect_f(self.snap(r)), self.ink(c))
            };
        }
    }

    pub fn round(&self, r: Rect, radius: f32, c: Rgba) {
        if c.a > 0.0 {
            // SAFETY: rectangle et pinceau valides.
            unsafe {
                self.target
                    .FillRoundedRectangle(&rounded(self.snap(r), radius), self.ink(c))
            };
        }
    }

    /// Anneau de largeur `width` dessiné à l'intérieur du bord.
    pub fn ring(&self, r: Rect, radius: f32, width: f32, c: Rgba) {
        if c.a <= 0.0 {
            return;
        }
        let half = width / 2.0;
        let shape = rounded(self.snap(r).inset(half, half), radius - half);
        // SAFETY: rectangle et pinceau valides.
        unsafe {
            self.target
                .DrawRoundedRectangle(&shape, self.ink(c), width, None)
        };
    }

    /// Carré posé sur la pointe (flèche d'infobulle), de demi-diagonale `half`.
    pub fn diamond(&self, center: (f32, f32), half: f32, c: Rgba) {
        let turned =
            Matrix3x2::rotation(45.0) * Matrix3x2::translation(center.0, center.1) * self.base;
        let side = half * std::f32::consts::SQRT_2;
        let ink = self.ink(c);
        // SAFETY: la transformation de base est rétablie après le tracé.
        unsafe {
            self.target.SetTransform(&turned);
            self.target.FillRectangle(
                &rect_f(Rect::new(-side / 2.0, -side / 2.0, side, side)),
                ink,
            );
            self.target.SetTransform(&self.base);
        }
    }

    /// Dessine dans un repère décalé de `(dx, dy)`.
    pub fn shifted(&self, dx: f32, dy: f32, draw: impl FnOnce(&Canvas)) {
        let inner = Canvas {
            gfx: self.gfx,
            target: self.target,
            kit: self.kit,
            scale: self.scale,
            base: Matrix3x2::translation(dx, dy) * self.base,
            opacity: self.opacity.clone(),
            night: self.night.clone(),
            flat: self.flat.clone(),
        };
        // SAFETY: la transformation de base est rétablie après le tracé.
        unsafe { self.target.SetTransform(&inner.base) };
        draw(&inner);
        unsafe { self.target.SetTransform(&self.base) };
    }

    pub fn dot(&self, center: (f32, f32), radius: f32, c: Rgba) {
        let ellipse = D2D1_ELLIPSE {
            point: Vector2::new(center.0, center.1),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: ellipse et pinceau valides.
        unsafe { self.target.FillEllipse(&ellipse, self.ink(c)) };
    }

    /// Ombre courte sous un élément, en couches concentriques.
    // ponytail: approximation du flou CSS de 2 px ; utiliser `ui::shadow` au-delà de 4 px.
    pub fn soft_shadow(&self, r: Rect, radius: f32, dy: f32, c: Rgba) {
        for (grow, k) in [(1.0, 0.35), (0.5, 0.35), (0.0, 0.5)] {
            let r = Rect { y: r.y + dy, ..r }.inset(-grow, -grow);
            // SAFETY: rectangle et pinceau valides.
            unsafe {
                self.target
                    .FillRoundedRectangle(&rounded(r, radius + grow), self.ink(c.fade(k)))
            };
        }
    }

    pub fn icon(&self, icon: Icon, center: (f32, f32), size: f32, c: Rgba) {
        self.icon_with(icon, center, size, c, IconStyle::default());
    }

    pub fn icon_with(&self, icon: Icon, center: (f32, f32), size: f32, c: Rgba, style: IconStyle) {
        let Ok(geometry) = self.gfx.geometry(icon.shape()) else {
            return;
        };
        let k = size / 24.0 * style.scale;
        let width = match icon {
            Icon::AeroWing | Icon::AeroFlap => LOGO_STROKE,
            Icon::AeroName => 0.0,
            _ => stroke_width(size),
        };
        // Icône posée sur un pixel entier : traits identiques d'un bouton à l'autre.
        let snap = |v: f32| ((v - size / 2.0) * self.scale).round() / self.scale + size / 2.0;
        let transform = Matrix3x2::translation(-12.0, -12.0)
            * Matrix3x2::rotation(style.turn * 360.0)
            * Matrix3x2::scale(k, k)
            * Matrix3x2::translation(snap(center.0), snap(center.1))
            * self.base;
        let ink = self.ink(c);
        // SAFETY: géométrie fermée ; la transformation de base est rétablie ensuite.
        unsafe {
            self.target.SetTransform(&transform);
            if style.filled {
                self.target.FillGeometry(&geometry, ink, None);
            }
            if width > 0.0 {
                self.target
                    .DrawGeometry(&geometry, ink, width, &self.gfx.round);
            }
            self.target.SetTransform(&self.base);
        }
    }

    pub fn measure(&self, text: &str, font: Font) -> f32 {
        self.gfx.measure(text, font)
    }

    /// Texte sur une ligne, centré verticalement, tronqué par « … ».
    pub fn text(&self, text: &str, font: Font, r: Rect, c: Rgba, align: Align) {
        if text.is_empty() || r.w <= 0.0 {
            return;
        }
        let Ok(layout) = self.gfx.layout(text, font, (r.w, r.h), align) else {
            return;
        };
        // SAFETY: mise en page et pinceau valides. Les émojis d'un titre restent en couleur.
        unsafe {
            self.target.DrawTextLayout(
                Vector2::new(r.x, r.y),
                &layout,
                self.ink(c),
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }

    /// Logo embarqué d'un site, couche par couche.
    // ponytail: l'opacité s'applique à chaque couche, celles du dessous transparaissent donc un peu
    // dans un onglet endormi ; `PushLayer` si cela se remarque.
    fn logo(&self, logo: &Logo, r: Rect) {
        let fit =
            Matrix3x2::scale(r.w / 24.0, r.h / 24.0) * Matrix3x2::translation(r.x, r.y) * self.base;
        // SAFETY: géométries fermées ; la transformation de base est rétablie ensuite.
        unsafe {
            self.target.SetTransform(&fit);
            for &(hex, shape) in logo.layers {
                if let Ok(geometry) = self.gfx.geometry(shape) {
                    self.target
                        .FillGeometry(&geometry, self.ink(rgb(hex)), None);
                }
            }
            self.target.SetTransform(&self.base);
        }
    }

    /// Logo embarqué, favicon réel, ou pastille à l'initiale du site.
    pub fn site(
        &self,
        tile: &Tile,
        favicon: Option<&Favicon>,
        r: Rect,
        radius: f32,
        font_size: f32,
    ) {
        if let Some(logo) = tile.logo {
            self.logo(logo, self.snap(r));
            return;
        }
        let known = favicon.and_then(|icon| Some((icon, self.favicon(icon).ok()?)));
        if let Some((icon, brush)) = known {
            let size = (icon.width as f32, icon.height as f32);
            self.rounded_bitmap(&brush, size, self.snap(r), radius * 0.8);
            return;
        }
        let snapped = self.snap(r);
        match tile.stops {
            [(_, only)] => self.round(r, radius, super::theme::rgb(*only)),
            stops => {
                let stops: Vec<_> = stops
                    .iter()
                    .map(|&(at, hex)| (at, super::theme::rgb(hex)))
                    .collect();
                self.gradient(snapped, radius, tile.angle, &stops)
            }
        }
        let pixel = 1.0 / self.scale;
        match tile.border {
            Some(border) => self.ring(r, radius, pixel.max(1.0), border),
            None => self.ring(r, radius, 1.0, Tile::RING),
        }
        if *tile == super::tiles::AERO {
            let style = IconStyle {
                filled: true,
                ..IconStyle::default()
            };
            for (icon, color) in [(Icon::AeroFlap, rgb(FLAP)), (Icon::AeroWing, tile.ink)] {
                self.icon_with(icon, snapped.center(), snapped.w, color, style);
            }
            return;
        }
        let font = Font::new(font_size, 700);
        let font = if tile.serif { font.serif() } else { font };
        self.text(
            tile.letter.encode_utf8(&mut [0; 4]),
            font,
            snapped,
            tile.ink,
            Align::Center,
        );
    }

    /// Dégradé linéaire CSS (`angle` en degrés, 0 = vers le haut).
    pub fn gradient(&self, r: Rect, radius: f32, angle: f32, stops: &[(f32, Rgba)]) {
        let (sin, cos) = angle.to_radians().sin_cos();
        let half = ((r.w * sin).abs() + (r.h * cos).abs()) / 2.0;
        let ((cx, cy), (dx, dy)) = (r.center(), (sin * half, -cos * half));
        self.sweep(r, radius, [(cx - dx, cy - dy), (cx + dx, cy + dy)], stops);
    }

    /// Dégradé d'un point à l'autre, dans `r` ; au-delà, ses dernières couleurs se prolongent.
    pub fn sweep(&self, r: Rect, radius: f32, [from, to]: [(f32, f32); 2], stops: &[(f32, Rgba)]) {
        let Ok(brush) = self.gradient_brush(stops) else {
            return;
        };
        // SAFETY: pinceau de cette cible, rectangle valide pendant l'appel.
        unsafe {
            brush.SetStartPoint(Vector2::new(from.0, from.1));
            brush.SetEndPoint(Vector2::new(to.0, to.1));
            brush.SetOpacity(self.opacity.get());
            self.target
                .FillRoundedRectangle(&rounded(r, radius), &brush);
        }
    }

    /// Nappe de lumière dans `r`, éteinte à `reach` de son centre.
    pub fn pool(&self, r: Rect, radius: f32, (x, y): (f32, f32), reach: f32, c: Rgba) {
        let Ok(brush) = self.pool_brush(Rgba { a: 1.0, ..c }) else {
            return;
        };
        // SAFETY: pinceau de cette cible, rectangle valide pendant l'appel.
        unsafe {
            brush.SetCenter(Vector2::new(x, y));
            brush.SetRadiusX(reach);
            brush.SetRadiusY(reach);
            brush.SetOpacity(c.a * self.opacity.get());
            self.target
                .FillRoundedRectangle(&rounded(r, radius), &brush);
        }
    }

    /// Grain d'un thème : un motif tiré une fois, répété au pixel près.
    pub fn grain(&self, r: Rect, radius: f32, dark: bool, opacity: f32) {
        if opacity <= 0.0 {
            return;
        }
        let slot = &self.kit.grain[usize::from(dark)];
        let brush = slot.get().cloned().or_else(|| {
            let side = glass::GRAIN as u32;
            let tile = create_bitmap(self.target, (side, side), glass::grain(dark)).ok()?;
            let mode = D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR;
            let new = self.bitmap_brush(&tile, D2D1_EXTEND_MODE_WRAP, mode).ok()?;
            Some(slot.get_or_init(|| new).clone())
        });
        let Some(brush) = brush else { return };
        // SAFETY: pinceau de cette cible, structures valides pendant l'appel.
        unsafe {
            brush.SetTransform(&Matrix3x2::scale(1.0 / self.scale, 1.0 / self.scale));
            brush.SetOpacity(opacity * self.opacity.get());
            self.target
                .FillRoundedRectangle(&rounded(r, radius), &brush);
        }
    }

    /// Favicon de `width` × `height` pixels aux coins arrondis, comme les pastilles.
    fn rounded_bitmap(
        &self,
        brush: &ID2D1BitmapBrush,
        (width, height): (f32, f32),
        r: Rect,
        radius: f32,
    ) {
        let fit = Matrix3x2::scale(r.w / width, r.h / height) * Matrix3x2::translation(r.x, r.y);
        // SAFETY: pinceau de cette cible, structures valides pendant l'appel.
        unsafe {
            brush.SetTransform(&fit);
            brush.SetOpacity(self.opacity.get());
            self.target.FillRoundedRectangle(&rounded(r, radius), brush);
        }
    }
}

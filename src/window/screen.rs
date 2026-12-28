//! Image d'une fenêtre d'AERO (ADR-020) : dessinée par la carte graphique dans une chaîne
//! d'images que Windows compose derrière ses fenêtres enfants, avec son opacité.
//!
//! Aucun appel n'attend l'écran ni Chromium : une image qui ne peut pas partir est refaite au
//! battement suivant.

use windows::Win32::Foundation::{HANDLE, HMODULE, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result};
use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::WaitForSingleObject;

use super::loading::Loader;
use crate::ui::layout::Rect;
use crate::ui::render::{Canvas, Gfx, Kit};
use crate::ui::shell::Loading;

/// Carte graphique, commune aux surfaces de la fenêtre.
#[derive(Clone)]
struct Card {
    d3d: ID3D11Device,
    d2d: ID2D1Device,
    composition: IDCompositionDevice,
}

/// Place dans la file d'images de Windows : prise une fois, tenue jusqu'à l'envoi.
struct Gate {
    handle: HANDLE,
    open: bool,
}

impl Drop for Gate {
    fn drop(&mut self) {
        // SAFETY: poignée donnée par la chaîne d'images, fermée une seule fois.
        unsafe { CloseHandle(self.handle.0) };
    }
}

pub struct Screen {
    card: Card,
    swap: IDXGISwapChain1,
    /// Un film montre chaque image calculée ; la fenêtre d'AERO, elle, préfère la plus récente.
    gate: Option<Gate>,
    context: ID2D1DeviceContext,
    kit: Kit,
    /// Taille de la fenêtre à l'image précédente, nulle avant la première.
    size: (u32, u32),
    /// Taille des tampons ; Windows cache ce qui dépasse de la fenêtre.
    room: (u32, u32),
    /// Zones des deux images précédentes, absentes du tampon qui revient.
    last: [RECT; 2],
    visual: IDCompositionVisual,
    effect: IDCompositionEffectGroup,
    loader: Loader,
    /// La composition cesse avec elle.
    target: Option<IDCompositionTarget>,
}

const WAITABLE: DXGI_SWAP_CHAIN_FLAG = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;

/// `shared` : un autre fil enverra des images à cette carte graphique.
fn device(kind: D3D_DRIVER_TYPE, shared: bool) -> Result<ID3D11Device> {
    let alone = D3D11_CREATE_DEVICE_SINGLETHREADED;
    let alone = if shared { Default::default() } else { alone };
    let mut device = None;
    // SAFETY: structure de sortie valide ; aucune bibliothèque logicielle externe.
    unsafe {
        D3D11CreateDevice(
            None,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | alone,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
    }
    device.ok_or_else(windows::core::Error::empty)
}

/// Réserve un peu plus large que la fenêtre : refaire les tampons à chaque pixel gagné pendant un
/// redimensionnement le rendrait saccadé.
fn fit(need: u32, have: u32) -> u32 {
    if need <= have && have - need < 768 {
        have
    } else {
        need.next_multiple_of(256)
    }
}

fn union(a: RECT, b: RECT) -> RECT {
    if a.right <= a.left {
        return b;
    }
    if b.right <= b.left {
        return a;
    }
    RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

impl Screen {
    /// Image derrière les fenêtres enfants : la page et le champ d'adresse.
    pub fn new(gfx: &Gfx, hwnd: HWND, size: (u32, u32), shared: bool) -> Result<Self> {
        let kinds = match std::env::var("AERO_GPU").as_deref() {
            Ok("warp") => [D3D_DRIVER_TYPE_WARP; 2],
            _ => [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP],
        };
        let d3d = device(kinds[0], shared).or_else(|_| device(kinds[1], shared))?;
        let dxgi: IDXGIDevice1 = d3d.cast()?;
        // SAFETY: appels COM sur le thread UI, structures valides pendant chaque appel.
        let card = unsafe {
            Card {
                d2d: gfx.factory.cast::<ID2D1Factory1>()?.CreateDevice(&dxgi)?,
                composition: DCompositionCreateDevice(&dxgi)?,
                d3d,
            }
        };
        Self::on(card, hwnd, size, shared)
    }

    /// Surface d'une autre fenêtre, sur la même carte graphique.
    pub fn beside(&self, hwnd: HWND, size: (u32, u32)) -> Result<Self> {
        Self::on(self.card.clone(), hwnd, size, false)
    }

    /// `film` : montre chaque image calculée, au lieu de la plus récente.
    fn on(card: Card, hwnd: HWND, size: (u32, u32), film: bool) -> Result<Self> {
        let room = (fit(size.0, 0), fit(size.1, 0));
        // SAFETY: appels COM sur le thread UI, structures valides pendant chaque appel.
        unsafe {
            let context = card
                .d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let dxgi: IDXGIDevice1 = card.d3d.cast()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let swap = factory.CreateSwapChainForComposition(
                &card.d3d,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: room.0,
                    Height: room.1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    // Une à l'écran, une prête, une en cours. Avec deux, AERO redessinerait celle
                    // que Windows montre encore : la sidebar s'y vidait le temps d'une image.
                    BufferCount: 3,
                    Flags: if film { WAITABLE.0 as u32 } else { 0 },
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                },
                None,
            )?;
            let gate = if film {
                let swap: IDXGISwapChain2 = swap.cast()?;
                swap.SetMaximumFrameLatency(2)?;
                Some(Gate {
                    handle: swap.GetFrameLatencyWaitableObject(),
                    open: false,
                })
            } else {
                None
            };
            let composition = &card.composition;
            // Derrière les fenêtres enfants : la page et le champ d'adresse.
            let target = composition.CreateTargetForHwnd(hwnd, false)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&swap)?;
            let effect = composition.CreateEffectGroup()?;
            visual.SetEffect(&effect)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;
            let screen = Self {
                kit: Kit::new(&context)?,
                swap,
                gate,
                context,
                size: (0, 0),
                room,
                last: [RECT::default(); 2],
                visual,
                effect,
                loader: Loader::default(),
                target: Some(target),
                card,
            };
            screen.bind()?;
            Ok(screen)
        }
    }

    /// Rend la fenêtre, pour qu'une autre image prenne la place de celle-ci.
    #[allow(dead_code)] // Installateur.
    pub fn release(&mut self) {
        self.target = None;
        // SAFETY: objet de composition vivant, thread UI.
        let _ = unsafe { self.card.composition.Commit() };
    }

    /// Carte graphique de cette image, pour y calculer autre chose.
    #[allow(dead_code)] // Installateur.
    pub fn device(&self) -> &ID3D11Device {
        &self.card.d3d
    }

    /// Une image calculée par cette carte graphique, prête à être dessinée.
    #[allow(dead_code)] // Installateur.
    pub fn bitmap(&self, texture: &ID3D11Texture2D) -> Result<ID2D1Bitmap> {
        // SAFETY: texture de la même carte graphique, propriétés valides pendant l'appel.
        unsafe {
            let bitmap = self.context.CreateBitmapFromDxgiSurface(
                &texture.cast::<IDXGISurface>()?,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                }),
            )?;
            bitmap.cast()
        }
    }

    /// Dessin gardé à part, que `Canvas::mist` rend plus ou moins flou.
    #[allow(dead_code)] // Installateur.
    pub fn mist(&self, gfx: &Gfx, scale: f32, draw: impl FnOnce(&Canvas)) -> Result<ID2D1Effect> {
        // SAFETY: BeginDraw et EndDraw sont appariés, hors de `paint` ; le contexte retrouve ensuite
        // la cible de la fenêtre.
        unsafe {
            let list = self.context.CreateCommandList()?;
            let window = self.context.GetTarget()?;
            self.context.SetTarget(&list);
            self.context.BeginDraw();
            gfx.draw(&self.context, &self.kit, scale, (0.0, 0.0), draw);
            let drawn = self.context.EndDraw(None, None);
            self.context.SetTarget(&window);
            drawn?;
            list.Close()?;
            let blur = self.context.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetInput(0, &list, true);
            Ok(blur)
        }
    }

    /// Le contexte dessine dans le tampon libre de la chaîne.
    fn bind(&self) -> Result<()> {
        // SAFETY: tampon 0 toujours disponible en écriture.
        unsafe {
            let surface: IDXGISurface = self.swap.GetBuffer(0)?;
            self.context.SetTarget(&self.canvas(&surface)?);
        }
        Ok(())
    }

    /// Cible de dessin sur cette surface.
    fn canvas(&self, surface: &IDXGISurface) -> Result<ID2D1Bitmap1> {
        // SAFETY: surface de la même carte graphique, propriétés valides pendant l'appel.
        unsafe {
            self.context.CreateBitmapFromDxgiSurface(
                surface,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                }),
            )
        }
    }

    /// Windows, qui compose, et l'image de la fenêtre, sous laquelle ranger les autres.
    pub(super) fn composition(&self) -> (&IDCompositionDevice, &IDCompositionVisual) {
        (&self.card.composition, &self.visual)
    }

    /// Petite image de `w` × `h` DIP, dessinée une fois, que Windows déplace ensuite.
    pub(super) fn picture(
        &self,
        gfx: &Gfx,
        (w, h): (f32, f32),
        scale: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<IDCompositionSurface> {
        let [width, height] = [w, h].map(|v| (v * scale).ceil().max(1.0));
        // SAFETY: les deux BeginDraw et leurs EndDraw sont appariés, comme la zone de dessin ; le
        // contexte retrouve ensuite la cible de la fenêtre.
        unsafe {
            let surface = self.card.composition.CreateSurface(
                width as u32,
                height as u32,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_ALPHA_MODE_PREMULTIPLIED,
            )?;
            let mut at = POINT::default();
            let room: IDXGISurface = surface.BeginDraw(None, &mut at)?;
            let window = self.context.GetTarget()?;
            self.context.SetTarget(&self.canvas(&room)?);
            self.context.BeginDraw();
            let origin = (at.x as f32 / scale, at.y as f32 / scale);
            gfx.draw(&self.context, &self.kit, scale, origin, |c| {
                // La surface peut être un coin d'une image plus grande.
                c.clipped(Rect::new(0.0, 0.0, width / scale, height / scale), |c| {
                    c.clear();
                    draw(c);
                });
            });
            let drawn = self.context.EndDraw(None, None);
            self.context.SetTarget(&window);
            drawn?;
            surface.EndDraw()?;
            Ok(surface)
        }
    }

    /// Montre ces indicateurs de chargement. Windows les anime sans repasser par AERO.
    pub fn load(&mut self, gfx: &Gfx, wanted: Loading, scale: f32) -> Result<()> {
        let mut loader = std::mem::take(&mut self.loader);
        let shown = loader.show(self, gfx, wanted, scale);
        self.loader = loader;
        shown
    }

    /// Décale l'image, en pixels, et règle son opacité : rien n'est redessiné.
    pub fn pose(&self, x: f32, opacity: f32) -> Result<()> {
        // SAFETY: objets de composition vivants, thread UI.
        unsafe {
            self.visual.SetOffsetX2(x.round())?;
            self.effect.SetOpacity2(opacity)?;
            self.card.composition.Commit()
        }
    }

    /// Windows a-t-il de la place pour une image ? Sinon elle serait calculée pour être jetée.
    /// N'attend jamais.
    pub fn free(&mut self) -> bool {
        let Some(gate) = &mut self.gate else {
            return true;
        };
        // SAFETY: poignée vivante, attente nulle.
        gate.open = gate.open || unsafe { WaitForSingleObject(gate.handle.0, 0) } == WAIT_OBJECT_0;
        gate.open
    }

    /// Refait `dirty` (pixels). `draw` reçoit la zone à couvrir, en DIP. Faux si l'image n'a pas
    /// pu partir : la zone reste à dessiner.
    pub fn paint(
        &mut self,
        gfx: &Gfx,
        size: (u32, u32),
        dirty: RECT,
        scale: f32,
        draw: impl FnOnce(&Canvas, Rect),
    ) -> Result<bool> {
        let whole = RECT {
            left: 0,
            top: 0,
            right: size.0 as i32,
            bottom: size.1 as i32,
        };
        let mut dirty = dirty;
        let resized = size != self.size;
        if resized {
            let room = (fit(size.0, self.room.0), fit(size.1, self.room.1));
            if room != self.room {
                // SAFETY: le contexte rend le tampon avant qu'il change de taille.
                unsafe {
                    self.context.SetTarget(None);
                    self.swap.ResizeBuffers(
                        0,
                        room.0,
                        room.1,
                        DXGI_FORMAT_UNKNOWN,
                        // Le même qu'à la création, sinon Windows refuse.
                        if self.gate.is_some() {
                            WAITABLE
                        } else {
                            DXGI_SWAP_CHAIN_FLAG(0)
                        },
                    )?;
                }
                self.bind()?;
                self.room = room;
            }
            (self.size, self.last, dirty) = (size, [whole; 2], whole);
        }
        self.free();
        let mut area = union(union(dirty, self.last[0]), self.last[1]);
        area.right = area.right.min(whole.right);
        area.bottom = area.bottom.min(whole.bottom);
        // La page couvrait tout ce qui était à refaire ; une zone vide est une erreur pour DXGI.
        if area.right <= area.left || area.bottom <= area.top {
            return Ok(true);
        }
        let dip = |v: i32| v as f32 / scale;
        let clip = D2D_RECT_F {
            left: dip(area.left),
            top: dip(area.top),
            right: dip(area.right),
            bottom: dip(area.bottom),
        };
        // SAFETY: BeginDraw et EndDraw, Push et Pop sont appariés ; structures valides pendant
        // chaque appel.
        let sent = unsafe {
            self.context.BeginDraw();
            gfx.draw(&self.context, &self.kit, scale, (0.0, 0.0), |c| {
                self.context
                    .PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
                c.clear();
                draw(
                    c,
                    Rect::new(
                        clip.left,
                        clip.top,
                        clip.right - clip.left,
                        clip.bottom - clip.top,
                    ),
                );
                self.context.PopAxisAlignedClip();
            });
            self.context.EndDraw(None, None)?;
            self.swap.Present1(
                u32::from(self.gate.is_some()),
                DXGI_PRESENT_DO_NOT_WAIT,
                &DXGI_PRESENT_PARAMETERS {
                    // Aucun rectangle : tout le tampon, exigé pour le premier envoi.
                    DirtyRectsCount: u32::from(!resized),
                    pDirtyRects: &mut area,
                    ..Default::default()
                },
            )
        };
        if sent == DXGI_ERROR_WAS_STILL_DRAWING {
            self.last[0] = area;
            return Ok(false);
        }
        sent.ok()?;
        if let Some(gate) = &mut self.gate {
            gate.open = false;
        }
        self.last = [dirty, self.last[0]];
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::fit;

    #[test]
    fn buffers_cover_the_window_and_rarely_change() {
        assert_eq!(fit(2400, 0), 2560);
        assert_eq!(fit(2561, 2560), 2816);
        assert_eq!(fit(1900, 2560), 2560);
        assert_eq!(fit(1200, 2560), 1280);
    }
}

//! Indicateurs de chargement animés par Windows (ADR-027).
//!
//! L'anneau d'un onglet et la ligne de la barre tournent tant qu'une page se charge, donc au
//! moment où Chromium occupe le plus ce thread : dessinés ici image par image, ils avançaient par
//! à-coups et faisaient redessiner toute la barre. Ce sont deux petites images fixes, que Windows
//! déplace seul jusqu'à la fin du chargement.

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::DirectComposition::*;
use windows::core::Result;

use super::screen::Screen;
use crate::ui::anim::{LINE_PART, LINE_SWEEP, LOADER_TURN};
use crate::ui::icons::Icon;
use crate::ui::layout::Rect;
use crate::ui::render::Gfx;
use crate::ui::shell::Loading;
use crate::ui::theme::Rgba;

/// Côté de l'image d'un anneau : l'icône et la place de son lissage.
const SIDE: f32 = 20.0;

#[derive(Default)]
pub(super) struct Loader {
    shown: Loading,
    scale: f32,
    rings: Option<Rings>,
    line: Option<(IDCompositionVisual, IDCompositionEffectGroup)>,
}

/// Anneaux d'une même image et d'une même rotation, limités à la liste des onglets.
struct Rings {
    list: IDCompositionVisual,
    picture: IDCompositionSurface,
    turn: IDCompositionRotateTransform,
    each: Vec<(IDCompositionVisual, IDCompositionEffectGroup)>,
}

/// Va de `from` à `to` en `ms`, sans fin.
fn endless(
    on: &IDCompositionDevice,
    from: f32,
    to: f32,
    ms: f32,
) -> Result<IDCompositionAnimation> {
    let period = f64::from(ms) / 1000.0;
    // SAFETY: appels COM sur le thread UI.
    unsafe {
        let animation = on.CreateAnimation()?;
        animation.AddCubic(0.0, from, (to - from) / period as f32, 0.0, 0.0)?;
        animation.AddRepeat(period, period)?;
        Ok(animation)
    }
}

fn area(w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: w,
        bottom: h,
    }
}

impl Loader {
    /// Accorde les images à `wanted`. Rien n'est envoyé à Windows si rien n'a changé.
    pub fn show(&mut self, screen: &Screen, gfx: &Gfx, wanted: Loading, scale: f32) -> Result<()> {
        if wanted == self.shown && scale == self.scale {
            return Ok(());
        }
        let (on, root) = screen.composition();
        let restyled =
            (scale, wanted.ink, wanted.motion) != (self.scale, self.shown.ink, self.shown.motion);
        let look = |line: Option<(Rect, f32, Rgba)>| line.map(|(r, _, ink)| (r, ink));
        // SAFETY: objets de composition vivants, thread UI.
        unsafe {
            if restyled || wanted.rings.is_empty() {
                if let Some(rings) = self.rings.take() {
                    root.RemoveVisual(&rings.list)?;
                }
            }
            if !wanted.rings.is_empty() {
                let rings = match &mut self.rings {
                    Some(rings) => rings,
                    none => none.insert(Rings::new(screen, gfx, &wanted, scale)?),
                };
                rings.place(on, &wanted, scale)?;
            }
            if restyled || look(wanted.line) != look(self.shown.line) {
                if let Some((track, _)) = self.line.take() {
                    root.RemoveVisual(&track)?;
                }
                if let Some((r, _, ink)) = wanted.line {
                    self.line = Some(line(screen, gfx, (r, ink), wanted.motion, scale)?);
                }
            }
            if let (Some((_, effect)), Some((_, opacity, _))) = (&self.line, wanted.line) {
                effect.SetOpacity2(opacity)?;
            }
            (self.shown, self.scale) = (wanted, scale);
            on.Commit()
        }
    }
}

impl Rings {
    fn new(screen: &Screen, gfx: &Gfx, wanted: &Loading, scale: f32) -> Result<Self> {
        let (on, root) = screen.composition();
        let half = SIDE / 2.0;
        let picture = screen.picture(gfx, (SIDE, SIDE), scale, |c| {
            c.icon(Icon::LoaderCircle, (half, half), 16.0, wanted.ink);
        })?;
        // SAFETY: appels COM sur le thread UI.
        unsafe {
            let turn = on.CreateRotateTransform()?;
            turn.SetCenterX2(half * scale)?;
            turn.SetCenterY2(half * scale)?;
            if wanted.motion {
                turn.SetAngle(&endless(on, 0.0, 360.0, LOADER_TURN)?)?;
            }
            let list = on.CreateVisual()?;
            root.AddVisual(&list, true, None::<&IDCompositionVisual>)?;
            Ok(Self {
                list,
                picture,
                turn,
                each: Vec::new(),
            })
        }
    }

    fn place(&mut self, on: &IDCompositionDevice, wanted: &Loading, scale: f32) -> Result<()> {
        // SAFETY: objets de composition vivants, thread UI.
        unsafe {
            while self.each.len() > wanted.rings.len() {
                if let Some((visual, _)) = self.each.pop() {
                    self.list.RemoveVisual(&visual)?;
                }
            }
            while self.each.len() < wanted.rings.len() {
                let (visual, effect) = (on.CreateVisual()?, on.CreateEffectGroup()?);
                visual.SetContent(&self.picture)?;
                visual.SetTransform(&self.turn)?;
                visual.SetEffect(&effect)?;
                visual.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
                self.list
                    .AddVisual(&visual, true, None::<&IDCompositionVisual>)?;
                self.each.push((visual, effect));
            }
            let clip = wanted.list;
            self.list.SetClip2(&D2D_RECT_F {
                left: clip.x * scale,
                top: clip.y * scale,
                right: clip.right() * scale,
                bottom: clip.bottom() * scale,
            })?;
            for ((visual, effect), ((x, y), opacity)) in self.each.iter().zip(&wanted.rings) {
                visual.SetOffsetX2(((x - SIDE / 2.0) * scale).round())?;
                visual.SetOffsetY2(((y - SIDE / 2.0) * scale).round())?;
                effect.SetOpacity2(*opacity)?;
            }
        }
        Ok(())
    }
}

/// Un segment qui traverse `r` sans fin, ou toute la ligne sans animation.
fn line(
    screen: &Screen,
    gfx: &Gfx,
    (r, ink): (Rect, Rgba),
    motion: bool,
    scale: f32,
) -> Result<(IDCompositionVisual, IDCompositionEffectGroup)> {
    let (on, root) = screen.composition();
    let part = r.w * if motion { LINE_PART } else { 1.0 };
    let picture = screen.picture(gfx, (part, r.h), scale, |c| {
        c.fill(Rect::new(0.0, 0.0, part, r.h), ink);
    })?;
    // SAFETY: appels COM sur le thread UI, structures valides pendant chaque appel.
    unsafe {
        let (track, segment) = (on.CreateVisual()?, on.CreateVisual()?);
        track.SetOffsetX2((r.x * scale).round())?;
        track.SetOffsetY2((r.y * scale).round())?;
        track.SetClip2(&area(r.w * scale, r.h * scale))?;
        let effect = on.CreateEffectGroup()?;
        track.SetEffect(&effect)?;
        segment.SetContent(&picture)?;
        if motion {
            let sweep = endless(on, -part * scale, r.w * scale, LINE_SWEEP)?;
            segment.SetOffsetX(&sweep)?;
        }
        track.AddVisual(&segment, true, None::<&IDCompositionVisual>)?;
        root.AddVisual(&track, true, None::<&IDCompositionVisual>)?;
        Ok((track, effect))
    }
}

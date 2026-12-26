//! Ombre portée floue d'un rectangle arrondi, équivalente à `box-shadow` CSS.
//!
//! Direct2D 1.0 n'a pas d'effet de flou : la couverture est calculée exactement
//! (intégrale gaussienne) dans un seul coin, puis reportée par symétrie. Un grand panneau
//! étire l'ombre d'un petit, gardée en mémoire : seuls ses coins diffèrent d'un aplat.

use std::cell::RefCell;
use std::rc::Rc;

use super::theme::{Rgba, Shadow};

/// Taille en pixels, style, rayon et échelle (bits des `f32`).
type Key = ((usize, usize), *const Shadow, u32, u32);

/// Ombres gardées : quelques styles et les hauteurs courantes de la barre de commande.
const MAX_TILES: usize = 16;

thread_local! {
    static TILES: RefCell<Vec<(Key, Rc<Vec<u32>>)>> = const { RefCell::new(Vec::new()) };
}

fn tile(
    size: (usize, usize),
    side: usize,
    radius: f32,
    scale: f32,
    shadows: &'static [Shadow],
) -> Rc<Vec<u32>> {
    let key = (size, shadows.as_ptr(), radius.to_bits(), scale.to_bits());
    let known = TILES.with_borrow(|t| t.iter().find(|(k, _)| *k == key).map(|(_, p)| Rc::clone(p)));
    known.unwrap_or_else(|| {
        let mut pixels = vec![0; size.0 * size.1];
        let inner = |v: usize| v.saturating_sub(2 * side) as f32;
        let panel = (side as f32, side as f32, inner(size.0), inner(size.1));
        paint(&mut pixels, size, panel, radius, scale, shadows);
        let pixels = Rc::new(pixels);
        TILES.with_borrow_mut(|t| {
            if t.len() >= MAX_TILES {
                t.clear();
            }
            t.push((key, Rc::clone(&pixels)));
        });
        pixels
    })
}

/// Remplit `out` (BGRA prémultiplié, `width × height`) avec l'ombre d'un panneau placé à `side`
/// pixels des bords. `radius` : rayon du panneau en pixels.
pub fn fill(
    out: &mut [u32],
    (width, height): (usize, usize),
    side: usize,
    radius: f32,
    scale: f32,
    shadows: &'static [Shadow],
) {
    let blur = shadows.iter().map(|s| s.1).fold(0.0, f32::max);
    // À deux écarts types du bord opposé, il ne compte plus que pour 2 % de l'ombre.
    let least = 2 * side + (2.0 * blur * scale + 2.0 * radius).ceil() as usize;
    let (w, h) = (width.min(least), height.min(least));
    let tile = tile((w, h), side, radius, scale, shadows);
    let (left, top) = (w / 2, h / 2);
    for (y, row) in out.chunks_exact_mut(width).enumerate() {
        let from = if y < top {
            y
        } else {
            (y + h).saturating_sub(height).max(top)
        };
        let source = &tile[from * w..][..w];
        row[..left].copy_from_slice(&source[..left]);
        row[left..width - (w - left)].fill(source[left]);
        row[width - (w - left)..].copy_from_slice(&source[left..]);
    }
}

/// Marge à réserver autour du panneau pour contenir toutes les ombres.
pub fn margin(shadows: &[Shadow]) -> f32 {
    shadows
        .iter()
        .map(|&(dy, blur, _)| (dy + blur * 1.25).ceil())
        .fold(0.0, f32::max)
}

/// Approximation de `erf` (Abramowitz et Stegun 7.1.27, erreur < 5·10⁻⁴).
fn erf(x: f32) -> f32 {
    let a = x.abs();
    let d = 1.0 + a * (0.278393 + a * (0.230389 + a * (0.000972 + a * 0.078108)));
    let v = 1.0 - 1.0 / (d * d * d * d);
    if x < 0.0 { -v } else { v }
}

/// Couverture en `(x, y)` (origine au centre) d'un rectangle arrondi `2hw × 2hh` flouté.
fn coverage(x: f32, y: f32, hw: f32, hh: f32, radius: f32, sigma: f32) -> f32 {
    const STEPS: usize = 8;
    let (lo, hi) = ((y - 3.0 * sigma).max(-hh), (y + 3.0 * sigma).min(hh));
    if hi <= lo {
        return 0.0;
    }
    let step = (hi - lo) / STEPS as f32;
    let k = std::f32::consts::FRAC_1_SQRT_2 / sigma;
    let mut sum = 0.0;
    for i in 0..STEPS {
        let row = lo + (i as f32 + 0.5) * step;
        // Demi-largeur du rectangle arrondi sur cette ligne.
        let inset = (row.abs() - (hh - radius)).clamp(0.0, radius);
        let half = hw - radius + (radius * radius - inset * inset).sqrt();
        let across = 0.5 * (erf((x + half) * k) - erf((x - half) * k));
        let d = (row - y) / sigma;
        sum += across * (-0.5 * d * d).exp();
    }
    (sum * step / (sigma * (2.0 * std::f32::consts::PI).sqrt())).clamp(0.0, 1.0)
}

/// Compose les ombres dans `out`, pixels BGRA prémultipliés de `width × height`.
/// `panel` est le rectangle du panneau (x, y, l, h) en pixels, `scale` le facteur DPI.
pub(super) fn paint(
    out: &mut [u32],
    (width, height): (usize, usize),
    panel: (f32, f32, f32, f32),
    radius: f32,
    scale: f32,
    shadows: &[Shadow],
) {
    let (px, py, pw, ph) = panel;
    for &(dy, blur, color) in shadows {
        let sigma = (blur * scale / 2.0).max(0.5);
        let (cx, cy) = (px + pw / 2.0, py + ph / 2.0 + dy * scale);
        let (hw, hh) = (pw / 2.0, ph / 2.0);
        // Au-delà de 3σ + rayon vers l'intérieur, la couverture ne dépend plus que du
        // bord le plus proche : un seul coin suffit pour toute la surface.
        let reach = 3.0 * sigma + radius.max(3.0 * sigma);
        let corner_w = (hw + 3.0 * sigma).min(3.0 * sigma + reach).ceil() as usize + 1;
        let corner_h = (hh + 3.0 * sigma).min(3.0 * sigma + reach).ceil() as usize + 1;
        let (left, top) = (cx - hw - 3.0 * sigma, cy - hh - 3.0 * sigma);
        let (right, bottom) = (cx + hw + 3.0 * sigma, cy + hh + 3.0 * sigma);
        let corner: Vec<f32> = (0..corner_w * corner_h)
            .map(|i| {
                let (ix, iy) = ((i % corner_w) as f32, (i / corner_w) as f32);
                let x = (left + ix - cx).min(0.0);
                let y = (top + iy - cy).min(0.0);
                coverage(x, y, hw, hh, radius, sigma) * color.a
            })
            .collect();

        for y in 0..height {
            let fy = y as f32 + 0.5;
            let from_edge = (fy - top).min(bottom - fy);
            if from_edge < 0.0 {
                continue;
            }
            let row = (from_edge as usize).min(corner_h - 1) * corner_w;
            for x in 0..width {
                let fx = x as f32 + 0.5;
                let from_edge = (fx - left).min(right - fx);
                if from_edge < 0.0 {
                    continue;
                }
                let a = corner[row + (from_edge as usize).min(corner_w - 1)];
                if a > 0.0 {
                    out[y * width + x] = over(color, a, out[y * width + x]);
                }
            }
        }
    }
}

/// Le même pixel prémultiplié, moins présent.
pub(super) fn faded(pixel: u32, k: f32) -> u32 {
    let bytes = pixel.to_le_bytes();
    u32::from_le_bytes(bytes.map(|v| (f32::from(v) * k + 0.5) as u8))
}

/// `source-over` en BGRA prémultiplié.
pub(super) fn over(color: Rgba, a: f32, below: u32) -> u32 {
    let channel = |shift: u32, v: f32| {
        let under = ((below >> shift) & 0xFF) as f32;
        ((v * a * 255.0 + under * (1.0 - a) + 0.5) as u32) << shift
    };
    channel(24, 1.0) | channel(16, color.r) | channel(8, color.g) | channel(0, color.b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::{TOOLTIP_SHADOW, popover_shadow, rgba};

    #[test]
    fn fades_out_before_the_margin_and_never_clips() {
        for (shadows, w, h) in [
            (popover_shadow(false), 260.0, 430.0),
            (TOOLTIP_SHADOW, 190.0, 50.0),
        ] {
            let m = margin(shadows);
            let (tw, th) = ((w + 2.0 * m) as usize, (h + 2.0 * m) as usize);
            let mut px = vec![0u32; tw * th];
            paint(&mut px, (tw, th), (m, m, w, h), 14.0, 1.0, shadows);
            let alpha = |x: usize, y: usize| px[y * tw + x] >> 24;
            for x in 0..tw {
                assert!(
                    alpha(x, 0) <= 2 && alpha(x, th - 1) <= 2,
                    "coupure nette au bord"
                );
            }
            let below = alpha(tw / 2, (m + h) as usize + 2);
            let above = alpha(tw / 2, m as usize - 3);
            assert!(
                below > above && below > 10,
                "ombre décalée vers le bas : {below} / {above}"
            );
            // Symétrie horizontale et prémultiplication.
            assert_eq!(px[(th / 2) * tw + 3], px[(th / 2) * tw + tw - 4]);
            assert!(px.iter().all(|p| (p & 0xFF) <= p >> 24));
        }
    }

    #[test]
    fn stretching_a_small_shadow_matches_the_exact_one() {
        let (shadows, side, size) = (popover_shadow(true), 104, (1300, 520));
        let (mut exact, mut fast) = (vec![0; size.0 * size.1], vec![0; size.0 * size.1]);
        let panel = (104.0, 104.0, 1092.0, 312.0);
        paint(&mut exact, size, panel, 28.0, 2.0, shadows);
        fill(&mut fast, size, side, 28.0, 2.0, shadows);
        for (i, (a, b)) in exact.iter().zip(&fast).enumerate() {
            let (x, y) = (i % size.0, i / size.0);
            // Le panneau, opaque, cache le reste.
            if (side..size.0 - side).contains(&x) && (side..size.1 - side).contains(&y) {
                continue;
            }
            assert!(
                (a >> 24).abs_diff(b >> 24) <= 5,
                "({x}, {y}) : {a:x} / {b:x}"
            );
        }
    }

    #[test]
    fn large_blur_matches_the_straight_edge_integral() {
        // Au milieu d'un long bord, la couverture vaut 1/2 sur l'arête.
        let c = coverage(0.0, -200.0, 200.0, 200.0, 14.0, 12.0);
        assert!((c - 0.5).abs() < 0.02, "{c}");
        assert!(coverage(0.0, 0.0, 200.0, 200.0, 14.0, 12.0) > 0.98);
        assert_eq!(over(rgba(0, 1.0), 1.0, 0), 0xFF00_0000);
    }
}

//! Matière du verre, sans Direct2D : surfaces posées dessus, lumière de leurs bords, grain.
//!
//! La fenêtre est la seule feuille de verre. Ce qui est posé dessus est un aplat éclairé, jamais un
//! second verre ; le volume vient de l'ombre et de la lumière, jamais d'un trait.

use std::sync::OnceLock;

use super::shadow;
use super::theme::{Rgba, Shadow, rgba};

/// Surface posée sur le verre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pane {
    Rest,
    Hover,
    Selected,
    /// Couleur d'un site, à poser par-dessus `Selected`.
    Site(Rgba),
}

/// Part de la couleur d'un site derrière le titre d'un onglet ; un favori, sans texte, la prend toute.
pub const ROW_TINT: f32 = 0.45;

/// Tour d'une surface : son ombre dehors, la lumière prise par ses bords dedans.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rim {
    shadow: Option<Shadow>,
    ink: Rgba,
    /// Éclat du bord, puis lueur plus profonde.
    light: [f32; 2],
}

/// Corps, de haut en bas, et tour.
pub struct Matter {
    pub body: [Rgba; 2],
    pub rim: Rim,
}

const fn white(a: f32) -> Rgba {
    rgba(0xFFFFFF, a)
}

const fn lit(top: f32, bottom: f32, light: [f32; 2], shadow: Option<Shadow>) -> Matter {
    Matter {
        body: [white(top), white(bottom)],
        rim: Rim {
            shadow,
            ink: white(1.0),
            light,
        },
    }
}

impl Pane {
    pub fn matter(self, dark: bool) -> Matter {
        match (self, dark) {
            (Pane::Rest, true) => lit(0.085, 0.05, [0.06, 0.06], None),
            (Pane::Rest, false) => lit(0.46, 0.34, [0.45, 0.20], None),
            (Pane::Hover, true) => lit(0.06, 0.06, [0.0, 0.03], None),
            // En clair aussi, le survol éclaire : un gris salirait le verre.
            (Pane::Hover, false) => lit(0.30, 0.30, [0.0, 0.10], None),
            (Pane::Selected, true) => {
                let shadow = (3.0, 12.0, rgba(0x000000, 0.30));
                lit(0.13, 0.09, [0.12, 0.10], Some(shadow))
            }
            (Pane::Selected, false) => {
                let shadow = (2.5, 12.0, rgba(0x000000, 0.13));
                lit(0.86, 0.74, [0.70, 0.30], Some(shadow))
            }
            (Pane::Site(site), _) => {
                let site = site.tamed(dark);
                let (wash, [top, bottom], light, shade) = if dark {
                    (
                        site.lerp(white(1.0), 0.08),
                        [0.32, 0.22],
                        [0.16, 0.24],
                        0.38,
                    )
                } else {
                    (site, [0.12, 0.24], [0.05, 0.18], 0.30)
                };
                Matter {
                    body: [wash.fade(top), wash.fade(bottom)],
                    rim: Rim {
                        shadow: Some((2.0, 14.0, site.fade(shade))),
                        ink: site.lerp(white(1.0), 0.45),
                        light,
                    },
                }
            }
        }
    }
}

/// Lumière prise à `t` DIP du bord, dont `(nx, ny)` est la direction vers l'extérieur : elle vient
/// d'en haut à gauche et revient un peu à l'opposé. Elle s'éteint à `radius` du bord : le milieu de
/// la surface ne dépend donc pas de sa taille.
fn edge([shine, glow]: [f32; 2], t: f32, (nx, ny): (f32, f32), radius: f32) -> f32 {
    let facing = -0.45 * nx - 0.89 * ny;
    let lamp = 0.07 + facing.max(0.0).powf(1.4) + 0.40 * (-facing).max(0.0).powi(2);
    let depth = shine * (-(t / 2.0).powi(2)).exp() + glow * (-t / 5.0).exp();
    let end = (1.0 - (t / radius).powi(2)).max(0.0);
    (depth * lamp * end * end).min(1.0)
}

/// Géométrie du tour d'une surface, en pixels : un carré qui n'a que ses quatre coins et une ligne
/// entre eux. Étiré par cette ligne, il habille une surface de toute taille.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub side: usize,
    /// Place de l'ombre, puis côté d'un coin.
    margin: usize,
    cap: usize,
}

impl Rim {
    /// Calcule le tour une fois pour toutes, en BGRA prémultiplié. `radius` est en DIP.
    pub fn bake(&self, radius: f32, scale: f32) -> (Frame, Vec<u32>) {
        let around = self.shadow.as_ref().map(std::slice::from_ref);
        let margin = around.map_or(0.0, shadow::margin) * scale;
        let (margin, round) = (margin.ceil() as usize, radius * scale);
        let cap = round.ceil() as usize;
        let inner = 2 * cap + 1;
        let side = inner + 2 * margin;
        let mut pixels = vec![0; side * side];
        if let Some(shadows) = around {
            let (at, size) = (margin as f32, inner as f32);
            let panel = (at, at, size, size);
            shadow::paint(&mut pixels, (side, side), panel, round, scale, shadows);
        }
        // Milieu des coins arrondis, compté depuis celui du carré.
        let core = inner as f32 / 2.0 - round;
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let from = |v: usize| v as f32 + 0.5 - side as f32 / 2.0;
            let past = |v: f32| (v.abs() - core).max(0.0) * v.signum();
            let (x, y) = (past(from(i % side)), past(from(i / side)));
            let far = x.hypot(y);
            let inside = (round - far + 0.5).clamp(0.0, 1.0);
            // Le verre est translucide : l'ombre s'arrête à son bord.
            *pixel = shadow::faded(*pixel, 1.0 - inside);
            if inside > 0.0 && far > 0.0 {
                let depth = (round - far).max(0.0) / scale;
                let light = edge(self.light, depth, (x / far, y / far), radius);
                *pixel = shadow::over(self.ink, light * inside, *pixel);
            }
        }
        (Frame { side, margin, cap }, pixels)
    }
}

/// Un morceau de l'image, puis sa place depuis le bord de la surface : `[de, à, de, à]`, en pixels.
pub type Cut = [i32; 4];

impl Frame {
    /// Les trois morceaux d'un axe, pour une surface de `len` pixels. Plus petite que ses deux
    /// coins, elle les rogne sans les superposer.
    pub fn cuts(&self, len: i32) -> [Cut; 3] {
        let [side, margin, cap] = [self.side, self.margin, self.cap].map(|v| v as i32);
        let near = cap.min(len / 2);
        let far = cap.min(len - near);
        [
            [0, margin + near, -margin, near],
            [margin + cap, margin + cap + 1, near, len - far],
            [side - margin - far, side, len - far, len + margin],
        ]
    }
}

/// Côté du motif de grain, en pixels : assez grand pour que la répétition ne se voie pas.
pub const GRAIN: usize = 256;

/// Opacité du grain pour la glissière des Paramètres, de 0 à 100. Au bout, il est 2,5 fois plus
/// présent que d'origine, pas 5.
pub fn grain_opacity(dark: bool, slider: u8) -> f32 {
    let usual = if dark { 0.059 } else { 0.091 };
    usual * (f32::from(slider) / 20.0).powf(0.57)
}

/// Grain d'un thème, en BGRA prémultiplié : du blanc et du noir, calculés une fois. L'encre qui
/// contraste le plus avec le fond est allégée ; sinon, elle piquerait le verre de points.
pub fn grain(dark: bool) -> &'static [u8] {
    static TILES: [OnceLock<Vec<u8>>; 2] = [const { OnceLock::new() }; 2];
    TILES[usize::from(dark)].get_or_init(|| {
        let (light, shade) = if dark { (0.22, 1.0) } else { (1.0, 0.24) };
        let ink = |v: f32| {
            let a = (v.abs() * if v > 0.0 { light } else { shade } * 255.0 + 0.5) as u8;
            let white = if v > 0.0 { a } else { 0 };
            [white, white, white, a]
        };
        speckle().into_iter().flat_map(ink).collect()
    })
}

/// Bruit de -1 à 1 dont il ne reste que les détails fins : ni pixels isolés, ni taches.
fn speckle() -> Vec<f32> {
    // Au-delà, un point trop rare et trop fort se remarquerait.
    const MOST: f32 = 2.6;
    // xorshift : le même grain à chaque lancement.
    let mut seed = 0x9E37_79B9_u32;
    let mut chance = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as f32 + 1.0) / (u32::MAX as f32 + 1.0)
    };
    let mut bell = |_| {
        let far = (-2.0 * chance().ln()).max(0.0).sqrt();
        far * (std::f32::consts::TAU * chance()).cos()
    };
    let raw: Vec<f32> = (0..GRAIN * GRAIN).map(&mut bell).collect();
    let (fine, broad) = (blurred(&raw, 0.5), blurred(&raw, 1.6));
    let kept: Vec<f32> = fine.iter().zip(&broad).map(|(a, b)| a - b).collect();
    let count = kept.len() as f32;
    let mean = kept.iter().sum::<f32>() / count;
    let spread = (kept.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / count).sqrt();
    let level = |v: f32| ((v - mean) / spread).clamp(-MOST, MOST) / MOST;
    kept.into_iter().map(level).collect()
}

/// Flou gaussien d'un motif qui se répète.
fn blurred(source: &[f32], sigma: f32) -> Vec<f32> {
    let reach = (3.0 * sigma).ceil() as usize;
    let weight = |i: usize| (-0.5 * ((i as f32 - reach as f32) / sigma).powi(2)).exp();
    let weights: Vec<f32> = (0..=2 * reach).map(weight).collect();
    let total: f32 = weights.iter().sum();
    // Le long des lignes puis, retourné, le long des colonnes.
    let pass = |from: &[f32]| -> Vec<f32> {
        let at = |i: usize| {
            let (x, y) = (i / GRAIN, i % GRAIN);
            let near =
                |(k, w): (usize, &f32)| w * from[y * GRAIN + (x + GRAIN + k - reach) % GRAIN];
            weights.iter().enumerate().map(near).sum::<f32>() / total
        };
        (0..from.len()).map(at).collect()
    };
    pass(&pass(source))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::rgb;

    /// Moyenne et écart type.
    fn stats(values: &[f32]) -> (f32, f32) {
        let count = values.len() as f32;
        let mean = values.iter().sum::<f32>() / count;
        let spread = values.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / count;
        (mean, spread.sqrt())
    }

    #[test]
    fn grain_keeps_the_tone_and_never_clumps() {
        // Gris habituel du verre dans chaque thème.
        for (dark, under, most) in [(true, 46.0, 1.3), (false, 205.0, 2.1)] {
            let tile = grain(dark);
            assert_eq!(tile.len(), GRAIN * GRAIN * 4);
            let opacity = grain_opacity(dark, 20);
            let shift = |p: &[u8]| (f32::from(p[0]) - under * f32::from(p[3]) / 255.0) * opacity;
            let shifts: Vec<f32> = tile.chunks_exact(4).map(shift).collect();
            let (mean, spread) = stats(&shifts);
            let soft = (0..GRAIN * GRAIN / 16).map(|i| {
                let (x, y) = (i % (GRAIN / 4) * 4, i / (GRAIN / 4) * 4);
                let block = (0..16).map(|k| shifts[(y + k / 4) * GRAIN + x + k % 4]);
                block.sum::<f32>() / 16.0
            });
            let (_, clumps) = stats(&soft.collect::<Vec<_>>());
            let peak = shifts.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            println!(
                "sombre {dark} : {mean:.3} ± {spread:.2}, taches {clumps:.2}, pointe {peak:.1}"
            );
            assert!(mean.abs() < 0.05, "le ton du verre ne bouge pas : {mean}");
            assert!(spread > 0.6 && spread < most, "discret : {spread}");
            assert!(clumps < 0.25 * spread, "aucune tache : {clumps}");
            assert!(peak < 3.0 * spread, "aucun point : {peak}");
        }
        let ends = grain_opacity(true, 100) / grain_opacity(true, 20);
        assert!((ends - 2.5).abs() < 0.01 && grain_opacity(true, 0) == 0.0);
    }

    #[test]
    fn a_rim_fits_any_size_without_a_seam() {
        for (radius, scale) in [(13.0, 2.0), (11.0, 1.25), (13.0, 1.0)] {
            let site = Pane::Site(rgb(0xFF0000)).matter(true).rim;
            for rim in [
                Pane::Rest.matter(false).rim,
                Pane::Selected.matter(true).rim,
                site,
            ] {
                let (frame, pixels) = rim.bake(radius, scale);
                let alpha = |x: usize, y: usize| pixels[y * frame.side + x] >> 24;
                let (middle, last) = (frame.side / 2, frame.side - 1);
                assert_eq!(alpha(middle, middle), 0, "le milieu reste au corps");
                if frame.margin > 0 {
                    assert!(alpha(middle, 0) + alpha(middle, last) <= 2, "ombre entière");
                }
                // La ligne étirée prolonge ses voisines : aucune couture.
                for y in 0..frame.side {
                    let (here, beside) = (alpha(middle, y), alpha(middle - 1, y));
                    assert!(
                        here.abs_diff(beside) <= 4,
                        "{radius} {scale} {y} : {here} / {beside}"
                    );
                }
                assert!(pixels.iter().all(|p| (p >> 16 & 0xFF) <= p >> 24));
            }
        }
    }

    #[test]
    fn the_cuts_of_a_rim_cover_a_surface_exactly_once() {
        let (frame, _) = Pane::Selected.matter(true).rim.bake(13.0, 2.0);
        let margin = frame.margin as i32;
        for len in [92, 72, 53, 52, 40, 7] {
            let cuts = frame.cuts(len);
            assert_eq!((cuts[0][2], cuts[2][3]), (-margin, len + margin));
            assert!(
                cuts[0][3] == cuts[1][2] && cuts[1][3] == cuts[2][2] && cuts[1][2] <= cuts[1][3]
            );
            for [from, to, start, end] in [cuts[0], cuts[2]] {
                assert_eq!(to - from, end - start, "un coin n'est jamais étiré");
            }
        }
    }
}

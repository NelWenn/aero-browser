//! La marée de l'installateur : ce que l'encre fait à chaque instant, sur tout l'écran.
//!
//! Une vague déploie la carte en cinq volets, sur les cinq notes du son ; l'encre y coule pendant
//! l'installation, sans jamais sortir de la fenêtre ; puis la carte s'envole : portée par une dernière vague, elle devient
//! la page d'AERO, et la colonne s'en déploie comme le volet d'une aile. L'encre est un fluide simulé,
//! qui contourne le logo ; les gestes qui doivent tomber juste sont calculés.

use std::f32::consts::FRAC_PI_2;
use std::time::Instant;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Result;

use super::tide::{Gpu, Pair, Set, Target, View, passes, set};
use crate::ui::layout::Rect;

/// Les cinq notes du son, en secondes ; chacune a son écho une demi-seconde après.
const NOTE: [f32; 5] = [0.436, 0.542, 0.647, 0.733, 0.839];
const ECHO: f32 = 0.5;
/// Largeurs des volets, et durée d'un déploiement.
const SLATS: [f32; 5] = [0.205, 0.185, 0.215, 0.19, 0.205];
const TURN: f32 = 0.27;
/// Vitesse de l'air qui retient son souffle, en DIP/s.
const LULL: f32 = 120.0;
/// Ouverture finie.
pub const OPENED: f32 = 3.0;
/// Durée de l'envol.
pub const LANDED: f32 = 1.6;
/// La vague qui porte la carte : sa longueur et le creux de son front, dans une page de `SPAN` de
/// large, et sa montée vers la droite, qui est celle du courant.
const LENGTH: f32 = 520.0;
const HOLLOW: f32 = 120.0;
const SPAN: f32 = 1076.0;
const CLIMB: f32 = -0.32;

const ASPECT: f32 = 1400.0 / 890.0;
/// Écart entre deux plis, et largeur de bande sous laquelle il ne diminue plus.
const PLEATS: f32 = 1.2;
const TIGHT: f32 = 130.0;
/// Coins de la carte.
pub const RADIUS: f32 = 12.0;
/// Débord de l'ombre autour de la carte.
pub const MARGIN: f32 = 130.0;

/// Encres du bleu d'AERO : un éclat voisin, rare et large, et la couleur même.
const COLD: u32 = 0x1FB6F2;
const MAIN: u32 = 0x2E63E7;
const FLAP: u32 = 0x8FB4FF;

/// Finesse du calcul, choisie d'après la carte graphique.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Quality {
    cells: u32,
    ink: u32,
    /// Précision de la pression, en tours simples ; `ease` les rend en bien moins de passes. Mesuré :
    /// 45, soit 7 passes, laisse aussi peu de divergence que 30 vrais tours de Jacobi.
    sweeps: usize,
    /// Part du point d'écran où la vague se calcule.
    wave: f32,
}

const FINE: Quality = Quality {
    cells: 384,
    ink: 1120,
    sweeps: 45,
    wave: 1.0,
};
const LIGHT: Quality = Quality {
    cells: 256,
    ink: 720,
    sweeps: 36,
    wave: 0.6,
};
/// Sans carte graphique : une seule image, fixe.
const BARE: Quality = Quality {
    cells: 192,
    ink: 560,
    sweeps: 14,
    wave: 0.1,
};
/// Chemin de l'encre en un pas, en points, au plus.
const STRIDE: f32 = 13.0;
/// Au-delà, en ms, le moteur plus léger prend le relais : 60 images par seconde ne tiendraient plus.
const PATIENCE: f32 = 16.0;
/// Au-delà, même avec lui, une image fixe vaut mieux que ce film-là.
const TOO_SLOW: f32 = 40.0;

/// Où en est l'installateur.
#[derive(Clone, Copy, Debug)]
pub struct Cue {
    /// Secondes d'ouverture ; `OPENED` ou plus ensuite.
    pub open: f32,
    /// Part installée.
    pub part: Option<f32>,
    /// AERO s'ouvre dessous : l'air retient son souffle, et ce que Windows fait attendre ne se voit pas.
    pub hush: bool,
    /// Secondes depuis que la carte s'envole ; négatif avant.
    pub film: f32,
    /// Encre présente : elle s'en va avec AERO quand on le retire.
    pub ink: f32,
    /// Pointeur, en points de l'écran.
    pub pointer: (f32, f32),
}

/// La vraie fenêtre d'AERO, en points de l'écran.
#[derive(Clone, Copy, Debug)]
pub struct Shore {
    pub window: Rect,
    /// Barre d'adresse comprise.
    pub page: Rect,
    /// Bords gauche, haut, droit et bas de la zone de travail : la barre des tâches est au-delà.
    pub work: [f32; 4],
    /// Logo de l'accueil, quand c'est lui qui est là : centre et demi-taille.
    pub hello: Option<[f32; 3]>,
}

/// Zone gardée sans encre pour un texte, quand elle sert.
pub type Pad = (Rect, bool);

struct Flow {
    speed: f32,
    jet: f32,
    half: f32,
    amount: f32,
    hold: f32,
    off: f32,
    angle: f32,
    wind: [f32; 2],
    path: f32,
    pads: [(Rect, f32); 3],
    pointer: (f32, f32),
}

pub struct Show {
    gpu: Gpu,
    quality: Quality,
    screen: (f32, f32),
    pixels: (u32, u32),
    time: f32,
    frame: f32,
    flow: Flow,
    velocity: Pair,
    carried: Target,
    walls: Target,
    /// Place du logo dans le domaine quand `walls` a été dessinée.
    seat: Option<[f32; 4]>,
    divergence: Target,
    pressure: Pair,
    over: Vec<[f32; 2]>,
    way: Target,
    ink: Pair,
    drifted: Target,
    matter: Target,
    lit: Target,
    soft: Pair,
    haze: Pair,
    relief: Target,
    air: Target,
    wave: Target,
    sheen: Target,
    mark: View,
    /// Ce que Windows montrait sans l'installateur, puis avec AERO en place.
    desk: View,
    aero: View,
    /// La place d'AERO : tant qu'il y paraît, `desk` la cache.
    shore: Option<Shore>,
    picture: Target,
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Départ et arrivée doux.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (6.0 * t - 15.0) + 10.0)
}

fn ease_out(t: f32, power: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powf(power)
}

/// Ressort amorti : `t` en secondes, `f` en hertz, `z` amortissement (1 : sans rebond).
fn spring(t: f32, f: f32, z: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let w = std::f32::consts::TAU * f;
    if z >= 1.0 {
        return 1.0 - (-w * t).exp() * (1.0 + w * t);
    }
    let d = w * (1.0 - z * z).sqrt();
    1.0 - (-z * w * t).exp() * ((d * t).cos() + z * w / d * (d * t).sin())
}

/// Pression : de combien dépasser la correction des deux couleurs du damier, passe après passe. Avec
/// cette suite (Tchebychev), √n passes valent n tours simples ; la dernière étale ce qui reste.
fn ease(sweeps: usize) -> Vec<[f32; 2]> {
    let n = (sweeps as f32).sqrt().ceil();
    let r = 1.0 / (1.0 + (2.0 * n / sweeps as f32).powi(2));
    let (mut out, mut w) = (Vec::new(), 1.0);
    for i in 1..n as usize {
        let next = 1.0 / (1.0 - r * w / if i == 1 { 2.0 } else { 4.0 });
        out.push([w, next]);
        w = 1.0 / (1.0 - r * next / 4.0);
    }
    out.push([1.0, 0.5]);
    out
}

fn linear(hex: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| {
        let c = (hex >> shift & 255) as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// Deux fois la même couleur : l'installateur n'en change pas.
fn twice(c: [f32; 3]) -> [f32; 6] {
    [c[0], c[1], c[2], c[0], c[1], c[2]]
}

fn absorption(hex: u32) -> [f32; 3] {
    linear(hex).map(|c| -c.max(0.0025).ln())
}

/// Un élan, de 0 à `from` jusqu'à exactement 1 à `LANDED` : quatre inerties de suite, donc un départ
/// sans à-coup et une longue pose. `w` : sa vivacité.
fn glide(t: f32, w: f32, from: f32) -> f32 {
    let four = |x: f32| {
        if x <= 0.0 {
            0.0
        } else {
            1.0 - (-x).exp() * (1.0 + x + x * x / 2.0 + x * x * x / 6.0)
        }
    };
    four(w * (t - from)) / four(w * (LANDED - from))
}

/// Une bosse, au plus haut à `at`, éteinte à la fin de l'envol.
fn bump(t: f32, at: f32) -> f32 {
    let x = t.max(0.0) / at;
    x.powi(3) * (3.0 * (1.0 - x)).exp() * (1.0 - smooth(t / LANDED))
}

fn centre(r: Rect) -> [f32; 4] {
    [r.x + r.w / 2.0, r.y + r.h / 2.0, r.w / 2.0, r.h / 2.0]
}

// ------------------------------------------------------------------------------- Le logo

/// Tracés de l'aile et du volet, dans la grille de 512 du logo.
const WING: [f32; 26] = [
    110.7, 402.0, 167.0, 319.4, 222.4, 251.1, 257.1, 180.0, 274.4, 144.4, 270.6, 113.2, 255.2,
    105.7, 228.8, 92.9, 198.2, 114.6, 180.9, 150.2, 140.4, 233.1, 130.9, 323.8, 110.7, 402.0,
];
const FLAP_SHAPE: [f32; 26] = [
    401.3, 402.0, 349.8, 336.4, 299.9, 281.8, 264.9, 224.9, 290.6, 179.7, 293.1, 164.7, 295.1,
    152.8, 305.4, 159.7, 315.2, 170.6, 322.9, 183.9, 363.8, 254.8, 378.3, 334.2, 401.3, 402.0,
];
const MARK: u32 = 384;

/// Contour, centre en 0 et boîte de -1 à 1.
fn outline(path: &[f32]) -> Vec<[f32; 2]> {
    let mut at = [path[0], path[1]];
    let mut out = Vec::new();
    for curve in path[2..].chunks_exact(6) {
        for step in 0..24 {
            let (t, u) = (step as f32 / 24.0, 1.0 - step as f32 / 24.0);
            let point = [0, 1].map(|j| {
                u * u * u * at[j]
                    + 3.0 * u * u * t * curve[j]
                    + 3.0 * u * t * t * curve[2 + j]
                    + t * t * t * curve[4 + j]
            });
            out.push([(point[0] - 256.0) / 176.0, (point[1] - 252.0) / 176.0]);
        }
        at = [curve[4], curve[5]];
    }
    out
}

/// Distance signée, négative dedans ; le contour est arrondi comme le logo.
fn distance(shape: &[[f32; 2]], x: f32, y: f32) -> f32 {
    let (mut best, mut inside) = (f32::MAX, false);
    let mut before = shape[shape.len() - 1];
    for &[bx, by] in shape {
        let [ax, ay] = before;
        let (ex, ey, px, py) = (bx - ax, by - ay, x - ax, y - ay);
        let t = ((px * ex + py * ey) / (ex * ex + ey * ey).max(1e-9)).clamp(0.0, 1.0);
        best = best.min((px - ex * t).powi(2) + (py - ey * t).powi(2));
        if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
            inside = !inside;
        }
        before = [bx, by];
    }
    best.sqrt() * if inside { -1.0 } else { 1.0 } - 4.0 / 176.0
}

/// Distances à l'aile et au volet, de -1,5 à 1,5.
fn mark_field() -> Vec<u8> {
    let shapes = [outline(&WING), outline(&FLAP_SHAPE)];
    let place = |i: u32| ((i as f32 + 0.5) / MARK as f32 * 2.0 - 1.0) * 1.5;
    let mut bytes = Vec::with_capacity((MARK * MARK * 8) as usize);
    for y in 0..MARK {
        for x in 0..MARK {
            for shape in &shapes {
                bytes.extend(distance(shape, place(x), place(y)).to_le_bytes());
            }
        }
    }
    bytes
}

// ------------------------------------------------------------------------------- La carte

/// Place du logo sur la carte : centre et demi-taille.
fn seat(card: Rect) -> [f32; 3] {
    [
        card.x + card.w * 0.6,
        card.y + card.h * 0.46,
        (card.h * 0.247).min(138.0),
    ]
}

/// Les couleurs de l'encre. Ici, la vague ne les change pas : `weave` l'ignore (abscisse au loin).
fn look() -> Set {
    set! {
        u_main: twice(absorption(MAIN)),
        u_cold: twice(absorption(COLD)),
        u_wave: [1e5, 1.0, 0.0, 0.0],
    }
}

impl Show {
    /// `screen` : l'écran, en points, puis en pixels.
    pub fn new(device: &ID3D11Device, screen: (f32, f32), pixels: (u32, u32)) -> Result<Self> {
        Self::made(device, screen, pixels, FINE)
    }

    fn made(
        device: &ID3D11Device,
        screen: (f32, f32),
        pixels: (u32, u32),
        quality: Quality,
    ) -> Result<Self> {
        let gpu = Gpu::new(device)?;
        let full = DXGI_FORMAT_R32G32B32A32_FLOAT;
        let half = DXGI_FORMAT_R16G16B16A16_FLOAT;
        let slim = DXGI_FORMAT_R16G16_FLOAT;
        let fine = if gpu.smooths(full) { full } else { half };
        let ink = if quality == FINE { fine } else { half };
        let tall = |w: u32| (w, (w as f32 / ASPECT).round() as u32);
        let i = tall(quality.ink);
        // La pression range quatre cellules par point : il en faut un nombre pair.
        let few = (
            quality.cells / 2,
            (quality.cells as f32 / ASPECT / 2.0).round() as u32,
        );
        let n = (2 * few.0, 2 * few.1);
        let wave = [screen.0, screen.1].map(|v| (v * quality.wave).ceil().max(1.0) as u32);
        let wave = (wave[0], wave[1]);
        // Un point tous les 4 px, et un peu au-delà des bords : voir `breeze`.
        let air = [screen.0, screen.1].map(|v| (v / 4.0).ceil() as u32 + 3);
        let mark = gpu.still(
            (MARK, MARK),
            DXGI_FORMAT_R32G32_FLOAT,
            &mark_field(),
            MARK * 8,
        )?;
        let show = Self {
            quality,
            screen,
            pixels,
            time: 0.0,
            frame: 0.0,
            flow: Flow::new(),
            velocity: gpu.pair(n, 1, slim)?,
            carried: gpu.target(n, 2, half)?,
            walls: gpu.target(n, 1, half)?,
            seat: None,
            divergence: gpu.target(few, 1, half)?,
            pressure: gpu.pair(few, 1, half)?,
            over: ease(quality.sweeps),
            way: gpu.target(n, 1, half)?,
            ink: gpu.pair(i, 1, ink)?,
            drifted: gpu.target(i, 1, ink)?,
            matter: gpu.target(i, 2, half)?,
            lit: gpu.target(i, 1, half)?,
            soft: gpu.pair((140, 89), 1, half)?,
            haze: gpu.pair((140, 89), 1, half)?,
            relief: gpu.target((256, 256), 1, half)?,
            // Le relief et les bruits en 32 bits : en 16, les pentes montrent des marches.
            air: gpu.target((air[0], air[1]), 1, fine)?,
            wave: gpu.layers(wave, &[half, fine])?,
            sheen: gpu.target(wave, 3, half)?,
            // Des écrans noirs d'un point, remplacés par `watch` et `land` avant de servir.
            desk: gpu.still((1, 1), DXGI_FORMAT_B8G8R8A8_UNORM, &[0; 4], 4)?,
            aero: gpu.still((1, 1), DXGI_FORMAT_B8G8R8A8_UNORM, &[0; 4], 4)?,
            shore: None,
            picture: gpu.target(pixels, 1, DXGI_FORMAT_B8G8R8A8_UNORM)?,
            mark,
            gpu,
        };
        let common = show.common(Rect::default());
        show.gpu.draw(
            &show.relief,
            &passes::SWELL,
            &[&common],
            &[("u_mark", &show.mark)],
            None,
        )?;
        Ok(show)
    }

    /// Le même, pour un autre écran ou une carte graphique réinitialisée.
    pub fn again(
        &self,
        device: &ID3D11Device,
        screen: (f32, f32),
        pixels: (u32, u32),
    ) -> Result<Self> {
        Self::made(device, screen, pixels, self.quality)
    }

    /// Prépare tout avant la première image : la carte graphique traduit ses effets au premier
    /// usage. Rend un moteur plus léger s'il le faut, ce que coûte une image des plus chargées, en ms,
    /// et faux si même lui est trop lent.
    pub fn rehearsed(mut self, device: &ID3D11Device, card: Rect) -> Result<(Self, f32, bool)> {
        if self.gpu.software() {
            return Ok((
                Self::made(device, self.screen, self.pixels, BARE)?,
                0.0,
                false,
            ));
        }
        let cue = Cue {
            open: 0.7,
            ..Cue::REST
        };
        let measure = |show: &mut Self| -> Result<f32> {
            let act = |show: &mut Self| show.frame(&cue, card, &[], 1.0 / 60.0, None);
            act(show)?;
            show.frame(&Cue::REST, card, &[], 0.016, None)?;
            // L'envol, vers une fenêtre quelconque.
            show.shore = Some(Shore {
                window: card,
                page: card,
                work: [0.0; 4],
                hello: None,
            });
            show.frame(
                &Cue {
                    film: 0.6,
                    ..Cue::REST
                },
                card,
                &[],
                0.016,
                None,
            )?;
            show.shore = None;
            show.gpu.finish(&show.picture)?;
            // La meilleure de quelques suites : un programme occupé à côté ne dit rien de la carte. Un
            // mauvais résultat a donc droit à un peu plus de temps avant d'être cru.
            let (mut best, began, mut round) = (f32::MAX, Instant::now(), 0);
            while round < 3 || (best > PATIENCE && began.elapsed().as_millis() < 400) {
                round += 1;
                let from = Instant::now();
                for _ in 0..3 {
                    act(show)?;
                }
                show.gpu.finish(&show.picture)?;
                best = best.min(from.elapsed().as_secs_f32() * 1000.0 / 3.0);
                if best > 4.0 * TOO_SLOW {
                    break;
                }
            }
            Ok(best)
        };
        let mut ms = measure(&mut self)?;
        if ms > PATIENCE {
            self = Self::made(device, self.screen, self.pixels, LIGHT)?;
            ms = measure(&mut self)?;
        }
        log(&format!("marée : {:?}, {ms:.1} ms par image", self.quality));
        self.reset();
        Ok((self, ms, ms < TOO_SLOW))
    }

    /// L'encre repart de rien.
    pub fn reset(&mut self) {
        for target in [&self.ink.read, &self.velocity.read, &self.pressure.read] {
            self.gpu.clear(target);
        }
        self.flow = Flow::new();
    }

    /// Un courant établi, sans attendre : ouverture sans film, ou sans mouvement.
    pub fn settled(&mut self, cue: &Cue, card: Rect, pads: &[Pad]) -> Result<()> {
        self.flow.rest();
        self.flow.keep(pads, 1.0);
        // Une carte graphique absente ou très lente s'arrête en chemin : l'encre est déjà là.
        let from = Instant::now();
        for step in 0..130 {
            // La bande traverse d'abord toute la carte, puis contourne le logo.
            self.advance(cue, card, 1.0 / 60.0, step < 2)?;
            if step % 10 == 9 {
                self.gpu.finish(&self.ink.read)?;
                if from.elapsed().as_millis() > 1200 {
                    break;
                }
            }
        }
        self.expose(card)
    }

    /// Garde ce que Windows montre : l'image s'en sert là où l'encre la déplace. Rien ne quitte la
    /// carte graphique.
    pub fn watch(&mut self, desk: View) {
        self.desk = desk;
    }

    /// AERO va paraître là : l'image gardée cache sa place, jusqu'à ce que la carte s'y pose.
    pub fn cover(&mut self, shore: Shore) {
        self.shore = Some(shore);
    }

    /// AERO y est, et voici ce que Windows montre alors : l'envol peut commencer.
    pub fn land(&mut self, aero: View, shore: Shore) {
        (self.aero, self.shore) = (aero, Some(shore));
    }

    pub fn picture(&self) -> &ID3D11Texture2D {
        &self.picture.texture
    }

    fn common(&self, window: Rect) -> Set {
        set! {
            u_size: [self.screen.0, self.screen.1],
            u_time: [self.time],
            u_frame: [self.frame],
            u_win: [window.x, window.y, window.w, window.h],
            u_rad: [RADIUS],
        }
    }

    /// Domaine du courant : l'écran entier, centré sur la carte, qu'on peut déplacer.
    fn domain(&self, card: Rect) -> [f32; 4] {
        let w = (self.screen.0 + 90.0).max((self.screen.1 + 70.0) * ASPECT);
        let (x, y) = card.center();
        [x - w / 2.0, y + 24.0 - w / ASPECT / 2.0, w, w / ASPECT]
    }

    fn base(&self, card: Rect) -> Set {
        let (f, dom) = (&self.flow, self.domain(card));
        let mut pads = [0.0; 20];
        let mut on = [0.0; 5];
        for (i, (place, k)) in f.pads.iter().enumerate() {
            pads[4 * i..4 * i + 4].copy_from_slice(&centre(*place));
            on[i] = *k;
        }
        let n = self.velocity.read.size;
        let mut out = self.common(card);
        out.extend(set! {
            u_dom: dom,
            u_n: [n.0 as f32, n.1 as f32],
            u_h: [dom[2] / n.0 as f32],
            u_dt: [0.0],
            u_logo: seat(card),
            u_move: [0.0; 3],
            u_dir: [f.angle.cos(), f.angle.sin()],
            u_bend: [-1.3 * f.angle],
            u_slope: [PLEATS / f.half.max(TIGHT) * dom[2] / self.ink.read.size.0 as f32],
            u_pad: pads,
            u_padon: on,
        });
        out
    }

    /// Une image : avance l'encre de `dt` secondes et peint l'écran, ou `area` seulement (pixels).
    pub fn frame(
        &mut self,
        cue: &Cue,
        card: Rect,
        pads: &[Pad],
        dt: f32,
        area: Option<RECT>,
    ) -> Result<()> {
        self.flow.keep(pads, 1.0 - (-dt * 7.0).exp());
        // À l'envol, l'encre cède son élan à la vague, puis se fige sous elle.
        let k = 1.0 - smooth((cue.film - 0.1) / 0.3);
        let dt = if cue.film < 0.0 {
            dt
        } else if k > 0.01 {
            0.9 * k * dt
        } else {
            0.0
        };
        if dt > 0.0 {
            let most = if self.quality == FINE { 3.0 } else { 2.0 };
            let steps = (self.flow.jet * dt / STRIDE).ceil().clamp(1.0, most);
            for _ in 0..steps as usize {
                self.time += dt / steps;
                self.advance(cue, card, dt / steps, false)?;
            }
            self.expose(card)?;
        }
        self.frame += 1.0;
        self.paint(cue, card, area)
    }

    /// `fill` : l'encre d'amont remplit toute la bande, au lieu d'entrer par le bord.
    fn advance(&mut self, cue: &Cue, card: Rect, dt: f32, fill: bool) -> Result<()> {
        let dom = self.domain(card);
        let logo = seat(card);
        self.flow.steer(cue, logo[2], dt);
        let mut base = self.base(card);
        // La carte se déplace d'un bloc, le logo avec elle : rien à emporter, rien à fondre.
        base.extend(set! { u_dt: [dt], u_spin: [0.0; 2], u_shift: [0.0; 3], u_swing: [0.0], u_rest: [0.0; 3] });
        let (f, gpu) = (&mut self.flow, &self.gpu);
        let dir = [f.angle.cos(), f.angle.sin()];
        let (wind, jet) = (dir.map(|v| v * f.speed), dir.map(|v| v * f.jet));
        let pull = (cue.pointer.0 - f.pointer.0, cue.pointer.1 - f.pointer.1);
        let fast = pull.0.hypot(pull.1) / dt;
        let calm = if fast > 0.0 {
            (900.0 / fast).min(1.0) / dt
        } else {
            0.0
        };
        f.pointer = cue.pointer;
        let forces = set! {
            u_wind: wind,
            u_dwind: [wind[0] - f.wind[0], wind[1] - f.wind[1]],
            u_jet: jet,
            u_roll: [0.16, 0.0, logo[1] - 40.0],
            u_grip: [0.7, 2.4, 7.0 * f.hold],
            u_mouse: [cue.pointer.0, cue.pointer.1, 70.0, 0.12],
            u_mousev: [pull.0 * calm, pull.1 * calm],
        };
        f.wind = wind;
        let mark = ("u_mark", &self.mark);

        // Les bords du logo ne changent que si l'écran change : il ne bouge pas sur sa carte.
        let seat = [logo[0] - dom[0], logo[1] - dom[1], logo[2], dom[2]];
        if self
            .seat
            .is_none_or(|old| old.iter().zip(&seat).any(|(a, b)| (a - b).abs() > 0.01))
        {
            gpu.draw(&self.walls, &passes::WALLS, &[&base], &[mark], None)?;
            self.seat = Some(seat);
        }
        let walls = ("u_w", &self.walls.views[0]);
        let old = ("u_v", &self.velocity.read.views[0]);
        gpu.draw(&self.carried, &passes::CARRY, &[&base], &[mark, old], None)?;
        let ink = ("u_ink", &self.ink.read.views[0]);
        let [hat, path] =
            [("u_hat", 0), ("u_path", 1)].map(|(name, i)| (name, &self.carried.views[i]));
        gpu.turn(
            &mut self.velocity,
            &passes::PUSH,
            &[&base, &forces],
            "u_v",
            &[mark, hat, path, ink],
        )?;
        let now = ("u_v", &self.velocity.read.views[0]);
        gpu.draw(
            &self.divergence,
            &passes::DIVERGE,
            &[&base],
            &[mark, now, walls],
            None,
        )?;
        let spread = ("u_d", &self.divergence.views[0]);
        for over in &self.over {
            let over = set! { u_over: *over };
            gpu.turn(
                &mut self.pressure,
                &passes::RELAX,
                &[&base, &over],
                "u_p",
                &[mark, spread, walls],
            )?;
        }
        let pressure = ("u_p", &self.pressure.read.views[0]);
        gpu.turn(
            &mut self.velocity,
            &passes::PROJECT,
            &[&base],
            "u_v",
            &[mark, pressure, walls],
        )?;
        let now = ("u_v", &self.velocity.read.views[0]);
        gpu.draw(&self.way, &passes::PATHS, &[&base], &[mark, now], None)?;

        let way = ("u_way", &self.way.views[0]);
        let a = ("u_a", &self.ink.read.views[0]);
        let size = self.haze.read.size;
        let [across, down] = [[2.2 / size.0 as f32, 0.0], [0.0, 1.1 / size.1 as f32]]
            .map(|step| set! { u_step: step });
        gpu.flip(&mut self.haze, |to, _| {
            gpu.draw(to, &passes::HAZE, &[&base, &across], &[mark, a], None)
        })?;
        gpu.turn(
            &mut self.haze,
            &passes::SHRINK,
            &[&base, &down],
            "u_m",
            &[mark],
        )?;
        gpu.draw(
            &self.drifted,
            &passes::DRIFT,
            &[&base],
            &[mark, way, a],
            None,
        )?;
        let feed = set! {
            u_src: [dom[0], logo[1] - (logo[0] - dom[0]) * f.angle.tan()],
            u_band: [f.off * logo[2], f.half, f.amount, f.path],
            u_wet: [3.5 * f.hold * cue.ink],
            u_calm: [5.0 * (f.jet / 300.0).max(1.0)],
            u_keen: [0.5],
            u_tap: [1.0],
            u_gate: [if fill { 1e6 } else { dom[0] + 44.0 }],
        };
        let hat = ("u_ha", &self.drifted.views[0]);
        let haze = ("u_haze", &self.haze.read.views[0]);
        gpu.turn(
            &mut self.ink,
            &passes::SETTLE,
            &[&base, &feed],
            "u_a",
            &[mark, way, hat, haze],
        )
    }

    /// L'encre en lumière : fine pour la carte, floue pour ce qu'elle teinte autour.
    fn expose(&mut self, card: Rect) -> Result<()> {
        let mark = ("u_mark", &self.mark);
        let (base, look) = (self.base(card), look());
        let gpu = &self.gpu;
        let ink = ("u_a", &self.ink.read.views[0]);
        gpu.draw(
            &self.matter,
            &passes::WEAVE,
            &[&base, &look],
            &[mark, ink],
            None,
        )?;
        let [m, z] = [0, 1].map(|i| &self.matter.views[i]);
        gpu.draw(
            &self.lit,
            &passes::LIGHT,
            &[&base],
            &[mark, ("u_m", m), ("u_z", z)],
            None,
        )?;
        gpu.flip(&mut self.soft, |to, _| {
            gpu.draw(to, &passes::ABSORBED, &[&base], &[mark, ("u_m", m)], None)
        })?;
        let size = self.soft.read.size;
        // Au pas de √2, un flou a la largeur de deux flous de suite au pas de 1.
        for step in [[1.41 / size.0 as f32, 0.0], [0.0, 1.41 / size.1 as f32]] {
            let step = set! { u_step: step };
            gpu.turn(
                &mut self.soft,
                &passes::SHRINK,
                &[&base, &step],
                "u_m",
                &[mark],
            )?;
        }
        Ok(())
    }

    fn paint(&mut self, cue: &Cue, card: Rect, area: Option<RECT>) -> Result<()> {
        let o = cue.open;
        let surge = o < 1.8;
        let mark = ("u_mark", &self.mark);
        let (base, look, gpu) = (self.base(card), look(), &self.gpu);
        if surge {
            let back = |at: f32, by: f32| by * spring(o - at, 2.4, 1.0);
            let k = self.screen.0 / 1440.0;
            let wash = set! {
                u_wave: [
                    k * (-20.0 + 1150.0 * o + 950.0 * o * o),
                    mix(0.62, 1.22, ease_out(o / 0.5, 2.0)),
                    900.0 - back(0.80, 560.0) - back(NOTE[0] + ECHO - 0.02, 180.0)
                        - back(NOTE[2] + ECHO - 0.02, 110.0) - back(NOTE[4] + ECHO - 0.02, 100.0),
                    1.3,
                ],
                u_edge: [50.0, 120.0, 0.4, 0.95],
                u_len: [0.42],
                u_ebb: [smooth((o - 0.80) / 0.2)],
                u_gone: [smooth((o - 1.28) / 0.22)],
                u_few: [self.air.size.0 as f32, self.air.size.1 as f32],
            };
            gpu.draw(&self.air, &passes::BREEZE, &[&base, &wash], &[mark], None)?;
            let air = ("u_air", &self.air.views[0]);
            gpu.draw(
                &self.wave,
                &passes::WASH,
                &[&base, &look, &wash],
                &[mark, air],
                None,
            )?;
            let [m, z] = [0, 1].map(|i| &self.wave.views[i]);
            gpu.draw(
                &self.sheen,
                &passes::GLOSS,
                &[&base],
                &[mark, ("u_m", m), ("u_z", z)],
                None,
            )?;
        }
        let images = [
            mark,
            ("u_desk", &self.desk),
            ("u_aero", &self.aero),
            ("u_l", &self.lit.views[0]),
            ("u_soft", &self.soft.read.views[0]),
            ("u_swell", &self.relief.views[0]),
            ("u_tl", &self.sheen.views[0]),
            ("u_ts", &self.sheen.views[1]),
            ("u_tb", &self.sheen.views[2]),
        ];
        let common = set! {
            u_seat: seat(card),
            u_flap: linear(FLAP),
            u_inks: [self.lit.size.0 as f32, self.lit.size.1 as f32],
        };
        if let Some(shore) = self.shore.filter(|_| cue.film >= 0.0) {
            let flight = self.flight(cue.film, card, &shore);
            return gpu.draw(
                &self.picture,
                &passes::FLIGHT,
                &[&base, &common, &flight],
                &images,
                area,
            );
        }
        // Les ondes des volets s'éteignent peu après la vague : 2,04 s.
        let last = if o < 2.2 {
            &passes::OPENING
        } else {
            &passes::SHOW
        };
        let scene = self.scene(cue, card, surge);
        gpu.draw(
            &self.picture,
            last,
            &[&base, &common, &scene],
            &images,
            area,
        )
    }

    /// L'envol, à `t` secondes : la carte devient la page d'AERO.
    fn flight(&self, t: f32, card: Rect, shore: &Shore) -> Set {
        let (from, page) = (seat(card), shore.page);
        // Sans logo dans la page, le nôtre va où la carte l'aurait mené, et la vague l'emporte.
        let home = shore.hello.unwrap_or_else(|| {
            let (kx, ky) = (page.w / card.w, page.h / card.h);
            [
                page.x + (from[0] - card.x) * kx,
                page.y + (from[1] - card.y) * ky,
                from[2] * kx,
            ]
        });
        // Un court recul, puis l'élan ; en vol, la feuille se rapproche un peu.
        let (go, lift) = (glide(t, 7.6, 0.0) - 0.032 * bump(t, 0.13), bump(t, 0.5));
        let size = mix(from[2], home[2], go);
        let near = 1.0 + 0.022 * lift;
        let fly = [
            mix(from[0], home[0], go),
            mix(from[1], home[1], go) - 6.0 * lift,
            size * near,
        ];
        // Les bords de la feuille se comptent depuis le logo, à son échelle : l'un ne quitte pas l'autre.
        let open = glide(t, 11.0, 0.0);
        let side = |of: Rect, logo: [f32; 3]| {
            [
                of.x - logo[0],
                of.y - logo[1],
                of.right() - logo[0],
                of.bottom() - logo[1],
            ]
            .map(|v| v / logo[2])
        };
        let (before, after) = (side(card, from), side(page, home));
        let [x, y, right, bottom] =
            std::array::from_fn(|i| mix(before[i], after[i], open) * fly[2]);
        // La vague part d'où elle ne touche pas encore la carte, et finit quand elle a quitté la page :
        // comptée depuis elles et non depuis l'écran, elle va du même pas sur tous.
        let (way, unit) = ([CLIMB.cos(), CLIMB.sin()], page.w / SPAN);
        let reach = |of: Rect, logo: [f32; 3]| {
            let k = home[2] / logo[2] / unit;
            [
                (of.x, of.y),
                (of.right(), of.y),
                (of.x, of.bottom()),
                (of.right(), of.bottom()),
            ]
            .map(|(x, y)| {
                let (u, v) = ((x - logo[0]) * k, (y - logo[1]) * k);
                let across = (v * way[0] - u * way[1]) / 620.0;
                u * way[0] + v * way[1] + HOLLOW * across * across
            })
        };
        let first = reach(card, from).into_iter().fold(f32::MAX, f32::min) - 140.0;
        let last = reach(page, home).into_iter().fold(f32::MIN, f32::max) + 660.0;
        let land = smooth((t - 1.1) / (LANDED - 1.12));
        let turn = (1.0 - glide(t, 7.6, 0.42)) * FRAC_PI_2;
        let window = shore.window;
        set! {
            u_main: absorption(MAIN),
            u_cold: absorption(COLD),
            u_work: shore.work,
            u_glass: [window.x, window.y, window.w, window.h],
            u_page: [page.x, page.y, page.w, page.h],
            u_leaf: [fly[0] + x, fly[1] + y, right - x, bottom - y],
            u_home: home,
            u_fly: fly,
            u_way: [way[0], way[1], -way[1], way[0]],
            u_wave: [mix(first, last, glide(t, 6.3, 0.0)), LENGTH, unit, HOLLOW],
            u_turn: [turn.cos(), turn.sin(), mix(-0.3, 1.35, glide(t, 10.0, 0.6)), 1.0 - land],
            u_rest: [glide(t, 9.0, 0.55), 1.0 - land, 22.0 + 26.0 * lift, land],
            u_round: [RADIUS * near],
            u_hold: [smooth(t / 0.6)],
            u_inset: [2.5 * (1.0 - smooth((t - 1.2) / (LANDED - 1.2)))],
            u_kept: [f32::from(u8::from(shore.hello.is_some()))],
        }
    }

    fn scene(&self, cue: &Cue, card: Rect, surge: bool) -> Set {
        let o = cue.open;
        let slats = o < 1.0;
        // Les volets : chacun part de la tranche exacte, vue de l'œil, et claque à plat sur sa note.
        let weld = smooth((o - NOTE[4]) / 0.07);
        let middle = card.x + card.w / 2.0;
        let (mut x, mut slat, mut lean) = (card.x, [0.0; 20], [0.0; 10]);
        for (i, share) in SLATS.into_iter().enumerate() {
            let (wide, a) = (share * card.w, o - NOTE[i]);
            let u = ((a + TURN) / TURN).clamp(0.0, 1.0);
            let edge = FRAC_PI_2 + ((x - middle) / 1500.0).atan();
            let angle = if a < 0.0 {
                edge * (1.0 - u.powf(1.9))
            } else {
                -0.15 * (1.0 - weld) * (-a / 0.06).exp() * (a * 40.0).sin()
            };
            let there = if a < 0.0 { ease_out(u * 1.3, 2.0) } else { 1.0 };
            slat[4 * i..4 * i + 4].copy_from_slice(&[x, wide, angle, there]);
            lean[2 * i..2 * i + 2].copy_from_slice(&[angle.cos(), angle.sin()]);
            x += wide;
        }
        // Chaque choc déforme l'écran autour de lui.
        let mut rings = [0.0; 24];
        let mut ring = |i: usize, at: [f32; 4]| rings[4 * i..4 * i + 4].copy_from_slice(&at);
        if o < OPENED {
            let mut from = 0.0;
            for (i, share) in SLATS.into_iter().enumerate() {
                let (a, last) = (o - NOTE[i], i == 4);
                let along = from + if last { 0.0 } else { share / 2.0 };
                from += share;
                if a > 0.0 && a < 1.2 {
                    let (start, force, long) = if last {
                        (30.0, 30.0, 0.42)
                    } else {
                        (90.0, 9.0, 0.2)
                    };
                    ring(
                        i,
                        [
                            card.x + card.w * along,
                            card.y + card.h * if last { 0.5 } else { 0.6 },
                            start + 1500.0 * a,
                            force * (-a / long).exp() * smooth(a / 0.05),
                        ],
                    );
                }
            }
        }
        set! {
            u_slat: slat,
            u_lean: lean,
            u_ring: rings,
            u_joint: [5.0 * (1.0 - weld), 9.0 * (1.0 - weld)],
            u_cover: self.shore.map_or([0.0; 4], |shore| centre(shore.window)),
            u_work: self.shore.map_or([0.0; 4], |shore| shore.work),
            u_tide: [if surge { 1.0 - smooth((o - 1.45) / 0.3) } else { 0.0 }],
            u_slats: [f32::from(u8::from(slats))],
        }
    }
}

impl Cue {
    /// Carte ouverte, au repos.
    pub const REST: Self = Self {
        open: OPENED,
        part: None,
        hush: false,
        film: -1.0,
        ink: 1.0,
        pointer: (0.0, 0.0),
    };
}

impl Flow {
    fn new() -> Self {
        Self {
            speed: 1400.0,
            jet: 1650.0,
            half: 54.0,
            amount: 1.2,
            hold: 0.0,
            off: 0.3,
            angle: -0.2,
            wind: [0.0; 2],
            path: 0.0,
            pads: [(Rect::default(), 0.0); 3],
            pointer: (0.0, 0.0),
        }
    }

    /// Réglages d'un courant déjà établi.
    fn rest(&mut self) {
        (self.jet, self.speed, self.half) = (420.0, 310.0, 100.0);
        (self.hold, self.off, self.angle) = (1.0, 0.15, -0.22);
    }

    fn keep(&mut self, pads: &[Pad], quick: f32) {
        for (kept, (place, on)) in self.pads.iter_mut().zip(pads) {
            // Une zone éteinte prend sa nouvelle place d'un coup ; allumée, elle y glisse.
            let k = if kept.1 < 0.05 { 1.0 } else { quick };
            let r = &mut kept.0;
            if *on {
                *r = Rect::new(
                    mix(r.x, place.x, k),
                    mix(r.y, place.y, k),
                    mix(r.w, place.w, k),
                    mix(r.h, place.h, k),
                );
            }
            kept.1 += (f32::from(u8::from(*on)) - kept.1) * quick;
        }
    }

    /// Ce que le courant doit devenir. `logo` : sa demi-taille.
    fn steer(&mut self, cue: &Cue, logo: f32, dt: f32) {
        let o = cue.open;
        let (jet, half, amount, hold, off, angle) = match cue.part {
            _ if o < OPENED => (
                mix(1650.0, 420.0, smooth(o / 1.7)),
                mix(66.0, 0.72 * logo, smooth((o + 0.1) / 1.1)),
                1.3,
                smooth((o - 0.3) / 0.9),
                0.3,
                -0.2,
            ),
            Some(p) => (
                mix(420.0, 860.0, p),
                mix(0.72, 1.18, p) * logo,
                1.35,
                1.0,
                mix(0.15, 0.4, p),
                mix(-0.22, -0.32, p),
            ),
            None => (260.0, 0.72 * logo, 1.25, 1.0, 0.15, -0.22),
        };
        let jet = if cue.hush { LULL } else { jet };
        // L'encre qui part ne revient pas d'amont.
        let amount = amount * cue.ink;
        let speed = jet * if o < OPENED { 0.86 } else { 0.74 };
        let toward =
            |now: &mut f32, to: f32, rate: f32| *now += (to - *now) * (1.0 - (-dt * rate).exp());
        let quick = if cue.hush { 4.5 } else { 6.0 };
        toward(&mut self.jet, jet, quick);
        toward(&mut self.speed, speed, quick);
        toward(&mut self.half, half, 4.0);
        toward(&mut self.amount, amount, 26.0);
        toward(&mut self.hold, hold, 6.0);
        toward(&mut self.off, off, 1.5);
        toward(&mut self.angle, angle, 1.5);
        self.path += dt * self.jet.max(60.0) / 300.0;
    }
}

/// Mesures d'un essai, dans le dossier temporaire ; rien dans la version publiée.
pub fn log(line: &str) {
    if cfg!(debug_assertions) {
        use std::io::Write as _;
        let path = std::env::temp_dir().join("aero-setup-trace.txt");
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{line}");
        }
    }
}

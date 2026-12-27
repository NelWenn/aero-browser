//! Durées et courbes d'animation (docs/UI_DESIGN.md A.6). Aucune boucle ici : la
//! fenêtre ne redessine que tant qu'une animation est en cours.

pub const MICRO: f32 = 120.0;
pub const STATE: f32 = 180.0;
/// Une ligne de la liste rejoint sa nouvelle place.
pub const FLOW: f32 = 300.0;
/// Le sélecteur va d'un onglet à l'autre : son bord avant, puis son bord arrière, qui l'étire.
pub const GLIDE: (f32, f32) = (280.0, 400.0);
pub const OVERLAY_IN: f32 = 220.0;
pub const OVERLAY_OUT: f32 = 120.0;
pub const PANEL: f32 = 380.0;
pub const THEME: f32 = 200.0;
/// Le ciel de la barre change avec celui de la page Nouvel onglet, au pas de sa caméra (`home.js`).
pub const SKY: f32 = 800.0;
/// Un tour de l'anneau d'un onglet qui se charge.
pub const LOADER_TURN: f32 = 800.0;
/// Un passage du segment de la ligne de chargement, et sa part de la barre.
pub const LINE_SWEEP: f32 = 1200.0;
pub const LINE_PART: f32 = 0.3;

/// Courbe `cubic-bezier` CSS : x1, y1, x2, y2.
pub type Curve = [f32; 4];
pub const STANDARD: Curve = [0.2, 0.0, 0.0, 1.0];
/// Ressort sans rebond, comme les panneaux de macOS : départ vif, longue arrivée.
pub const SPRING: Curve = [0.32, 0.72, 0.0, 1.0];
/// Apparition et disparition d'une surface flottante.
pub const ENTER: Curve = [0.16, 1.0, 0.3, 1.0];
pub const LEAVE: Curve = [0.4, 0.0, 1.0, 1.0];
/// Un voyage de la page Nouvel onglet.
pub const DRIFT: Curve = [0.25, 0.1, 0.25, 1.0];

/// Évalue une courbe (dichotomie sur x, monotone).
fn bezier([x1, y1, x2, y2]: Curve, x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let at = |p1: f32, p2: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t
    };
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..18 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < x {
            lo = mid
        } else {
            hi = mid
        }
    }
    at(y1, y2, (lo + hi) / 2.0)
}

/// Transition d'une valeur vers une autre. Les instants sont en millisecondes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anim {
    from: f32,
    to: f32,
    start: f64,
    duration: f32,
    curve: Curve,
}

impl Anim {
    pub fn new(from: f32, to: f32, now: f64, duration: f32) -> Self {
        Self {
            from,
            to,
            start: now,
            duration,
            curve: STANDARD,
        }
    }

    pub fn along(self, curve: Curve) -> Self {
        Self { curve, ..self }
    }

    pub fn fixed(value: f32) -> Self {
        Self::new(value, value, 0.0, 0.0)
    }

    /// Repart de la valeur courante vers `to` : une animation interrompue ne saute pas.
    pub fn retarget(&mut self, to: f32, now: f64, duration: f32) {
        if self.to != to {
            *self = Self::new(self.value(now), to, now, duration);
        }
    }

    pub fn progress(&self, now: f64) -> f32 {
        // Sans animation, l'image d'avant le changement reste à redessiner une fois.
        if self.duration <= 0.0 {
            return if now < self.start { 0.0 } else { 1.0 };
        }
        (((now - self.start) as f32) / self.duration).clamp(0.0, 1.0)
    }

    pub fn value(&self, now: f64) -> f32 {
        self.from + (self.to - self.from) * bezier(self.curve, self.progress(now))
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn done(&self, now: f64) -> bool {
        self.progress(now) >= 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eases_monotonically_and_retargets_without_jump() {
        let ease = |t| bezier(STANDARD, t);
        let mut last = 0.0;
        for i in 0..=100 {
            let v = ease(i as f32 / 100.0);
            assert!(v >= last - 1e-4 && (0.0..=1.0).contains(&v));
            last = v;
        }
        assert!(ease(0.25) > 0.6, "départ rapide, arrivée douce");
        let half = |curve| Anim::new(0.0, 1.0, 0.0, 100.0).along(curve).value(50.0);
        assert!(half(ENTER) > 0.6 && half(LEAVE) < 0.4);

        let mut a = Anim::new(0.0, 1.0, 1000.0, 200.0);
        assert_eq!(a.value(900.0), 0.0);
        let mid = a.value(1050.0);
        a.retarget(0.0, 1050.0, 100.0);
        assert!((a.value(1050.0) - mid).abs() < 1e-5);
        assert!(a.done(1150.0) && a.value(1150.0) == 0.0);
        assert!(Anim::fixed(0.4).done(0.0) && Anim::fixed(0.4).value(0.0) == 0.4);
    }
}

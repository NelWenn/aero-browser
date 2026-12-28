//! AERO-Setup.exe : installe, met à jour et retire AERO.
//!
//! Le programme porte AERO à sa suite (`pack`). Il se copie, sans ce bagage, dans le dossier
//! d'installation : c'est lui que Windows lance pour désinstaller.

#[cfg(windows)]
mod install;
#[cfg_attr(not(windows), allow(dead_code))]
mod pack;
#[cfg(windows)]
mod show;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod stage;
#[cfg(windows)]
mod tide;

/// Progression montrée : elle rattrape la vraie sans à-coups, continue un peu sans elle, et ne
/// recule jamais.
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Gauge {
    shown: f32,
    /// Part par seconde.
    speed: f32,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Gauge {
    /// `real` : la vraie progression ; `dt` : secondes depuis l'image précédente.
    fn follow(&mut self, real: f32, dt: f32) {
        let done = real >= 1.0;
        let (least, most) = if done {
            (0.35, 1.0)
        } else {
            (0.012, (real + 0.04).min(0.97))
        };
        let wanted = ((real - self.shown) * 3.0).clamp(least, 0.60);
        self.speed += (wanted - self.speed) * (1.0 - (-dt / 0.18).exp());
        self.shown = (self.shown + self.speed * dt).min(most).max(self.shown);
    }
}

/// Heure des images : elle avance de périodes entières de l'écran, et non du moment, un peu flottant,
/// où Windows réveille ce fil. Sans cela, un mouvement rapide tremble même à cadence pleine.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Tempo {
    /// Entre deux images de l'écran, en ms.
    step: f64,
    /// On peint une image de l'écran sur `every`, jamais moins de 60 par seconde.
    every: u64,
    most: u64,
    time: f64,
    /// Part récente d'images en retard.
    strain: f32,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Tempo {
    /// `cost` : ms de calcul d'une image. Une cadence tenue vaut mieux qu'une plus haute, trouée.
    fn new(step: f64, cost: f32) -> Self {
        let step = if (2.0..100.0).contains(&step) {
            step
        } else {
            1000.0 / 60.0
        };
        let most = ((17.0 / step) as u64).max(1);
        let mut tempo = Self {
            step,
            every: 1,
            most,
            time: f64::NAN,
            strain: 0.0,
        };
        tempo.pace(cost);
        tempo
    }

    /// Une autre scène commence, dont une image coûte `cost`.
    fn pace(&mut self, cost: f32) {
        let every = (f64::from(cost) * 1.1 / self.step).ceil() as u64;
        (self.every, self.strain) = (every.clamp(1, self.most), 0.0);
    }

    /// Heure de l'image à peindre quand Windows réveille ce fil à `at` ; rien s'il est trop tôt.
    fn tick(&mut self, at: f64) -> Option<f64> {
        if self.time.is_nan() {
            self.time = at;
            return Some(at);
        }
        let passed = ((at - self.time) / self.step).round().max(0.0);
        if passed < self.every as f64 {
            return None;
        }
        self.time += passed * self.step;
        // Les deux horloges dérivent un peu.
        self.time += 0.04 * (at - self.time);
        self.strain += (f32::from(u8::from(passed > self.every as f64)) - self.strain) * 0.05;
        if self.strain > 0.35 && self.every < self.most {
            (self.every, self.strain) = (self.every + 1, 0.0);
        }
        Some(self.time)
    }
}

/// Un texte de l'installateur, dans la langue de Windows : en anglais partout ailleurs qu'en français.
#[cfg(windows)]
fn say(en: &'static str, fr: &'static str) -> &'static str {
    if crate::window::util::french() {
        fr
    } else {
        en
    }
}

#[cfg(windows)]
pub fn run() -> i32 {
    use std::path::Path;
    use std::process::Command;
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
    };

    // Même règle que `build.rs` pour les bibliothèques chargées en cours de route.
    // SAFETY: appel sans pointeur, avant tout autre fil.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };

    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let Ok(own) = std::env::current_exe() else {
        return 1;
    };
    if let ["--pack", folder, out] = args[..] {
        return i32::from(pack::build(&own, Path::new(folder), Path::new(out)).is_err());
    }
    // Lancé par AERO, il serait dans le dossier à remplacer : Windows refuserait d'y toucher.
    let temp = std::env::temp_dir();
    let _ = std::env::set_current_dir(&temp);
    #[cfg(debug_assertions)]
    install::use_test_registry();
    // Ce que `window::system` écrit dans le registre suit aussi la langue de Windows.
    crate::lang::choose(Default::default(), crate::window::util::french());

    let started = match args[..] {
        ["--uninstall"] => {
            // Le programme est dans le dossier à retirer : une copie s'en charge.
            // ponytail: Windows nettoie lui-même le dossier temporaire, où elle reste.
            let copy = temp.join("AERO-Setup-remove.exe");
            let ready = std::fs::copy(&own, &copy);
            return i32::from(
                ready
                    .and_then(|_| Command::new(copy).arg("--remove").spawn())
                    .is_err(),
            );
        }
        ["--remove"] => stage::open(stage::Job::Remove),
        ["--update", pid] => return i32::from(stage::update(pid.parse().unwrap_or(0)).is_err()),
        ["--update", pid, "--reopen"] => stage::open(stage::Job::Update(pid.parse().unwrap_or(0))),
        _ => stage::open(stage::Job::Install),
    };
    if let Err(why) = &started {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        let [text, title] = [why, "AERO"].map(crate::window::util::wide);
        // SAFETY: chaînes terminées par zéro ; Windows montre et ferme son message.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_ICONERROR,
            )
        };
    }
    i32::from(started.is_err())
}

#[cfg(test)]
mod tests {
    use super::{Gauge, Tempo};

    #[test]
    fn the_figure_only_grows_and_reaches_the_end_only_when_it_is_true() {
        let mut gauge = Gauge::default();
        let mut before = 0.0;
        // La vraie progression avance par paliers, puis reste bloquée à 60 %.
        for frame in 0..600 {
            let real = ((frame / 60) as f32 * 0.2).min(0.6);
            gauge.follow(real, 1.0 / 60.0);
            assert!(gauge.shown >= before && gauge.shown < 1.0);
            assert!(gauge.shown - before < 0.02, "sans à-coup");
            before = gauge.shown;
        }
        assert!((0.6..=0.65).contains(&before), "{before}");
        let frames = (0..).find(|_| {
            gauge.follow(1.0, 1.0 / 60.0);
            gauge.shown >= 1.0
        });
        assert!(frames.is_some_and(|n| n < 90), "{frames:?}");
    }

    #[test]
    fn images_keep_the_pace_of_the_screen() {
        // Un écran à 120 Hz, dont le réveil tremble de 2 ms ; l'horloge du programme dérive.
        let step = 1000.0 / 120.0;
        let wake = |beat: u64| {
            500.0 + beat as f64 * step * 1.0005 + [0.0, 2.0, 0.6, 1.4][beat as usize % 4]
        };
        let steps = |mut tempo: Tempo, beats: &mut dyn Iterator<Item = u64>| -> Vec<f64> {
            let times: Vec<f64> = beats.filter_map(|beat| tempo.tick(wake(beat))).collect();
            times.windows(2).map(|t| t[1] - t[0]).collect()
        };
        let even = |lapses: &[f64], step: f64| {
            lapses
                .iter()
                .all(|lapse| (lapse - step).abs() < 0.03 * step)
        };
        assert!(even(&steps(Tempo::new(step, 4.0), &mut (0..2000)), step));
        // Des images trop chères : une sur deux, exactement. Et l'écran deux fois plus lent, ou plus
        // rapide, que ce que Windows annonce ne fait ni bond ni tremblement.
        assert!(even(
            &steps(Tempo::new(step, 11.0), &mut (0..2000)),
            2.0 * step
        ));
        assert!(even(
            &steps(Tempo::new(step, 4.0), &mut (0..2000).step_by(2)),
            2.0 * step
        ));
        assert!(even(
            &steps(Tempo::new(2.0 * step, 4.0), &mut (0..2000)),
            2.0 * step
        ));
        // Un arrêt de dix images : l'heure suit, d'un nombre entier de périodes.
        let stop = steps(Tempo::new(step, 4.0), &mut (0..400).chain(410..800));
        assert!((stop[399] - 11.0 * step).abs() < 0.03 * step && even(&stop[400..], step));
        // Trop souvent en retard, le film passe à une image sur deux, sans descendre sous 60.
        let mut late = Tempo::new(step, 4.0);
        for beat in 0..400 {
            late.tick(wake(3 * beat));
        }
        assert_eq!((late.every, Tempo::new(1000.0 / 60.0, 30.0).every), (2, 1));
        // Une scène plus légère retrouve la pleine cadence.
        late.pace(4.0);
        assert_eq!(late.every, 1);
    }
}

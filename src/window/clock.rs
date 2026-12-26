//! Horloge des animations : un message par image de l'écran, pour les seules fenêtres qui bougent.
//!
//! `WM_TIMER` ne convient pas : précis à 15 ms près et servi après tous les autres messages, il
//! saute des images dès que CEF travaille. Un thread attend ici la composition de Windows, puis
//! dépose `WM_APP_FRAME`. Une fenêtre qui n'a pas fini de dessiner n'en reçoit pas un second.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use super::util::now;
use super::win32::WM_APP_FRAME;

struct Dancer {
    hwnd: isize,
    /// Un message est en route ou en cours de traitement.
    busy: bool,
}

struct Clock {
    started: bool,
    /// Heure de la dernière composition de Windows (`util::now`), nulle avant la première.
    beat: f64,
    dancers: Vec<Dancer>,
}

static CLOCK: Mutex<Clock> = Mutex::new(Clock {
    started: false,
    beat: 0.0,
    dancers: Vec::new(),
});
static WAKE: Condvar = Condvar::new();

fn lock() -> MutexGuard<'static, Clock> {
    CLOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Demande des images pour cette fenêtre, jusqu'à `stop`.
pub fn start(hwnd: HWND) {
    let hwnd = hwnd as isize;
    let mut clock = lock();
    if clock.dancers.iter().any(|d| d.hwnd == hwnd) {
        return;
    }
    clock.dancers.push(Dancer { hwnd, busy: false });
    if !clock.started {
        clock.started = true;
        thread::spawn(beat);
    }
    WAKE.notify_one();
}

/// La fenêtre a fini son image : elle peut recevoir la suivante.
pub fn drawn(hwnd: HWND) {
    let mut clock = lock();
    if let Some(dancer) = clock.dancers.iter_mut().find(|d| d.hwnd == hwnd as isize) {
        dancer.busy = false;
    }
}

pub fn stop(hwnd: HWND) {
    lock().dancers.retain(|d| d.hwnd != hwnd as isize);
}

/// Heure de la dernière composition : elle suit l'écran de plus près que l'arrivée du message.
#[allow(dead_code)] // Installateur.
pub fn beaten() -> f64 {
    lock().beat
}

fn beat() {
    // SAFETY: ne change que ce fil, qui dort presque tout le temps : une image n'attend pas.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    loop {
        let idle = WAKE.wait_while(lock(), |clock| clock.dancers.is_empty());
        drop(idle.unwrap_or_else(PoisonError::into_inner));
        let before = Instant::now();
        // SAFETY: attend la prochaine composition ; sans état partagé.
        let composed = unsafe { DwmFlush() } >= 0;
        // Écran éteint ou session distante : Windows répond aussitôt.
        if !composed || before.elapsed() < Duration::from_millis(1) {
            thread::sleep(Duration::from_millis(8));
        }
        let mut clock = lock();
        clock.beat = now();
        for dancer in clock.dancers.iter_mut().filter(|d| !d.busy) {
            // SAFETY: une fenêtre détruite entre-temps fait seulement échouer l'appel.
            let sent = unsafe { PostMessageW(dancer.hwnd as HWND, WM_APP_FRAME, 0, 0) };
            dancer.busy = sent != 0;
        }
    }
}

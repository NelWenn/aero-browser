//! Petits accès Win32 partagés par les fenêtres de la coque.

use std::ptr;
use std::sync::OnceLock;
use std::time::Instant;

use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows_sys::Win32::Globalization::{GetUserDefaultGeoName, GetUserDefaultUILanguage};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RRF_RT_REG_MULTI_SZ, RegGetValueW,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST,
    SystemParametersInfoW,
};

use crate::app::shortcuts::Mods;
use crate::pages::french::speaks;

/// Chaîne UTF-16 terminée par zéro.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Bit de `lparam` d'une touche maintenue enfoncée.
pub const REPEAT: LPARAM = 1 << 30;

/// Horloge monotone des animations, en millisecondes.
pub fn now() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// Pixels par DIP de l'écran où se trouve la fenêtre.
pub fn scale_of(hwnd: HWND) -> f32 {
    // SAFETY: renvoie 0 pour un HWND invalide.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}

pub fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    // SAFETY: structure de sortie valide.
    unsafe { GetClientRect(hwnd, &mut rect) };
    (rect.right, rect.bottom)
}

/// Coordonnées signées d'un message souris.
pub fn point(lparam: LPARAM) -> (i32, i32) {
    (lparam as i16 as i32, (lparam >> 16) as i16 as i32)
}

/// Position de la souris à l'écran.
pub fn cursor() -> (i32, i32) {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: structure de sortie valide.
    unsafe { GetCursorPos(&mut at) };
    (at.x, at.y)
}

pub fn key_down(key: u16) -> bool {
    // SAFETY: lecture de l'état clavier du thread.
    unsafe { GetKeyState(key as i32) < 0 }
}

pub fn mods() -> Mods {
    Mods {
        ctrl: key_down(VK_CONTROL),
        shift: key_down(VK_SHIFT),
        alt: key_down(VK_MENU),
    }
}

/// Code de touche d'une lettre reçue par `WM_SYSCHAR`.
pub fn char_key(wparam: WPARAM) -> u16 {
    u8::try_from(wparam).map_or(0, |c| c.to_ascii_uppercase().into())
}

/// Thème « applications » choisi dans les paramètres Windows.
pub fn system_dark() -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("AppsUseLightTheme");
    let (mut value, mut size) = (1u32, size_of::<u32>() as u32);
    // SAFETY: chaînes terminées par zéro, tampon de 4 octets annoncé comme tel.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    status == 0 && value == 0
}

/// Windows est-il affiché en français ? Demandé une seule fois : il faut fermer la session pour
/// changer sa langue.
pub fn french() -> bool {
    static FRENCH: OnceLock<bool> = OnceLock::new();
    *FRENCH.get_or_init(|| {
        // Les essais choisissent la langue sans toucher à celle de Windows.
        #[cfg(debug_assertions)]
        if let Ok(tag) = std::env::var("AERO_SETUP_LANG") {
            return tag == "fr";
        }
        // SAFETY: simple lecture de la langue d'affichage de Windows.
        speaks(unsafe { GetUserDefaultUILanguage() })
    })
}

/// Pays choisi dans Windows, « FR ». Vide si Windows n'en annonce aucun.
pub fn country() -> String {
    let mut name = [0u16; 16];
    // SAFETY: Windows écrit au plus la longueur annoncée, zéro final compris, et rend ce qu'il a écrit.
    let len = unsafe { GetUserDefaultGeoName(name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..len.max(1) as usize - 1])
}

/// Langues choisies dans Windows, dans l'ordre, telles que CEF les attend : « fr-FR,en-GB ».
/// Vide si Windows n'en annonce aucune.
pub fn languages() -> String {
    let key = wide(r"Control Panel\International\User Profile");
    let name = wide("Languages");
    let mut list = [0u16; 512];
    let mut size = size_of_val(&list) as u32;
    // SAFETY: chaînes terminées par zéro, taille du tampon annoncée en octets.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_MULTI_SZ,
            ptr::null_mut(),
            list.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return String::new();
    }
    // Une valeur par langue, séparées par zéro.
    let tag = |t: &&str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let list = String::from_utf16_lossy(&list);
    list.split('\0').filter(tag).collect::<Vec<_>>().join(",")
}

/// Paramètre d'accessibilité Windows « Effets d'animation ».
pub fn animations_enabled() -> bool {
    // Les essais regardent le mouvement réduit sans toucher au réglage de Windows.
    #[cfg(debug_assertions)]
    if std::env::var_os("AERO_STILL").is_some() {
        return false;
    }
    let mut enabled = 1i32;
    // SAFETY: SPI_GETCLIENTAREAANIMATION écrit un BOOL.
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0) };
    enabled != 0
}

/// Paramètre d'accessibilité Windows « Thèmes de contraste ».
pub fn contrast_theme() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut state = HIGHCONTRASTW {
        cbSize: size,
        ..Default::default()
    };
    // SAFETY: `cbSize` renseigné ; un échec laisse zéro.
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, (&raw mut state).cast(), 0) };
    state.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Avance de l'heure locale sur l'heure universelle, en secondes.
pub fn utc_offset() -> i64 {
    let mut zone = TIME_ZONE_INFORMATION::default();
    // SAFETY: structure de sortie valide.
    let season = unsafe { GetTimeZoneInformation(&mut zone) };
    // 2 : `TIME_ZONE_ID_DAYLIGHT`, l'heure d'été.
    let extra = if season == 2 {
        zone.DaylightBias
    } else {
        zone.StandardBias
    };
    -60 * i64::from(zone.Bias + extra)
}

fn memory() -> MEMORYSTATUSEX {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `dwLength` renseigné ; un échec laisse zéro.
    unsafe { GlobalMemoryStatusEx(&mut status) };
    status
}

/// Mémoire vive de la machine, en Go arrondis.
pub fn memory_gb() -> usize {
    ((memory().ullTotalPhys + (1 << 29)) >> 30) as usize
}

/// Part de la mémoire vive déjà prise, en pour cent.
pub fn memory_load() -> u32 {
    memory().dwMemoryLoad
}

/// `(écran entier, zone de travail)` du moniteur où se trouve une fenêtre.
pub fn monitor_rects(hwnd: HWND) -> (RECT, RECT) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: fenêtre vivante, `cbSize` renseigné.
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info);
    }
    (info.rcMonitor, info.rcWork)
}

//! Champ d'édition natif de la barre d'adresse.
//!
//! Au repos l'adresse est dessinée par la coque ; pendant la saisie, un contrôle `EDIT` sans
//! bordure prend sa place : sélection, IME, presse-papiers et lecteurs d'écran sont ceux de
//! Windows.

use std::cell::Cell;
use std::ptr;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DeleteObject,
    FF_DONTCARE, FW_NORMAL, HFONT, OUT_DEFAULT_PRECIS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    EM_GETSEL, EM_LIMITTEXT, EM_REPLACESEL, EM_SETCUEBANNER, EM_SETMARGINS, EM_SETSEL,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, VK_BACK, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::util::{REPEAT, char_key, mods, point, wide};
use super::win32;
use crate::app::controller;
use crate::app::shortcuts::shortcut;
use crate::ui::layout::{Hit, Rect};

/// Longueur maximale acceptée, au-delà de toute URL réelle.
const MAX_LENGTH: usize = 8192;

/// Procédure d'origine de la classe `EDIT`.
static ORIGINAL: AtomicIsize = AtomicIsize::new(0);

pub struct Address {
    pub hwnd: HWND,
    font: Cell<HFONT>,
    /// Un texte est posé par le programme : `EN_CHANGE` n'est pas une frappe.
    quiet: Cell<bool>,
}

impl Address {
    pub fn new(parent: HWND) -> Option<Self> {
        let class = wide("EDIT");
        // SAFETY: classe système ; le contrôle est détruit avec sa fenêtre parente.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                WS_CHILD | WS_CLIPSIBLINGS | ES_AUTOHSCROLL as u32,
                0,
                0,
                0,
                0,
                parent,
                ptr::null_mut(),
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        // SAFETY: sous-classement standard sur le thread propriétaire du contrôle.
        unsafe {
            let previous = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, edit_proc as *const () as isize);
            ORIGINAL.store(previous, Ordering::Relaxed);
            SendMessageW(hwnd, EM_LIMITTEXT, MAX_LENGTH, 0);
        }
        Some(Self {
            hwnd,
            font: Cell::new(ptr::null_mut()),
            quiet: Cell::new(false),
        })
    }

    pub fn set_scale(&self, scale: f32) {
        let face = wide("Segoe UI Variable Text");
        // SAFETY: l'ancienne police n'est libérée qu'une fois remplacée dans le contrôle.
        unsafe {
            let font = CreateFontW(
                -(16.0 * scale).round() as i32,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                // Même lissage en niveaux de gris que le texte dessiné par Direct2D.
                ANTIALIASED_QUALITY as u32,
                FF_DONTCARE as u32,
                face.as_ptr(),
            );
            if font.is_null() {
                return;
            }
            SendMessageW(self.hwnd, WM_SETFONT, font as WPARAM, 0);
            SendMessageW(
                self.hwnd,
                EM_SETMARGINS,
                (EC_LEFTMARGIN | EC_RIGHTMARGIN) as WPARAM,
                // Le bord du champ passe sous celui de la barre de commande (`Row::Field`).
                (0x0001_0001 * (2.0 * scale).ceil() as u32) as LPARAM,
            );
            let old = self.font.replace(font);
            if !old.is_null() {
                DeleteObject(old);
            }
        }
    }

    /// Place le champ au-dessus de la page.
    pub fn place(&self, area: Rect, scale: f32) {
        let px = |v: f32| (v * scale).round() as i32;
        // SAFETY: contrôle vivant.
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOP,
                px(area.x),
                px(area.y),
                px(area.w).max(0),
                px(area.h),
                SWP_NOACTIVATE,
            );
        }
    }

    /// Affiche le champ et lui donne le clavier, texte entièrement sélectionné.
    pub fn open(&self) {
        // SAFETY: contrôle vivant, thread UI.
        unsafe {
            ShowWindow(self.hwnd, SW_SHOW);
            SetFocus(self.hwnd);
        }
        self.select_all();
    }

    pub fn hide(&self) {
        // SAFETY: contrôle vivant, thread UI.
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    pub fn select_all(&self) {
        // SAFETY: message standard d'un contrôle EDIT.
        unsafe { SendMessageW(self.hwnd, EM_SETSEL, 0, -1) };
    }

    pub fn set_text(&self, text: &str) {
        let text = wide(text);
        self.quiet.set(true);
        // SAFETY: chaîne terminée par zéro.
        unsafe { SetWindowTextW(self.hwnd, text.as_ptr()) };
        self.quiet.set(false);
    }

    /// Texte pâle d'un champ vide.
    pub fn set_hint(&self, text: &str) {
        let text = wide(text);
        // SAFETY: chaîne terminée par zéro, copiée par le contrôle.
        unsafe { SendMessageW(self.hwnd, EM_SETCUEBANNER, 1, text.as_ptr() as LPARAM) };
    }

    pub fn is_quiet(&self) -> bool {
        self.quiet.get()
    }

    pub fn text(&self) -> String {
        text_of(self.hwnd)
    }

    pub fn is_empty(&self) -> bool {
        // SAFETY: contrôle vivant.
        unsafe { GetWindowTextLengthW(self.hwnd) == 0 }
    }
}

impl Drop for Address {
    fn drop(&mut self) {
        let font = self.font.replace(ptr::null_mut());
        if !font.is_null() {
            // SAFETY: police créée par `set_scale` ; la fenêtre est déjà détruite.
            unsafe { DeleteObject(font) };
        }
    }
}

fn text_of(hwnd: HWND) -> String {
    // SAFETY: tampon dimensionné d'après la longueur annoncée, zéro final compris.
    unsafe {
        let mut buffer = vec![0u16; GetWindowTextLengthW(hwnd) as usize + 1];
        let length = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..length as usize])
    }
}

/// `Ctrl+Retour arrière` : efface le mot qui précède le curseur.
fn delete_word(hwnd: HWND) {
    let (mut start, mut end) = (0u32, 0u32);
    // SAFETY: EM_GETSEL écrit deux DWORD.
    unsafe {
        SendMessageW(
            hwnd,
            EM_GETSEL,
            (&raw mut start) as WPARAM,
            (&raw mut end) as LPARAM,
        );
    }
    if start == end {
        let text: Vec<u16> = text_of(hwnd).encode_utf16().collect();
        start = word_start(&text, end as usize) as u32;
    }
    let empty = [0u16];
    // SAFETY: remplace la sélection par une chaîne vide, annulable avec Ctrl+Z.
    unsafe {
        SendMessageW(hwnd, EM_SETSEL, start as WPARAM, end as LPARAM);
        SendMessageW(hwnd, EM_REPLACESEL, 1, empty.as_ptr() as LPARAM);
    }
}

fn word_start(text: &[u16], end: usize) -> usize {
    let is_word = |c: &u16| char::from_u32(*c as u32).is_none_or(char::is_alphanumeric);
    let end = end.min(text.len());
    let trimmed = text[..end].iter().rposition(is_word).map_or(0, |i| i + 1);
    text[..trimmed]
        .iter()
        .rposition(|c| !is_word(c))
        .map_or(0, |i| i + 1)
}

unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: valeur renvoyée par SetWindowLongPtrW pour cette classe, ou procédure absente.
    let original: WNDPROC = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Relaxed)) };
    let default = || unsafe { CallWindowProcW(original, hwnd, msg, wparam, lparam) };
    let Some(app) = controller::app() else {
        return default();
    };
    match msg {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let (key, mods) = (wparam as u16, mods());
            match key {
                VK_RETURN => win32::submit(&app, mods.alt),
                VK_ESCAPE => win32::focus_page(&app),
                VK_UP | VK_DOWN => win32::step_suggestion(&app, key == VK_UP),
                VK_TAB if !mods.ctrl => win32::leave(&app, Some(Hit::Address), mods.shift),
                VK_BACK if mods.ctrl => delete_word(hwnd),
                0x41 if mods.ctrl && !mods.alt => app.window.address.select_all(),
                _ if win32::key(&app, key, mods, lparam & REPEAT != 0) => {}
                _ => return default(),
            }
            0
        }
        // Caractères des touches déjà traitées ci-dessus : EDIT émettrait un bip.
        WM_CHAR if matches!(wparam, 0x01 | 0x09 | 0x0A | 0x0D | 0x1B | 0x7F) => 0,
        WM_SYSCHAR
            if matches!(wparam, 0x0D | 0x20) || shortcut(char_key(wparam), mods()).is_some() =>
        {
            0
        }
        WM_CONTEXTMENU => {
            win32::field_menu(&app, hwnd, point(lparam));
            0
        }
        WM_KILLFOCUS => {
            let result = default();
            win32::address_blurred(&app, wparam as HWND);
            result
        }
        _ => default(),
    }
}

#[cfg(test)]
mod tests {
    use super::word_start;

    #[test]
    fn deletes_one_word_of_an_address() {
        let at = |text: &str| {
            let units: Vec<u16> = text.encode_utf16().collect();
            String::from_utf16_lossy(&units[..word_start(&units, units.len())])
        };
        assert_eq!(at("https://exemple.fr/une-page"), "https://exemple.fr/une-");
        assert_eq!(at("https://exemple.fr/"), "https://exemple.");
        assert_eq!(at("météo paris"), "météo ");
        assert_eq!(at("mot"), "");
        assert_eq!(at(""), "");
    }
}

//! Texte du presse-papiers de Windows.

use std::ptr;

use windows_sys::Win32::Foundation::{GlobalFree, HWND};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};

use super::util::wide;

/// `CF_UNICODETEXT`.
const TEXT: u32 = 13;
/// Au-delà, ce n'est ni une adresse ni une recherche.
const MAX_UNITS: usize = 8192;

pub fn has_text() -> bool {
    // SAFETY: simple lecture d'état.
    unsafe { IsClipboardFormatAvailable(TEXT) != 0 }
}

/// Début du texte copié, sur une seule ligne.
pub fn read(owner: HWND) -> Option<String> {
    // SAFETY: le bloc appartient au presse-papiers, ouvert pendant toute la lecture ; celle-ci
    // ne dépasse ni sa taille ni le zéro final.
    let units = unsafe {
        if OpenClipboard(owner) == 0 {
            return None;
        }
        let block = GetClipboardData(TEXT);
        let start = if block.is_null() {
            ptr::null()
        } else {
            GlobalLock(block).cast::<u16>()
        };
        let units = (!start.is_null()).then(|| {
            let length = (GlobalSize(block) / 2).min(MAX_UNITS);
            let text = std::slice::from_raw_parts(start, length);
            let end = text.iter().position(|&unit| unit == 0);
            let text = text[..end.unwrap_or(length)].to_vec();
            GlobalUnlock(block);
            text
        });
        CloseClipboard();
        units?
    };
    let text = String::from_utf16_lossy(&units);
    let words: Vec<&str> = text.split_whitespace().collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// Faux si une autre application tient le presse-papiers.
pub fn write(owner: HWND, text: &str) -> bool {
    let units = wide(text);
    // SAFETY: le bloc a la taille copiée ; il passe à Windows, ou est libéré en cas d'échec.
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        let target = if block.is_null() {
            ptr::null_mut()
        } else {
            GlobalLock(block).cast::<u16>()
        };
        if target.is_null() {
            return false;
        }
        ptr::copy_nonoverlapping(units.as_ptr(), target, units.len());
        GlobalUnlock(block);
        let mut given = false;
        if OpenClipboard(owner) != 0 {
            EmptyClipboard();
            given = !SetClipboardData(TEXT, block).is_null();
            CloseClipboard();
        }
        if !given {
            GlobalFree(block);
        }
        given
    }
}

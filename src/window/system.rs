//! AERO vu par Windows : son inscription parmi les navigateurs, et celui qui ouvre les liens.
//!
//! Tout est écrit pour le seul compte de l'utilisateur, sans droits d'administrateur. Windows
//! réserve à l'utilisateur le choix de son navigateur : AERO ouvre seulement le bon réglage.

use std::path::Path;
use std::ptr;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, ReleaseDC,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_DWORD, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW,
    RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::Shell::{
    ASSOCF_NONE, ASSOCSTR_PROGID, AssocQueryStringW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
    SHChangeNotify, SHDefExtractIconW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, SW_SHOWNORMAL};

use super::util::wide;
use crate::lang::tr;

/// Côté des icônes de programmes, en pixels : net sur un écran à 150 %.
const ICON: i32 = 48;

/// Icône d'un programme inscrit auprès de Windows (`chrome.exe`), au format `.ico`.
pub fn program_icon(program: &str) -> Option<Vec<u8>> {
    let key = wide(&format!(
        r"Software\Microsoft\Windows\CurrentVersion\App Paths\{program}"
    ));
    let path = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .find_map(|hive| {
            let mut path = [0u16; 1024];
            let mut size = size_of_val(&path) as u32;
            // SAFETY: tampon et taille en octets concordent ; `RegGetValueW` termine le texte par zéro.
            let status = unsafe {
                RegGetValueW(
                    hive,
                    key.as_ptr(),
                    ptr::null(),
                    RRF_RT_REG_SZ,
                    ptr::null_mut(),
                    path.as_mut_ptr().cast(),
                    &mut size,
                )
            };
            (status == 0).then_some(path)
        })?;
    let mut icon = ptr::null_mut();
    // SAFETY: chemin terminé par zéro ; l'icône rendue est détruite plus bas.
    let status =
        unsafe { SHDefExtractIconW(path.as_ptr(), 0, 0, &mut icon, ptr::null_mut(), ICON as u32) };
    if status != 0 || icon.is_null() {
        return None;
    }
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: ICON,
        biHeight: ICON,
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    };
    let mut info = BITMAPINFO {
        bmiHeader: header,
        ..Default::default()
    };
    let mut pixels = vec![0u8; (ICON * ICON * 4) as usize];
    // SAFETY: le tampon a la taille d'une image de 32 bits par pixel ; tout objet GDI obtenu est rendu.
    let rows = unsafe {
        let mut parts = std::mem::zeroed();
        let known = GetIconInfo(icon, &mut parts) != 0;
        DestroyIcon(icon);
        if !known {
            return None;
        }
        let screen = GetDC(ptr::null_mut());
        let rows = GetDIBits(
            screen,
            parts.hbmColor,
            0,
            ICON as u32,
            pixels.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(ptr::null_mut(), screen);
        DeleteObject(parts.hbmColor);
        DeleteObject(parts.hbmMask);
        rows
    };
    (rows == ICON).then(|| ico(&pixels))
}

/// Fichier `.ico` d'une seule image : son entête, celui d'une image deux fois plus haute, les
/// pixels, puis un masque vide, car la transparence est dans les pixels.
fn ico(pixels: &[u8]) -> Vec<u8> {
    let mask = (ICON as usize).div_ceil(32) * 4 * ICON as usize;
    let mut out = vec![0, 0, 1, 0, 1, 0, ICON as u8, ICON as u8, 0, 0, 1, 0, 32, 0];
    out.extend((40 + pixels.len() as u32 + mask as u32).to_le_bytes());
    out.extend(22u32.to_le_bytes());
    out.extend(
        [40, ICON as u32, 2 * ICON as u32, 32 << 16 | 1]
            .map(u32::to_le_bytes)
            .concat(),
    );
    out.extend([0; 24]);
    out.extend(pixels);
    out.resize(out.len() + mask, 0);
    out
}

/// Type de document qu'AERO déclare à Windows.
const PROGID: &str = "AEROHTML";
const CLASS: &str = r"Software\Classes\AEROHTML";
const CLIENT: &str = r"Software\Clients\StartMenuInternet\AERO";
const REGISTERED: &str = r"Software\RegisteredApplications";
const FILES: [&str; 5] = [".htm", ".html", ".xhtml", ".svg", ".pdf"];

/// AERO se propose à Windows pour ouvrir ce fichier.
#[allow(dead_code)] // Navigateur seul.
pub fn opens(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    FILES.iter().any(|kind| path.ends_with(kind))
}

/// Écrit un texte dans le registre de l'utilisateur. Faux en cas de refus.
pub fn write(key: &str, name: &str, value: &str) -> bool {
    let (key, name, value) = (wide(key), wide(name), wide(value));
    let size = size_of_val(&value[..]) as u32;
    // SAFETY: chaînes terminées par zéro, taille de la valeur annoncée en octets.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            value.as_ptr().cast(),
            size,
        )
    };
    status == 0
}

#[allow(dead_code)] // Installateur.
pub fn write_number(key: &str, name: &str, value: u32) -> bool {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: chaînes terminées par zéro, valeur de quatre octets annoncée comme telle.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_DWORD,
            (&raw const value).cast(),
            4,
        )
    };
    status == 0
}

/// Efface une clé d'AERO et tout ce qu'elle contient.
#[allow(dead_code)] // Installateur.
pub fn forget(key: &str) {
    let key = wide(key);
    // SAFETY: chaîne terminée par zéro.
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) };
}

fn changed() {
    // SAFETY: cet événement ne prend aucun argument.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            ptr::null(),
            ptr::null(),
        )
    };
}

/// Déclare cet exécutable comme navigateur. Faux si Windows a refusé une écriture.
pub fn register(exe: &Path) -> bool {
    let exe = exe.display();
    let icon = format!("{exe},0");
    let abilities = format!(r"{CLIENT}\Capabilities");
    // `--single-argument` : la suite est une seule adresse, quoi qu'elle contienne. Un lien piégé
    // ne peut donc pas ajouter d'option à la ligne de commande.
    let open = format!("\"{exe}\" --single-argument %1");
    let mut done = [
        write(CLASS, "", tr("AERO Document")),
        write(&format!(r"{CLASS}\DefaultIcon"), "", &icon),
        write(&format!(r"{CLASS}\shell\open\command"), "", &open),
        write(CLIENT, "", "AERO"),
        write(&format!(r"{CLIENT}\DefaultIcon"), "", &icon),
        write(
            &format!(r"{CLIENT}\shell\open\command"),
            "",
            &format!("\"{exe}\""),
        ),
        write(&abilities, "ApplicationName", "AERO"),
        write(
            &abilities,
            "ApplicationDescription",
            tr("A fast, calm browser for Windows."),
        ),
        write(&abilities, "ApplicationIcon", &icon),
        write(REGISTERED, "AERO", &abilities),
    ]
    .iter()
    .all(|ok| *ok);
    for scheme in ["http", "https"] {
        done &= write(&format!(r"{abilities}\URLAssociations"), scheme, PROGID);
    }
    for kind in FILES {
        done &= write(&format!(r"{abilities}\FileAssociations"), kind, PROGID);
    }
    changed();
    done
}

#[allow(dead_code)] // Installateur.
pub fn unregister() {
    forget(CLIENT);
    forget(CLASS);
    let (key, name) = (wide(REGISTERED), wide("AERO"));
    // SAFETY: chaînes terminées par zéro ; la clé appartient aussi à d'autres programmes.
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
    changed();
}

/// Vrai si Windows ouvre les liens avec AERO.
pub fn is_default() -> bool {
    let scheme = wide("https");
    let mut found = [0u16; 128];
    let mut size = found.len() as u32;
    // SAFETY: chaîne terminée par zéro, taille du tampon annoncée en caractères.
    let status = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_PROGID,
            scheme.as_ptr(),
            ptr::null(),
            found.as_mut_ptr(),
            &mut size,
        )
    };
    let text = String::from_utf16_lossy(&found);
    status == 0 && text.split('\0').next() == Some(PROGID)
}

/// Ouvre la page de Windows qui choisit le navigateur, sur AERO. Faux si elle ne s'ouvre pas.
pub fn choose_default(hwnd: HWND) -> bool {
    let listed = std::env::current_exe().is_ok_and(|exe| register(&exe));
    let page = wide("ms-settings:defaultapps?registeredAppUser=AERO");
    // SAFETY: chaîne constante terminée par zéro.
    let opened = unsafe {
        ShellExecuteW(
            hwnd,
            ptr::null(),
            page.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    listed && opened as usize > 32
}

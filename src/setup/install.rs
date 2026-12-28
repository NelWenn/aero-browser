//! Pose et retrait d'AERO : dossier, raccourcis, registre. Tout reste dans le compte de
//! l'utilisateur, aucun droit d'administrateur n'est demandé.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
};
use windows::core::{HSTRING, Interface};

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};

use super::pack::{Pack, stub_size};
use crate::settings::{default_local_data_dir, trial};
use crate::update::REPO;
use crate::update::fetch::SETUP;
use crate::window::system;

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\AERO";
const EXE: &str = "AERO.exe";
/// Ce qu'AERO écrit dans son dossier de données. Le reste ne lui appartient pas.
const DATA: [&str; 17] = [
    "profile",
    "private",
    "erase",
    "exceptions.txt",
    "shield.dat",
    "logs",
    "update",
    "shell.conf",
    "session.txt",
    "history.txt",
    "bookmarks.txt",
    "home.json",
    "icons.bin",
    "passwords.dat",
    "ai.dat",
    "calendars.dat",
    "calendars.old",
];

/// Dossier d'installation. Le dossier de données est à côté : une mise à jour n'y touche pas.
pub fn folder() -> PathBuf {
    let local = default_local_data_dir();
    local.with_file_name("Programs").join("AERO")
}

pub fn exe() -> PathBuf {
    folder().join(EXE)
}

/// AERO tourne : Windows refuse d'écrire dans un programme ouvert.
pub fn in_use() -> bool {
    let exe = exe();
    exe.exists() && OpenOptions::new().write(true).open(exe).is_err()
}

/// Ce processus est l'AERO installé, pas une copie compilée ailleurs.
pub fn runs_from_here(pid: u32) -> bool {
    let mut path = [0_u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: poignée fermée après la lecture ; tampon et longueur valides.
    let read = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        let read = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length);
        CloseHandle(process);
        read
    };
    let path = String::from_utf16_lossy(&path[..length as usize]);
    read != 0 && path.eq_ignore_ascii_case(&exe().display().to_string())
}

/// Essais : le registre de l'utilisateur est remplacé par une clé à part.
#[cfg(debug_assertions)]
pub fn use_test_registry() {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, RegCreateKeyW, RegOverridePredefKey,
    };
    let Ok(key) = std::env::var("AERO_SETUP_HIVE") else {
        return;
    };
    let key = crate::window::util::wide(&key);
    let mut hive = std::ptr::null_mut();
    // SAFETY: clé créée puis donnée à Windows pour la vie du programme.
    unsafe {
        RegCreateKeyW(HKEY_CURRENT_USER, key.as_ptr(), &mut hive);
        RegOverridePredefKey(HKEY_CURRENT_USER, hive);
    }
}

/// Laisse à AERO le temps de finir de se fermer.
pub fn wait_until_free(seconds: u32) -> bool {
    for _ in 0..seconds * 5 {
        if !in_use() {
            return true;
        }
        thread::sleep(Duration::from_millis(200));
    }
    !in_use()
}

/// Renomme en insistant : un antivirus garde parfois un fichier neuf ouvert un instant.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut last = Ok(());
    for _ in 0..25 {
        last = fs::rename(from, to);
        if last.is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
    last
}

fn clear(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Installe ou remplace AERO. La version en place reste entière tant que la nouvelle n'est pas
/// complète, et revient si l'échange échoue.
pub fn install(pack: Pack, desktop: bool, each: impl Fn(f32)) -> io::Result<()> {
    let folder = folder();
    let (new, old) = (folder.with_extension("new"), folder.with_extension("old"));
    clear(&new)?;
    fs::create_dir_all(&new)?;
    let size = pack.size();
    // Les raccourcis et le registre valent les derniers centièmes.
    let placed = pack
        .extract(&new, |part| each(part * 0.98))
        .and_then(|()| keep_setup(&new.join(SETUP)));
    if let Err(error) = placed {
        let _ = clear(&new);
        return Err(error);
    }
    clear(&old)?;
    let replaces = folder.exists();
    if replaces {
        rename(&folder, &old)?;
    }
    if let Err(error) = rename(&new, &folder) {
        if replaces {
            rename(&old, &folder)?;
        }
        return Err(error);
    }
    let _ = clear(&old);
    if trial().is_none() {
        declare(size);
        shortcuts(desktop);
    }
    each(1.0);
    Ok(())
}

/// Copie du programme seul : il servira aux mises à jour et à la désinstallation.
fn keep_setup(to: &Path) -> io::Result<()> {
    let own = std::env::current_exe()?;
    let size = stub_size(&own)?;
    io::copy(&mut File::open(own)?.take(size), &mut File::create(to)?)?;
    Ok(())
}

/// Inscrit AERO parmi les programmes et les navigateurs de Windows.
fn declare(size: u64) {
    let (folder, exe) = (folder(), exe());
    let setup = folder.join(SETUP);
    let text = |name: &str, value: &str| system::write(UNINSTALL, name, value);
    let site = format!("https://github.com/{REPO}");
    text("DisplayName", "AERO");
    text("DisplayVersion", env!("CARGO_PKG_VERSION"));
    text("Publisher", "NelWenn");
    text("DisplayIcon", &format!("{},0", exe.display()));
    text("InstallLocation", &folder.display().to_string());
    text(
        "UninstallString",
        &format!("\"{}\" --uninstall", setup.display()),
    );
    text("URLInfoAbout", &site);
    text("HelpLink", &format!("{site}/issues"));
    for (name, value) in [
        ("NoModify", 1),
        ("NoRepair", 1),
        ("EstimatedSize", (size / 1024) as u32),
    ] {
        system::write_number(UNINSTALL, name, value);
    }
    system::register(&exe);
}

/// Raccourci du menu Démarrer, et celui du bureau s'il est demandé.
fn shortcuts(desktop: bool) {
    let places = [start_menu(), desktop.then(desktop_folder).flatten()];
    for place in places.into_iter().flatten() {
        let _ = fs::create_dir_all(&place);
        // Sans raccourci, AERO reste installé et joignable : ce n'est pas un échec.
        let _ = shortcut(&place.join("AERO.lnk"));
    }
}

fn start_menu() -> Option<PathBuf> {
    let roaming = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(roaming).join(r"Microsoft\Windows\Start Menu\Programs"))
}

fn desktop_folder() -> Option<PathBuf> {
    // SAFETY: Windows alloue la chaîne ; elle est copiée, puis rendue.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let copy = path.to_string().ok();
        CoTaskMemFree(Some(path.as_ptr().cast()));
        copy.map(PathBuf::from)
    }
}

fn shortcut(at: &Path) -> windows::core::Result<()> {
    let exe = exe();
    // SAFETY: COM est ouvert sur ce thread ; les chaînes vivent pendant chaque appel.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe.as_path()))?;
        link.SetWorkingDirectory(&HSTRING::from(folder().as_path()))?;
        link.SetIconLocation(&HSTRING::from(exe.as_path()), 0)?;
        link.SetDescription(&HSTRING::from(super::say(
            "A fast, calm browser for Windows",
            "Un navigateur rapide et calme pour Windows",
        )))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}

/// Retire AERO de l'ordinateur. `data` : efface aussi le profil, les favoris et les mots de passe.
pub fn remove(data: bool) -> io::Result<()> {
    clear(&folder())?;
    if trial().is_none() {
        for place in [start_menu(), desktop_folder()].into_iter().flatten() {
            let link = place.join("AERO.lnk");
            if leads_to_us(&link) {
                let _ = fs::remove_file(link);
            }
        }
        system::unregister();
        system::forget(UNINSTALL);
    }
    if data {
        let folder = default_local_data_dir();
        // Et l'écriture en cours de chacun, qu'un arrêt brutal a pu laisser.
        let parts = DATA.map(|name| folder.join(name).with_extension("tmp"));
        for path in DATA.map(|name| folder.join(name)).into_iter().chain(parts) {
            if path.is_dir() {
                clear(&path)?;
            } else if path.exists() {
                fs::remove_file(path)?;
            }
        }
        // Reste en place s'il contient autre chose.
        let _ = fs::remove_dir(folder);
    }
    Ok(())
}

/// Un raccourci nommé AERO peut mener ailleurs, à une copie compilée par exemple.
fn leads_to_us(link: &Path) -> bool {
    // Le chemin y est écrit en clair, en UTF-16 ou en ANSI selon le champ.
    let Ok(bytes) = fs::read(link) else {
        return false;
    };
    let target = exe().display().to_string();
    let wide: Vec<u8> = target.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let holds = |part: &[u8]| bytes.windows(part.len()).any(|found| found == part);
    holds(&wide) || holds(target.as_bytes())
}

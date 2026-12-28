//! Téléchargements : où les écrire, et de quoi les suspendre, les reprendre ou les annuler.
//!
//! CEF fait le transfert ; le modèle garde la liste. Ce module relie les deux.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr;

use cef::*;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::app::controller::{self, App as Shell};
use crate::app::files::{free_name, safe_name};
use crate::app::state::{Command, Download, Event, Fetch, Handling, TabId};
use crate::log_info;
use crate::navigation::file_url;
use crate::window::util::{now, wide};
use crate::window::{system, win32};

/// Une page peut en lancer en boucle : au-delà, les suivants sont refusés.
const MAX_RUNNING: usize = 20;
/// CEF annonce chaque bloc reçu ; l'interface n'en suit que quelques-uns par seconde (ms).
const REFRESH: f64 = 250.0;

struct Known {
    id: u32,
    /// Navigateur qui l'a lancé.
    key: u32,
    /// Emplacement prévu, jusqu'à ce que CEF donne le vrai.
    path: String,
    callback: Option<DownloadItemCallback>,
    /// Dernier état transmis au modèle, et son instant.
    told: Option<(Fetch, f64)>,
}

#[derive(Default)]
pub struct Downloads(RefCell<Vec<Known>>);

/// Dossier Téléchargements de Windows, que l'utilisateur a pu déplacer.
pub fn folder() -> PathBuf {
    let mut raw = ptr::null_mut();
    // SAFETY: Windows alloue la chaîne, terminée par zéro ; elle est libérée après copie.
    let found = unsafe {
        let known = SHGetKnownFolderPath(&FOLDERID_Downloads, 0, ptr::null_mut(), &mut raw) >= 0;
        let text = (known && !raw.is_null()).then(|| {
            let length = (0..).take_while(|&i| *raw.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(raw, length))
        });
        CoTaskMemFree(raw.cast());
        text
    };
    found.map_or_else(std::env::temp_dir, PathBuf::from)
}

impl Downloads {
    /// Ce navigateur a-t-il un transfert en cours ? CEF ne dit plus rien d'un transfert dont le
    /// navigateur est détruit.
    pub fn busy(&self, key: u32) -> bool {
        self.0.borrow().iter().any(|k| k.key == key)
    }

    /// Une page peut-elle en lancer un de plus ?
    pub fn allowed(&self, app: &Shell) -> bool {
        let state = app.state.borrow();
        state.downloads.iter().filter(|d| d.active()).count() < MAX_RUNNING
    }

    /// Choisit l'emplacement d'un fichier, sans jamais en remplacer un autre.
    pub fn begin(
        &self,
        app: &Shell,
        (key, id): (u32, u32),
        suggested: &str,
        callback: &BeforeDownloadCallback,
    ) {
        let folder = folder();
        let (path, ask) = {
            let state = app.state.borrow();
            let known = self.0.borrow();
            let taken = |name: &str| {
                let path = folder.join(name);
                let text = path.to_string_lossy();
                // Un transfert en cours n'a pas encore créé son fichier définitif.
                path.exists()
                    || known.iter().any(|k| k.path == text)
                    || (state.downloads.iter()).any(|d| d.active() && d.path == text)
            };
            let name = free_name(&safe_name(suggested), taken);
            let path = folder.join(name).to_string_lossy().into_owned();
            (path, state.options.ask)
        };
        log_info!("download_start", ask = ask);
        self.0.borrow_mut().push(Known {
            id,
            key,
            path: path.clone(),
            callback: None,
            told: None,
        });
        callback.cont(Some(&CefString::from(path.as_str())), ask.into());
    }

    /// CEF annonce l'avancement d'un transfert.
    pub fn update(
        &self,
        app: &Shell,
        tab: Option<TabId>,
        item: &DownloadItem,
        callback: Option<&mut DownloadItemCallback>,
    ) {
        let id = item.id();
        let state = if item.is_complete() != 0 {
            Fetch::Done
        } else if item.is_canceled() != 0 {
            Fetch::Stopped
        } else if item.is_interrupted() != 0 {
            Fetch::Failed
        } else if item.is_paused() != 0 {
            Fetch::Paused
        } else {
            Fetch::Running
        };
        let over = !matches!(state, Fetch::Running | Fetch::Paused);
        let real = CefString::from(&item.full_path()).to_string();
        let path = {
            let mut known = self.0.borrow_mut();
            let Some(at) = known.iter().position(|k| k.id == id) else {
                return;
            };
            let entry = &mut known[at];
            entry.callback = callback.map(|c| c.clone());
            if !real.is_empty() {
                entry.path.clone_from(&real);
            } else if !over {
                // L'utilisateur choisit encore l'emplacement.
                return;
            }
            let recent = |(told, at): (Fetch, f64)| told == state && now() - at < REFRESH;
            if entry.told.is_some_and(recent) {
                return;
            }
            entry.told = Some((state, now()));
            if over {
                known.remove(at).path
            } else {
                entry.path.clone()
            }
        };
        if over {
            log_info!("download_end", state = format!("{state:?}"));
        }
        let count = |bytes: i64| u64::try_from(bytes).unwrap_or(0);
        app.post(Event::Download {
            tab,
            item: Download {
                id,
                url: CefString::from(&item.url()).to_string(),
                path,
                received: count(item.received_bytes()),
                total: count(item.total_bytes()),
                speed: count(item.current_speed()),
                state,
            },
        });
    }

    pub fn handle(&self, app: &Shell, id: u32, handling: Handling) {
        let state = app.state.borrow();
        let Some(item) = state.downloads.iter().find(|d| d.id == id).cloned() else {
            return;
        };
        drop(state);
        match handling {
            Handling::Open | Handling::Show if item.state != Fetch::Done => {}
            Handling::Open | Handling::Show if !Path::new(&item.path).exists() => {
                win32::toast(app, "This file was moved or deleted");
            }
            // Windows confierait ces fichiers à l'AERO normal, qui les noterait.
            Handling::Open if app.state.borrow().private && system::opens(&item.path) => {
                controller::command(Command::OpenInNewTab(file_url(&item.path)));
            }
            // Windows vérifie lui-même un programme venu d'Internet (marque `Zone.Identifier`).
            Handling::Open => shell_open(app, &item.path, None),
            Handling::Show => {
                shell_open(
                    app,
                    "explorer.exe",
                    Some(&format!("/select,\"{}\"", item.path)),
                );
            }
            Handling::Pause | Handling::Resume | Handling::Cancel => {
                let callback = {
                    let known = self.0.borrow();
                    let entry = known.iter().find(|k| k.id == id);
                    entry.and_then(|k| k.callback.clone())
                };
                match (callback, handling) {
                    (Some(c), Handling::Pause) => c.pause(),
                    (Some(c), Handling::Resume) => c.resume(),
                    (Some(c), _) => c.cancel(),
                    (None, _) => {}
                }
            }
        }
    }
}

fn shell_open(app: &Shell, file: &str, arguments: Option<&str>) {
    let (file, arguments) = (wide(file), arguments.map(wide));
    let arguments = arguments.as_ref().map_or(ptr::null(), |a| a.as_ptr());
    // SAFETY: chaînes terminées par zéro, vivantes pendant l'appel.
    let result = unsafe {
        ShellExecuteW(
            app.window.hwnd,
            ptr::null(),
            file.as_ptr(),
            arguments,
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Au-delà de 32, l'ouverture a réussi.
    if result as usize <= 32 {
        win32::toast(app, "Windows couldn’t open this file");
    }
}

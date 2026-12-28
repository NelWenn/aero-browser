//! Gardien des mots de passe : relie le coffre (`vault`), Windows Hello, les pages et les menus
//! (ADR-029).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::controller::{self, App};
use super::state::{Command, Event, Options, TabId};
use crate::engine::{downloads, forms};
use crate::lang::tr;
use crate::ui::menu;
use crate::vault::{
    Act, DRAFT, Field, Form, Overview, Put, Report, Secret, Vault, csv, host, seal,
};
use crate::vault::{strong, wipe};
use crate::window::util::now;
use crate::window::{clipboard, win32};
use crate::{log_info, log_warn};

/// À côté des préférences.
const FILE: &str = "passwords.dat";
/// Après un accord de Windows Hello, durée où il n'est pas redemandé (ms).
const GRACE: f64 = 120_000.0;
/// Un mot de passe copié quitte le presse-papiers après ce délai.
const CLIPBOARD: Duration = Duration::from_secs(45);
/// Âge maximal d'un export proposé tout seul.
const RECENT: Duration = Duration::from_secs(3600);

/// Proposition d'enregistrer un compte.
struct Offer {
    tab: TabId,
    site: String,
    user: String,
    password: Secret,
    /// Remplace un mot de passe déjà enregistré.
    change: bool,
    /// La connexion semble réussie.
    ready: bool,
}

/// Compte repris d'un export, déjà scellé.
type Sealed = (String, String, Vec<u8>);

#[derive(Default)]
pub struct Keeper {
    vault: RefCell<Vault>,
    /// Absent dans une démonstration : rien n'est écrit.
    path: Option<PathBuf>,
    /// Le fichier existe mais ne s'ouvre pas : il n'est jamais remplacé.
    locked: Cell<bool>,
    /// Windows Hello n'est pas configuré.
    open: Cell<bool>,
    /// Dernier accord de Windows Hello.
    passed: Cell<Option<f64>>,
    /// Ce qui attend cet accord.
    waiting: RefCell<Option<Box<dyn FnOnce(&App)>>>,
    field: RefCell<Option<(TabId, Field)>>,
    /// Nom tapé à la première étape d'une connexion en deux pages.
    names: RefCell<HashMap<TabId, (String, String)>>,
    offer: RefCell<Option<Offer>>,
    found: RefCell<Option<PathBuf>>,
    report: RefCell<Option<(Report, PathBuf)>>,
    conflicts: RefCell<Vec<Sealed>>,
    /// Mot de passe encore dans le presse-papiers.
    copied: Cell<Option<u32>>,
}

impl Keeper {
    pub fn load(folder: Option<&Path>) -> Self {
        let mut keeper = Self::default();
        let Some(path) = folder.map(|folder| folder.join(FILE)) else {
            return keeper;
        };
        match fs::read(&path) {
            Ok(bytes) => match seal::open_file(&bytes).and_then(|text| Vault::parse(&text)) {
                Some(vault) => keeper.vault = RefCell::new(vault),
                None => {
                    log_warn!("passwords_locked");
                    keeper.locked.set(true);
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => keeper.locked.set(true),
        }
        keeper.path = Some(path);
        keeper
    }

    pub fn overview(&self) -> Overview {
        let vault = self.vault.borrow();
        let row = |l: &crate::vault::Login| (l.id, l.site.clone(), l.user.clone());
        let name = |path: &PathBuf| Some(path.file_name()?.to_string_lossy().into_owned());
        Overview {
            logins: vault.logins.iter().map(row).collect(),
            never: vault.never.clone(),
            locked: self.locked.get(),
            open: self.open.get(),
            found: self.found.borrow().as_ref().and_then(name),
            report: self
                .report
                .borrow()
                .as_ref()
                .map(|(report, _)| report.clone()),
        }
    }

    /// Écrit le coffre. Un échec laisse l'ancien fichier intact.
    fn save(&self, app: &App) -> bool {
        let Some(path) = &self.path else { return true };
        let write = || -> io::Result<()> {
            let bytes = seal::seal_file(&self.vault.borrow().serialize())
                .ok_or(io::ErrorKind::PermissionDenied)?;
            let temp = path.with_extension("tmp");
            let mut file = File::create(&temp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, path)
        };
        let saved = !self.locked.get() && write().is_ok();
        if !saved {
            log_warn!("passwords_save_failed");
            win32::toast(app, "Your passwords couldn’t be saved");
        }
        saved
    }

    /// Mot de passe d'un compte, avec son site et son nom.
    fn reveal(&self, id: u32) -> Option<(String, String, Secret)> {
        let vault = self.vault.borrow();
        let login = vault.get(id)?;
        let password = seal::open(&login.site, &login.user, &login.sealed)?;
        Some((login.site.clone(), login.user.clone(), password))
    }

    fn put(&self, app: &App, site: &str, user: &str, password: &Secret) -> Option<Put> {
        let sealed = seal::seal(site, user, password)?;
        let put = self.vault.borrow_mut().put(site, user, sealed);
        self.save(app).then_some(put)
    }
}

/// Vérifie Windows Hello et cherche un export récent, sans faire attendre l'interface.
pub fn look_around(app: &App) {
    // ponytail: un export sur le Bureau ou ailleurs se choisit à la main.
    let folder = downloads::folder();
    app.work(
        move || (seal::hello_ready(), find_export(&folder)),
        |app, (ready, found)| {
            let keeper = &app.keeper;
            let before = (
                keeper.open.replace(!ready),
                keeper.found.replace(found.clone()),
            );
            if before != (!ready, found) {
                app.refresh_shown(None);
            }
        },
    );
}

/// Export de mots de passe le plus récent d'un dossier.
fn find_export(folder: &Path) -> Option<PathBuf> {
    let mut found = Vec::new();
    for file in fs::read_dir(folder).ok()?.flatten() {
        let path = file.path();
        let csv = (path.extension()).is_some_and(|e| e.eq_ignore_ascii_case("csv"));
        let Some(info) = csv.then(|| file.metadata().ok()).flatten() else {
            continue;
        };
        let Ok(at) = info.modified() else { continue };
        let recent = at.elapsed().is_ok_and(|age| age < RECENT);
        if recent && info.is_file() && info.len() <= csv::MAX_BYTES {
            found.push((at, path));
        }
    }
    found.sort();
    let passwords = |path: &PathBuf| read(path).is_some_and(|text| csv::recognised(text.text()));
    found
        .into_iter()
        .rev()
        .map(|(_, path)| path)
        .find(passwords)
}

fn read(path: &Path) -> Option<Secret> {
    if fs::metadata(path).ok()?.len() > csv::MAX_BYTES {
        return None;
    }
    match String::from_utf8(fs::read(path).ok()?) {
        Ok(text) => Some(Secret::from(text)),
        Err(error) => {
            wipe(&mut error.into_bytes());
            None
        }
    }
}

/// Exécute `then` après l'accord de Windows Hello, aussitôt s'il est récent ou non configuré.
/// `always` : le redemander quand même.
fn verified(app: &App, reason: &'static str, always: bool, then: impl FnOnce(&App) + 'static) {
    let keeper = &app.keeper;
    let recent = (keeper.passed.get()).is_some_and(|at| now() - at < GRACE);
    if keeper.open.get() || (recent && !always) {
        return then(app);
    }
    // Une seule demande à la fois : la suivante attend un nouveau clic.
    if keeper.waiting.borrow().is_some() {
        return;
    }
    *keeper.waiting.borrow_mut() = Some(Box::new(then));
    seal::verify(app.window.hwnd, tr(reason), |passed| {
        controller::deliver(move |app| {
            let then = app.keeper.waiting.borrow_mut().take();
            if let Some(then) = then.filter(|_| passed) {
                app.keeper.passed.set(Some(now()));
                then(app);
            }
        });
    });
}

// --- Pages web --------------------------------------------------------------------------

pub fn form(app: &App, tab: TabId, form: Form) {
    let keeper = &app.keeper;
    let shown = app.state.borrow().active_id() == Some(tab);
    match form {
        Form::Field(field) if shown => offer_logins(app, tab, field),
        Form::Field(_) => {}
        Form::Left => {
            if shown {
                leave_field(app);
            }
        }
        Form::Named { site, user } => {
            let mut names = keeper.names.borrow_mut();
            names.retain(|&tab, _| app.state.borrow().tab(tab).is_some());
            names.insert(tab, (site, user));
        }
        Form::Sent {
            site,
            user,
            password,
            sure,
        } => sent(app, (tab, sure), site, user, password),
        Form::Settled { asking } => {
            let mut offer = keeper.offer.borrow_mut();
            let Some(waiting) = offer.as_mut().filter(|o| o.tab == tab && !o.ready) else {
                return;
            };
            if asking {
                // La page redemande le mot de passe : il était sans doute faux.
                *offer = None;
            } else {
                waiting.ready = true;
                drop(offer);
                show(app);
            }
        }
    }
}

/// Propose sous le champ les comptes de ce site.
fn offer_logins(app: &App, tab: TabId, field: Field) {
    let logins: Vec<(u32, String)> = (app.keeper.vault.borrow().find(&field.site).iter())
        .map(|l| (l.id, l.user.clone()))
        .collect();
    // Un mot de passe créé dans une fenêtre privée se perdrait avec elle.
    let fresh = field.fresh && !app.state.borrow().private;
    if logins.is_empty() && !fresh {
        return;
    }
    let menu = menu::login_menu(host(&field.site), &logins, fresh);
    let at = field.at;
    *app.keeper.field.borrow_mut() = Some((tab, field));
    win32::show_login(app, menu, Some(at));
}

/// Le champ est quitté, ou la fenêtre a bougé : son menu se ferme.
pub fn leave_field(app: &App) {
    if app.keeper.field.borrow_mut().take().is_some() {
        win32::hide_login(app);
        show(app);
    }
}

/// Remplit le formulaire de `field`, si son onglet est toujours affiché.
fn fill(app: &App, (tab, field): &(TabId, Field), user: &str, password: &Secret, fresh: bool) {
    let shown = app.state.borrow().active_id() == Some(*tab);
    let browser = app.tabs.live(*tab).filter(|_| shown);
    let filled = browser.is_some_and(|b| forms::fill(&b, field, user, password, fresh));
    log_info!("password_filled", done = filled);
}

fn sent(app: &App, (tab, sure): (TabId, bool), site: String, mut user: String, password: Secret) {
    let keeper = &app.keeper;
    if app.state.borrow().private {
        return;
    }
    if let Some((from, name)) = keeper.names.borrow_mut().remove(&tab) {
        if user.is_empty() && from == site {
            user = name;
        }
    }
    let known: Vec<(u32, String, String, bool)> = {
        let vault = keeper.vault.borrow();
        let same = |l: &crate::vault::Login| {
            seal::open(&l.site, &l.user, &l.sealed).is_some_and(|known| known == password)
        };
        let found = vault.find(&site).into_iter();
        found
            .filter(|l| crate::vault::renews(&l.site, &site))
            .map(|l| (l.id, l.site.clone(), l.user.clone(), same(l)))
            .collect()
    };
    // Mot de passe créé par AERO : déjà enregistré, il ne lui manque que son nom.
    if let Some((id, ..)) = known.iter().find(|k| k.3 && k.2 == DRAFT) {
        if !user.is_empty() && keeper.put(app, &site, &user, &password).is_some() {
            keeper.vault.borrow_mut().remove(*id);
            keeper.save(app);
            win32::toast(app, "Password saved");
            app.refresh_shown(None);
        }
        return;
    }
    let mut others = known.iter().filter(|k| k.2 != DRAFT);
    let before = if user.is_empty() {
        // Un seul compte ici : c'est le sien.
        others.next().filter(|_| others.next().is_none())
    } else {
        others.find(|k| k.2 == user)
    };
    let wanted = app.state.borrow().options.passwords && !keeper.locked.get();
    let refused = keeper.vault.borrow().never.contains(&site);
    if before.is_some_and(|k| k.3) || !wanted || refused {
        return;
    }
    let (site, user, change) = match before {
        Some((_, site, user, _)) => (site.clone(), user.clone(), true),
        None => (site, user, false),
    };
    *keeper.offer.borrow_mut() = Some(Offer {
        tab,
        site,
        user,
        password,
        change,
        ready: sure,
    });
    show(app);
}

/// Montre la proposition en attente si son onglet est affiché, la cache sinon.
pub fn show(app: &App) {
    if app.keeper.field.borrow().is_some() {
        return;
    }
    let menu = {
        let mut offer = app.keeper.offer.borrow_mut();
        let state = app.state.borrow();
        if offer.as_ref().is_some_and(|o| state.tab(o.tab).is_none()) {
            *offer = None;
        }
        let shown = |o: &&Offer| o.ready && state.active_id() == Some(o.tab);
        (offer.as_ref().filter(shown)).map(|o| menu::save_menu(host(&o.site), &o.user, o.change))
    };
    match menu {
        Some(menu) => win32::show_login(app, menu, None),
        None => win32::hide_login(app),
    }
}

// --- Actions ----------------------------------------------------------------------------

pub fn run(app: &App, act: &Act) {
    let keeper = &app.keeper;
    match act {
        &Act::Show(id) => verified(app, "Show this password", false, move |app| {
            if let Some((site, user, password)) = app.keeper.reveal(id) {
                win32::show_menu(
                    app,
                    menu::password_menu(id, host(&site), &user, password.text()),
                );
            }
        }),
        &Act::Copy(id) => verified(app, "Copy this password", false, move |app| {
            if let Some((.., password)) = app.keeper.reveal(id) {
                copy(app, &password);
            }
        }),
        &Act::CopyUser(id) => {
            let user = keeper.vault.borrow().get(id).map(|l| l.user.clone());
            let done = user.is_some_and(|user| {
                clipboard::write(app.window.hwnd, &user, app.state.borrow().private)
            });
            win32::toast(app, if done { "User name copied" } else { BUSY });
        }
        &Act::AskRemove(id) => {
            let login = (keeper.vault.borrow().get(id)).map(|l| (l.site.clone(), l.user.clone()));
            if let Some((site, user)) = login {
                win32::show_menu(app, menu::remove_menu(id, host(&site), &user));
            }
        }
        &Act::Remove(id) => {
            keeper.vault.borrow_mut().remove(id);
            keeper.save(app);
        }
        &Act::Fill(id) => {
            let Some(field) = keeper.field.borrow_mut().take() else {
                return;
            };
            let fill = move |app: &App| {
                let login = app.keeper.reveal(id);
                // Relu ici : le site du champ doit être celui du compte.
                let own = app
                    .keeper
                    .vault
                    .borrow()
                    .find(&field.1.site)
                    .iter()
                    .any(|l| l.id == id);
                if let Some((_, user, password)) = login.filter(|_| own) {
                    let user = if user == DRAFT { "" } else { &user };
                    fill(app, &field, user, &password, false);
                }
            };
            if app.state.borrow().options.hello {
                verified(app, "Fill in your password", false, fill);
            } else {
                fill(app);
            }
        }
        Act::Strong => {
            let Some(field) = keeper.field.borrow_mut().take() else {
                return;
            };
            let mut random = [0; 84];
            if !seal::random(&mut random) {
                return win32::toast(app, "Windows couldn’t create a password");
            }
            let password = strong(&random);
            wipe(&mut random);
            // Enregistré avant d'être rempli : il ne peut pas se perdre.
            if keeper.put(app, &field.1.site, DRAFT, &password).is_some() {
                fill(app, &field, "", &password, true);
                win32::toast(app, "Strong password saved in AERO");
            }
        }
        Act::Save => {
            let Some(offer) = keeper.offer.borrow_mut().take() else {
                return;
            };
            let put = keeper.put(app, &offer.site, &offer.user, &offer.password);
            if let Some(put) = put {
                let changed = put == Put::Changed;
                win32::toast(
                    app,
                    if changed {
                        "Password updated"
                    } else {
                        "Password saved"
                    },
                );
            }
        }
        Act::Never => {
            if let Some(offer) = keeper.offer.borrow_mut().take() {
                keeper.vault.borrow_mut().never.push(offer.site);
                keeper.save(app);
            }
        }
        Act::NotNow => {
            // Échap ferme d'abord le menu d'un champ, sans répondre à la proposition.
            if keeper.field.borrow_mut().take().is_none() {
                *keeper.offer.borrow_mut() = None;
            }
        }
        Act::Allow(site) => {
            keeper
                .vault
                .borrow_mut()
                .never
                .retain(|known| known != site);
            keeper.save(app);
        }
        Act::Import => {
            let what = (tr("Choose an exported passwords file"), "", ".csv");
            app.tabs.pick(what, false, import);
        }
        Act::ImportFound => {
            let found = keeper.found.borrow_mut().take();
            if let Some(path) = found {
                import(app, path);
            }
        }
        Act::Replace => {
            let conflicts = std::mem::take(&mut *keeper.conflicts.borrow_mut());
            for (site, user, sealed) in conflicts {
                keeper.vault.borrow_mut().put(&site, &user, sealed);
            }
            keeper.save(app);
            if let Some((report, _)) = &mut *keeper.report.borrow_mut() {
                report.kept = 0;
            }
            win32::toast(app, "Passwords replaced");
        }
        Act::DeleteFile => {
            if let Some((report, path)) = &mut *keeper.report.borrow_mut() {
                let gone = fs::remove_file(path).is_ok();
                win32::toast(
                    app,
                    if gone {
                        "File deleted"
                    } else {
                        "The file couldn’t be deleted"
                    },
                );
                if gone {
                    report.file = None;
                }
            }
        }
        Act::KeepFile => {
            *keeper.report.borrow_mut() = None;
            keeper.conflicts.borrow_mut().clear();
        }
        Act::Export => verified(app, "Export every password", true, |app| {
            let what = (tr("Export passwords"), tr("AERO passwords.csv"), ".csv");
            app.tabs.pick(what, true, export);
        }),
        &Act::Hello(hello) => {
            let set = move |app: &App| {
                let options = Options {
                    hello,
                    ..app.state.borrow().options
                };
                app.post(Event::Command(Command::SetOptions(options)));
            };
            // L'enlever demande la même preuve que ce qu'il protège.
            if hello {
                set(app);
            } else {
                verified(app, "Stop asking before filling in passwords", true, set);
            }
        }
    }
    show(app);
    app.refresh_shown(None);
}

const BUSY: &str = "The clipboard is busy";

fn copy(app: &App, password: &Secret) {
    let Some(copied) = clipboard::write_secret(app.window.hwnd, password.text()) else {
        return win32::toast(app, BUSY);
    };
    app.keeper.copied.set(Some(copied));
    win32::toast(app, "Password copied for 45 seconds");
    app.work(
        || std::thread::sleep(CLIPBOARD),
        move |app, ()| {
            if app.keeper.copied.get() == Some(copied) {
                forget_copy(app);
            }
        },
    );
}

/// Retire du presse-papiers le mot de passe copié. Aussi à la fermeture d'AERO.
pub fn forget_copy(app: &App) {
    if let Some(copied) = app.keeper.copied.take() {
        clipboard::clear(app.window.hwnd, copied);
    }
}

// --- Reprise et export ------------------------------------------------------------------

/// Lit un export et scelle ses mots de passe hors du thread de l'interface.
fn import(app: &App, path: PathBuf) {
    let known = app.keeper.vault.borrow().clone();
    app.work(
        move || {
            let export = read(&path).and_then(|text| csv::read(text.text()))?;
            let mut report = Report {
                skipped: export.skipped,
                ..Report::default()
            };
            let (mut fresh, mut conflicts) = (Vec::new(), Vec::new());
            for entry in &export.entries {
                let exact = |l: &&crate::vault::Login| l.site == entry.site && l.user == entry.user;
                let before = known.logins.iter().find(exact);
                let password = before.and_then(|l| seal::open(&l.site, &l.user, &l.sealed));
                if password.as_ref() == Some(&entry.password) {
                    report.same += 1;
                    continue;
                }
                let sealed = seal::seal(&entry.site, &entry.user, &entry.password)?;
                let row = (entry.site.clone(), entry.user.clone(), sealed);
                match before {
                    Some(_) => conflicts.push(row),
                    None => fresh.push(row),
                }
            }
            Some((report, fresh, conflicts, path))
        },
        |app, result| {
            let Some((mut report, fresh, conflicts, path)) = result else {
                return win32::toast(app, "No passwords were found in this file");
            };
            let keeper = &app.keeper;
            for (site, user, sealed) in fresh {
                let put = keeper.vault.borrow_mut().put(&site, &user, sealed);
                report.added += usize::from(put == Put::Added);
            }
            if report.added > 0 && !keeper.save(app) {
                return;
            }
            report.kept = conflicts.len();
            report.file = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            log_info!(
                "passwords_imported",
                added = report.added,
                kept = report.kept
            );
            *keeper.conflicts.borrow_mut() = conflicts;
            *keeper.report.borrow_mut() = Some((report, path));
            app.refresh_shown(None);
        },
    );
}

fn export(app: &App, path: PathBuf) {
    let vault = app.keeper.vault.borrow();
    let open = |l: &crate::vault::Login| {
        let password = seal::open(&l.site, &l.user, &l.sealed)?;
        Some((l.site.clone(), l.user.clone(), password))
    };
    let rows: Vec<_> = vault.logins.iter().filter_map(open).collect();
    let text = csv::write(rows.iter().map(|(s, u, p)| (s.as_str(), u.as_str(), p)));
    let saved = rows.len() == vault.logins.len() && fs::write(&path, text.text()).is_ok();
    win32::toast(
        app,
        if saved {
            "Exported. Delete the file once you have used it: anyone can read it"
        } else {
            "The passwords couldn’t be exported"
        },
    );
}

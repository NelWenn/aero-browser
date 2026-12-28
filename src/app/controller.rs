//! Chef d'orchestre : applique les événements au modèle, exécute les effets, puis met la
//! coque à jour.
//!
//! Tout se passe sur le thread UI de CEF. Un événement est traité jusqu'au bout avant le
//! suivant : ceux qu'un effet provoque attendent leur tour. Les rappels CEF ne touchent
//! jamais au modèle directement, ils déposent un événement (`post`).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, PoisonError};

use cef::RequestContext;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, IsWindow, PostMessageW, WM_CHAR};

use super::assistant::{self, Assistant};
use super::icons;
use super::keeper::{self, Keeper};
use super::prefs::{self, Placement, Prefs};
use super::state::{
    Command, Effect, Erase, Event, Favicon, Favorite, Flight, Life, SidebarMode, State, Tab, TabId,
    warm_tabs,
};
use super::widgets;
use crate::ai::{Finder, go_alone};
use crate::engine::chatgpt;
use crate::engine::downloads::{self, Downloads};
use crate::engine::handler::revive;
use crate::engine::profile;
use crate::engine::scheme::Pages;
use crate::engine::tabs::{PANEL, Tabs};
use crate::import;
use crate::lang::{self, tr};
use crate::logging::span;
use crate::navigation::{Engine, Page, normalize_user_input, set_engine};
use crate::pages::{self, Link, Snapshot, home::Landing};
use crate::settings::AeroSettings;
use crate::ui::layout::Hit;
use crate::ui::theme::{Palette, Rgba, Sky, set_tint};
use crate::ui::tips::enabled;
use crate::ui::view::Shown;
use crate::update::fetch::Updater;
use crate::window::popup::Popup;
use crate::window::util::{country, french, memory_gb, system_dark, utc_offset};
use crate::window::{MainWindow, system, win32};
use crate::{log_debug, log_info, log_warn};

/// À côté des préférences.
const SESSION_FILE: &str = "session.txt";
const HISTORY_FILE: &str = "history.txt";
const LIBRARY_FILE: &str = "bookmarks.txt";
const HOME_FILE: &str = "home.json";
/// Au-delà, ce n'est pas un export de favoris.
const MAX_LIBRARY: u64 = 50 * 1024 * 1024;
/// Sites où le bloqueur ne retire rien.
const SPARED_FILE: &str = "exceptions.txt";
const FILES: [&str; 5] = [
    SESSION_FILE,
    HISTORY_FILE,
    LIBRARY_FILE,
    HOME_FILE,
    SPARED_FILE,
];
const ICONS_FILE: &str = "icons.bin";

/// Travail confié par un autre thread, exécuté sur celui de l'interface.
type Errand = Box<dyn FnOnce(&App) + Send>;

static MAIL: Mutex<Vec<Errand>> = Mutex::new(Vec::new());
/// Fenêtre à réveiller quand il y a du travail.
static WINDOW: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

/// Fait exécuter `errand` par le thread de l'interface, depuis n'importe quel thread. Sans effet si
/// AERO se ferme.
pub fn deliver(errand: impl FnOnce(&App) + Send + 'static) {
    let mut mail = MAIL.lock().unwrap_or_else(PoisonError::into_inner);
    mail.push(Box::new(errand));
    drop(mail);
    // SAFETY: une fenêtre détruite ou absente refuse simplement le message.
    unsafe { PostMessageW(WINDOW.load(Ordering::Relaxed), win32::WM_APP_EVENTS, 0, 0) };
}

pub struct App {
    pub state: RefCell<State>,
    pub window: MainWindow,
    pub tabs: Tabs,
    pub downloads: Downloads,
    pub keeper: Keeper,
    pub assistant: Assistant,
    pub updater: Updater,
    /// AERO ouvre les liens de Windows, au dernier regard.
    default: Cell<bool>,
    /// Onglet dont une page interne se charge, et s'il a manqué une mise à jour.
    arriving: Cell<Option<(TabId, bool)>>,
    /// Onglet du dernier accueil affiché, et ce que sa page montre.
    pub home: RefCell<(TabId, Snapshot)>,
    /// Prouve qu'une action vient d'une page d'AERO. Change à chaque démarrage.
    pub key: String,
    pages: Pages,
    prefs_path: PathBuf,
    queue: RefCell<VecDeque<Event>>,
    /// Un événement est en cours de traitement.
    busy: Cell<bool>,
    /// Un message `WM_APP_EVENTS` est déjà en route.
    posted: Cell<bool>,
    /// Une démonstration ne remplace pas la session enregistrée.
    keep: bool,
    /// L'écriture de la session est déjà prévue.
    due: Cell<bool>,
    /// Contenu de `FILES` déjà sur le disque.
    saved: RefCell<[String; 5]>,
    /// Sites et images de `icons.bin`.
    icons: RefCell<Vec<(String, u64)>>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

pub fn app() -> Option<Rc<App>> {
    APP.with_borrow(Clone::clone)
}

/// Traite un événement tout de suite. Réservé aux messages Win32.
pub fn dispatch(event: Event) {
    if let Some(app) = app() {
        app.queue.borrow_mut().push_back(event);
        app.drain();
    }
}

pub fn command(command: Command) {
    dispatch(Event::Command(command));
}

pub fn popup_closed(popup: &Popup) {
    if let Some(app) = app() {
        win32::popup_closed(&app, popup);
    }
}

/// Crée la fenêtre et ouvre le premier onglet. Appelé une fois CEF initialisé.
pub fn start(
    settings: &AeroSettings,
    pages: Pages,
    context: RequestContext,
) -> Result<(), &'static str> {
    let prefs_path = settings.shell_file.clone();
    let private = settings.private;
    let newcomer = !prefs_path.exists() && !private;
    let prefs = Prefs::load(&prefs_path);
    // Une fenêtre privée ne cache pas exactement celle d'où elle vient.
    let beside = |w: Placement| Placement {
        x: w.x + 36,
        y: w.y + 36,
        ..w
    };
    let place = if private {
        prefs.window.map(beside)
    } else {
        prefs.window
    };
    let window = MainWindow::create(place)?;
    if private {
        window.hide_from_recall();
    }
    log_info!("window_created");

    let warm = (settings.warm_tabs).unwrap_or_else(|| warm_tabs(memory_gb()));
    log_info!("warm_limit", tabs = warm);
    let mut state = State::new(warm);
    (state.theme, state.sidebar, state.sidebar_width) =
        (prefs.theme, prefs.sidebar, prefs.sidebar_width);
    state.system_dark = system_dark();
    state.options = prefs.options;
    set_engine(prefs.options.engine);
    state.settle(&country());
    let mut saved: [String; 5] = Default::default();
    let mut kept = Vec::new();
    if settings.demo {
        state.seed_demo();
    } else {
        let read = FILES.map(|name| std::fs::read_to_string(prefs_path.with_file_name(name)).ok());
        state.restore_exceptions(read[4].as_deref());
        saved = read.map(Option::unwrap_or_default);
        let restored = state.restore(&saved[0]);
        kept = load_icons(&prefs_path);
        state.give_icons(&kept);
        if private {
            state.restore_home(&saved[3]);
            state.go_private();
            go_alone();
        } else {
            state.restore_visits(&saved[1]);
            state.restore_library(&saved[2]);
            state.restore_home(&saved[3]);
            if let Some(text) = widgets::load(&prefs_path) {
                state.restore_calendars(text.text());
            }
        }
        log_info!(
            "session_restored",
            found = restored,
            tabs = state.spaces.iter().map(|s| s.tabs.len()).sum::<usize>()
        );
    }
    set_tint(state.tint());
    profile::settle(&context, &state.options, state.rules());
    let last = state.active_id();
    let sample = state.space().tabs.get(1).map(|t| t.id);
    let dark = state.dark();
    let folder = prefs_path.parent().filter(|_| !settings.demo);
    let keeper = Keeper::load(folder);
    WINDOW.store(window.hwnd.cast(), Ordering::Relaxed);
    let app = Rc::new(App {
        keeper,
        assistant: Assistant::load(folder),
        updater: Updater::default(),
        default: Cell::new(false),
        arriving: Cell::new(None),
        home: RefCell::default(),
        tabs: Tabs::new(window.hwnd, context),
        state: RefCell::new(state),
        window,
        downloads: Downloads::default(),
        key: pages::nonce(),
        pages,
        prefs_path,
        queue: RefCell::new(VecDeque::new()),
        busy: Cell::new(false),
        posted: Cell::new(false),
        keep: !settings.demo && !private,
        due: Cell::new(false),
        saved: RefCell::new(saved),
        icons: RefCell::new(marks(&kept)),
    });
    APP.with_borrow_mut(|slot| *slot = Some(Rc::clone(&app)));
    win32::set_dark_frame(app.window.hwnd, dark);
    app.tabs.set_theme(dark);
    app.set_flight();
    win32::relayout(&app);

    let first = match settings
        .initial_url
        .as_deref()
        .and_then(normalize_user_input)
    {
        Some(url) => Command::OpenInNewTab(url),
        None if settings.demo => sample.map_or(Command::NewTab, Command::Activate),
        None if newcomer => Command::OpenPage(Page::Welcome),
        None => last.map_or(Command::NewTab, Command::Activate),
    };
    // Avant d'afficher la fenêtre : le moteur de la page démarre pendant qu'elle se dessine.
    command(first);
    app.window.open(prefs.window.is_some_and(|w| w.maximized));
    if !private {
        chatgpt::look();
    }
    Ok(())
}

fn load_icons(prefs_path: &Path) -> Vec<(String, Rc<Favicon>)> {
    let _span = span("icons");
    let bytes = icons::load(&prefs_path.with_file_name(ICONS_FILE));
    let icon = |(key, png): (&str, &[u8])| Some((key.to_string(), Rc::new(revive(png)?)));
    icons::read(&bytes).into_iter().filter_map(icon).collect()
}

/// Ce qui distingue une liste d'icônes d'une autre, sans garder leurs images.
fn marks(icons: &[(String, Rc<Favicon>)]) -> Vec<(String, u64)> {
    let mark = |(key, icon): &(String, Rc<Favicon>)| (key.clone(), icon.id);
    icons.iter().map(mark).collect()
}

/// Le dernier navigateur est fermé : détruit la fenêtre et quitte la boucle de messages.
pub fn finish() {
    if let Some(hwnd) = detach() {
        // SAFETY: fenêtre créée par `start`, hors de tout rappel CEF.
        unsafe { DestroyWindow(hwnd) };
    }
    cef::quit_message_loop();
}

/// Libère l'application et ses références CEF, obligatoirement avant `CefShutdown`.
/// Renvoie la fenêtre si elle existait encore.
pub fn detach() -> Option<HWND> {
    let app = APP.with_borrow_mut(Option::take)?;
    app.save_prefs();
    app.save_session();
    keeper::forget_copy(&app);
    Some(app.window.hwnd)
}

/// Filet de sécurité après l'arrêt de CEF : détruit une fenêtre restée ouverte.
pub fn destroy_leftover(hwnd: Option<HWND>) {
    match hwnd {
        // SAFETY: `IsWindow` évite une double destruction.
        Some(hwnd) if unsafe { IsWindow(hwnd) } != 0 => {
            log_info!("leftover_window_destroyed");
            unsafe { DestroyWindow(hwnd) };
        }
        Some(_) => log_debug!("leftover_window_invalid"),
        None => log_debug!("leftover_window_none"),
    }
}

/// Ce que la coque doit redessiner après une série d'événements.
#[derive(Default)]
struct Damage {
    all: bool,
    tabs: Vec<TabId>,
    favorites: bool,
}

/// Aspect avant un événement, pour animer ce qui change.
struct Before {
    palette: Palette,
    dark: bool,
    sidebar: SidebarMode,
    space: usize,
    hue: Rgba,
    active: Option<TabId>,
    starred: bool,
    blank: bool,
    /// Le panneau de l'assistant est visible, et il est demandé.
    chat: (bool, bool),
    /// Où va une recherche, son moteur, et ChatGPT connecté ou non.
    search: (Finder, Engine, bool),
    sky: Option<Sky>,
}

impl App {
    /// Dépose un événement, traité dès le retour à la boucle de messages.
    pub fn post(&self, event: Event) {
        self.queue.borrow_mut().push_back(event);
        if !self.posted.replace(true) {
            // SAFETY: fenêtre vivante tant que `App` existe.
            unsafe { PostMessageW(self.window.hwnd, win32::WM_APP_EVENTS, 0, 0) };
        }
    }

    pub fn drain(&self) {
        self.posted.set(false);
        if self.busy.replace(true) {
            return;
        }
        let _span = span("events");
        let active = self.state.borrow().active_id();
        let mut damage = Damage::default();
        loop {
            let mail = std::mem::take(&mut *MAIL.lock().unwrap_or_else(PoisonError::into_inner));
            let idle = mail.is_empty();
            mail.into_iter().for_each(|errand| errand(self));
            match self.next_event() {
                Some(event) => self.step(event, &mut damage),
                None if idle => break,
                None => {}
            }
        }
        self.busy.set(false);
        self.sync(active, damage);
        self.tabs.release(|key| self.downloads.busy(key));
    }

    /// Fonction à part : l'emprunt de la file ne doit pas durer pendant le traitement.
    fn next_event(&self) -> Option<Event> {
        self.queue.borrow_mut().pop_front()
    }

    fn look(&self) -> Before {
        let state = self.state.borrow();
        let dark = state.dark();
        Before {
            palette: self.window.view.borrow().palette(dark, self.window.time()),
            dark,
            sidebar: state.sidebar,
            space: state.current,
            hue: (self.window.view.borrow())
                .hue(state.tint()[usize::from(!dark)], self.window.time()),
            active: state.active_id(),
            starred: state.favored(),
            blank: state.active().is_some_and(Tab::is_blank),
            chat: (state.chatting(), state.chat),
            search: (state.options.finder, state.options.engine, state.chatgpt),
            sky: state.sky(),
        }
    }

    fn step(&self, event: Event, damage: &mut Damage) {
        let opened = match event {
            Event::OpenedByPage { browser, .. } => browser,
            Event::Unclaimed(key) => Some(key),
            _ => None,
        };
        // Tout se ferme : un navigateur créé maintenant empêcherait l'arrêt.
        if !self.tabs.quitting() {
            self.handle(event, opened, damage);
        }
        if let Some(key) = opened {
            self.tabs.drop_unclaimed(key);
        }
    }

    fn handle(&self, event: Event, opened: Option<u32>, damage: &mut Damage) {
        let stays = match &event {
            Event::Command(command) => !matches!(command, Command::Quit | Command::Answer(_)),
            event => matches!(event, Event::Relaunched(_)),
        };
        match &event {
            Event::Probed { tab, report } => {
                self.tabs.probed(*tab);
                if *tab == PANEL {
                    self.tabs.retire_panel(self, report.hold);
                }
            }
            Event::Tick { tight, .. } => self.tabs.tire_panel(*tight),
            _ => {}
        }
        if stays {
            self.tabs.stay_open();
        }
        // Avant tout le monde : le coffre, l'assistant et la fenêtre agissent sans le modèle.
        if let Event::Command(command) | Event::PageAction { command, .. } = &event {
            let refused = self.state.borrow().refused(command);
            if let Some(reason) = refused {
                damage.all = true;
                return win32::notice(self, reason);
            }
        }
        let event = match event {
            Event::Form { tab, form } => return keeper::form(self, tab, form),
            Event::Command(Command::Vault(act))
            | Event::PageAction {
                command: Command::Vault(act),
                ..
            } => return keeper::run(self, &act),
            Event::Command(Command::Assistant(act)) => {
                let tab = self.state.borrow().active_id();
                return tab.map_or((), |tab| assistant::run(self, tab, &act));
            }
            // Le panneau n'est pas un onglet : il parle pour celui qui est affiché.
            Event::PageAction {
                tab,
                command: Command::Assistant(act),
            } => {
                let shown = self.state.borrow().active_id();
                let tab = if tab == PANEL { shown } else { Some(tab) };
                return tab.map_or((), |tab| assistant::run(self, tab, &act));
            }
            Event::PageAction {
                command: Command::Type(typed),
                ..
            } => return self.type_ahead(&typed),
            // La barre s'ouvre : rien ne change dans la page, qui l'accueille d'un geste sans saccade.
            Event::PageAction {
                command: command @ Command::SearchWith(_),
                ..
            } => {
                win32::run(self, &command);
                return;
            }
            event => event,
        };
        // Ce que montrent les Paramètres et l'accueil, changé sans passer par eux.
        let shown = matches!(
            event,
            Event::Sources(_)
                | Event::ChatGpt(_)
                | Event::Imported { .. }
                | Event::Command(Command::SetOptions(_))
        );
        match &event {
            Event::Command(Command::Navigate(url)) => assistant::heading(self, url, true),
            Event::Command(Command::OpenInNewTab(url)) => assistant::heading(self, url, false),
            _ => {}
        }
        match &event {
            Event::Command(command) if win32::run(self, command) => return,
            // Le modèle ignore ensuite ce que la fenêtre a fait, et met la page à jour.
            Event::PageAction { command, .. } => {
                win32::run(self, command);
            }
            _ => {}
        }
        let progress = matches!(event, Event::Download { .. });
        let ready = match event {
            Event::Loading {
                tab,
                loading: false,
                ..
            } => Some(tab),
            _ => None,
        };
        // Sans son onglet : l'ouvrir ou le fermer ne change rien aux pages qui le montrent.
        let favorites = || {
            let state = self.state.borrow();
            let shown = |f: &Favorite| (f.title.clone(), f.url.clone());
            state
                .space()
                .favorites
                .iter()
                .map(shown)
                .collect::<Vec<_>>()
        };
        let sorted = matches!(event, Event::Command(_)).then(favorites);
        match &event {
            Event::UnloadPrompt(_) | Event::Stays(_) | Event::Unclaimed(_) => {}
            // Le modèle y renonce aux icônes qui ne viennent pas : leur anneau s'arrête.
            Event::Tick { .. } => {
                let state = self.state.borrow();
                let due = state.all_tabs().filter(|t| t.busy() && !t.loading);
                damage.tabs.extend(due.map(|t| t.id));
            }
            Event::Probed { .. } | Event::Heard(_) | Event::Draft(_) => {}
            // La coque ne montre rien de l'accueil : un voyage dans la page ne la redessine pas.
            Event::PageAction {
                command: Command::SetHome(..) | Command::FindCity(_),
                ..
            }
            | Event::Cities(_)
            | Event::Weather { .. }
            | Event::Calendar { .. } => {}
            Event::Icon { tab, .. } => {
                damage.tabs.push(*tab);
                damage.favorites = true;
            }
            Event::IconDue(tab)
            | Event::Address { tab, .. }
            | Event::Title { tab, .. }
            | Event::Loading { tab, .. }
            | Event::LoadFailed { tab, .. } => damage.tabs.push(*tab),
            _ => damage.all = true,
        }
        let closed = matches!(event, Event::Closed(_));
        let before = self.look();
        let effects = self.state.borrow_mut().update(event);
        let tinted = set_tint(self.state.borrow().tint());
        let after = self.look();
        self.animate_change(&before, &after, tinted);
        let mut fresh = false;
        if before.chat != after.chat {
            let ((was, _), (on, _)) = (before.chat, after.chat);
            win32::chat_changed(self, on, before.chat.1 != after.chat.1);
            // Il a pu dormir pendant que la conversation avançait, ou en montrer une autre.
            fresh = on && !was;
        }
        for effect in effects {
            match effect {
                Effect::Park(tab) => damage.tabs.push(tab),
                Effect::Probe { .. }
                | Effect::Refresh(_)
                | Effect::Return { .. }
                | Effect::FindCity(_)
                | Effect::Weather(_)
                | Effect::Calendar(_)
                | Effect::KeepCalendars
                | Effect::Tell(..) => {}
                _ => damage.all = true,
            }
            match effect {
                // La page a pu tarder à se fermer : l'utilisateur tape peut-être déjà ailleurs.
                Effect::FocusPage if closed => win32::settle_focus(self),
                effect => self.apply(effect, opened),
            }
        }
        if progress {
            self.refresh_shown(Some(Page::Downloads));
        }
        if let (Some(tab), Some((arrived, missed))) = (ready, self.arriving.get()) {
            if tab == arrived {
                self.arriving.set(None);
                if missed {
                    self.refresh_page(tab);
                }
            }
        }
        if let Some(tab) = ready {
            assistant::arrived(self, tab);
            win32::cover_arrived(self, tab);
        }
        if let Some(tab) = after.active.filter(|_| fresh) {
            self.show_talk(tab);
        }
        if shown {
            self.refresh_shown(None);
        }
        if tinted {
            self.refresh_page(PANEL);
            self.refresh_all(&[Page::NewTab]);
        }
        // Le champ d'un nouvel onglet resté derrière mène encore à l'ancienne destination.
        if before.search != after.search {
            self.refresh_all(&[Page::NewTab, Page::Settings]);
        }
        // Rangés, renommés ou retirés depuis la sidebar : la page qui les montre suit.
        if sorted.is_some_and(|before| before != favorites()) {
            self.refresh_shown(Some(Page::Favorites));
        }
        // Un changement d'onglet donne déjà le clavier (`FocusPage`).
        if before.active == after.active && before.blank != after.blank {
            win32::settle_focus(self);
        }
    }

    fn animate_change(&self, before: &Before, after: &Before, tinted: bool) {
        let time = self.window.time();
        let width = self.state.borrow().sidebar_width;
        let mut view = self.window.view.borrow_mut();
        if before.dark != after.dark || tinted {
            view.start_theme(before.palette, time);
        }
        if before.sidebar != after.sidebar {
            view.start_panel(before.sidebar, after.sidebar, width, time);
        }
        if before.space != after.space || tinted {
            view.start_space(before.hue, time);
        }
        if before.sky != after.sky {
            view.start_sky(before.sky, time);
        }
        if before.active == after.active && before.starred != after.starred {
            view.start_star(time);
        }
        if before.chat.0 != after.chat.0 {
            view.start_chat(after.chat.0, before.active == after.active, time);
        }
    }

    fn apply(&self, effect: Effect, opened: Option<u32>) {
        match effect {
            Effect::Create { tab, url } => {
                if !self.tabs.create(self, tab, &url, opened) {
                    win32::toast(self, "The tab couldn’t be created");
                }
            }
            Effect::Show(tab) => {
                // Avant `show` : la page qui l'avait demandé est encore celle qui s'affiche.
                let _ = win32::leave_page_fullscreen(self);
                self.tabs.show(tab);
            }
            Effect::Close { tab, force } => self.tabs.close(self, tab, force),
            Effect::Park(tab) => self.tabs.park(self, tab),
            Effect::Probe { tab, leaving } => self.tabs.probe(tab, leaving),
            Effect::Return { tab, spot } => self.tabs.bring_back(tab, spot),
            Effect::FlightChanged => self.set_flight(),
            Effect::LanguageChanged => self.set_language(),
            Effect::Load { tab, url } => {
                // Un état de chargement encore en file décrit la navigation que celle-ci remplace.
                let stale = |e: &Event| matches!(e, Event::Loading { tab: t, .. } if *t == tab);
                self.queue.borrow_mut().retain(|event| !stale(event));
                self.tabs.load(tab, &url);
            }
            Effect::Back(tab) => self.tabs.back(tab, assistant::links(self, tab)),
            Effect::Forward(tab) => self.tabs.forward(tab),
            Effect::Reload { tab, hard } => self.tabs.reload(tab, hard),
            Effect::Stop(tab) => self.tabs.stop(tab),
            Effect::FocusPage => win32::focus_page(self),
            Effect::Ask => self.tabs.show_question(self),
            Effect::AskName(named) => win32::ask_name(self, named),
            Effect::Refresh(tab) => self.refresh_page(tab),
            Effect::ThemeChanged => {
                let dark = self.state.borrow().dark();
                win32::set_dark_frame(self.window.hwnd, dark);
                self.tabs.set_theme(dark);
                self.refresh_all(&[Page::NewTab]);
                win32::restyle_popups(self);
            }
            Effect::SavePrefs => self.save_prefs(),
            Effect::Guard => {
                let state = self.state.borrow();
                profile::settle(&self.tabs.context, &state.options, state.rules());
            }
            Effect::Erase(what) => {
                if !self.keep {
                    return;
                }
                profile::erase_later(&self.prefs_path, what);
                if what == Erase::Everything {
                    profile::sign_out(&self.tabs.context);
                    win32::notice(
                        self,
                        "Sites have forgotten you. AERO erases the rest when it next starts",
                    );
                }
            }
            Effect::Import(source, profile) => {
                let source = Some(source);
                self.work(
                    move || import::read(&profile),
                    move |app, haul| app.post(Event::Imported { source, haul }),
                );
            }
            Effect::ImportFile => {
                let what = (tr("Choose an exported bookmarks file"), "", ".html");
                self.tabs.pick(what, false, |app, path| {
                    let read = move || {
                        let small = std::fs::metadata(&path).ok()?.len() <= MAX_LIBRARY;
                        let bytes = small.then(|| std::fs::read(&path).ok()).flatten()?;
                        Some(import::html_bookmarks(&String::from_utf8_lossy(&bytes)))
                    };
                    app.work(read, |app, haul| {
                        app.post(Event::Imported { source: None, haul })
                    });
                });
            }
            Effect::FindCity(name) => widgets::find(self, name),
            Effect::Weather(city) => widgets::forecast(self, city),
            Effect::Calendar(address) => widgets::read(self, address),
            Effect::KeepCalendars if !self.keep => {}
            Effect::KeepCalendars => {
                let calendars = self.state.borrow().saved_calendars();
                widgets::save(self, &self.prefs_path, calendars);
            }
            Effect::Tell(tab, script) => self.tabs.patch(tab, &script),
            Effect::Toast(text) => win32::notice(self, text),
            Effect::CloseAll => self.tabs.close_all(self),
            Effect::Raise => win32::raise(self),
        }
    }

    /// Prend la langue choisie. La suite d'événements en cours redessine la fenêtre, son titre et
    /// ce qui se prépare d'avance ; les pages internes ouvertes sont réécrites ici.
    fn set_language(&self) {
        lang::choose(self.state.borrow().options.language, french());
        for tab in self.internal_tabs() {
            self.refresh_page(tab);
        }
        self.tabs.reload(PANEL, false);
    }

    /// Accorde la fenêtre et le moteur à l'allure choisie.
    fn set_flight(&self) {
        let (glide, spare) = {
            let state = self.state.borrow();
            let glide = state.options.flight == Flight::Glide;
            (glide, state.spare())
        };
        log_info!("flight", glide = glide);
        win32::set_flight(self, glide);
        self.tabs.set_ahead(self, spare);
        self.refresh_page(PANEL);
    }

    /// Accorde la coque au modèle, une seule fois par série d'événements.
    fn sync(&self, previous: Option<TabId>, damage: Damage) {
        let (active, shown, loading, usable, title) = {
            let state = self.state.borrow();
            let usable = |hit| (hit, enabled(&state, hit));
            let shown = |tab: &Tab| {
                let hit = Hit::of(&state, tab.id);
                // Une tuile garde l'icône de son favori, où que soit allée sa page.
                let tint = match hit {
                    Hit::Favorite(index) => state.space().favorites[index].tint(),
                    _ => tab.tint(),
                };
                let tab = tab.id;
                Shown { tab, hit, tint }
            };
            (
                state.active_id(),
                state.active().map(shown),
                state.active().is_some_and(|t| t.loading),
                [Hit::Back, Hit::Forward, Hit::Star, Hit::Assistant].map(usable),
                win32::window_title(&state),
            )
        };
        {
            let mut view = self.window.view.borrow_mut();
            if active != previous {
                view.reset_loading(loading);
            }
            view.set_loading(loading, self.window.time());
            view.follow(
                &self.window.layout.borrow(),
                shown,
                usable,
                self.window.time(),
            );
        }
        self.window.set_title(&title);
        win32::relayout(self);
        if active != previous {
            win32::scroll_to_active(self);
            keeper::leave_field(self);
            keeper::show(self);
        }
        // Elle a pu vieillir pendant qu'un autre onglet était affiché.
        if !self.follow_home() && active != previous {
            self.refresh_shown(None);
        }
        if self.keep && !self.due.replace(true) {
            win32::save_later(self.window.hwnd);
        }
        if damage.all {
            self.window.invalidate_all();
        } else {
            damage.tabs.iter().for_each(|&tab| {
                let hit = Hit::of(&self.state.borrow(), tab);
                self.window.invalidate_hit(hit);
            });
            if damage.tabs.iter().any(|&tab| Some(tab) == active) {
                self.window.invalidate_toolbar();
            }
            if damage.favorites {
                self.window.invalidate_favorites();
            }
        }
        assistant::follow(self);
        self.window.animate();
        win32::prepare_later(self.window.hwnd);
    }

    /// L'accueil affiché suit tout ce qui le change ailleurs : un favori, une visite, une icône, une
    /// couleur. Faux si l'onglet affiché n'en est pas un.
    fn follow_home(&self) -> bool {
        let tab = self
            .state
            .borrow()
            .active()
            .filter(|t| t.is_blank())
            .map(|t| t.id);
        let Some(tab) = tab else { return false };
        let now = self.newtab_data();
        let same = {
            let mut shown = self.home.borrow_mut();
            let mine = self.state.borrow().shaped_home(tab);
            shown.1.home.catch_up(&now.home, mine);
            *shown == (tab, now)
        };
        if !same {
            self.refresh_page(tab);
        }
        true
    }

    /// Écrit dans la barre de recherche ce qui est tapé dans une page Nouvel onglet.
    fn type_ahead(&self, typed: &str) {
        // Déjà ouverte, elle garde ce qui y est écrit.
        if !self.window.view.borrow().editing {
            win32::begin_edit(self);
        }
        if self.window.view.borrow().editing {
            for unit in typed.encode_utf16() {
                // SAFETY: transmet le caractère au champ qui vient de prendre le focus.
                unsafe { PostMessageW(self.window.address.hwnd, WM_CHAR, unit as usize, 0) };
            }
        }
    }

    /// Données de la page Nouvel onglet : des sites, rien de l'historique.
    pub fn newtab_data(&self) -> Snapshot {
        let state = self.state.borrow();
        Snapshot {
            dark: state.dark(),
            french: lang::french(),
            options: state.options,
            chatgpt: state.chatgpt,
            theme: state.theme,
            key: self.key.clone(),
            home: Landing::of(&state),
            ..Snapshot::default()
        }
    }

    /// Données de toutes les pages internes. `tab` : celui dont on montre la conversation.
    fn snapshot(&self, tab: TabId) -> Snapshot {
        let state = self.state.borrow();
        let shown = if tab == PANEL {
            state.active()
        } else {
            state.tab(tab)
        };
        let link = |f: &Favorite| Link {
            title: f.title.clone(),
            url: f.url.clone(),
            at: 0,
        };
        Snapshot {
            favorites: state.space().favorites.iter().map(link).collect(),
            history: state.history.clone(),
            downloads: state.downloads.clone(),
            bookmarks: state.bookmarks.clone(),
            sources: state.sources.clone(),
            passwords: self.keeper.overview(),
            update: self.updater.status(),
            default: self.default.get(),
            desk: self.assistant.desk(shown),
            sidebar: state.sidebar,
            folder: downloads::folder().to_string_lossy().into_owned(),
            spared: state.spared.clone(),
            offset: utc_offset(),
            ..self.newtab_data()
        }
    }

    /// Fait `job` sur un autre thread, puis rend son résultat à `done` sur celui de l'interface.
    pub fn work<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&App, T) + Send + 'static,
    ) {
        std::thread::spawn(move || {
            let result = job();
            deliver(move |app| done(app, result));
        });
    }

    /// Une page qui montre l'extérieur s'ouvre, ou AERO revient devant : cherche les autres
    /// navigateurs, un export de mots de passe et l'état de Windows Hello.
    pub fn look_around(&self) {
        self.work(
            || {
                let folder = |name| {
                    std::env::var_os(name)
                        .map(PathBuf::from)
                        .unwrap_or_default()
                };
                let mut found = import::find(&folder("LOCALAPPDATA"), &folder("APPDATA"));
                for profile in &mut found {
                    if let Some(icon) = system::program_icon(profile.browser.program()) {
                        profile.icon = format!("data:image/x-icon;base64,{}", pages::base64(&icon));
                    }
                }
                (found, system::is_default())
            },
            |app, (found, default)| {
                if app.default.replace(default) != default {
                    app.refresh_shown(None);
                }
                let state = app.state.borrow();
                let known: Vec<_> = state.sources.iter().map(|s| &s.profile).collect();
                let same = known.into_iter().eq(&found);
                drop(state);
                if !same {
                    app.post(Event::Sources(found));
                }
            },
        );
        keeper::look_around(self);
        assistant::count(self);
    }

    /// AERO revient devant : l'utilisateur a pu exporter ses mots de passe ou régler Windows.
    pub fn returned(&self) {
        let page = self.state.borrow().active().and_then(Tab::page);
        if page.is_some_and(shows_outside) {
            self.look_around();
        }
    }

    /// Met à jour l'onglet affiché s'il montre cette page interne, ou n'importe laquelle.
    pub fn refresh_shown(&self, page: Option<Page>) {
        let shown = {
            let state = self.state.borrow();
            let same = |t: &&Tab| t.page().is_some_and(|p| page.is_none_or(|page| page == p));
            state.active().filter(same).map(|t| t.id)
        };
        if let Some(tab) = shown {
            self.refresh_page(tab);
        }
    }

    /// Met à jour tous les onglets qui montrent une de ces pages, affichés ou non.
    pub fn refresh_all(&self, pages: &[Page]) {
        for tab in self.internal_tabs() {
            let page = self.state.borrow().tab(tab).and_then(Tab::page);
            if page.is_some_and(|page| pages.contains(&page)) {
                self.refresh_page(tab);
            }
        }
    }

    /// Montre où en est la conversation d'un onglet, sur sa page de réponse et dans le panneau.
    pub fn show_talk(&self, tab: TabId) {
        let (data, answer, panel) = {
            let state = self.state.borrow();
            let Some(shown) = state.tab(tab) else { return };
            let data = Snapshot {
                dark: state.dark(),
                french: lang::french(),
                options: state.options,
                chatgpt: state.chatgpt,
                desk: self.assistant.desk(Some(shown)),
                key: self.key.clone(),
                offset: utc_offset(),
                ..Snapshot::default()
            };
            let answer = shown.page() == Some(Page::Ask) && shown.life == Life::Live;
            (
                data,
                answer,
                state.chatting() && state.active_id() == Some(tab),
            )
        };
        if answer {
            self.tabs.patch(tab, &pages::push(Page::Ask, &data));
        }
        if panel {
            self.tabs.patch(PANEL, &pages::push(Page::Chat, &data));
        }
    }

    /// Remplace le contenu d'une page interne. Un clic sur une action la dit « en chargement » le
    /// temps d'être intercepté : le script vérifie lui-même que la page est là.
    pub fn refresh_page(&self, tab: TabId) {
        if tab == PANEL {
            // Remplacer son contenu effacerait la question en cours de frappe.
            let url = self.tabs.internal_url(PANEL);
            let script = url.and_then(|url| pages::restyle(&url, &self.snapshot(PANEL)));
            if let Some(script) = script {
                self.tabs.patch(PANEL, &script);
            }
            let active = self.state.borrow().active_id();
            return active.map_or((), |tab| self.show_talk(tab));
        }
        let url = {
            let state = self.state.borrow();
            let ready = |t: &&Tab| t.life == Life::Live;
            (state.tab(tab).filter(ready)).map(|t| (!t.failed).then(|| t.url.clone()))
        };
        // Un onglet en échec garde l'adresse du site : sa page d'erreur a la sienne.
        let url = url.and_then(|url| url.or_else(|| self.tabs.internal_url(tab)));
        // Pas encore là, elle est servie avec les données d'avant : à refaire à son arrivée.
        if self
            .arriving
            .get()
            .is_some_and(|(arriving, _)| arriving == tab)
        {
            self.arriving.set(Some((tab, true)));
        }
        let Some(url) = url else { return };
        let home = url == Page::NewTab.url();
        let data = if home {
            self.newtab_data()
        } else {
            self.snapshot(tab)
        };
        if let Some(script) = pages::patch(&url, &data) {
            self.tabs.patch(tab, &script);
        }
        if home && self.state.borrow().active_id() == Some(tab) {
            *self.home.borrow_mut() = (tab, data);
        }
    }

    /// Une page d'AERO donnée à cet onglet se charge encore : elle recevra les données d'alors.
    pub fn awaits(&self, tab: TabId) {
        self.arriving.set(Some((tab, true)));
    }

    /// Prépare les données de la page interne qui s'ouvre, lues ensuite par le thread réseau.
    pub fn refresh_pages(&self, tab: TabId, page: Option<Page>) {
        // Le panneau reçoit sa conversation à son arrivée : il ne prend pas la place d'un onglet.
        if page.is_some() && tab != PANEL {
            self.arriving.set(Some((tab, false)));
        }
        if page.is_some_and(shows_outside) {
            self.look_around();
        }
        if page == Some(Page::Settings) {
            chatgpt::look();
        }
        let latest = self.snapshot(tab);
        self.pages.update(|snapshot| *snapshot = latest);
    }

    /// Onglets, vivants ou non, qui affichent une page interne.
    pub fn internal_tabs(&self) -> Vec<TabId> {
        let state = self.state.borrow();
        let tabs = state.spaces.iter().flat_map(|s| &s.tabs);
        tabs.filter(|t| t.failed || t.page().is_some())
            .map(|t| t.id)
            .collect()
    }

    pub fn save_prefs(&self) {
        if !self.keep {
            return;
        }
        let prefs = {
            let state = self.state.borrow();
            Prefs {
                theme: state.theme,
                sidebar: state.sidebar,
                sidebar_width: state.sidebar_width,
                options: state.options,
                window: self.window.placement(),
            }
        };
        if let Err(error) = prefs.save(&self.prefs_path) {
            log_warn!("prefs_save_failed", kind = format!("{:?}", error.kind()));
        }
    }

    /// Écrit la session, l'historique, les favoris rangés et l'accueil s'ils ont changé.
    pub fn save_session(&self) {
        self.due.set(false);
        if !self.keep {
            return;
        }
        let _span = span("save");
        let latest = {
            let state = self.state.borrow();
            let visits = (state.options.history).then(|| state.visits());
            [
                state.session(),
                visits.unwrap_or_default(),
                state.library(),
                state.home.json(),
                state.exceptions(),
            ]
        };
        let mut saved = self.saved.borrow_mut();
        for ((old, new), name) in saved.iter_mut().zip(latest).zip(FILES) {
            if *old == new {
                continue;
            }
            match prefs::write(&self.prefs_path.with_file_name(name), &new) {
                Ok(()) => *old = new,
                Err(error) => {
                    log_warn!("session_save_failed", kind = format!("{:?}", error.kind()));
                }
            }
        }
        self.save_icons();
    }

    /// Écrit les icônes quand la session gagne ou perd un site. Une image qui change pour un même
    /// site attend la fermeture : un site qui anime la sienne ferait réécrire le fichier sans fin.
    fn save_icons(&self) {
        let latest = self.state.borrow().icons();
        let mut saved = self.icons.borrow_mut();
        let closing = self.tabs.quitting();
        let new = marks(&latest);
        let same = |((site, id), (key, new)): (&(String, u64), &(String, u64))| {
            site == key && (id == new || !closing)
        };
        if saved.len() == new.len() && saved.iter().zip(&new).all(same) {
            return;
        }
        let content = icons::write(
            latest
                .iter()
                .map(|(key, icon)| (key.as_str(), &icon.png[..])),
        );
        match prefs::write(&self.prefs_path.with_file_name(ICONS_FILE), content) {
            Ok(()) => *saved = new,
            Err(error) => log_warn!("icons_save_failed", kind = format!("{:?}", error.kind())),
        }
    }
}

/// Pages qui montrent ce qu'il y a sur l'ordinateur en dehors d'AERO.
fn shows_outside(page: Page) -> bool {
    matches!(page, Page::Settings | Page::Passwords | Page::Welcome)
}

/// Sans fenêtre ou sans navigateur, quitter plutôt que laisser un processus vide.
pub fn abort(reason: &str) {
    eprintln!("AERO: {reason}");
    cef::quit_message_loop();
}

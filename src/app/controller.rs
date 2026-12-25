//! Chef d'orchestre : applique les événements au modèle, exécute les effets, puis met la
//! coque à jour.
//!
//! Tout se passe sur le thread UI de CEF. Un événement est traité jusqu'au bout avant le
//! suivant : ceux qu'un effet provoque attendent leur tour. Les rappels CEF ne touchent
//! jamais au modèle directement, ils déposent un événement (`post`).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, IsWindow, PostMessageW};

use super::prefs::{self, Prefs};
use super::state::{
    Command, Effect, Event, Favorite, Flight, Life, SidebarMode, State, Tab, TabId, warm_tabs,
};
use crate::engine::downloads::{self, Downloads};
use crate::engine::scheme::Pages;
use crate::engine::tabs::Tabs;
use crate::logging::span;
use crate::navigation::{Page, normalize_user_input, set_engine};
use crate::pages::{self, Link, Snapshot, VISIBLE_RECENTS};
use crate::settings::AeroSettings;
use crate::ui::layout::Hit;
use crate::ui::theme::{Palette, Rgba};
use crate::ui::tips::enabled;
use crate::window::popup::Popup;
use crate::window::util::{memory_gb, now, system_dark, utc_offset};
use crate::window::{MainWindow, win32};
use crate::{log_debug, log_info, log_warn};

/// À côté des préférences.
const SESSION_FILE: &str = "session.txt";
const HISTORY_FILE: &str = "history.txt";

pub struct App {
    pub state: RefCell<State>,
    pub window: MainWindow,
    pub tabs: Tabs,
    pub downloads: Downloads,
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
    /// Session et historique déjà sur le disque.
    saved: RefCell<[String; 2]>,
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
pub fn start(settings: &AeroSettings, pages: Pages) -> Result<(), &'static str> {
    let prefs_path = settings.shell_file.clone();
    let prefs = Prefs::load(&prefs_path);
    let window = MainWindow::create(prefs.window)?;
    log_info!("window_created");

    let warm = (settings.warm_tabs).unwrap_or_else(|| warm_tabs(memory_gb()));
    log_info!("warm_limit", tabs = warm);
    let mut state = State::new(warm);
    (state.theme, state.sidebar, state.sidebar_width) =
        (prefs.theme, prefs.sidebar, prefs.sidebar_width);
    state.system_dark = system_dark();
    state.options = prefs.options;
    set_engine(prefs.options.engine);
    let mut saved = [String::new(), String::new()];
    if settings.demo {
        state.seed_demo();
    } else {
        for (text, name) in saved.iter_mut().zip([SESSION_FILE, HISTORY_FILE]) {
            *text = std::fs::read_to_string(prefs_path.with_file_name(name)).unwrap_or_default();
        }
        let restored = state.restore(&saved[0]);
        state.restore_visits(&saved[1]);
        log_info!(
            "session_restored",
            found = restored,
            tabs = state.spaces.iter().map(|s| s.tabs.len()).sum::<usize>()
        );
    }
    let last = state.active_id();
    let dark = state.dark();
    let app = Rc::new(App {
        tabs: Tabs::new(window.hwnd),
        state: RefCell::new(state),
        window,
        downloads: Downloads::default(),
        key: pages::nonce(),
        pages,
        prefs_path,
        queue: RefCell::new(VecDeque::new()),
        busy: Cell::new(false),
        posted: Cell::new(false),
        keep: !settings.demo,
        due: Cell::new(false),
        saved: RefCell::new(saved),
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
        None if settings.demo => Command::ActivateIndex(1),
        None => last.map_or(Command::NewTab, Command::Activate),
    };
    // Avant d'afficher la fenêtre : le moteur de la page démarre pendant qu'elle se dessine.
    command(first);
    app.window.show(prefs.window.is_some_and(|w| w.maximized));
    Ok(())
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
        while let Some(event) = self.next_event() {
            self.step(event, &mut damage);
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
            palette: self.window.view.borrow().palette(dark, now()),
            dark,
            sidebar: state.sidebar,
            space: state.current,
            hue: (self.window.view.borrow()).hue(state.space().color.color(dark), now()),
            active: state.active_id(),
            starred: state.active().is_some_and(|t| state.is_favorite(&t.url)),
            blank: state.active().is_some_and(Tab::is_blank),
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
        if let Event::Probed { tab, .. } = event {
            self.tabs.probed(tab);
        }
        if stays {
            self.tabs.stay_open();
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
        let favorites = || self.state.borrow().space().favorites.clone();
        let sorted = matches!(event, Event::Command(_)).then(favorites);
        match &event {
            Event::UnloadPrompt(_) | Event::Stays(_) | Event::Unclaimed(_) => {}
            // Le modèle y renonce aux icônes qui ne viennent pas : leur anneau s'arrête.
            Event::Tick { .. } => {
                let state = self.state.borrow();
                let due = state.all_tabs().filter(|t| t.busy() && !t.loading);
                damage.tabs.extend(due.map(|t| t.id));
            }
            Event::Probed { .. } => {}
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
        let after = self.look();
        self.animate_change(&before, &after);
        for effect in effects {
            match effect {
                Effect::Park(tab) => damage.tabs.push(tab),
                Effect::Probe { .. } | Effect::Refresh(_) => {}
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
        // Rangés, renommés ou retirés depuis la sidebar : la page qui les montre suit.
        if sorted.is_some_and(|before| before != favorites()) {
            self.refresh_shown(Some(Page::Favorites));
            self.refresh_shown(Some(Page::NewTab));
        }
        // Un changement d'onglet donne déjà le clavier (`FocusPage`).
        if before.active == after.active && before.blank != after.blank {
            win32::settle_focus(self);
        }
    }

    fn animate_change(&self, before: &Before, after: &Before) {
        let time = now();
        let width = self.state.borrow().sidebar_width;
        let mut view = self.window.view.borrow_mut();
        if before.dark != after.dark {
            view.start_theme(before.palette, time);
        }
        if before.sidebar != after.sidebar {
            view.start_panel(before.sidebar, after.sidebar, width, time);
        }
        if before.space != after.space {
            view.start_space(before.hue, time);
        }
        if before.active == after.active && before.starred != after.starred {
            view.start_star(time);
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
            Effect::FlightChanged => self.set_flight(),
            Effect::Load { tab, url } => {
                // Un état de chargement encore en file décrit la navigation que celle-ci remplace.
                let stale = |e: &Event| matches!(e, Event::Loading { tab: t, .. } if *t == tab);
                self.queue.borrow_mut().retain(|event| !stale(event));
                self.tabs.load(tab, &url);
            }
            Effect::Back(tab) => self.tabs.back(tab),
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
                win32::restyle_popups(self);
            }
            Effect::SavePrefs => self.save_prefs(),
            Effect::Toast(text) => win32::notice(self, text),
            Effect::CloseAll => self.tabs.close_all(self),
            Effect::Raise => win32::raise(self),
        }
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
    }

    /// Accorde la coque au modèle, une seule fois par série d'événements.
    fn sync(&self, previous: Option<TabId>, damage: Damage) {
        let (active, loading, usable, title) = {
            let state = self.state.borrow();
            let usable = |hit| (hit, enabled(&state, hit));
            (
                state.active_id(),
                state.active().is_some_and(|t| t.loading),
                [Hit::Back, Hit::Forward, Hit::Star].map(usable),
                win32::window_title(&state),
            )
        };
        {
            let mut view = self.window.view.borrow_mut();
            if active != previous {
                view.reset_loading(loading);
            }
            view.set_loading(loading, now());
            view.follow(active, usable, now());
        }
        self.window.set_title(&title);
        win32::relayout(self);
        if active != previous {
            win32::scroll_to_active(self);
            // Elle a pu vieillir pendant qu'un autre onglet était affiché.
            self.refresh_shown(None);
        }
        if self.keep && !self.due.replace(true) {
            win32::save_later(self.window.hwnd);
        }
        if damage.all {
            self.window.invalidate_all();
        } else {
            damage
                .tabs
                .iter()
                .for_each(|&tab| self.window.invalidate_hit(Hit::Tab(tab)));
            if damage.tabs.iter().any(|&tab| Some(tab) == active) {
                self.window.invalidate_toolbar();
            }
            if damage.favorites {
                self.window.invalidate_favorites();
            }
        }
        self.window.animate();
        win32::prepare_later(self.window.hwnd);
    }

    /// Données de la page Nouvel onglet : le reste ne doit pas la faire recharger d'avance.
    pub fn newtab_data(&self) -> Snapshot {
        let state = self.state.borrow();
        let link = |f: &Favorite| Link {
            title: f.title.clone(),
            url: f.url.clone(),
            at: 0,
        };
        Snapshot {
            dark: state.dark(),
            favorites: state.space().favorites.iter().map(link).collect(),
            history: state
                .history
                .iter()
                .take(VISIBLE_RECENTS)
                .cloned()
                .collect(),
            ..Snapshot::default()
        }
    }

    /// Données de toutes les pages internes.
    fn snapshot(&self) -> Snapshot {
        let state = self.state.borrow();
        Snapshot {
            history: state.history.clone(),
            downloads: state.downloads.clone(),
            options: state.options,
            theme: state.theme,
            sidebar: state.sidebar,
            folder: downloads::folder().to_string_lossy().into_owned(),
            key: self.key.clone(),
            offset: utc_offset(),
            ..self.newtab_data()
        }
    }

    /// Met à jour l'onglet affiché s'il montre cette page interne, ou n'importe laquelle.
    fn refresh_shown(&self, page: Option<Page>) {
        let shown = {
            let state = self.state.borrow();
            let same = |t: &&Tab| t.page().is_some_and(|p| page.is_none_or(|page| page == p));
            state.active().filter(same).map(|t| t.id)
        };
        if let Some(tab) = shown {
            self.refresh_page(tab);
        }
    }

    /// Remplace le contenu d'une page interne. Un clic sur une action la dit « en chargement » le
    /// temps d'être intercepté : le script vérifie lui-même que la page est là.
    fn refresh_page(&self, tab: TabId) {
        let url = {
            let state = self.state.borrow();
            let ready = |t: &&Tab| t.life == Life::Live;
            state.tab(tab).filter(ready).map(|t| t.url.clone())
        };
        let script = url.and_then(|url| pages::patch(&url, &self.snapshot()));
        if let Some(script) = script {
            self.tabs.patch(tab, &script);
        }
    }

    /// Prépare les données des pages internes, lues ensuite par le thread réseau.
    pub fn refresh_pages(&self) {
        let latest = self.snapshot();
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

    /// Écrit la session et l'historique s'ils ont changé.
    pub fn save_session(&self) {
        self.due.set(false);
        if !self.keep {
            return;
        }
        let _span = span("save");
        let latest = {
            let state = self.state.borrow();
            let visits = (state.options.history).then(|| state.visits());
            [state.session(), visits.unwrap_or_default()]
        };
        let mut saved = self.saved.borrow_mut();
        let files = [SESSION_FILE, HISTORY_FILE];
        for ((old, new), name) in saved.iter_mut().zip(latest).zip(files) {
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
    }

    /// Recherche envoyée par le formulaire de la page Nouvel onglet.
    pub fn search_from_page(&self, tab: TabId, terms: &str) {
        let shown = self.state.borrow().active_id() == Some(tab);
        if let Some(url) = normalize_user_input(terms).filter(|_| shown) {
            self.post(Event::Command(Command::Navigate(url)));
        }
    }
}

/// Sans fenêtre ou sans navigateur, quitter plutôt que laisser un processus vide.
pub fn abort(reason: &str) {
    eprintln!("AERO: {reason}");
    cef::quit_message_loop();
}

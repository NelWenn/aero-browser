//! Navigateurs CEF vivants : un par onglet ACTIVE ou WARM.
//!
//! Chaque `Browser` porte une clé unique, transmise à ses gestionnaires. Une notification
//! dont la clé n'est plus rattachée à un onglet (parqué, fermé) est ignorée. Aucun emprunt
//! d'un `RefCell` ne dure pendant un appel CEF ou Win32 : ceux-ci peuvent rappeler ce module.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr;
use std::rc::Rc;

use cef::*;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, GetWindowRgnBox, RDW_INVALIDATE, RDW_NOCHILDREN, RDW_UPDATENOW,
    RedrawWindow, SetWindowRgn,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GW_CHILD, GetWindow, HWND_BOTTOM, HWND_TOP, PostMessageW, SET_WINDOW_POS_FLAGS,
    SW_HIDE, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SetTimer, SetWindowPos, ShowWindow, WM_CLOSE, WS_EX_NOACTIVATE, WS_VISIBLE,
};

use super::handler::AeroClient;
use super::profile;
use crate::ai::brain::ROOM;
use crate::ai::talk::Reading;
use crate::ai::web::cut;
use crate::app::controller::{self, App};
use crate::app::dates;
use crate::app::state::{Command, Event, Hold, PageAct, Report, Spot, TabId};
use crate::lang::french;
use crate::logging::sanitize_url;
use crate::navigation::{Page, history_steps, host_of, is_internal_scheme, is_web, parse_internal};
use crate::pages::{self, Snapshot};
use crate::ui::menu::Menu;
use crate::window::util::now;
use crate::window::win32;
use crate::{log_debug, log_error, log_info};

/// Étapes d'un navigateur neuf jusqu'à son affichage.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
enum Stage {
    /// Aucun document : la coque peint le fond.
    Empty,
    /// Le premier document est arrivé.
    Document,
    /// La page est entièrement chargée.
    Loaded,
    /// Déjà affichée, puis mise au repos : elle doit se redessiner au réveil.
    Asleep,
    /// La page a eu le temps de peindre : sa surface est en place.
    Painted,
}

/// Page remplacée, encore à l'écran le temps que la suivante se dessine.
enum Leaving {
    Tab(TabId),
    /// Onglet fermé : il ne reste que sa fenêtre, à détruire.
    Closed(HWND),
}

/// Faux onglet de la page « Nouvel onglet » préparée d'avance. Le modèle l'ignore : ses
/// identifiants commencent à 1.
const SPARE: TabId = 0;
/// Navigateur du panneau de l'assistant : vivant, mais inconnu du modèle.
pub const PANEL: TabId = TabId::MAX;
/// Le panneau fermé dort, puis rend ses 49 Mo (ms). On le rouvre souvent coup sur coup : le
/// refaire à chaque fois se verrait.
const PANEL_REST: f64 = 120_000.0;

/// Temps laissé à une page pour réagir avant qu'un second essai la ferme de force (ms).
const PATIENCE: f64 = 3000.0;

/// Ce que retient la page, puis où elle en est : `Report::read` lit la réponse. Quand elle est sur
/// le point de partir, elle peut aussi s'y opposer comme à toute fermeture (`beforeunload`).
const PROBE: &str = "(() => {
  const all = what => [...document.querySelectorAll(what)];
  const media = all('video,audio');
  const loud = m => !m.muted && m.volume > 0;
  const part = media.filter(m => !m.ended && !m.loop && m.currentTime > 5 && (m.paused || loud(m)))
    .sort((a, b) => b.duration - a.duration)[0];
  const plays = navigator.mediaSession?.playbackState === 'playing';
  const seen = plays || media.some(m => loud(m) && m.currentTime > 0);
  const say = hold => [hold, +seen, Math.round(scrollY), Math.floor(part?.currentTime || 0), +LEAVING, Math.max(0, media.indexOf(part))].join(' ');
  if (plays || media.some(m => loud(m) && !m.ended && !m.paused)) return say('playing');
  // Une vidéo sans son dans sa fenêtre flottante, ou le texte d'un éditeur qui vit dans un cadre.
  if (document.pictureInPictureElement || window.documentPictureInPicture?.window) return say('typed');
  const editor = f => f.contentDocument?.designMode === 'on' || f.contentDocument?.body?.isContentEditable;
  if (all('iframe').some(f => editor(f) && f.contentDocument.body.textContent.trim())) return say('typed');
  const fields = 'textarea:not([role],[name$=captcha-response]),form[method=post i] :is(input:not([type]),[type=text],[type=email],[type=tel])';
  if (all(fields).some(f => f.value.trim() && f.value !== f.defaultValue)) return say('typed');
  if (LEAVING) {
    const leave = document.createEvent('BeforeUnloadEvent');
    leave.initEvent('beforeunload', false, true);
    dispatchEvent(leave);
    if (leave.defaultPrevented || leave.returnValue) return say('typed');
  }
  return say(part ? 'paused' : 'free');
})()";

/// Lit ce que la personne regarde : l'article s'il tient une bonne part de la page, sinon tout ce
/// qui se voit, avec ce qu'elle a sélectionné et la fiche du produit en vente. La page peut fausser
/// la réponse : `Reading::from_page` la borne et la relit.
const READ: &str = "(() => {
  const cut = (text, most) => String(text || '').slice(0, most).toWellFormed();
  const tidy = text => (text || '').replace(/[^\\S\\n]+/g, ' ').replace(/ ?\\n\\s*\\n\\s*/g, '\\n\\n').trim();
  const all = what => [...document.querySelectorAll(what)].slice(0, 60);
  const longest = what => all(what).filter(e => e.checkVisibility()).map(e => e.innerText || '')
    .reduce((a, b) => b.length > a.length ? b : a, '');
  const body = document.body?.innerText || '';
  const good = text => text.length > 200 && text.length > body.length * 0.4;
  const text = [longest('article'), longest('main,[role=main]')].find(good) || body;
  // Le texte choisi dans un champ peut être un mot de passe.
  const typing = document.activeElement?.matches('input');
  const found = [];
  const look = (node, depth) => {
    if (!node || typeof node !== 'object' || depth > 4 || found.length > 2) return;
    if (/^Product/.test([node['@type']].flat()[0])) found.push(node);
    else Object.values(node).forEach(part => look(part, depth + 1));
  };
  for (const tag of all('script[type=\"application/ld+json\"]')) {
    try { look(JSON.parse(tag.textContent), 0); } catch {}
  }
  const heavy = ['image', 'url', 'logo', 'review', '@context', '@id'];
  return JSON.stringify({
    title: cut(document.title, 300),
    picked: cut(typing ? '' : tidy(getSelection()?.toString()), 8000),
    about: cut(document.querySelector('meta[name=description],meta[property=\"og:description\"]')?.content, 600),
    product: found.length ? cut(JSON.stringify(found, (k, v) => heavy.includes(k) ? undefined : v), 6000) : '',
    text: cut(tidy(text), ROOM),
  });
})()";

/// Ramène une page rechargée où elle en était. Son texte et son lecteur arrivent après elle : elle
/// a cinq secondes pour être assez haute, dix pour avoir un lecteur assez long, qui n'est pas un
/// direct et que son site n'a pas déjà avancé.
const RETURN: &str = "(function go(n, y, time) {
  if (y && (scrollY > 0 || n < 25 || document.documentElement.scrollHeight - innerHeight >= y)) {
    if (!scrollY) scrollTo(0, y);
    y = 0;
  }
  const media = document.querySelectorAll('video,audio');
  const player = media[media.length > 1 ? PLAYER : 0];
  if (time && player?.duration > time && player.duration < 86400) {
    if (player.currentTime < 5) player.currentTime = time;
    time = 0;
  }
  if (n && (y || time)) setTimeout(go, 200, n - 1, y, time);
})(50, SCROLL, SECONDS)";

/// Met le curseur dans le champ du panneau. Tout script envoyé vérifie d'abord la page.
const COMPOSE: &str = "if(location.protocol==='aero:')\
  document.querySelector('textarea')?.focus({preventScroll:true})";

wrap_dev_tools_message_observer! {
    struct ProbeObserver {
        key: u32,
        id: Rc<Cell<i32>>,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(
            &self,
            _browser: Option<&mut Browser>,
            message_id: i32,
            _success: i32,
            result: Option<&[u8]>,
        ) {
            if message_id != self.id.get() {
                return;
            }
            let Some(app) = controller::app() else { return };
            let Some(tab) = app.tabs.tab_of(self.key) else { return };
            let report = Report::read(&String::from_utf8_lossy(result.unwrap_or_default()));
            app.post(Event::Probed { tab, report });
        }
    }
}

/// Plus longue réponse acceptée d'une page, en octets.
const REPLY: usize = 1024 * 1024;

wrap_dev_tools_message_observer! {
    struct ReadObserver {
        key: u32,
        id: Rc<Cell<i32>>,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(
            &self,
            _browser: Option<&mut Browser>,
            message_id: i32,
            _success: i32,
            result: Option<&[u8]>,
        ) {
            if message_id != self.id.get() {
                return;
            }
            let reply = result.filter(|r| r.len() < REPLY).unwrap_or_default();
            let (key, reply) = (self.key, String::from_utf8_lossy(reply).into_owned());
            controller::deliver(move |app| app.tabs.heard(app, key, &reply));
        }
    }
}

wrap_string_visitor! {
    struct TextVisitor {
        key: u32,
    }

    impl CefStringVisitor {
        fn visit(&self, string: Option<&CefString>) {
            let text = string.map(CefString::to_string).unwrap_or_default();
            let (key, text) = (self.key, cut(text.trim(), ROOM));
            controller::deliver(move |app| {
                let page = Reading { text, ..Reading::default() };
                app.tabs.told(app, key, Some(page).filter(|page| !page.text.is_empty()));
            });
        }
    }
}

/// Fait évaluer `script` par la page. `id` reçoit le numéro de la réponse : chaque observateur du
/// navigateur entend aussi celles des autres. Faux si rien n'est parti.
fn evaluate(host: &BrowserHost, script: &str, id: &Cell<i32>) -> bool {
    let Some(mut params) = dictionary_value_create() else {
        return false;
    };
    let expression = CefString::from("expression");
    params.set_string(Some(&expression), Some(&CefString::from(script)));
    let method = CefString::from("Runtime.evaluate");
    id.set(host.execute_dev_tools_method(0, Some(&method), Some(&mut params)));
    id.get() != 0
}

/// Adresse de la page affichée, sans l'endroit où elle est ouverte.
fn address(browser: &Browser) -> Option<String> {
    let url = CefString::from(&browser.main_frame()?.url()).to_string();
    Some(url.split('#').next().unwrap_or_default().to_string())
}

type Told = Box<dyn FnOnce(&App, Option<Reading>)>;

/// Ce qui attend le texte d'une page.
struct Reader {
    url: String,
    /// Réponse attendue à `READ`, tant que ceci existe.
    watch: Option<Registration>,
    done: Told,
}

struct Live {
    key: u32,
    tab: TabId,
    /// Absent entre la demande de création et `on_after_created`.
    browser: Option<Browser>,
    /// Adresse demandée avant que le navigateur existe.
    queued: Option<String>,
    stage: Stage,
    /// Page d'AERO affichée, vide pour un site.
    ours: Option<Page>,
    /// Dernière demande de fermeture (ms), ou 0 si la page n'en attend pas la suite.
    asked: f64,
    /// Plantée sous sa question en se fermant : CEF ignore désormais `close_browser`.
    stuck: bool,
    /// Elle filme ou enregistre.
    capture: bool,
    /// Réponse attendue à `probe`, tant que ceci existe.
    probe: Option<Registration>,
    reader: Option<Reader>,
}

/// Temps laissé à une surface pour peindre, là où elle en est.
fn paint_delay(stage: Stage) -> Option<u32> {
    match stage {
        Stage::Document => Some(250),
        Stage::Loaded => Some(96),
        Stage::Asleep => Some(64),
        Stage::Empty | Stage::Painted => None,
    }
}

impl Live {
    fn new(key: u32, tab: TabId, browser: Option<Browser>, stage: Stage) -> Self {
        Self {
            key,
            tab,
            browser,
            queued: None,
            stage,
            ours: None,
            asked: 0.0,
            stuck: false,
            capture: false,
            probe: None,
            reader: None,
        }
    }
}

/// Page qui retient des modifications : Chromium attend une réponse avant de la quitter.
struct Question {
    key: u32,
    browser: Browser,
    menu: Menu,
    callback: JsdialogCallback,
    /// Une fermeture demandée entre-temps : « Quitter » vaut aussi pour elle.
    close: bool,
}

/// Navigateur créé par CEF à la demande d'une page (`window.open`).
pub enum Origin {
    /// Devient un onglet, en gardant le lien `window.opener`.
    Tab {
        opener: TabId,
        url: String,
        background: bool,
    },
    /// Fenêtre indépendante avec des dimensions imposées (connexion OAuth, etc.).
    Window,
}

pub struct Tabs {
    parent: HWND,
    /// Où s'ouvrent toutes les pages (`profile::open`).
    pub context: RequestContext,
    bounds: Cell<RECT>,
    /// Rayon des coins de la page, et ordonnée qui la met hors de la fenêtre, en pixels.
    shape: Cell<(i32, i32, i32)>,
    /// Place du panneau de l'assistant et rayon de ses coins, tant qu'il est à l'écran.
    panel: Cell<Option<(RECT, i32)>>,
    /// Dernier instant où il y était.
    panel_left: Cell<f64>,
    shown: Cell<Option<TabId>>,
    /// Instant où l'onglet affiché a été demandé, tant que sa page n'est pas à l'écran.
    awaited: Cell<Option<f64>>,
    /// L'accueil qui attend que l'installateur s'efface.
    hushed: Cell<Option<TabId>>,
    leaving: Cell<Option<Leaving>>,
    minimized: Cell<bool>,
    live: RefCell<Vec<Live>>,
    expected: RefCell<Vec<(u32, Origin)>>,
    /// Navigateurs ouverts par une page, en attente de leur onglet.
    adoptable: RefCell<Vec<(u32, Browser)>>,
    /// Fenêtres indépendantes ouvertes par une page.
    windows: RefCell<Vec<(u32, Browser)>>,
    /// Pages fermées, gardées cachées et muettes jusqu'à la fin de leurs téléchargements.
    /// ponytail: la page garde sa mémoire jusque-là ; la vider si de longs transferts le montrent.
    held: RefCell<Vec<(u32, Browser)>>,
    /// AERO se ferme et attend la réponse de la première, depuis cet instant.
    asked_windows: Cell<Option<f64>>,
    /// Une seule question est à l'écran, la première ; les autres attendent leur tour.
    questions: RefCell<Vec<Question>>,
    next_key: Cell<u32>,
    /// `Browser` demandés et pas encore détruits.
    alive: Cell<usize>,
    quitting: Cell<bool>,
    dark: Cell<bool>,
    /// Garder une page « Nouvel onglet » d'avance.
    ahead: Cell<bool>,
    /// Données affichées par celle-ci.
    shown_ahead: RefCell<Snapshot>,
}

fn child(browser: &Browser) -> Option<HWND> {
    let hwnd: HWND = browser.host()?.window_handle().0.cast();
    (!hwnd.is_null()).then_some(hwnd)
}

/// Découpe la page à la forme de la carte : bas arrondi, haut contre la barre, sauf si elle est
/// `alone`. Sa région la suit : elle n'est refaite que si sa taille change. `whole` : rien n'en
/// dépasse.
fn round_corners(hwnd: HWND, (width, height): (i32, i32), radius: i32, alone: bool, whole: bool) {
    let mut before = RECT::default();
    // SAFETY: fenêtre enfant CEF vivante ; Windows devient propriétaire de la région.
    unsafe {
        let rounded = GetWindowRgnBox(hwnd, &mut before) != 0;
        if rounded == (radius > 0) && (!rounded || (before.right, before.bottom) == (width, height))
        {
            return;
        }
        let region = match radius {
            0 => ptr::null_mut(),
            r => {
                let top = if alone { 0 } else { -2 * r };
                CreateRoundRectRgn(0, top, width + 1, height + 1, 2 * r, 2 * r)
            }
        };
        // Pendant une animation, Windows compose la page déjà peinte : inutile de la redemander.
        SetWindowRgn(hwnd, region, i32::from(whole));
    }
}

/// Réveille une page ou la met au repos : minuteries ralenties, plus d'animation, comme un
/// onglet masqué de Chrome. Chromium suit la visibilité de sa propre fenêtre, posée dans la
/// surface CEF ; `was_hidden` ne vaut que pour le rendu hors écran.
fn set_awake(browser: &Browser, awake: bool) {
    let Some(surface) = child(browser) else {
        return;
    };
    let visibility = if awake {
        SWP_SHOWWINDOW
    } else {
        SWP_HIDEWINDOW
    };
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | visibility;
    // SAFETY: fenêtre enfant CEF vivante, thread UI ; un résultat nul est ignoré.
    // `ShowWindow` ne prévient pas une fenêtre dont le parent est déjà masqué.
    unsafe {
        SetWindowPos(
            GetWindow(surface, GW_CHILD),
            ptr::null_mut(),
            0,
            0,
            0,
            0,
            flags,
        )
    };
}

fn navigate(browser: &Browser, url: &str) {
    if let Some(frame) = browser.main_frame() {
        frame.load_url(Some(&CefString::from(url)));
    }
}

type Picked = Box<dyn FnOnce(&App, PathBuf)>;

wrap_run_file_dialog_callback! {
    struct AeroPick {
        done: Rc<RefCell<Option<Picked>>>,
    }

    impl RunFileDialogCallback {
        fn on_file_dialog_dismissed(&self, file_paths: Option<&mut CefStringList>) {
            let path = file_paths.and_then(|paths| std::mem::take(paths).into_iter().next());
            let done = self.done.borrow_mut().take();
            if let (Some(app), Some(path), Some(done)) = (controller::app(), path, done) {
                done(&app, path.into());
            }
        }
    }
}

fn internal_url(browser: &Browser) -> Option<String> {
    let url = CefString::from(&browser.main_frame()?.url()).to_string();
    is_internal_scheme(&url).then_some(url)
}

fn run_script(browser: &Browser, script: &str) {
    if let Some(frame) = browser.main_frame() {
        frame.execute_java_script(Some(&CefString::from(script)), None, 0);
    }
}

/// Position courante dans l'historique d'un navigateur et, pour chaque entrée, si c'est une page
/// d'erreur AERO.
type Entries = (usize, Vec<bool>);

wrap_navigation_entry_visitor! {
    struct EntryVisitor {
        found: Rc<RefCell<Entries>>,
    }

    impl NavigationEntryVisitor {
        fn visit(&self, entry: Option<&mut NavigationEntry>, current: i32, index: i32, _total: i32) -> i32 {
            let url = entry.map(|e| CefString::from(&e.url()).to_string()).unwrap_or_default();
            let mut found = self.found.borrow_mut();
            if current != 0 {
                found.0 = index as usize;
            }
            found.1.push(matches!(parse_internal(&url), Some((Page::Error, _))));
            1
        }
    }
}

fn entries(browser: &Browser) -> Entries {
    let found = Rc::new(RefCell::new(Entries::default()));
    if let Some(host) = browser.host() {
        // Appel synchrone sur le thread UI ; 0 : toutes les entrées, cinquante au plus.
        host.navigation_entries(Some(&mut EntryVisitor::new(found.clone())), 0);
    }
    found.take()
}

/// Décalages de « Précédent » et « Suivant ».
pub(super) fn steps(browser: &Browser) -> (Option<i32>, Option<i32>) {
    let (at, errors) = entries(browser);
    history_steps(at, &errors)
}

fn go(browser: &Browser, step: Option<i32>) {
    match step {
        Some(-1) => browser.go_back(),
        Some(1) => browser.go_forward(),
        // CEF n'expose pas de saut dans l'historique.
        Some(step) => run_script(browser, &format!("history.go({step})")),
        None => {}
    }
}

impl Tabs {
    pub fn new(parent: HWND, context: RequestContext) -> Self {
        Self {
            parent,
            context,
            bounds: Cell::new(RECT::default()),
            shape: Cell::new((0, 0, 0)),
            panel: Cell::new(None),
            panel_left: Cell::new(0.0),
            shown: Cell::new(None),
            awaited: Cell::new(None),
            hushed: Cell::new(None),
            leaving: Cell::new(None),
            minimized: Cell::new(false),
            live: RefCell::new(Vec::new()),
            expected: RefCell::new(Vec::new()),
            adoptable: RefCell::new(Vec::new()),
            windows: RefCell::new(Vec::new()),
            held: RefCell::default(),
            asked_windows: Cell::new(None),
            questions: RefCell::new(Vec::new()),
            next_key: Cell::new(1),
            alive: Cell::new(0),
            quitting: Cell::new(false),
            dark: Cell::new(false),
            ahead: Cell::new(false),
            shown_ahead: RefCell::default(),
        }
    }

    fn with<R>(
        &self,
        test: impl Fn(&Live) -> bool,
        read: impl FnOnce(&mut Live) -> R,
    ) -> Option<R> {
        self.live
            .borrow_mut()
            .iter_mut()
            .find(|l| test(l))
            .map(read)
    }

    fn browser(&self, tab: TabId) -> Option<Browser> {
        self.with(|l| l.tab == tab, |l| l.browser.clone()).flatten()
    }

    fn shown_browser(&self) -> Option<Browser> {
        let shown = self.shown.get()?;
        self.with(
            |l| l.tab == shown && l.stage != Stage::Empty,
            |l| l.browser.clone(),
        )
        .flatten()
    }

    /// Onglet auquel un navigateur est rattaché.
    pub fn tab_of(&self, key: u32) -> Option<TabId> {
        self.with(|l| l.key == key, |l| l.tab)
    }

    /// Le même, d'après le numéro que CEF donne au navigateur.
    pub fn tab_in(&self, browser: i32) -> Option<TabId> {
        let it = |l: &Live| {
            l.browser
                .as_ref()
                .is_some_and(|b| b.identifier() == browser)
        };
        self.with(it, |l| l.tab)
    }

    fn new_key(&self) -> u32 {
        let key = self.next_key.get();
        self.next_key.set(key + 1);
        key
    }

    fn window_info(&self) -> WindowInfo {
        let b = self.bounds.get();
        let area = Rect {
            x: b.left,
            y: b.top,
            width: b.right - b.left,
            height: b.bottom - b.top,
        };
        let mut info = WindowInfo {
            runtime_style: RuntimeStyle::ALLOY,
            ..Default::default()
        }
        .set_as_child(sys::HWND(self.parent.cast()), &area);
        info.style &= !WS_VISIBLE;
        // Sans ce style, CEF donne le clavier à chaque navigateur créé, même masqué : les
        // raccourcis et la saisie d'adresse seraient perdus. `focus` le donne au bon moment.
        info.ex_style |= WS_EX_NOACTIVATE;
        info
    }

    /// Retire un navigateur ouvert par une page de la liste d'attente.
    fn take_opened(&self, key: u32) -> Option<Browser> {
        let mut waiting = self.adoptable.borrow_mut();
        waiting
            .iter()
            .position(|(k, _)| *k == key)
            .map(|at| waiting.swap_remove(at).1)
    }

    /// Donne un navigateur à un onglet. `opened` : celui que CEF a déjà créé pour une page.
    pub fn create(&self, app: &App, tab: TabId, url: &str, opened: Option<u32>) -> bool {
        if let Some(key) = opened {
            let Some(browser) = self.take_opened(key) else {
                // La page l'a déjà refermé.
                app.post(Event::Closed(tab));
                return true;
            };
            // Ce qui s'est chargé avant que l'onglet existe n'a été annoncé à personne.
            let frame = browser.main_frame();
            let arrived = frame.map(|f| CefString::from(&f.url()).to_string());
            if let Some(url) = arrived.filter(|url| !matches!(url.as_str(), "" | "about:blank")) {
                app.post(Event::Address { tab, url });
                if browser.is_loading() == 0 {
                    app.post(Event::Loading {
                        tab,
                        loading: false,
                        can_back: false,
                        can_forward: false,
                    });
                }
            }
            let live = Live::new(key, tab, Some(browser), Stage::Document);
            self.live.borrow_mut().push(live);
            log_info!(
                "tab_lifecycle",
                tab = tab,
                state = "adopted",
                alive = self.alive.get()
            );
            return true;
        }
        if url == Page::NewTab.url() && self.claim(app, tab) {
            return true;
        }
        let key = self.new_key();
        let live = Live::new(key, tab, None, Stage::Empty);
        self.live.borrow_mut().push(live);
        self.alive.set(self.alive.get() + 1);
        log_info!("browser_create_start", tab = tab, url = sanitize_url(url));
        let mut client = Some(AeroClient::new(key));
        let created = browser_host_create_browser(
            Some(&self.window_info()),
            client.as_mut(),
            Some(&CefString::from(url)),
            Some(&BrowserSettings::default()),
            None,
            Some(&mut self.context.clone()),
        );
        if created != 1 {
            log_error!("browser_create_failed", tab = tab, result = created);
            self.live.borrow_mut().retain(|l| l.key != key);
            self.alive.set(self.alive.get() - 1);
            if self.alive.get() == 0 {
                controller::abort("CEF could not create the browser.");
            }
            return false;
        }
        log_info!("browser_created", tab = tab);
        true
    }

    /// Garde une page « Nouvel onglet » déjà dessinée sous le bord de la fenêtre : ouvrir un
    /// onglet ne fait plus que la déplacer. Appelé quand AERO est au repos, autant de fois que
    /// nécessaire : chaque appel fait avancer la préparation d'une étape.
    pub fn prepare(&self, app: &App) {
        // La page que l'utilisateur attend passe d'abord ; son arrivée ramène ici. Chaque adresse
        // et chaque titre d'une page qui se charge changerait aussi celle-ci, pour rien.
        let loading = app.state.borrow().active().is_some_and(|t| t.loading);
        let waiting = self.awaited.get().is_some() || loading;
        if !self.ahead.get() || self.quitting.get() || self.minimized.get() || waiting {
            return;
        }
        let found = self.with(
            |l| l.tab == SPARE,
            |l| (l.browser.clone(), l.stage, l.ours == Some(Page::NewTab)),
        );
        match found {
            None => {
                *self.shown_ahead.borrow_mut() = app.newtab_data();
                self.create(app, SPARE, &Page::NewTab.url(), None);
            }
            Some((Some(browser), stage @ (Stage::Loaded | Stage::Painted), works)) => {
                let snapshot = app.newtab_data();
                // L'endroit où l'on s'est arrêté lui sera dit quand elle servira : chaque voyage la referait.
                let mut shown = self.shown_ahead.borrow_mut();
                shown.home.catch_up(&snapshot.home, true);
                let stale = *shown != snapshot;
                drop(shown);
                if stale && !works {
                    // Une page d'erreur : seul un nouveau chargement peut la remplacer.
                    *self.shown_ahead.borrow_mut() = snapshot;
                    self.with(|l| l.tab == SPARE, |l| l.stage = Stage::Document);
                    return browser.reload();
                }
                self.with(|l| l.tab == SPARE, |l| l.stage = Stage::Painted);
                self.put(&browser, false, SWP_NOZORDER);
                // Le thread réseau l'a servie avec les données d'un autre instant : à son arrivée, elle
                // reçoit toujours celles-ci.
                if works && (stale || stage == Stage::Loaded) {
                    if let Some(script) = pages::patch(&Page::NewTab.url(), &snapshot) {
                        run_script(&browser, &script);
                    }
                    run_script(&browser, "window.home?.rest()");
                    *self.shown_ahead.borrow_mut() = snapshot;
                }
            }
            // Elle se charge encore : son prochain événement ramène ici.
            Some(_) => {}
        }
    }

    /// Garde ou non une page d'avance.
    pub fn set_ahead(&self, app: &App, on: bool) {
        self.ahead.set(on);
        if !on {
            self.remove(app, SPARE);
        }
    }

    /// Donne à un onglet la page préparée d'avance. Faux s'il n'y en a pas.
    fn claim(&self, app: &App, tab: TabId) -> bool {
        let claimed = self.with(
            |l| l.tab == SPARE,
            |l| {
                l.tab = tab;
                let works = l.ours == Some(Page::NewTab);
                (l.browser.clone(), l.stage, works)
            },
        );
        let Some((browser, stage, works)) = claimed else {
            return false;
        };
        if stage < Stage::Loaded {
            app.awaits(tab);
        } else {
            // Sa fin de chargement n'a été annoncée à personne.
            app.post(Event::Loading {
                tab,
                loading: false,
                can_back: false,
                can_forward: false,
            });
            match browser {
                Some(browser) if works => {
                    // Un favori ou une visite de la dernière seconde.
                    let snapshot = app.newtab_data();
                    let mut shown = self.shown_ahead.borrow_mut();
                    shown.home.catch_up(&snapshot.home, true);
                    if *shown != snapshot {
                        if let Some(script) = pages::patch(&Page::NewTab.url(), &snapshot) {
                            run_script(&browser, &script);
                        }
                    }
                    let place = snapshot.home.whereabouts();
                    run_script(&browser, &format!("window.home?.wake({place})"));
                    *app.home.borrow_mut() = (tab, snapshot);
                }
                Some(browser) => browser.reload(),
                None => {}
            }
        }
        log_info!(
            "tab_lifecycle",
            tab = tab,
            state = "claimed",
            stage = format!("{stage:?}")
        );
        true
    }

    /// Prépare un navigateur que CEF va créer lui-même pour une page.
    pub fn expect(&self, origin: Origin) -> (Client, Option<WindowInfo>) {
        let key = self.new_key();
        let info = matches!(origin, Origin::Tab { .. }).then(|| self.window_info());
        self.expected.borrow_mut().push((key, origin));
        (AeroClient::new(key), info)
    }

    /// `on_after_created`.
    pub fn created(&self, app: &App, key: u32, browser: &Browser) {
        let expected = {
            let mut expected = self.expected.borrow_mut();
            expected
                .iter()
                .position(|(k, _)| *k == key)
                .map(|at| expected.swap_remove(at).1)
        };
        if expected.is_some() {
            self.alive.set(self.alive.get() + 1);
        }
        match expected {
            Some(_) if self.quitting.get() => return self.reject(app, key, browser),
            Some(Origin::Window) => {
                // Elle n'a pas été interrogée avec les autres.
                self.stay_open();
                self.windows.borrow_mut().push((key, browser.clone()));
                if let Some(hwnd) = child(browser) {
                    win32::dress(app, hwnd);
                    // Windows lui a donné le clavier avant que sa page existe.
                    // SAFETY: lecture de la fenêtre active de ce thread.
                    if let Some(host) = browser
                        .host()
                        .filter(|_| unsafe { GetActiveWindow() } == hwnd)
                    {
                        host.set_focus(1);
                    }
                }
                return;
            }
            Some(Origin::Tab {
                opener,
                url,
                background,
            }) => {
                set_awake(browser, !background);
                self.adoptable.borrow_mut().push((key, browser.clone()));
                app.post(Event::OpenedByPage {
                    tab: opener,
                    url,
                    background,
                    browser: Some(key),
                });
                return;
            }
            None => {}
        }
        let attached = self.with(
            |l| l.key == key,
            |l| {
                l.browser = Some(browser.clone());
                (l.tab, l.queued.take())
            },
        );
        match attached {
            // Endormie jusqu'à son chargement : elle se sait cachée, et ménage la carte graphique
            // qu'elle partage avec la page qu'on regarde.
            Some((SPARE, _)) => {
                set_awake(browser, false);
                self.put(browser, false, SWP_NOZORDER | SWP_SHOWWINDOW);
            }
            // Refermé pendant sa création, il dort en attendant de servir.
            Some((PANEL, _)) => {
                set_awake(browser, false);
                self.wake_panel();
            }
            Some((_, queued)) => {
                log_info!("browser_attached", count = self.alive.get());
                if let Some(url) = queued {
                    navigate(browser, &url);
                }
                if self.is_shown(key) && !self.minimized.get() {
                    self.reveal();
                } else {
                    set_awake(browser, false);
                }
            }
            // Onglet fermé ou parqué pendant la création.
            None => self.reject(app, key, browser),
        }
    }

    /// Referme un navigateur dont plus personne ne veut, au prochain tour de boucle : CEF n'a pas
    /// fini de le créer, le détruire pendant `on_after_created` ferait planter le processus.
    fn reject(&self, app: &App, key: u32, browser: &Browser) {
        self.adoptable.borrow_mut().push((key, browser.clone()));
        app.post(Event::Unclaimed(key));
    }

    /// Ferme un navigateur ouvert par une page si son onglet n'a pas été chargé (limite
    /// d'onglets vivants atteinte, ou page d'origine disparue), ou une fenêtre indépendante
    /// plantée.
    pub fn drop_unclaimed(&self, key: u32) {
        let windows = self.windows.borrow().clone();
        if let Some((_, browser)) = windows.iter().find(|(k, _)| *k == key) {
            self.discard_window(browser);
        } else if let Some(host) = self.take_opened(key).and_then(|b| b.host()) {
            host.close_browser(1);
        }
    }

    /// Détruit une fenêtre indépendante qui ne répond plus : CEF ignorerait `close_browser`.
    fn discard_window(&self, browser: &Browser) {
        if let Some(window) = child(browser) {
            // SAFETY: fenêtre CEF vivante, thread UI, hors de tout rappel CEF.
            unsafe { DestroyWindow(window) };
        }
    }

    /// Fait avancer un navigateur vers son affichage. Faux s'il a déjà dépassé cette étape.
    fn advance(&self, key: u32, stage: Stage) -> bool {
        let advanced = self.with(
            |l| l.key == key,
            |l| {
                let further = l.stage < stage;
                if further {
                    l.stage = stage;
                }
                further
            },
        );
        advanced == Some(true)
    }

    /// Un document est arrivé. Le premier d'un navigateur se peint hors de vue ; une autre page
    /// d'AERO aussi, en thème sombre : Chromium change de processus, sa surface redevient blanche.
    pub fn ready(&self, app: &App, key: u32, ours: Option<Page>) {
        let blank = ours.is_some() && self.dark.get() && self.is_shown(key);
        let again = self.with(
            |l| l.key == key,
            |l| {
                let again = l.ours != ours && blank && l.stage == Stage::Painted;
                l.ours = ours;
                if again {
                    l.stage = Stage::Document;
                }
                again
            },
        );
        if again == Some(true) {
            self.position(0);
            self.uncover();
            return self.await_paint();
        }
        if self.advance(key, Stage::Document) && self.is_shown(key) {
            if win32::page_focus_allowed(app) {
                self.focus();
            }
            self.await_paint();
        }
    }

    pub fn is_panel(&self, key: u32) -> bool {
        self.tab_of(key) == Some(PANEL)
    }

    /// Met le panneau de l'assistant à sa place, ou le retire. La page le découvre et le recouvre
    /// en glissant : il est toujours derrière elle. Son navigateur naît à la première ouverture.
    pub fn place_panel(&self, app: &App, place: Option<(RECT, i32)>) {
        let sides = |(r, radius): (RECT, i32)| (r.left, r.top, r.right, r.bottom, radius);
        let before = self.panel.get();
        if before.map(sides) == place.map(sides) || self.quitting.get() {
            return;
        }
        self.panel.set(place);
        match (before, place) {
            (_, None) => {
                self.panel_left.set(now());
                self.sleep(PANEL);
            }
            (Some(_), Some(_)) => self.put_panel(0),
            (None, Some(_)) if self.with(|l| l.tab == PANEL, |_| ()).is_some() => {
                self.wake_panel();
            }
            (None, Some(_)) => {
                if !self.create(app, PANEL, &Page::Chat.url(), None) {
                    app.post(Event::Notice("The assistant couldn’t be opened"));
                }
            }
        }
    }

    fn wake_panel(&self) {
        let browser = self.browser(PANEL).filter(|_| !self.minimized.get());
        if let Some(browser) = browser.filter(|_| self.panel.get().is_some()) {
            set_awake(&browser, true);
            self.put_panel(SWP_SHOWWINDOW);
            self.await_panel();
        }
    }

    /// Comme `position` : sous le bord de la fenêtre tant qu'il n'a rien peint.
    fn put_panel(&self, flags: SET_WINDOW_POS_FLAGS) {
        let found = self.with(
            |l| l.tab == PANEL,
            |l| (l.browser.clone(), l.stage == Stage::Painted),
        );
        let (Some((Some(browser), painted)), Some((r, radius))) = (found, self.panel.get()) else {
            return;
        };
        let Some(hwnd) = child(&browser) else { return };
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        let top = if painted { r.top } else { self.shape.get().1 };
        round_corners(hwnd, (width, height), radius, true, true);
        let flags = SWP_NOACTIVATE | flags;
        // SAFETY: fenêtre enfant CEF vivante, thread UI.
        unsafe { SetWindowPos(hwnd, HWND_BOTTOM, r.left, top, width, height, flags) };
    }

    /// Une surface neuve est blanche, son panneau ne l'est jamais : elle peint d'abord hors de vue,
    /// dans les deux thèmes.
    fn await_panel(&self) {
        let delay = self.with(|l| l.tab == PANEL, |l| paint_delay(l.stage));
        if let Some(delay) = delay.flatten().filter(|_| self.panel.get().is_some()) {
            // SAFETY: fenêtre principale vivante ; un nouvel appel remplace le délai en cours.
            unsafe { SetTimer(self.parent, win32::TIMER_PANEL, delay, None) };
        }
    }

    pub fn panel_painted(&self) {
        let ready = |l: &Live| l.tab == PANEL && !matches!(l.stage, Stage::Empty | Stage::Painted);
        if self.panel.get().is_some() && !self.minimized.get() {
            self.with(ready, |l| l.stage = Stage::Painted);
            self.put_panel(0);
        }
    }

    /// Donne le clavier au panneau. `compose` : dans son champ, et non là où il l'avait laissé.
    pub fn focus_panel(&self, compose: bool) {
        let found = self.with(
            |l| l.tab == PANEL && l.stage != Stage::Empty,
            |l| l.browser.clone(),
        );
        if let Some(browser) = found.flatten() {
            if let Some(host) = browser.host() {
                host.set_focus(1);
            }
            if compose {
                run_script(&browser, COMPOSE);
            }
        }
    }

    /// Panneau fermé depuis assez longtemps, ou mémoire rare : AERO lui demande s'il retient une
    /// question commencée. `probed` le ferme sinon.
    pub fn tire_panel(&self, tight: bool) {
        let late = tight || now() - self.panel_left.get() > PANEL_REST;
        if late && self.panel.get().is_none() {
            self.probe(PANEL, false);
        }
    }

    /// Réponse à `tire_panel`.
    pub fn retire_panel(&self, app: &App, hold: Hold) {
        if hold == Hold::Free && self.panel.get().is_none() {
            self.park(app, PANEL);
        }
    }

    /// L'accueil retient son courant tant que la marée le couvre : la carte est à elle.
    pub fn hush(&self, on: bool) {
        // Celui qui attendait, même si un autre onglet s'est ouvert depuis.
        if let Some(tab) = if on {
            self.shown.get()
        } else {
            self.hushed.take()
        } {
            self.patch(
                tab,
                &format!("document.documentElement.toggleAttribute('data-wait',{on})"),
            );
            self.hushed.set(on.then_some(tab));
        }
    }

    /// Une page a fini de se charger : sa première image suit de quelques millisecondes.
    pub fn loaded(&self, app: &App, key: u32) {
        if !self.advance(key, Stage::Loaded) {
            return; // Une action de la page, interceptée, la dit aussi « chargée ».
        }
        if self.is_shown(key) {
            self.await_paint();
        } else if self.is_panel(key) {
            self.await_panel();
            // On l'a ouvert pour écrire, et son champ vient d'arriver.
            if win32::chat_focus_allowed(app) {
                self.focus_panel(true);
            }
        } else if self.tab_of(key) == Some(SPARE) {
            if let Some(browser) = self.browser(SPARE) {
                set_awake(&browser, true); // elle peint, prête à servir
            }
        }
    }

    /// Une surface neuve ou réveillée reste blanche jusqu'à la première image de la page, ce qui
    /// éblouit en thème sombre : elle peint d'abord hors de vue.
    // ponytail: CEF n'annonce pas la première image, un délai mesuré la remplace.
    fn await_paint(&self) {
        let shown = self.shown.get();
        let stage = self.with(|l| Some(l.tab) == shown, |l| l.stage);
        let Some(delay) = stage.and_then(paint_delay) else {
            return;
        };
        if self.dark.get() || stage == Some(Stage::Asleep) {
            // SAFETY: fenêtre principale vivante ; un nouvel appel remplace le délai en cours.
            unsafe { SetTimer(self.parent, win32::TIMER_PAINT, delay, None) };
        } else {
            self.painted();
        }
    }

    /// Met en place la surface de l'onglet affiché.
    pub fn painted(&self) {
        let shown = self.shown.get();
        let key = self.with(
            |l| Some(l.tab) == shown && l.stage != Stage::Empty,
            |l| l.key,
        );
        if key.is_some_and(|key| self.advance(key, Stage::Painted)) {
            self.position(0);
            self.arrived();
        }
    }

    /// La page demandée est à l'écran.
    fn arrived(&self) {
        self.retire();
        if let Some(since) = self.awaited.take() {
            log_info!("page_shown", ms = (now() - since).round());
            win32::prepare_later(self.parent);
        }
    }

    fn reveal(&self) {
        // Fenêtre réduite : la page dort jusqu'à la restauration.
        if self.minimized.get() {
            return;
        }
        if let Some(browser) = self.shown.get().and_then(|tab| self.browser(tab)) {
            set_awake(&browser, true);
            self.position(SWP_SHOWWINDOW);
        }
    }

    /// La fenêtre est réduite ou restaurée : la page suit, Chromium ne le voit pas seul. Vrai si
    /// cela vient de changer.
    pub fn minimized(&self, on: bool) -> bool {
        if self.minimized.replace(on) == on {
            return false;
        }
        if !on {
            // Une page qui s'est chargée entre-temps n'a encore rien dessiné.
            let shown = self.shown.get();
            self.with(
                |l| Some(l.tab) == shown && l.stage == Stage::Painted,
                |l| l.stage = Stage::Asleep,
            );
            self.reveal();
            self.await_paint();
            self.wake_panel();
        } else {
            if let Some(tab) = self.shown.get() {
                self.sleep(tab);
            }
            self.sleep(PANEL);
        }
        true
    }

    /// Place la surface de l'onglet affiché, ou la garde sous le bord de la fenêtre tant que la
    /// page n'a rien peint : Chromium ne dessine que dans une fenêtre visible.
    fn position(&self, flags: SET_WINDOW_POS_FLAGS) {
        let shown = self.shown.get();
        let found = self.with(
            |l| Some(l.tab) == shown,
            |l| (l.browser.clone(), l.stage == Stage::Painted),
        );
        if let Some((Some(browser), painted)) = found {
            self.put(&browser, painted, flags);
        }
    }

    /// Met une surface à la place de la page, ou juste sous le bord de la fenêtre.
    fn put(&self, browser: &Browser, visible: bool, flags: SET_WINDOW_POS_FLAGS) {
        let Some(hwnd) = child(browser) else { return };
        let b = self.bounds.get();
        let (radius, below, edge) = self.shape.get();
        let top = if visible { b.top } else { below };
        let size = (b.right.min(edge) - b.left, b.bottom - b.top);
        round_corners(hwnd, size, radius, false, b.right <= edge);
        // SAFETY: fenêtre enfant CEF vivante, thread UI.
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOP,
                b.left,
                top,
                b.right - b.left,
                b.bottom - b.top,
                SWP_NOACTIVATE | flags,
            );
        }
    }

    /// Affiche un onglet. Le précédent reste à l'écran jusqu'à ce que sa page soit dessinée,
    /// sauf si elle doit encore se charger : le fond de la coque la remplace alors.
    pub fn show(&self, tab: TabId) {
        let previous = self.shown.replace(Some(tab)).filter(|p| *p != tab);
        self.awaited.set(Some(now()));
        if let Some(previous) = previous.filter(|p| self.browser(*p).is_some()) {
            if self.with(|l| l.tab == previous, |l| l.stage) == Some(Stage::Painted) {
                self.retire();
                self.leaving.set(Some(Leaving::Tab(previous)));
            } else {
                // Elle n'est jamais arrivée à l'écran : celle qui s'y trouve y reste.
                self.sleep(previous);
            }
        }
        self.reveal();
        self.await_paint();
        match self.with(|l| l.tab == tab, |l| l.stage) {
            Some(Stage::Painted) => self.arrived(),
            Some(Stage::Loaded | Stage::Asleep) => {}
            _ => self.retire(),
        }
        log_info!(
            "tab_lifecycle",
            tab = tab,
            state = "active",
            alive = self.alive.get()
        );
    }

    /// Fait disparaître la page que `show` a remplacée.
    fn retire(&self) {
        match self.leaving.take() {
            Some(Leaving::Tab(tab)) if self.shown.get() != Some(tab) => self.sleep(tab),
            Some(Leaving::Closed(surface)) => self.destroy(surface),
            _ => {}
        }
    }

    fn sleep(&self, tab: TabId) {
        self.with(
            |l| l.tab == tab && l.stage == Stage::Painted,
            |l| l.stage = Stage::Asleep,
        );
        if let Some(browser) = self.browser(tab) {
            self.hide(&browser);
        }
    }

    /// Détruit la surface d'un onglet fermé ; CEF poursuit avec `on_before_close`.
    fn destroy(&self, surface: HWND) {
        // SAFETY: fenêtre enfant d'un navigateur qui a accepté sa fermeture, thread UI.
        unsafe { DestroyWindow(surface) };
        self.uncover();
    }

    fn hide(&self, browser: &Browser) {
        if let Some(hwnd) = child(browser) {
            // SAFETY: fenêtre enfant CEF vivante, thread UI.
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            self.uncover();
            set_awake(browser, false);
        }
    }

    /// Repeint la zone qu'une surface vient de libérer sans attendre `WM_PAINT`, moins
    /// prioritaire que CEF : elle montrerait jusque-là le gris de Chromium.
    fn uncover(&self) {
        // SAFETY: fenêtre principale vivante, rectangle valide pendant l'appel.
        unsafe {
            RedrawWindow(
                self.parent,
                &self.bounds.get(),
                ptr::null_mut(),
                RDW_INVALIDATE | RDW_UPDATENOW | RDW_NOCHILDREN,
            )
        };
    }

    /// Zone réservée à la page, en pixels de la fenêtre principale ; `shape` : voir ce champ.
    /// `active` : l'onglet choisi, que `show` n'a peut-être pas encore affiché.
    pub fn place(&self, active: Option<TabId>, bounds: RECT, shape: (i32, i32, i32)) {
        let before = self.bounds.replace(bounds);
        let shaped = self.shape.replace(shape) != shape;
        let fixed =
            (before.left, before.top, before.bottom) == (bounds.left, bounds.top, bounds.bottom);
        let same = fixed && before.right == bounds.right;
        // Le panneau vient ou s'en va avec l'onglet choisi : la page quittée ne se recompose pas
        // pour ses dernières images. Au sortir du plein écran, elle suit : elle couvrirait la coque.
        let quit = fixed && self.shown.get() != active;
        // Le panneau qui s'ouvre ne change que le bord où la page est coupée.
        if (!same || shaped) && !quit {
            self.position(SWP_NOZORDER);
        }
        if !same {
            win32::prepare_later(self.parent);
        }
    }

    pub fn focus(&self) {
        if let Some(host) = self.shown_browser().and_then(|b| b.host()) {
            host.set_focus(1);
        }
    }

    pub fn is_shown(&self, key: u32) -> bool {
        self.tab_of(key)
            .is_some_and(|tab| Some(tab) == self.shown.get())
    }

    /// Referme les listes déroulantes des pages quand la fenêtre bouge.
    pub fn window_moved(&self) {
        if let Some(host) = self.shown_browser().and_then(|b| b.host()) {
            host.notify_move_or_resize_started();
        }
    }

    pub fn exit_fullscreen(&self) {
        if let Some(host) = self.shown_browser().and_then(|b| b.host()) {
            host.exit_fullscreen(1);
        }
    }

    pub fn load(&self, tab: TabId, url: &str) {
        log_info!("navigate_requested", tab = tab, url = sanitize_url(url));
        match self.browser(tab) {
            Some(browser) => navigate(&browser, url),
            None => {
                self.with(|l| l.tab == tab, |l| l.queued = Some(url.to_string()));
            }
        }
    }

    /// Navigateur visé par un bouton ou un raccourci de navigation.
    fn target(&self, tab: TabId, action: &str) -> Option<Browser> {
        let browser = self.browser(tab);
        match browser {
            Some(_) => log_debug!("nav_action", tab = tab, action = action),
            None => log_debug!(
                "nav_action_ignored",
                tab = tab,
                action = action,
                reason = "no_browser"
            ),
        }
        browser
    }

    /// `linking` : c'est l'onglet où la personne relie son compte. Chromium saute en silence une page
    /// quittée sans un geste de sa part, celle où AERO a choisi Google pour elle ; un script y revient.
    pub fn back(&self, tab: TabId, linking: bool) {
        let Some(browser) = self.target(tab, "back") else {
            return;
        };
        match steps(&browser).0 {
            Some(step) if linking => run_script(&browser, &format!("history.go({step})")),
            step => go(&browser, step),
        }
    }

    pub fn forward(&self, tab: TabId) {
        if let Some(browser) = self.target(tab, "forward") {
            go(&browser, steps(&browser).1);
        }
    }

    pub fn reload(&self, tab: TabId, hard: bool) {
        let on_error = |browser: &Browser| {
            let (at, errors) = entries(browser);
            errors.get(at) == Some(&true)
        };
        match self.target(tab, "reload") {
            // Revenir à l'entrée de l'échec redemande son adresse sans empiler une visite.
            Some(browser) if on_error(&browser) => browser.go_back(),
            Some(browser) if hard => browser.reload_ignore_cache(),
            Some(browser) => browser.reload(),
            None => {}
        }
    }

    pub fn stop(&self, tab: TabId) {
        if let Some(browser) = self.target(tab, "stop") {
            browser.stop_load();
        }
    }

    /// Exécute un script d'AERO dans une page interne, si c'est bien elle qui est affichée.
    pub fn patch(&self, tab: TabId, script: &str) {
        let browser = self.browser(tab).filter(|b| internal_url(b).is_some());
        if let Some(browser) = browser {
            run_script(&browser, script);
        }
    }

    /// Adresse de la page interne affichée. Celle d'une page d'erreur n'est pas celle de l'onglet.
    pub fn internal_url(&self, tab: TabId) -> Option<String> {
        internal_url(&self.browser(tab)?)
    }

    /// Ramène une page rechargée là où elle avait été laissée.
    pub fn bring_back(&self, tab: TabId, spot: Spot) {
        if let Some(browser) = self.browser(tab) {
            let script = RETURN.replace("SCROLL", &spot.scroll.to_string());
            let script = script.replace("SECONDS", &spot.seconds.to_string());
            run_script(
                &browser,
                &script.replace("PLAYER", &spot.player.to_string()),
            );
        }
    }

    /// Navigateur d'un onglet, s'il est vivant.
    pub fn live(&self, tab: TabId) -> Option<Browser> {
        self.browser(tab)
    }

    /// Ouvre la boîte de Windows : un fichier à lire, ou l'endroit où en écrire un (`save`).
    /// `what` : titre, nom proposé, extension.
    pub fn pick(
        &self,
        (title, name, extension): (&str, &str, &str),
        save: bool,
        done: impl FnOnce(&App, PathBuf) + 'static,
    ) {
        let Some(host) = self.shown_browser().and_then(|b| b.host()) else {
            return;
        };
        let mode = if save {
            FileDialogMode::SAVE
        } else {
            FileDialogMode::OPEN
        };
        let mut filters = CefStringList::new();
        filters.append(extension);
        let done: Picked = Box::new(done);
        host.run_file_dialog(
            mode,
            Some(&CefString::from(title)),
            Some(&CefString::from(name)),
            Some(&mut filters),
            Some(&mut AeroPick::new(Rc::new(RefCell::new(Some(done))))),
        );
    }

    /// Action choisie dans le menu de la page affichée.
    pub fn act(&self, act: &PageAct) {
        let Some(browser) = self.shown_browser() else {
            return;
        };
        let frame = browser.focused_frame().or_else(|| browser.main_frame());
        let (Some(frame), Some(host)) = (frame, browser.host()) else {
            return;
        };
        let with = |text: &str, run: &dyn Fn(Option<&CefString>)| run(Some(&CefString::from(text)));
        match act {
            PageAct::Undo => frame.undo(),
            PageAct::Redo => frame.redo(),
            PageAct::Cut => frame.cut(),
            PageAct::Copy => frame.copy(),
            PageAct::Paste => frame.paste(),
            PageAct::PastePlain => frame.paste_and_match_style(),
            PageAct::SelectAll => frame.select_all(),
            PageAct::Print => host.print(),
            PageAct::Save(url) => with(url, &|url| host.start_download(url)),
            PageAct::Correct(word) => with(word, &|word| host.replace_misspelling(word)),
            PageAct::Learn(word) => with(word, &|word| host.add_word_to_dictionary(word)),
        }
    }

    /// Autorité qui garantit l'identité du site affiché, et date de fin de son certificat.
    pub fn certificate(&self) -> Option<(String, String)> {
        let entry = self.shown_browser()?.host()?.visible_navigation_entry()?;
        let certificate = entry.sslstatus()?.x509_certificate()?;
        let issuer = CefString::from(&certificate.issuer()?.display_name()).to_string();
        // Microsecondes depuis 1601.
        let end = certificate.valid_expiry().val / 1_000_000 - 11_644_473_600;
        Some((issuer, dates::date(end.div_euclid(dates::DAY), french())))
    }

    /// Thème suivi par les pages web (`prefers-color-scheme`) et par les pages internes.
    pub fn set_theme(&self, dark: bool) {
        self.dark.set(dark);
        let variant = if dark {
            ColorVariant::DARK
        } else {
            ColorVariant::LIGHT
        };
        self.context.set_chrome_color_scheme(variant, 0);
        let internal = controller::app()
            .map(|app| app.internal_tabs())
            .unwrap_or_default();
        let script = if dark {
            "document.documentElement.dataset.theme='dark'"
        } else {
            "document.documentElement.dataset.theme='light'"
        };
        let internal = internal.into_iter().chain([SPARE, PANEL]);
        for browser in internal.filter_map(|tab| self.browser(tab)) {
            run_script(&browser, script);
        }
    }

    /// Demande à la page de se fermer. `force` : second essai. Il ne compte que si la page a eu
    /// le temps de répondre, sinon un double clic sur la croix perdrait un brouillon.
    pub fn close(&self, app: &App, tab: TabId, force: bool) {
        let (key, late) = self
            .with(
                |l| l.tab == tab,
                |l| {
                    if !force {
                        l.asked = now();
                    }
                    (l.key, l.stuck || now() - l.asked > PATIENCE)
                },
            )
            .unwrap_or_default();
        let asking = self.asks_already(app, key);
        let forced = late && !asking;
        log_info!("close_requested", tab = tab, forced = forced);
        match self.browser(tab) {
            Some(_) if asking => {}
            // Seule la destruction de sa surface ferme une page qui ne répond plus.
            Some(browser) if forced => {
                self.closing(app, key, &browser);
            }
            Some(browser) => {
                if let Some(host) = browser.host() {
                    host.close_browser(0);
                }
            }
            // Pas encore créé : `created` le refermera, faute d'onglet.
            None => {
                self.live.borrow_mut().retain(|l| l.tab != tab);
                app.post(Event::Closed(tab));
            }
        }
    }

    /// Ferme sans condition un navigateur retiré de `live`. Une page déjà interrogée attend
    /// peut-être sans fin, comme dans `close`.
    fn discard(&self, app: &App, live: Live) {
        let Some(browser) = live.browser else { return };
        self.dismiss(app, live.key);
        if live.stuck || live.asked > 0.0 {
            self.closing(app, live.key, &browser);
        } else if let Some(host) = browser.host() {
            host.close_browser(1);
        }
    }

    pub fn park(&self, app: &App, tab: TabId) {
        log_info!(
            "tab_lifecycle",
            tab = tab,
            state = "parked",
            alive = self.alive.get()
        );
        self.remove(app, tab);
    }

    /// Demande à une page si la décharger se remarquerait : elle joue un son, filme ou retient une
    /// saisie. La réponse est l'événement `Probed` ; sans réponse, la page reste.
    pub fn probe(&self, tab: TabId, leaving: bool) {
        let found = self.with(
            |l| l.tab == tab,
            |l| (l.key, l.capture, l.browser.as_ref().and_then(|b| b.host())),
        );
        let Some((key, capture, Some(host))) = found else {
            return;
        };
        if capture {
            if let Some(app) = controller::app() {
                let report = Report {
                    hold: Hold::Playing,
                    ..Report::default()
                };
                app.post(Event::Probed { tab, report });
            }
            return;
        }
        let script = PROBE.replace("LEAVING", if leaving { "true" } else { "false" });
        let id = Rc::new(Cell::new(0));
        let mut observer = ProbeObserver::new(key, id.clone());
        let waiting = host.add_dev_tools_message_observer(Some(&mut observer));
        self.with(|l| l.key == key, |l| l.probe = waiting);
        evaluate(&host, &script, &id);
    }

    /// La réponse est arrivée : Chromium cesse d'inspecter la page.
    pub fn probed(&self, tab: TabId) {
        let done = self.with(|l| l.tab == tab, |l| l.probe.take());
        // Détruite ici, hors de l'emprunt.
        drop(done);
    }

    /// Lit la page web de cet onglet pour l'assistant. `done` la reçoit, ou rien si elle n'a pas de
    /// texte ou a laissé sa place entre-temps ; une page figée ne répond jamais. Faux si rien ne peut
    /// être lu : `done` n'est alors pas appelée.
    pub fn read(&self, tab: TabId, done: impl FnOnce(&App, Option<Reading>) + 'static) -> bool {
        let found = self.with(|l| l.tab == tab, |l| Some((l.key, l.browser.clone()?)));
        let Some((key, browser)) = found.flatten() else {
            return false;
        };
        let url = address(&browser).filter(|url| is_web(url));
        let (Some(url), Some(host)) = (url, browser.host()) else {
            return false;
        };
        let id = Rc::new(Cell::new(0));
        let mut observer = ReadObserver::new(key, id.clone());
        let reader = Reader {
            url,
            watch: host.add_dev_tools_message_observer(Some(&mut observer)),
            done: Box::new(done),
        };
        let old = self.with(|l| l.key == key, |l| l.reader.replace(reader));
        // Détruit ici, hors de l'emprunt.
        drop(old);
        evaluate(&host, &READ.replace("ROOM", &ROOM.to_string()), &id)
    }

    /// La page a répondu à `READ`. Sans rien d'utile, son texte brut est demandé à Chromium.
    fn heard(&self, app: &App, key: u32, reply: &str) {
        let found = self.with(
            |l| l.key == key,
            |l| {
                let reader = l.reader.as_mut()?;
                Some((reader.watch.take(), reader.url.clone(), l.browser.clone()?))
            },
        );
        let Some((watch, url, browser)) = found.flatten() else {
            return;
        };
        drop(watch);
        match (Reading::from_page(&url, reply), browser.main_frame()) {
            (None, Some(frame)) => frame.text(Some(&mut TextVisitor::new(key))),
            (page, _) => self.told(app, key, page),
        }
    }

    fn told(&self, app: &App, key: u32, page: Option<Reading>) {
        let found = self.with(
            |l| l.key == key,
            |l| Some((l.reader.take()?, l.browser.clone()?)),
        );
        if let Some((reader, browser)) = found.flatten() {
            let same = address(&browser).as_ref() == Some(&reader.url);
            let page = page.filter(|_| same).map(|mut page| {
                if page.title.is_empty() {
                    page.title = host_of(&reader.url).to_string();
                }
                page.url = reader.url;
                page
            });
            (reader.done)(app, page);
        }
    }

    /// Une page commence ou cesse de filmer ou d'enregistrer.
    pub fn capturing(&self, key: u32, on: bool) {
        self.with(|l| l.key == key, |l| l.capture = on);
    }

    /// Ferme sans condition le navigateur d'un onglet, s'il en a un.
    fn remove(&self, app: &App, tab: TabId) {
        let entry = {
            let mut live = self.live.borrow_mut();
            live.iter()
                .position(|l| l.tab == tab)
                .map(|at| live.swap_remove(at))
        };
        if let Some(live) = entry {
            if let Some(browser) = &live.browser {
                self.hide(browser);
            }
            self.discard(app, live);
        }
    }

    /// Ferme tout sans condition ; `closed` termine l'application après le dernier.
    pub fn close_all(&self, app: &App) {
        self.quitting.set(true);
        profile::closing();
        log_info!("close_all", alive = self.alive.get());
        if self.alive.get() == 0 {
            self.finish(app);
        }
        self.retire();
        // Copie : chaque fermeture rappelle `closing` et `closed`, qui modifient les listes.
        for live in self.live.take() {
            self.discard(app, live);
        }
        self.release(|_| false);
        for host in self.adoptable.take().iter().filter_map(|(_, b)| b.host()) {
            host.close_browser(1);
        }
        // Il n'en reste que si une page vient encore d'en ouvrir une.
        let windows = self.windows.borrow().clone();
        for (key, browser) in windows {
            self.dismiss(app, key);
            self.discard_window(&browser);
        }
    }

    pub fn quitting(&self) -> bool {
        self.quitting.get()
    }

    /// Plus aucun navigateur : CEF peut s'arrêter.
    pub fn idle(&self) -> bool {
        self.alive.get() == 0
    }

    fn finish(&self, app: &App) {
        // SAFETY: la fenêtre est détruite au retour dans la boucle, hors des rappels CEF.
        unsafe { PostMessageW(app.window.hwnd, win32::WM_APP_FINISH, 0, 0) };
    }

    pub fn is_window(&self, key: u32) -> bool {
        self.windows.borrow().iter().any(|(k, _)| *k == key)
    }

    /// Demande aux fenêtres indépendantes de se fermer avant AERO, comme leur bouton Fermer :
    /// leur page peut retenir un brouillon. Une seule question à la fois, car les pages d'un même
    /// site partagent leur moteur, que la question de l'une bloque ; `closed` passe à la suivante.
    /// Faux s'il n'y en a plus.
    pub fn close_windows(&self, app: &App) -> bool {
        let windows = self.windows.borrow().clone();
        let Some((_, first)) = windows.first() else {
            return false;
        };
        let questions = self
            .questions
            .borrow()
            .iter()
            .map(|q| q.key)
            .collect::<Vec<_>>();
        if questions.iter().any(|&key| !self.is_window(key)) {
            // Celle d'un onglet doit d'abord recevoir sa réponse.
            self.announce(app);
            return true;
        }
        // Noté avant tout : `closed` peut suivre aussitôt.
        let asked = self.asked_windows.get();
        self.asked_windows.set(asked.or(Some(now())));
        if questions.iter().any(|&key| self.asks_already(app, key)) {
            return true;
        }
        match asked {
            None => {
                if let Some(hwnd) = child(first) {
                    // SAFETY: fenêtre vivante ; le message est traité au prochain tour de boucle.
                    unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
                }
            }
            // Second essai : elle ne répond plus.
            Some(at) if now() - at > PATIENCE => self.discard_window(first),
            Some(_) => {}
        }
        true
    }

    /// L'utilisateur se sert encore d'AERO : il ne se fermera pas avec sa dernière fenêtre.
    pub fn stay_open(&self) {
        self.asked_windows.set(None);
    }

    /// Une page retient des modifications : Chromium attend `callback` avant de la quitter.
    pub fn ask(
        &self,
        app: &App,
        key: u32,
        browser: &Browser,
        menu: Menu,
        callback: &JsdialogCallback,
    ) {
        self.questions.borrow_mut().push(Question {
            key,
            browser: browser.clone(),
            menu,
            callback: callback.clone(),
            close: false,
        });
        self.announce(app);
    }

    /// Demande l'affichage de la première question ; déjà affichée, elle repasse devant.
    pub fn announce(&self, app: &App) {
        let first = self.questions.borrow().first().map(|q| q.key);
        if let Some(key) = first {
            app.post(Event::UnloadPrompt(self.tab_of(key)));
        }
    }

    /// Vrai si cette page attend déjà une réponse, qui vaudra aussi pour sa fermeture. Lui
    /// redemander de se fermer serait dangereux : bloquée par sa question, elle passerait pour
    /// trop lente et Chromium la fermerait sans attendre.
    fn asks_already(&self, app: &App, key: u32) -> bool {
        let mut questions = self.questions.borrow_mut();
        let found = questions.iter_mut().find(|q| q.key == key);
        let asking = found.map(|q| q.close = true).is_some();
        drop(questions);
        if asking {
            self.announce(app);
        }
        asking
    }

    /// Affiche la première question devant la fenêtre de sa page.
    pub fn show_question(&self, app: &App) {
        let first = self
            .questions
            .borrow()
            .first()
            .map(|q| (q.key, q.browser.clone(), q.menu.clone()));
        if let Some((key, browser, menu)) = first {
            let window = child(&browser).filter(|_| self.is_window(key));
            win32::ask(app, window.unwrap_or(self.parent), menu);
        }
    }

    /// Répond à la page et retire sa question ; la suivante prend sa place à l'écran.
    fn settle(&self, app: &App, at: usize, leave: bool) -> Question {
        let question = self.questions.borrow_mut().remove(at);
        // Avant de rendre la fenêtre : Chromium refuse le clavier à une page qui attend encore.
        question.callback.cont(leave.into(), None);
        if at == 0 {
            win32::end_question(app);
            self.announce(app);
        }
        question
    }

    /// L'utilisateur a répondu à la question affichée.
    pub fn answer(&self, app: &App, leave: bool) {
        if self.questions.borrow().is_empty() {
            return;
        }
        log_info!("unload_prompt_answered", leave = leave);
        self.conclude(app, 0, leave);
    }

    /// Chromium retire lui-même la question d'une page, par exemple si l'une de ses parties
    /// change. Personne n'a accepté de la quitter : elle reste ouverte.
    pub fn withdraw(&self, app: &App, key: u32) {
        if let Some(at) = self.question_of(key) {
            log_info!("unload_prompt_dropped");
            self.conclude(app, at, false);
        }
    }

    fn question_of(&self, key: u32) -> Option<usize> {
        self.questions.borrow().iter().position(|q| q.key == key)
    }

    fn conclude(&self, app: &App, at: usize, leave: bool) {
        let question = self.settle(app, at, leave);
        if !leave {
            self.with(|l| l.key == question.key, |l| l.asked = 0.0);
            self.stay_open();
            if let Some(tab) = self.tab_of(question.key) {
                app.post(Event::Stays(tab));
            }
        }
        if let Some(host) = question.browser.host().filter(|_| leave && question.close) {
            host.close_browser(1);
        }
    }

    /// Une page se ferme ou a planté : sa question n'a plus d'objet. Vrai si elle en avait une.
    fn dismiss(&self, app: &App, key: u32) -> bool {
        let found = self.question_of(key);
        if let Some(at) = found {
            log_info!("unload_prompt_dropped");
            self.settle(app, at, true);
        }
        found.is_some()
    }

    /// Le moteur d'une page est tombé. Si elle attendait une réponse pour se fermer, CEF
    /// l'attendra toujours : un onglet montre son erreur et se fermera de force, une fenêtre
    /// indépendante disparaît.
    pub fn crashed(&self, app: &App, key: u32) {
        if self.tab_of(key) == Some(SPARE) {
            // La refaire pourrait la faire tomber sans fin.
            self.ahead.set(false);
            self.park(app, SPARE);
        }
        if self.is_panel(key) {
            // Il ne revient que si on le rouvre, pour la même raison ; sa conversation est dans AERO.
            self.park(app, PANEL);
            if self.panel.get().is_some() {
                app.post(Event::Command(Command::ToggleAssistant));
                app.post(Event::Notice(
                    "The assistant stopped. Open it again to carry on",
                ));
            }
        }
        if !self.dismiss(app, key) {
            return;
        }
        if self.is_window(key) {
            app.post(Event::Unclaimed(key));
        } else {
            self.with(|l| l.key == key, |l| l.stuck |= l.asked > 0.0);
        }
    }

    /// `do_close` : la page accepte de se fermer. Détruit la surface de ce seul navigateur,
    /// jamais la fenêtre principale. Faux pour une fenêtre indépendante, que CEF ferme.
    pub fn closing(&self, app: &App, key: u32, browser: &Browser) -> bool {
        // Une page qui met plus d'une demi-seconde à poser sa question se ferme sans réponse.
        self.dismiss(app, key);
        let held = self.hold(app, key, browser);
        if self.is_window(key) {
            return held;
        }
        let tab = self.tab_of(key);
        let painted = self.with(|l| l.key == key, |l| l.stage) == Some(Stage::Painted);
        self.live.borrow_mut().retain(|l| l.key != key);
        log_info!(
            "browser_do_close",
            action = if held { "hold" } else { "destroy_child" },
            tab_closed = tab.is_some()
        );
        // La page à l'écran attend sa remplaçante : `show` ou `close_all` suit `Closed`.
        let stays = painted && !held && tab == self.shown.get() && !self.quitting.get();
        let surface = child(browser).filter(|_| !held);
        if stays {
            self.retire();
            self.leaving.set(surface.map(Leaving::Closed));
        }
        if let Some(tab) = tab {
            app.post(Event::Closed(tab));
        }
        if let Some(surface) = surface.filter(|_| !stays) {
            self.destroy(surface);
        }
        true
    }

    /// Cache une page qui se ferme au lieu de la détruire, si elle télécharge encore.
    fn hold(&self, app: &App, key: u32, browser: &Browser) -> bool {
        let leaving = self.quitting.get() || self.asked_windows.get().is_some();
        if leaving || !app.downloads.busy(key) {
            return false;
        }
        if let Some(host) = browser.host() {
            host.set_audio_muted(1);
        }
        self.hide(browser);
        let mut held = self.held.borrow_mut();
        if held.iter().all(|(k, _)| *k != key) {
            held.push((key, browser.clone()));
        }
        true
    }

    /// Détruit les pages dont les téléchargements sont finis.
    pub fn release(&self, busy: impl Fn(u32) -> bool) {
        let over = |(key, _): &mut (u32, Browser)| !busy(*key);
        let done: Vec<_> = self.held.borrow_mut().extract_if(.., over).collect();
        for host in done.iter().filter_map(|(_, browser)| browser.host()) {
            host.close_browser(1);
        }
    }

    /// `on_before_close` : le navigateur est détruit.
    pub fn closed(&self, app: &App, key: u32) {
        let window = self.is_window(key);
        self.live.borrow_mut().retain(|l| l.key != key);
        self.windows.borrow_mut().retain(|(k, _)| *k != key);
        self.adoptable.borrow_mut().retain(|(k, _)| *k != key);
        self.held.borrow_mut().retain(|(k, _)| *k != key);
        self.dismiss(app, key);
        if window && self.asked_windows.take().is_some() {
            // SAFETY: fenêtre principale vivante tant qu'un navigateur l'est.
            unsafe { PostMessageW(self.parent, WM_CLOSE, 0, 0) };
        }
        self.alive.set(self.alive.get().saturating_sub(1));
        log_info!("browser_before_close", remaining = self.alive.get());
        if self.alive.get() == 0 && self.quitting.get() {
            log_info!("last_browser_closed");
            self.finish(app);
        }
    }
}

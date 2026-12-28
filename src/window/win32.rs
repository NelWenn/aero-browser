//! Fenêtre principale : cadre sans barre de titre native, dessin, souris, clavier, focus.

use std::cell::{Cell, RefCell};
use std::ptr;
use std::rc::Rc;

use windows::Win32::UI::Accessibility::{UIA_ButtonControlTypeId, UIA_TabItemControlTypeId};
use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_CLOAK, DWMWA_COLOR_DEFAULT,
    DWMWA_COLOR_NONE, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BLACKNESS, BeginPaint, DC_BRUSH, EndPaint, GetStockObject, HDC, InvalidateRect, OffsetRect,
    PAINTSTRUCT, PatBlt, ScreenToClient, SetBkColor, SetDCBrushColor, SetTextColor, UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, SHAppBarMessage,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::accessibility::{self, Id, Node};
use super::address::Address;
use super::audio;
use super::clipboard;
use super::clock;
use super::popup::{self, Kind, Look, Popup};
use super::screen::Screen;
use super::system;
use super::util::{
    REPEAT, animations_enabled, char_key, client_size, contrast_theme, cursor, key_down,
    memory_load, mods, monitor_rects, now, point, scale_of, system_dark, wide,
};
use crate::ai::guess::{self, Memory};
use crate::ai::{self, Finder, finders};
use crate::app::controller::{self, App};
use crate::app::keeper;
use crate::app::prefs::Placement;
use crate::app::shortcuts::{Mods, shortcut};
use crate::app::state::{
    Command, Event, Life, Named, Place, SIDEBAR_DEFAULT, SidebarMode, State, Tab, TabId,
};
use crate::app::suggest::{aim, says, suggest};
use crate::engine::guard;
use crate::lang::{fill, french, tr};
use crate::logging::span;
use crate::navigation::{Page, engine, without_credentials};
use crate::net::{self, Call};
use crate::ui::layout::{self, DEFAULT_WINDOW, Hit, Input, Layout, MIN_WINDOW, Rect, SPILL};
use crate::ui::menu::{self, Menu};
use crate::ui::popup::Content;
use crate::ui::render::{Canvas, Gfx};
use crate::ui::shell::{self, Scene, title_is_cut};
use crate::ui::theme::{Rgba, high_contrast, on_glass, set_high_contrast};
use crate::ui::tiles;
use crate::ui::tips::{self, tip};
use crate::ui::view::View;
use crate::update::fetch;
use crate::vault::Act;
use crate::{log_debug, log_error, log_info, log_warn};

mod float;
mod gestures;

use float::Float;
use gestures::Grip;

pub const CLASS: &str = "AeroBrowserMainWindow";

/// Traite les événements déposés par les rappels CEF.
pub const WM_APP_EVENTS: u32 = WM_APP + 1;
/// Dernier navigateur fermé : détruit la fenêtre hors de tout rappel CEF.
pub const WM_APP_FINISH: u32 = WM_APP + 2;
/// Une image d'animation, au rythme de l'écran (`clock`).
pub const WM_APP_FRAME: u32 = WM_APP + 3;
/// L'installateur, qui a lancé AERO derrière sa propre fenêtre, le laisse paraître ; puis, une
/// seconde fois, il lui laisse l'écran.
pub const WM_APP_REVEAL: u32 = WM_APP + 4;
/// Argument donné par l'installateur : la fenêtre attend `WM_APP_REVEAL` pour paraître.
pub const CURTAIN: &str = "--curtain";
/// Classe de la fenêtre de l'installateur.
pub const INSTALLER: &str = "AeroSetupWindow";
/// Propriété de la fenêtre dont la première page est chargée, lue par l'installateur : 2 si c'est
/// l'accueil, dont il connaît l'image, puis 3 quand il est peint à l'écran ; 1 sinon.
pub const READY: &str = "AERO.Ready";

const TIMER_TIP: usize = 2;
const TIMER_TOAST: usize = 3;
/// Une page neuve a eu le temps de peindre (`Tabs::await_paint`).
pub const TIMER_PAINT: usize = 4;
const TIMER_SPARE: usize = 5;
const TIMER_DRAG: usize = 6;
const TIMER_PEEK: usize = 7;
const TIMER_SAVE: usize = 8;
const TIMER_TICK: usize = 9;
const TIMER_REVEAL: usize = 10;
/// Comme `TIMER_PAINT`, pour le panneau de l'assistant.
pub const TIMER_PANEL: usize = 11;
const TIMER_GUESS: usize = 12;
/// Pause dans la frappe avant de demander des prédictions (ms).
const GUESS_DELAY: u32 = 110;
/// Sans nouvelles de l'installateur, AERO paraît de lui-même.
const REVEAL_DELAY: u32 = 8000;
/// Parue sous le voile, sans nouvelles non plus : sa page s'anime d'elle-même.
const SCENE_DELAY: u32 = 5000;
/// Entre deux recherches d'onglets à décharger (ms).
const TICK: u32 = 15_000;
/// Mémoire vive prise, en pour cent, à partir de laquelle les onglets masqués partent plus tôt.
const TIGHT: u32 = 85;
/// Attente avant d'écrire la session : plusieurs changements ne font qu'une écriture (ms).
const SAVE_DELAY: u32 = 2000;
/// Repos avant de préparer le prochain onglet (ms).
const SPARE_DELAY: u32 = 400;
const TIP_DELAY: u32 = 500;
const TOAST_DURATION: u32 = 2000;
/// Un clic sur le bouton d'un menu ouvert le ferme (perte d'activation) puis arrive au
/// bouton : pendant ce délai il ne doit pas le rouvrir.
const REOPEN_GUARD: f64 = 350.0;
/// Ce qu'une image peut faire avancer une animation, en ms. ponytail: sous 40 images par seconde, les
/// mouvements durent plus longtemps au lieu de sauter.
const LONGEST_STEP: f64 = 25.0;
/// Hauteur de la bordure de redimensionnement superposée à la barre, en DIP.
const TOP_BORDER: f32 = 6.0;
/// Défilement d'un cran de molette, en DIP.
const WHEEL_STEP: f32 = 48.0;

/// Zone qui reçoit le clavier quand la fenêtre est active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Page,
    /// Panneau de l'assistant.
    Chat,
    Address,
    Shell,
}

#[derive(Clone, Copy)]
struct Windowed {
    style: isize,
    place: WINDOWPLACEMENT,
}

/// Recherche en cours de frappe. Rien n'en reste une fois la barre fermée.
#[derive(Default)]
struct Search {
    /// Destination choisie pour cette ouverture.
    finder: Cell<Finder>,
    /// Change à chaque frappe : une prédiction plus ancienne n'est plus attendue.
    turn: Cell<u32>,
    memory: RefCell<Memory>,
    /// Prédictions montrées.
    guesses: RefCell<Vec<String>>,
}

pub struct MainWindow {
    pub hwnd: HWND,
    pub gfx: Gfx,
    pub view: RefCell<View>,
    pub address: Address,
    pub layout: RefCell<Layout>,
    scale: Cell<f32>,
    focus: Cell<Focus>,
    menu: RefCell<Option<Rc<Popup>>>,
    /// Comptes proposés sous un champ, ou proposition d'enregistrer. Le clavier reste à la page.
    login: RefCell<Option<Rc<Popup>>>,
    /// Question d'une page, ici ou devant une fenêtre indépendante.
    question: RefCell<Option<Rc<Popup>>>,
    tip: RefCell<Option<Rc<Popup>>>,
    toast: RefCell<Option<Rc<Popup>>>,
    /// Dernier menu fermé : bouton, instant et coin haut-gauche à l'écran.
    closed: Cell<(Option<Hit>, f64, (i32, i32))>,
    animating: Cell<bool>,
    /// Heure réelle de la dernière image animée, et retard pris par l'heure des animations.
    beat: Cell<f64>,
    late: Cell<f64>,
    dragging: Cell<bool>,
    /// Onglet sous le bouton enfoncé.
    grip: Cell<Option<Grip>>,
    /// Présente en mode immersif, où la sidebar flotte devant la page.
    float: RefCell<Option<Rc<Float>>>,
    /// Dernier instant où la souris était sur la sidebar flottante.
    near: Cell<f64>,
    /// Ce que le champ renomme, au lieu de chercher une adresse.
    naming: Cell<Option<Named>>,
    /// Nouvel onglet dont la barre de commande couvre le champ.
    /// Page Nouvel onglet dont le champ est devenu la barre de commande, et hauteur de celle-ci.
    covered: Cell<Option<(TabId, u32)>>,
    /// Verre sur lequel elle est posée : sa couleur derrière le texte, et s'il est sombre.
    pane: Cell<Option<(Rgba, bool)>>,
    search: Search,
    /// Présent en plein écran : état à rétablir.
    windowed: Cell<Option<Windowed>>,
    /// Présent tant que l'installateur couvre AERO ; vrai si la fenêtre paraîtra agrandie.
    veiled: Cell<Option<bool>>,
    /// Rien de facultatif ne démarre avant cette heure : la carte graphique est à la marée.
    quiet: Cell<f64>,
    /// Présent si la page a demandé le plein écran (vidéo) ; vrai si F11 l'avait précédée.
    page_fullscreen: Cell<Option<bool>>,
    title: RefCell<String>,
    /// Windows floute le bureau derrière la fenêtre (Windows 11).
    glass: Cell<bool>,
    /// Vol plané : ni animation, ni transparence.
    glide: Cell<bool>,
    /// Créée au premier dessin, refaite si la carte graphique est réinitialisée.
    screen: RefCell<Option<Screen>>,
    /// La barre de commande a été dessinée une fois.
    rehearsed: Cell<bool>,
}

impl MainWindow {
    /// Une fenêtre privée : Windows n'en garde pas d'image dans Recall, titres et adresses compris.
    /// Chromium le demande déjà pour ses pages.
    pub fn hide_from_recall(&self) {
        #[link(name = "msctf.dll", kind = "raw-dylib", modifiers = "+verbatim")]
        unsafe extern "system" {
            fn SetInputScope(hwnd: HWND, scope: i32) -> i32;
        }
        /// `IS_PRIVATE`.
        const PRIVATE: i32 = 61;
        // SAFETY: fenêtre de cette structure, sur son thread.
        if unsafe { SetInputScope(self.hwnd, PRIVATE) } < 0 {
            log_warn!("recall_not_told");
        }
    }

    /// Crée la fenêtre, masquée jusqu'au premier `show`.
    pub fn create(placement: Option<Placement>) -> Result<Self, &'static str> {
        let gfx = Gfx::new().map_err(|_| "Direct2D or DirectWrite is unavailable.")?;
        set_high_contrast(contrast_theme());
        let hwnd = create_window(placement)?;
        let Some(address) = Address::new(hwnd) else {
            // SAFETY: fenêtre créée ci-dessus.
            unsafe { DestroyWindow(hwnd) };
            return Err("The address field could not be created.");
        };
        let scale = scale_of(hwnd);
        address.set_scale(scale);
        set_icons(hwnd, &gfx, scale);
        Ok(Self {
            hwnd,
            gfx,
            view: RefCell::new(View::new(animations_enabled())),
            address,
            layout: RefCell::new(Layout::default()),
            scale: Cell::new(scale),
            focus: Cell::new(Focus::Page),
            menu: RefCell::new(None),
            login: RefCell::new(None),
            question: RefCell::new(None),
            tip: RefCell::new(None),
            toast: RefCell::new(None),
            closed: Cell::new((None, f64::MIN, (0, 0))),
            animating: Cell::new(false),
            beat: Cell::new(0.0),
            late: Cell::new(0.0),
            dragging: Cell::new(false),
            grip: Cell::new(None),
            float: RefCell::new(None),
            near: Cell::new(0.0),
            naming: Cell::new(None),
            covered: Cell::new(None),
            pane: Cell::new(None),
            search: Search::default(),
            // Dès maintenant : une fenêtre qui n'est pas encore montrée peut déjà prendre le clavier.
            veiled: Cell::new(
                std::env::args_os()
                    .any(|arg| arg == CURTAIN)
                    .then_some(false),
            ),
            quiet: Cell::new(0.0),
            windowed: Cell::new(None),
            page_fullscreen: Cell::new(None),
            title: RefCell::new(String::new()),
            // `set_flight` les règle avant le premier affichage.
            glass: Cell::new(false),
            glide: Cell::new(false),
            screen: RefCell::new(None),
            rehearsed: Cell::new(false),
        })
    }

    /// Montre la fenêtre, tout de suite ou quand l'installateur s'efface.
    pub fn open(&self, maximized: bool) {
        match self.veiled.get() {
            // SAFETY: fenêtre vivante.
            Some(_) => unsafe {
                self.veiled.set(Some(maximized));
                self.quiet.set(f64::INFINITY);
                SetTimer(self.hwnd, TIMER_REVEAL, REVEAL_DELAY, None);
                // Montrée mais voilée : tout s'y peint d'avance, et elle paraît ensuite d'un coup.
                // Agrandie, elle prendrait le premier plan : elle attend cachée.
                if !maximized {
                    self.cloak(true);
                    ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            },
            None => self.show(maximized),
        }
    }

    /// L'installateur s'efface en deux temps. La fenêtre paraît d'abord sous son voile et prend le
    /// clavier, pendant que rien ne bouge ; ensuite, la scène finie, sa page s'anime. Vrai au second.
    fn reveal(&self) -> bool {
        let Some(maximized) = self.veiled.take() else {
            // SAFETY: fenêtre vivante ; un délai absent est sans effet.
            unsafe { KillTimer(self.hwnd, TIMER_REVEAL) };
            self.quiet.set(now() + 1500.0);
            return true;
        };
        // SAFETY: fenêtre vivante ; le délai remplace celui en cours. Windows peut refuser le premier plan.
        unsafe {
            SetTimer(self.hwnd, TIMER_REVEAL, SCENE_DELAY, None);
            if IsWindowVisible(self.hwnd) == 0 {
                self.show(maximized);
            } else {
                self.cloak(false);
                SetForegroundWindow(self.hwnd);
            }
        }
        false
    }

    /// Sous le voile, AERO ne prend le clavier qu'à l'installateur. Il en a besoin : Windows réserve
    /// la carte graphique à la fenêtre active, et sans elle l'accueil se prépare deux fois moins vite.
    fn may_focus(&self) -> bool {
        let installer = wide(INSTALLER);
        // SAFETY: simples lectures, nom terminé par zéro.
        let (front, installer) = unsafe {
            (
                GetForegroundWindow(),
                FindWindowW(installer.as_ptr(), ptr::null()),
            )
        };
        self.veiled.get().is_none() || front == self.hwnd || front == installer
    }

    fn cloak(&self, on: bool) {
        let on = i32::from(on);
        // SAFETY: fenêtre vivante, valeur de la taille annoncée.
        unsafe { DwmSetWindowAttribute(self.hwnd, DWMWA_CLOAK as u32, (&raw const on).cast(), 4) };
    }

    /// Dit à l'installateur que la première page est là. Vrai si l'accueil attend sous le voile.
    pub fn announce(&self, arriving: bool) -> bool {
        let waits = arriving && self.veiled.get() == Some(false);
        if self.veiled.get().is_some() {
            // Le délai compte depuis que l'installateur peut agir, sinon il tomberait au milieu de la scène.
            // SAFETY: fenêtre vivante ; ce délai remplace celui en cours.
            unsafe { SetTimer(self.hwnd, TIMER_REVEAL, REVEAL_DELAY, None) };
        }
        self.tell(1 + isize::from(waits));
        waits
    }

    /// Dit à l'installateur que l'accueil, dévoilé, est à l'écran.
    pub fn painted(&self) {
        self.tell(3);
    }

    fn tell(&self, page: isize) {
        let name = wide(READY);
        // SAFETY: fenêtre vivante, nom terminé par zéro ; Windows retire la propriété avec elle.
        unsafe { SetPropW(self.hwnd, name.as_ptr(), page as HANDLE) };
    }

    fn show(&self, maximized: bool) {
        // SAFETY: fenêtre vivante.
        unsafe {
            ShowWindow(
                self.hwnd,
                if maximized {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_SHOWNORMAL
                },
            );
            UpdateWindow(self.hwnd);
        }
    }

    /// Position à mémoriser : celle de la fenêtre restaurée.
    pub fn placement(&self) -> Option<Placement> {
        let place = match self.windowed.get() {
            Some(before) => before.place,
            None => placement_of(self.hwnd)?,
        };
        let r = place.rcNormalPosition;
        // Une fenêtre réduite se souvient qu'elle était agrandie.
        let maximized = place.showCmd == SW_SHOWMAXIMIZED as u32
            || place.showCmd == SW_SHOWMINIMIZED as u32
                && place.flags & WPF_RESTORETOMAXIMIZED != 0;
        Some(Placement {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
            maximized,
        })
    }

    fn px(&self, r: Rect) -> RECT {
        let s = self.scale.get();
        RECT {
            left: (r.x * s).round() as i32,
            top: (r.y * s).round() as i32,
            right: (r.right() * s).round() as i32,
            bottom: (r.bottom() * s).round() as i32,
        }
    }

    fn invalidate(&self, r: Rect) {
        // Marge pour les ombres et les anneaux de focus qui débordent.
        let r = r.inset(-SPILL, -SPILL);
        let area = self.px(r);
        // SAFETY: fenêtre vivante, rectangle valide.
        unsafe { InvalidateRect(self.hwnd, &area, 0) };
        float::invalidate(self, Some(r));
    }

    pub fn invalidate_all(&self) {
        // SAFETY: fenêtre vivante.
        unsafe { InvalidateRect(self.hwnd, ptr::null(), 0) };
        float::invalidate(self, None);
    }

    pub fn invalidate_hit(&self, hit: Hit) {
        let rect = self.layout.borrow().rect(hit);
        if let Some(rect) = rect {
            self.invalidate(rect);
        }
    }

    pub fn invalidate_favorites(&self) {
        let layout = self.layout.borrow();
        // Repliée, la sidebar les range dans la liste.
        let grid = Some(layout.favorites).filter(|grid| grid.w > 0.0);
        self.invalidate(grid.unwrap_or(layout.list));
    }

    pub fn invalidate_toolbar(&self) {
        let bar = self.layout.borrow().bar;
        self.invalidate(bar);
    }

    /// Demande des images tant que quelque chose bouge.
    pub fn animate(&self) {
        if !self.animating.replace(true) {
            self.beat.set(now());
            clock::start(self.hwnd);
        }
    }

    /// Heure des animations. Une page qui se crée retient ce fil : l'heure attend alors avec lui,
    /// sinon le début du mouvement serait perdu.
    pub fn time(&self) -> f64 {
        now() - self.late.get()
    }

    fn to_screen(&self, x: f32, y: f32) -> (i32, i32) {
        let s = self.scale.get();
        let mut at = POINT {
            x: (x * s).round() as i32,
            y: (y * s).round() as i32,
        };
        // SAFETY: structure valide.
        unsafe { windows_sys::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut at) };
        (at.x, at.y)
    }

    /// Position de la souris, en pixels de cette fenêtre.
    fn pointer(&self) -> (i32, i32) {
        let (x, y) = cursor();
        let mut at = POINT { x, y };
        // SAFETY: structure valide.
        unsafe { ScreenToClient(self.hwnd, &mut at) };
        (at.x, at.y)
    }

    /// Point client en DIP.
    fn dip(&self, (x, y): (i32, i32)) -> (f32, f32) {
        let s = self.scale.get();
        (x as f32 / s, y as f32 / s)
    }

    fn hit(&self, at: (i32, i32)) -> Option<Hit> {
        let (x, y) = self.dip(at);
        self.layout.borrow().hit(x, y)
    }

    pub fn set_title(&self, title: &str) {
        if *self.title.borrow() != title {
            title.clone_into(&mut self.title.borrow_mut());
            let text = wide(title);
            // SAFETY: chaîne terminée par zéro.
            unsafe { SetWindowTextW(self.hwnd, text.as_ptr()) };
        }
    }
}

/// Position et état de la fenêtre. Le rectangle est relatif à la zone de travail : seul
/// `SetWindowPlacement` sait le rétablir, et il ramène à l'écran une fenêtre dont le moniteur a
/// été débranché.
fn placement_of(hwnd: HWND) -> Option<WINDOWPLACEMENT> {
    let mut place = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: `length` renseigné.
    (unsafe { GetWindowPlacement(hwnd, &mut place) } != 0).then_some(place)
}

fn create_window(placement: Option<Placement>) -> Result<HWND, &'static str> {
    let class = wide(CLASS);
    let title = wide("AERO");
    // SAFETY: création standard d'une fenêtre de premier niveau sur le thread UI de CEF.
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        // Échoue sans conséquence si la classe est déjà enregistrée.
        RegisterClassW(&WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(main_proc),
            hInstance: instance,
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            // Avec WS_SYSMENU, Windows dessinerait ses propres boutons sous le fond translucide.
            WS_OVERLAPPEDWINDOW & !WS_SYSMENU | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        if hwnd.is_null() {
            return Err("The main window could not be created.");
        }
        match placement {
            Some(p) => {
                let place = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as u32,
                    showCmd: SW_HIDE as u32,
                    rcNormalPosition: RECT {
                        left: p.x,
                        top: p.y,
                        right: p.x + p.width,
                        bottom: p.y + p.height,
                    },
                    ..Default::default()
                };
                SetWindowPlacement(hwnd, &place);
            }
            None => move_window(hwnd, default_rect(hwnd)),
        }
        Ok(hwnd)
    }
}

pub fn set_dark_frame(hwnd: HWND, dark: bool) {
    let value = i32::from(dark);
    // SAFETY: attribut BOOL ; ignoré par les versions de Windows qui ne le connaissent pas.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&raw const value).cast(),
            size_of::<i32>() as u32,
        );
    }
}

/// Demande à Windows 11 un fond translucide (acrylique), ou y renonce. Faux s'il ne le connaît
/// pas : le fond de la coque est alors opaque.
fn set_glass(hwnd: HWND, on: bool) -> bool {
    let kind = if on {
        DWMSBT_TRANSIENTWINDOW
    } else {
        DWMSBT_NONE
    };
    // Sans trait autour : l'ombre de Windows suffit. Le contraste élevé garde le sien.
    let border = if high_contrast() {
        DWMWA_COLOR_DEFAULT
    } else {
        DWMWA_COLOR_NONE
    };
    // SAFETY: attributs entiers, tailles annoncées exactes ; Windows 10 ignore la couleur du bord.
    let known = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&raw const border).cast(),
            size_of::<u32>() as u32,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            (&raw const kind).cast(),
            size_of::<i32>() as u32,
        )
    };
    known >= 0 && extend_frame(hwnd, [if on { -1 } else { 0 }; 4]) && on
}

/// Vol plané ou vol de croisière.
pub fn set_flight(app: &App, glide: bool) {
    let w = &app.window;
    w.glide.set(glide);
    w.glass.set(set_glass(w.hwnd, !glide && !high_contrast()));
    w.view.borrow_mut().motion = !glide && animations_enabled();
    // SAFETY: fenêtre vivante ; un nouvel appel remplace la minuterie.
    unsafe { SetTimer(w.hwnd, TIMER_TICK, TICK, None) };
}

/// Bords de la fenêtre où l'opacité de l'image compte ; -1 : partout.
fn extend_frame(hwnd: HWND, [left, right, top, bottom]: [i32; 4]) -> bool {
    let margins = MARGINS {
        cxLeftWidth: left,
        cxRightWidth: right,
        cyTopHeight: top,
        cyBottomHeight: bottom,
    };
    // SAFETY: structure valide pendant l'appel.
    unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) >= 0 }
}

/// Un contrôle Windows écrit une opacité nulle : pendant la saisie, le centre de la page, où se
/// trouve le champ d'adresse, est déclaré opaque.
fn frame_field(app: &App, editing: bool) {
    let w = &app.window;
    if !w.glass.get() {
        return;
    }
    let margins = if editing {
        let layout = w.layout.borrow();
        let inner = w.px(layout.content.inset(layout.radius, layout.radius));
        let (width, height) = client_size(w.hwnd);
        [
            inner.left,
            width - inner.right,
            inner.top,
            height - inner.bottom,
        ]
    } else {
        [-1; 4]
    };
    extend_frame(w.hwnd, margins);
}

/// Fenêtre indépendante ouverte par une page : cadre de Windows, au thème et à l'icône d'AERO.
pub fn dress(app: &App, hwnd: HWND) {
    set_dark_frame(hwnd, app.state.borrow().dark());
    for slot in [ICON_BIG, ICON_SMALL] {
        // SAFETY: les icônes restent celles de la fenêtre principale, qui se ferme en dernier.
        unsafe {
            let icon = SendMessageW(app.window.hwnd, WM_GETICON, slot as WPARAM, 0);
            SendMessageW(hwnd, WM_SETICON, slot as WPARAM, icon);
        }
    }
}

/// Emplacement, en pixels, de la fenêtre indépendante demandée par une page.
pub fn page_window(
    app: &App,
    size: (Option<i32>, Option<i32>),
    at: (Option<i32>, Option<i32>),
) -> Rect {
    let w = &app.window;
    let mut owner = RECT::default();
    // SAFETY: fenêtre vivante, structure de sortie valide.
    unsafe { GetWindowRect(w.hwnd, &mut owner) };
    let (_, work) = monitor_rects(w.hwnd);
    let [owner, work] = [owner, work].map(|r| {
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        Rect::new(r.left as f32, r.top as f32, width as f32, height as f32)
    });
    layout::popup_window(size, at, w.scale.get(), owner, work)
}

/// Pastille AERO dans la barre des tâches et Alt+Tab, dessinée aux tailles de cet écran.
pub fn set_icons(hwnd: HWND, gfx: &Gfx, scale: f32) {
    let dpi = (scale * 96.0).round() as u32;
    for (slot, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        // SAFETY: lecture d'une métrique système.
        let size = unsafe { GetSystemMetricsForDpi(metric, dpi) } as u32;
        let Some(icon) = popup::icon(gfx, &tiles::AERO, size) else {
            continue;
        };
        // SAFETY: la fenêtre rend l'icône précédente, que plus rien n'utilise.
        unsafe {
            let previous = SendMessageW(hwnd, WM_SETICON, slot as WPARAM, icon as LPARAM);
            DestroyIcon(previous as HICON);
        }
    }
}

/// Taille des maquettes, centrée et réduite si l'écran est plus petit.
fn default_rect(hwnd: HWND) -> RECT {
    let scale = scale_of(hwnd);
    let (_, work) = monitor_rects(hwnd);
    let (work_w, work_h) = (work.right - work.left, work.bottom - work.top);
    let width = ((DEFAULT_WINDOW.0 * scale) as i32).min(work_w);
    let height = ((DEFAULT_WINDOW.1 * scale) as i32).min(work_h);
    let (left, top) = (
        work.left + (work_w - width) / 2,
        work.top + (work_h - height) / 2,
    );
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

// --- Géométrie et dessin ----------------------------------------------------------------

/// Recalcule la géométrie puis replace la page et le champ d'adresse.
pub fn relayout(app: &App) {
    let w = &app.window;
    let (width, height) = client_size(w.hwnd);
    if width == 0 || height == 0 {
        return; // Fenêtre réduite dans la barre des tâches.
    }
    let (scale, time) = (w.scale.get(), w.time());
    let (active, layout, page, editing) = {
        let state = app.state.borrow();
        let view = w.view.borrow();
        let (fold, sidebar_w) = view.sidebar(&state, time);
        let size = (width as f32 / scale, height as f32 / scale);
        let settled = layout::page(size, view.page_side(sidebar_w, time));
        // Mesurée sur la page au repos : la sidebar qui se replie ne le redimensionne qu'une fois.
        let chat =
            (view.chat(time)).map_or((0.0, 0.0), |open| (layout::chat_room(settled.w), open));
        let layout = layout::compute(&Input {
            state: &state,
            size,
            fold,
            sidebar_w,
            chat,
            floating: view.peek,
            scroll: view.scroll,
            fullscreen: view.fullscreen,
            address_w: shell::address_width(&w.gfx, &state),
        });
        let mut page = layout.content;
        if !view.fullscreen {
            (page.w, page.h) = (settled.w - chat.0 * view.page_chat(time), settled.h);
        }
        (state.active_id(), layout, page, view.editing)
    };
    let chat = (layout.chat.w > 0.0).then(|| {
        let radius = (layout::PAGE_RADIUS * scale).round() as i32;
        (w.px(layout.chat), radius)
    });
    // Rayon de la carte, bord de la fenêtre et bord droit de la page, en pixels.
    let edge = w.px(layout.content).right;
    let shape = ((layout.radius * scale).round() as i32, height, edge);
    let held = w.view.borrow().focus;
    let focus = held.and_then(|hit| layout.successor(&w.layout.borrow(), hit));
    {
        let mut view = w.view.borrow_mut();
        (view.scroll, view.focus) = (layout.scroll, focus);
        view.flow(&w.layout.borrow(), &layout, &app.state.borrow(), time);
    }
    *w.layout.borrow_mut() = layout;
    if focus != held {
        // Un onglet fermé ou une sidebar repliée a emporté la zone qui avait le clavier.
        w.invalidate_all();
        // SAFETY: lecture du focus de ce thread.
        if let Some(hit) = focus.filter(|_| unsafe { GetFocus() } == w.hwnd) {
            accessibility::focused(w.hwnd, Id::Zone(hit));
        }
    }
    app.tabs.place(active, w.px(page), shape);
    app.tabs.place_panel(app, chat);
    float::follow(app);
    if editing {
        let blank = app.state.borrow().active().is_some_and(Tab::is_blank);
        if !blank {
            cover_field(app, None);
        }
        // Après la page, qui passe devant tout ce qui l'entoure.
        let bar = command_place(app);
        w.address.place(menu::field_in(bar), scale);
        frame_field(app, true);
        // La page a pu changer de place, de largeur, de verre ou être remplacée sous la barre : elle suit
        // son champ.
        let at = w.to_screen(bar.x, bar.y);
        let other = blank && w.covered.get().map(|(tab, _)| tab) != active;
        let stale = other || pane(app) != w.pane.get();
        let moved =
            |popup: Rc<Popup>| stale || popup.origin.get() != at || popup.width(&w.gfx) != bar.w;
        if suggestions(app).is_some_and(moved) {
            follow_command_bar(app);
        }
    }
}

/// Prépare le prochain onglet dès que plus rien ne se passe.
pub fn prepare_later(hwnd: HWND) {
    // SAFETY: fenêtre vivante ; un nouvel appel remplace le délai en cours.
    unsafe { SetTimer(hwnd, TIMER_SPARE, SPARE_DELAY, None) };
}

/// Écrira la session dans un instant.
pub fn save_later(hwnd: HWND) {
    // SAFETY: fenêtre vivante.
    unsafe { SetTimer(hwnd, TIMER_SAVE, SAVE_DELAY, None) };
}

/// Amène l'onglet actif dans la partie visible de la liste.
pub fn scroll_to_active(app: &App) {
    let w = &app.window;
    let Some(hit) = Hit::active(&app.state.borrow()) else {
        return;
    };
    let scroll = w.layout.borrow().scroll_to(hit);
    w.view.borrow_mut().scroll = scroll;
    relayout(app);
}

fn paint(app: &App) {
    let _span = span("paint");
    let w = &app.window;
    let mut ps = PAINTSTRUCT::default();
    let (width, height) = client_size(w.hwnd);
    // SAFETY: appariés ; Windows a déjà retiré la page de la zone à redessiner.
    unsafe {
        let dc = BeginPaint(w.hwnd, &mut ps);
        // La surface ordinaire de la fenêtre reste sous l'image, visible à travers le verre :
        // Windows l'a remplie de gris à l'ouverture, et la page y laisse des traces au retour du
        // plein écran. Le noir de GDI y est transparent.
        PatBlt(dc, 0, 0, width, height, BLACKNESS);
        EndPaint(w.hwnd, &ps);
    }
    if width == 0 || height == 0 {
        return;
    }
    draw(
        app,
        w.hwnd,
        &w.screen,
        &ps.rcPaint,
        |hwnd, size| Screen::new(&w.gfx, hwnd, size, false),
        shell::paint,
    );
    show_loading(app, &w.screen, false);
}

/// Accorde les indicateurs de chargement d'une surface à ce qu'elle montre.
fn show_loading(app: &App, screen: &RefCell<Option<Screen>>, floating: bool) {
    let w = &app.window;
    let wanted = {
        let (state, view, layout) = (app.state.borrow(), w.view.borrow(), w.layout.borrow());
        let scene = Scene {
            state: &state,
            view: &view,
            layout: &layout,
            glass: w.glass.get(),
            now: w.time(),
        };
        shell::loading(&scene, floating)
    };
    if let Some(screen) = &mut *screen.borrow_mut() {
        if let Err(error) = screen.load(&w.gfx, wanted, w.scale.get()) {
            log_warn!("loading_failed", code = error.code().0);
        }
    }
}

/// Refait la zone `dirty` (pixels) d'une surface de la fenêtre, créée au besoin par `make`.
fn draw(
    app: &App,
    hwnd: HWND,
    slot: &RefCell<Option<Screen>>,
    dirty: &RECT,
    make: impl FnOnce(windows::Win32::Foundation::HWND, (u32, u32)) -> windows::core::Result<Screen>,
    content: impl FnOnce(&Canvas, &Scene, Rect),
) {
    let w = &app.window;
    let (width, height) = client_size(hwnd);
    let (size, scale) = ((width as u32, height as u32), w.scale.get());
    let area = windows::Win32::Foundation::RECT {
        left: dirty.left,
        top: dirty.top,
        right: dirty.right,
        bottom: dirty.bottom,
    };
    let (state, view, layout) = (app.state.borrow(), w.view.borrow(), w.layout.borrow());
    let scene = Scene {
        state: &state,
        view: &view,
        layout: &layout,
        glass: w.glass.get(),
        now: w.time(),
    };
    let mut slot = slot.borrow_mut();
    let fresh = slot.is_none();
    let drawn = match slot.take() {
        Some(screen) => Ok(screen),
        None => make(windows::Win32::Foundation::HWND(hwnd), size),
    }
    .and_then(|mut screen| {
        let sent = screen.paint(&w.gfx, size, area, scale, |c, dirty| {
            content(c, &scene, dirty)
        })?;
        *slot = Some(screen);
        Ok(sent)
    });
    let again = |area: *const RECT| {
        // SAFETY: fenêtre vivante, rectangle valide ou nul.
        unsafe { InvalidateRect(hwnd, area, 0) };
    };
    match drawn {
        Ok(true) => {}
        Ok(false) => {
            again(dirty);
            w.animate();
        }
        Err(error) => {
            log_warn!("paint_failed", code = error.code().0);
            // Carte graphique réinitialisée : tout est à refaire, une seule fois.
            if !fresh {
                again(ptr::null());
            }
        }
    }
}

/// Une image d'animation : ne redessine que les zones en mouvement.
fn frame(app: &App) {
    let _span = span("frame");
    let w = &app.window;
    let gap = now() - w.beat.replace(now());
    w.late.set(w.late.get() + (gap - LONGEST_STEP).max(0.0));
    let time = w.time();
    let folding = w.view.borrow().panel_moving();
    let sliding = w.view.borrow().chat_moving();
    if folding || sliding {
        relayout(app);
    }
    let (rects, mut more) = w.view.borrow_mut().frame(&w.layout.borrow(), time);
    for r in rects {
        w.invalidate(r);
    }
    if sliding {
        // La page vient de découvrir une bande du panneau : sans attendre `WM_PAINT`, comme
        // `Tabs::uncover`, sinon le gris de Chromium s'y voit le temps d'une image.
        // SAFETY: fenêtre vivante, aucun emprunt en cours.
        unsafe { UpdateWindow(w.hwnd) };
    }
    if folding && !w.view.borrow().panel_moving() {
        // Repliée, la liste commence par les favoris : l'onglet affiché n'y est plus au même endroit.
        scroll_to_active(app);
        let list = w.layout.borrow().list;
        w.invalidate(list);
        more |= w.view.borrow_mut().tick(time);
    }
    show_loading(app, &w.screen, false);
    float::pose(app);
    if !more {
        w.animating.set(false);
        clock::stop(w.hwnd);
        // Dernière image d'une animation de panneau : la page prend sa taille définitive.
        relayout(app);
        if sliding {
            // Refermé, il est encore dessiné sous la page.
            let card = w.layout.borrow().card();
            w.invalidate(card);
        }
    }
}

// --- Focus et barre d'adresse -----------------------------------------------------------

/// Qui a le clavier hors de la coque. Sur un nouvel onglet vierge, la fenêtre le garde : la
/// première lettre tapée ouvre la barre d'adresse, même si la page n'est pas encore prête.
fn resting_focus(app: &App) -> Focus {
    if app.state.borrow().active().is_some_and(Tab::is_blank) {
        Focus::Shell
    } else {
        Focus::Page
    }
}

pub fn focus_page(app: &App) {
    leave_shell(app, resting_focus(app));
}

/// L'onglet affiché s'est fermé, devient vierge ou cesse de l'être : le clavier change de mains,
/// sauf si l'utilisateur s'en sert dans la coque ou dans une autre fenêtre.
pub fn settle_focus(app: &App) {
    let w = &app.window;
    let (editing, typed, held) = {
        let view = w.view.borrow();
        (view.editing, view.typed, view.focus.is_some())
    };
    if editing {
        if !typed || w.address.is_empty() {
            // Le champ montrait l'adresse de l'onglet précédent, ou sa question.
            let before = w.address.text();
            fill_address(app);
            w.address.select_all();
            if w.address.text() != before {
                w.search.finder.set(own_finder(app));
                show_command_bar(app, Keep::First);
            }
        }
    } else if held || w.focus.get() == Focus::Chat {
        // `relayout` passe l'anneau à la zone voisine si la sienne disparaît, et le panneau reste
        // ouvert : `chat_changed` rend le clavier quand il se ferme.
    } else if active_elsewhere(app).is_some() {
        // WM_SETFOCUS suivra ce choix au retour.
        w.focus.set(resting_focus(app));
    } else {
        focus_page(app);
    }
}

/// Autre fenêtre d'AERO qui a le clavier : menu, fenêtre indépendante ou question d'une page.
/// La fenêtre principale ne le lui reprend pas d'elle-même.
fn active_elsewhere(app: &App) -> Option<HWND> {
    // SAFETY: lecture de l'état de ce thread.
    let active = unsafe { GetActiveWindow() };
    (!active.is_null() && active != app.window.hwnd).then_some(active)
}

fn leave_shell(app: &App, to: Focus) {
    let w = &app.window;
    w.focus.set(to);
    let left = clear_shell_focus(app);
    // Une question désactive la fenêtre et garde le clavier : WM_SETFOCUS le rendra à la page
    // quand elle se fermera. De même une fenêtre voilée, qui le prendrait à un autre programme.
    // SAFETY: fenêtre vivante, thread UI.
    let enabled = w.may_focus() && unsafe { IsWindowEnabled(w.hwnd) } != 0;
    if enabled {
        // Le focus passe d'abord à la fenêtre : la page n'est peut-être pas encore prête.
        // SAFETY: fenêtre vivante, thread UI.
        unsafe { SetFocus(w.hwnd) };
    }
    end_edit(app);
    match to {
        Focus::Page if enabled => app.tabs.focus(),
        Focus::Chat if enabled => app.tabs.focus_panel(true),
        _ => {}
    }
    if to == Focus::Shell && left {
        // La fenêtre avait déjà le clavier : Windows n'annonce rien.
        accessibility::say(w.hwnd, tr(Page::NewTab.title()));
    }
}

/// Vrai si le clavier revient à la page. Une page qui arrive ne doit ni refermer un menu sous le
/// pointeur, ni couper une saisie dans une fenêtre indépendante, ni prendre le clavier à un autre programme.
pub fn page_focus_allowed(app: &App) -> bool {
    focus_allowed(app, Focus::Page)
}

/// De même pour le panneau de l'assistant.
pub fn chat_focus_allowed(app: &App) -> bool {
    focus_allowed(app, Focus::Chat)
}

fn focus_allowed(app: &App, to: Focus) -> bool {
    let w = &app.window;
    w.focus.get() == to && w.may_focus() && active_elsewhere(app).is_none()
}

/// La page, ou le panneau (`chat`), a reçu le clavier, par un clic ou à la demande d'AERO.
pub fn page_focused(app: &App, chat: bool) {
    let to = match chat {
        false => Focus::Page,
        true if app.state.borrow().chatting() => Focus::Chat,
        // Un clic pendant qu'il se ferme : masqué, il rendra le clavier à la fenêtre, et elle à
        // la page.
        true => resting_focus(app),
    };
    app.window.focus.set(to);
    clear_shell_focus(app);
}

/// Le panneau de l'assistant paraît ou s'en va. `asked` : on l'a demandé ; sinon il ne fait que
/// suivre l'onglet affiché, et le clavier reste où il est.
pub fn chat_changed(app: &App, on: bool, asked: bool) {
    let w = &app.window;
    if !on && w.focus.get() == Focus::Chat {
        // Avant de le masquer : Windows rendrait le clavier à la fenêtre, qui le lui redonnerait.
        focus_page(app);
    }
    relayout(app);
    let card = w.layout.borrow().card();
    w.invalidate(card);
    // SAFETY: même raison que dans `frame` ; sans animation, tout le panneau paraît ici.
    unsafe { UpdateWindow(w.hwnd) };
    w.animate();
    if on && asked {
        leave_shell(app, Focus::Chat);
    }
    if asked {
        let news = if on {
            "Assistant opened"
        } else {
            "Assistant closed"
        };
        accessibility::say(w.hwnd, tr(news));
    }
}

/// Échap dans le panneau : arrête la réponse en cours, puis le ferme.
pub fn leave_chat(app: &App) -> Command {
    let state = app.state.borrow();
    if app.assistant.desk(state.active()).talk.busy() {
        Command::Assistant(ai::Act::Stop)
    } else {
        Command::ToggleAssistant
    }
}

/// Vrai si une zone de la coque était désignée.
fn clear_shell_focus(app: &App) -> bool {
    let before = app.window.view.borrow_mut().focus.take();
    if let Some(hit) = before {
        app.window.invalidate_hit(hit);
    }
    before.is_some()
}

/// Donne le clavier à une zone de la coque et la rend visible.
pub fn focus_shell(app: &App, hit: Hit) {
    let w = &app.window;
    clear_shell_focus(app);
    w.focus.set(Focus::Shell);
    // SAFETY: fenêtre vivante, thread UI.
    unsafe { SetFocus(w.hwnd) };
    end_edit(app);
    let scroll = w.layout.borrow().scroll_to(hit);
    {
        let mut view = w.view.borrow_mut();
        view.focus = Some(hit);
        view.scroll = scroll;
    }
    relayout(app);
    w.invalidate_all();
    // La liste a pu défiler jusqu'à cette zone.
    w.animate();
    accessibility::focused(w.hwnd, Id::Zone(hit));
}

/// Zones annoncées aux lecteurs d'écran, dans l'ordre de lecture.
pub fn zones(app: &App) -> Vec<Hit> {
    let editing = app.window.view.borrow().editing;
    let layout = app.window.layout.borrow();
    let zones = layout.items.iter().map(|item| item.hit);
    // Pendant la saisie, le champ Windows remplace l'adresse dessinée.
    zones
        .filter(|&hit| hit.command().is_some() && !(editing && hit == Hit::Address))
        .collect()
}

pub fn describe(app: &App, hit: Hit) -> Option<Node> {
    let w = &app.window;
    let (r, visible) = {
        let layout = w.layout.borrow();
        let item = layout.items.iter().find(|item| item.hit == hit)?;
        let (x, y) = item.rect.center();
        (item.rect, !item.scrolls || layout.list.contains(x, y))
    };
    let (state, view) = (app.state.borrow(), w.view.borrow());
    let ((left, top), (right, bottom)) =
        (w.to_screen(r.x, r.y), w.to_screen(r.right(), r.bottom()));
    // SAFETY: lecture du focus de ce thread et de l'état de sa fenêtre, que la question d'une
    // page désactive.
    let (keyboard, open) = unsafe { (GetFocus() == w.hwnd, IsWindowEnabled(w.hwnd) != 0) };
    Some(Node {
        name: tips::name(&state, hit, view.maximized)?,
        help: tip(&state, hit).map(|t| t.sub).unwrap_or_default(),
        role: if matches!(hit, Hit::Tab(_) | Hit::Favorite(_)) {
            UIA_TabItemControlTypeId
        } else {
            UIA_ButtonControlTypeId
        },
        rect: RECT {
            left,
            top,
            right,
            bottom,
        },
        visible,
        enabled: open && tips::enabled(&state, hit),
        focusable: open && hit.focusable(),
        focused: keyboard && view.focus == Some(hit),
        selected: Hit::active(&state) == Some(hit),
    })
}

/// Sortie de la page (`None`) ou de l'adresse avec Tab : la coque prend le relais.
pub fn leave(app: &App, from: Option<Hit>, back: bool) {
    let hit = app.window.layout.borrow().next_focus(from, back);
    if let Some(hit) = hit {
        focus_shell(app, hit);
    }
}

/// F6 : barre latérale, adresse, page, panneau de l'assistant.
fn cycle_focus(app: &App, back: bool) {
    let w = &app.window;
    let first = {
        let layout = w.layout.borrow();
        let active = Hit::active(&app.state.borrow()).filter(|h| layout.rect(*h).is_some());
        // Repliée ou masquée, elle garde au moins son bouton.
        active.or_else(|| layout.next_focus(None, false))
    };
    // Celui qui se ferme se voit encore ; en plein écran, celui qui est ouvert ne se voit pas.
    let chat = w.layout.borrow().chat.w > 0.0 && app.state.borrow().chatting();
    let order = match (w.focus.get(), back) {
        (Focus::Page, false) | (Focus::Shell, true) if chat => {
            return leave_shell(app, Focus::Chat);
        }
        (Focus::Page | Focus::Chat, false) | (Focus::Address, true) => first,
        (Focus::Shell, false) | (Focus::Page, true) => Some(Hit::Address),
        (Focus::Address, false) | (Focus::Shell | Focus::Chat, true) => None,
    };
    match order {
        Some(Hit::Address) => begin_edit(app),
        Some(hit) => focus_shell(app, hit),
        // Sidebar masquée : F6 depuis la page mène à l'adresse.
        None if w.focus.get() == Focus::Page => begin_edit(app),
        None => leave_shell(app, Focus::Page),
    }
}

/// Ouvre la saisie d'adresse, texte entièrement sélectionné.
pub fn begin_edit(app: &App) {
    let w = &app.window;
    if w.view.borrow().editing && w.naming.get().is_none() {
        return w.address.open();
    }
    open_bar(app, own_finder(app));
}

/// Destination du réglage, ou celle de la question à laquelle répond la page affichée.
fn own_finder(app: &App) -> Finder {
    let state = app.state.borrow();
    match state.active().and_then(Tab::question) {
        Some(_) => Finder::Aero,
        None => state.options.finder,
    }
}

fn open_bar(app: &App, finder: Finder) {
    let w = &app.window;
    // Un menu qui se ferme rend le clavier : avant la barre, il ne lui prend rien.
    if suggestions(app).is_none() {
        close_menu(app);
    }
    w.search.finder.set(finder);
    if w.view.borrow().editing {
        w.naming.set(None);
        fill_address(app);
    } else {
        if w.page_fullscreen.get().is_some() {
            return;
        }
        // En plein écran (F11), la barre d'adresse revient avec la fenêtre.
        set_fullscreen(app, false);
        clear_shell_focus(app);
        w.focus.set(Focus::Address);
        fill_address(app);
        w.view.borrow_mut().editing = true;
        relayout(app);
    }
    w.address.open();
    show_command_bar(app, Keep::First);
    if w.naming.get().is_none() {
        // Où mène Entrée se voit : cela s'entend aussi.
        accessibility::say(w.hwnd, &says(finder));
    }
}

/// Dit aux pages Nouvel onglet laquelle a son champ sous la barre de commande, et la hauteur que doit
/// prendre son verre, quand cela change.
fn cover_field(app: &App, next: Option<(TabId, u32)>) {
    let before = app.window.covered.replace(next);
    if before == next {
        return;
    }
    let left = before.filter(|(tab, _)| next.is_none_or(|(now, _)| now != *tab));
    for (tab, tall) in [left.map(|(tab, _)| (tab, 0)), next].into_iter().flatten() {
        app.tabs.patch(tab, &format!("window.home?.field({tall})"));
    }
}

/// Texte, invite et fond du champ de la barre de commande.
pub fn field_inks(app: &App) -> (Rgba, Rgba, Rgba) {
    let w = &app.window;
    let (p, under) = match w.pane.get() {
        Some((color, dark)) => (on_glass(dark), color),
        None => {
            let dark = app.state.borrow().dark();
            let p = w.view.borrow().palette(dark, w.time());
            (p, p.raised)
        }
    };
    let hint = under.lerp(
        Rgba {
            a: 1.0,
            ..p.secondary
        },
        p.secondary.a,
    );
    (p.text, hint, under)
}

/// Verre de la page affichée, où poser la barre de commande.
fn pane(app: &App) -> Option<(Rgba, bool)> {
    let state = app.state.borrow();
    state.active().filter(|t| t.is_blank())?;
    state.sky()?.glass.filter(|_| !high_contrast())
}

/// Une page arrivée sous la barre déjà ouverte n'en a rien su.
pub fn cover_arrived(app: &App, tab: TabId) {
    if let Some((_, tall)) = app.window.covered.get().filter(|c| c.0 == tab) {
        app.tabs.patch(tab, &format!("window.home?.field({tall})"));
    }
}

/// Envoie la recherche en cours à cette destination, ou ouvre la barre sur elle.
fn search_with(app: &App, finder: Finder) {
    let w = &app.window;
    if !w.view.borrow().editing || w.naming.get().is_some() {
        return open_bar(app, finder);
    }
    w.search.finder.set(finder);
    w.address.set_hint(tr(finder.hint()));
    show_command_bar(app, Keep::Rank);
    accessibility::say(w.hwnd, &says(finder));
}

/// Tab dans le champ passe à la destination suivante (ADR-017). Un nom n'en a pas : Tab le quitte.
pub fn next_finder(app: &App, back: bool) {
    let w = &app.window;
    if w.naming.get().is_some() {
        return leave(app, Some(Hit::Address), back);
    }
    let chosen = w.search.finder.get();
    let all = finders();
    let at = all.iter().position(|&f| f == chosen).unwrap_or(0);
    let step = if back { all.len() - 1 } else { 1 };
    search_with(app, all[(at + step) % all.len()]);
}

/// Ouvre le champ sur le nom d'un groupe ou d'un espace.
pub fn ask_name(app: &App, named: Named) {
    let w = &app.window;
    if app.state.borrow().name_of(named).is_none() {
        return;
    }
    focus_page(app);
    w.naming.set(Some(named));
    begin_edit(app);
    if !w.view.borrow().editing {
        w.naming.set(None);
    }
}

/// Met dans le champ l'adresse de l'onglet affiché, la question à laquelle il répond, ou le nom à
/// changer.
fn fill_address(app: &App) {
    let w = &app.window;
    let naming = w.naming.get();
    let text = {
        let state = app.state.borrow();
        let tab = state.active().filter(|t| !t.is_blank());
        match naming {
            Some(named) => state.name_of(named).map(str::to_string),
            None => tab.map(|t| {
                let own = || without_credentials(t.shown_url());
                t.question().unwrap_or_else(own)
            }),
        }
        .unwrap_or_default()
    };
    w.address.set_hint(tr(match naming {
        Some(Named::Address(_)) => "Address",
        Some(_) => "Name",
        None => w.search.finder.get().hint(),
    }));
    w.address.set_text(&text);
    w.view.borrow_mut().typed = text.is_empty();
}

/// Ferme la saisie. Le focus doit déjà être ailleurs.
fn end_edit(app: &App) {
    let w = &app.window;
    if !std::mem::replace(&mut w.view.borrow_mut().editing, false) {
        return;
    }
    w.naming.set(None);
    cover_field(app, None);
    forget_guesses(app);
    w.search.memory.take();
    close_suggestions(app);
    w.address.hide();
    frame_field(app, false);
}

/// Le champ perd le clavier. Si toute la fenêtre est quittée, la saisie est conservée.
pub fn address_blurred(app: &App, next: HWND) {
    // SAFETY: simple test de parenté.
    let inside = next == app.window.hwnd || unsafe { IsChild(app.window.hwnd, next) } != 0;
    if inside {
        end_edit(app);
    }
}

/// Valide la saisie, dans un nouvel onglet si demandé.
pub fn submit(app: &App, new_tab: bool) {
    let text = app.window.address.text();
    let command = match app.window.naming.get() {
        Some(named) => Some(Command::Rename(named, text)),
        None => suggestions(app)
            .and_then(|popup| popup.selected())
            .or_else(|| aim(&text, app.window.search.finder.get()).map(Command::Navigate)),
    };
    focus_page(app);
    match command {
        Some(Command::Navigate(url)) if new_tab => controller::command(Command::OpenInNewTab(url)),
        Some(command) => controller::command(command),
        None => log_debug!("navigate_ignored", reason = "empty_input"),
    }
}

fn suggestions(app: &App) -> Option<Rc<Popup>> {
    app.window
        .menu
        .borrow()
        .clone()
        .filter(|popup| popup.kind == Kind::Suggestions)
}

fn close_suggestions(app: &App) {
    if let Some(popup) = suggestions(app) {
        *app.window.menu.borrow_mut() = None;
        popup.close(false);
    }
}

pub fn step_suggestion(app: &App, back: bool) {
    match suggestions(app) {
        Some(popup) => popup.step(&app.window.gfx, back),
        None => update_suggestions(app),
    }
}

/// L'utilisateur a modifié l'adresse.
fn update_suggestions(app: &App) {
    app.window.view.borrow_mut().typed = true;
    await_guesses(app);
    show_command_bar(app, Keep::First);
}

/// Oublie les prédictions montrées, et n'attend plus celles qui sont demandées.
fn forget_guesses(app: &App) {
    let search = &app.window.search;
    search.turn.set(search.turn.get().wrapping_add(1));
    search.guesses.take();
    // SAFETY: fenêtre vivante ; sans effet si la minuterie est éteinte.
    unsafe { KillTimer(app.window.hwnd, TIMER_GUESS) };
}

/// Montre les prédictions déjà connues de cette saisie, et demandera les autres à la première pause.
fn await_guesses(app: &App) {
    forget_guesses(app);
    let (w, search) = (&app.window, &app.window.search);
    let text = w.address.text();
    let wanted = w.naming.get().is_none() && app.state.borrow().options.predict;
    if !wanted || !guess::may_send(&text) {
        return;
    }
    let (list, known) = {
        let mut memory = search.memory.borrow_mut();
        (memory.show(&text), memory.has(&text))
    };
    search.guesses.replace(list);
    if !known {
        // SAFETY: fenêtre vivante ; un nouvel appel remplace le délai en cours.
        unsafe { SetTimer(w.hwnd, TIMER_GUESS, GUESS_DELAY, None) };
    }
}

/// Demande les prédictions du moteur choisi. Ni la saisie ni la réponse ne vont au journal.
fn ask_guesses(app: &App) {
    let turn = app.window.search.turn.get();
    let text = app.window.address.text();
    let Some(url) = guess::url(engine(), text.trim(), french()) else {
        return;
    };
    let ask = move || {
        let call = Call {
            url: &url,
            // Ecosia refuse une demande qui n'en a pas.
            headers: "Accept: */*\r\n",
            patience: Some(4),
            ..Call::default()
        };
        net::text(call, 64 * 1024)
    };
    app.work(ask, move |app, reply| {
        let search = &app.window.search;
        // Une frappe a suivi, ou la barre s'est fermée.
        let Some(reply) = reply.filter(|_| search.turn.get() == turn) else {
            return;
        };
        let list = guess::read(&reply, &text);
        search.memory.borrow_mut().keep(&text, list.clone());
        // Une ligne est désignée : la prochaine frappe montrera celles-ci.
        if suggestions(app).is_some_and(|popup| !popup.held()) {
            search.guesses.replace(list);
            show_command_bar(app, Keep::Command);
        }
    });
}

/// Place de la barre de commande : sur le champ d'un nouvel onglet, sinon en haut de la page.
fn command_place(app: &App) -> Rect {
    let blank = app.state.borrow().active().is_some_and(Tab::is_blank);
    app.window.layout.borrow().command(blank)
}

/// Ligne qu'Entrée choisit quand la barre de commande change.
enum Keep {
    /// La première : la saisie a changé.
    First,
    /// La même commande, où qu'elle soit passée.
    Command,
    /// Le même rang : la destination a changé, et avec elle la commande de chaque ligne.
    Rank,
}

/// Ouvre la barre de commande autour du champ, ou l'accorde à la saisie et à la fenêtre.
fn show_command_bar(app: &App, keep: Keep) {
    let _span = span("command_bar");
    let w = &app.window;
    let (typed, bar) = (w.view.borrow().typed, command_place(app));
    let popup = suggestions(app);
    // Une adresse pas encore modifiée n'a rien à proposer ; une question se repose, ici ou ailleurs.
    let text = if typed {
        w.address.text()
    } else {
        let state = app.state.borrow();
        state.active().and_then(Tab::question).unwrap_or_default()
    };
    let menu = if let Some(named) = w.naming.get() {
        menu::naming_bar(named, bar.w)
    } else {
        let (state, finder) = (app.state.borrow(), w.search.finder.get());
        let list = suggest(&state, &text, finder, &w.search.guesses.borrow());
        menu::command_bar(list, finder, bar.w)
    };
    let layout = menu.layout();
    let line = popup.as_ref().and_then(|popup| match keep {
        Keep::First => None,
        Keep::Command => {
            let kept = popup.selected()?;
            layout.targets.iter().position(|t| t.command == kept)
        }
        Keep::Rank => popup.same_rank(&layout),
    });
    let pane = pane(app);
    if w.pane.replace(pane) != pane {
        w.address.glaze(pane.map(|(color, _)| color.colorref()));
    }
    let content = Content::menu(menu, line.or_else(|| layout.step(None, false)));
    let content = content.on(pane.map(|(_, dark)| dark));
    let under = {
        let state = app.state.borrow();
        let tab = state.active().filter(|t| t.is_blank());
        tab.map(|t| (t.id, layout.height.round() as u32))
    };
    cover_field(app, under);
    let at = w.to_screen(bar.x, bar.y);
    match popup {
        Some(popup) => popup.set_content(&w.gfx, content, at),
        None => {
            let popup = open_popup(app, w.hwnd, Kind::Suggestions, None, content, |_| at);
            *w.menu.borrow_mut() = popup;
        }
    }
}

/// Dessine la barre de commande hors de vue, vide puis avec des suggestions : la première
/// ouverture ne coûte pas plus que les suivantes.
fn rehearse(app: &App) {
    let w = &app.window;
    let width = command_place(app).w;
    for typed in ["", "a"] {
        let list = suggest(&app.state.borrow(), typed, Finder::Aero, &["a b".into()]);
        let menu = menu::command_bar(list, Finder::Aero, width);
        let first = menu.layout().step(None, false);
        let content = Content::menu(menu, first);
        popup::rehearse(&w.gfx, &content, look(app), w.scale.get());
    }
}

/// La fenêtre a bougé : la barre de commande suit la page.
fn follow_command_bar(app: &App) {
    if suggestions(app).is_some() {
        show_command_bar(app, Keep::Command);
    }
}

// --- Surfaces flottantes ----------------------------------------------------------------

fn look(app: &App) -> Look {
    let state = app.state.borrow();
    (state.dark(), state.theme)
}

fn open_popup(
    app: &App,
    owner: HWND,
    kind: Kind,
    anchor: Option<Hit>,
    content: Content,
    place: impl FnOnce((i32, i32)) -> (i32, i32),
) -> Option<Rc<Popup>> {
    let w = &app.window;
    let motion = w.view.borrow().motion;
    let popup = Popup::open(
        owner,
        &w.gfx,
        (kind, anchor),
        content,
        look(app),
        motion,
        place,
    );
    if popup.is_none() {
        log_error!("popup_create_failed");
    }
    popup
}

/// Ouvre un menu. `place` donne son coin haut-gauche à l'écran ; il reste dans l'écran.
fn open_menu(
    app: &App,
    anchor: Option<Hit>,
    menu: Menu,
    place: impl FnOnce((i32, i32)) -> (i32, i32),
) {
    let w = &app.window;
    let (last, at, _) = w.closed.get();
    if anchor.is_some() && last == anchor && now() - at < REOPEN_GUARD {
        return;
    }
    hide_tip(app);
    close_menu(app);
    // Au clavier, la première entrée est déjà sélectionnée.
    let keyboard = w.view.borrow().focus.is_some();
    let first = if keyboard {
        menu.layout().step(None, false)
    } else {
        None
    };
    let content = Content::menu(menu, first);
    w.view.borrow_mut().open = anchor;
    let popup = open_popup(app, w.hwnd, Kind::Menu, anchor, content, |size| {
        on_screen(w.hwnd, place(size), size)
    });
    if let (Some(popup), Some(line)) = (&popup, first) {
        popup.announce(line);
    }
    *w.menu.borrow_mut() = popup;
    if let Some(hit) = anchor {
        w.invalidate_hit(hit);
    }
}

/// Garde une surface flottante dans l'écran de sa fenêtre.
pub fn on_screen(owner: HWND, (x, y): (i32, i32), (width, height): (i32, i32)) -> (i32, i32) {
    let (_, work) = monitor_rects(owner);
    let clamp = |v: i32, size: i32, low: i32, high: i32| v.min(high - size - 8).max(low + 8);
    (
        clamp(x, width, work.left, work.right),
        clamp(y, height, work.top, work.bottom),
    )
}

/// Pose la question d'une page au milieu de sa fenêtre, désactivée jusqu'à la réponse. Déjà
/// posée, la question repasse devant.
pub fn ask(app: &App, owner: HWND, menu: Menu) {
    let w = &app.window;
    // SAFETY: fenêtre vivante, thread UI. Réduite, elle cacherait sa question.
    unsafe {
        if IsIconic(owner) != 0 {
            ShowWindow(owner, SW_RESTORE);
        }
    }
    if w.question.borrow().is_none() {
        hide_tip(app);
        close_menu(app);
        let leave = menu.layout().step(None, true);
        let content = Content::menu(menu, leave);
        let popup = open_popup(app, owner, Kind::Question, None, content, |size| {
            let mut r = RECT::default();
            // SAFETY: fenêtre vivante, structure de sortie valide.
            unsafe { GetWindowRect(owner, &mut r) };
            let at = (r.left + r.right - size.0, r.top + r.bottom - size.1);
            on_screen(owner, (at.0 / 2, at.1 / 2), size)
        });
        let Some(popup) = popup else {
            // Sans question, rester sur la page est la seule réponse sans risque.
            return app.tabs.answer(app, false);
        };
        log_info!("unload_prompt_shown");
        if let Some(line) = leave {
            popup.announce(line);
        }
        *w.question.borrow_mut() = Some(popup);
    }
    raise_question(app, owner);
}

/// Fait passer devant la question posée par cette fenêtre. Faux s'il n'y en a pas.
fn raise_question(app: &App, owner: HWND) -> bool {
    let question = app.window.question.borrow().clone();
    question.filter(|p| p.owner == owner).is_some_and(|popup| {
        // SAFETY: fenêtre vivante. Depuis l'arrière-plan, Windows fait clignoter AERO à la place.
        unsafe { SetForegroundWindow(popup.hwnd) };
        true
    })
}

/// La question affichée a sa réponse ou n'a plus d'objet : sa fenêtre redevient active.
pub fn end_question(app: &App) {
    let open = app.window.question.borrow_mut().take();
    if let Some(popup) = open {
        popup.close(true);
    }
}

fn close_menu(app: &App) {
    let open = app.window.menu.borrow().clone();
    if let Some(popup) = open {
        popup_closed(app, &popup);
        popup.close(true);
    }
}

/// La fenêtre, ou le menu ouvert à sa place, gagne ou perd l'activation.
pub fn set_active(app: &App, active: bool) {
    let w = &app.window;
    let before = std::mem::replace(&mut w.view.borrow_mut().active_window, active);
    if before != active {
        w.invalidate_toolbar();
        let buttons = w.layout.borrow().buttons;
        w.invalidate(buttons);
    }
    if !active {
        hide_tip(app);
        keeper::leave_field(app);
    } else if !before {
        app.returned();
    }
}

/// Ouvre un menu sous le pointeur.
pub fn show_menu(app: &App, menu: Menu) {
    open_menu(app, None, menu, |_| cursor());
}

/// Montre la surface des mots de passe : sous un champ de la page dont `field` donne la place en
/// pixels, ou en haut à droite de la page. Un champ de place inconnue est sous le pointeur.
pub fn show_login(app: &App, menu: Menu, field: Option<Option<[i32; 4]>>) {
    let w = &app.window;
    hide_login(app);
    if w.page_fullscreen.get().is_some() {
        return;
    }
    let page = w.layout.borrow().content;
    let content = Content::menu(menu, None);
    let popup = open_popup(app, w.hwnd, Kind::Suggestions, None, content, |size| {
        let at = match field {
            Some(Some([x, y, _, height])) => {
                let origin = w.to_screen(page.x, page.y);
                (origin.0 + x, origin.1 + y + height + 4)
            }
            Some(None) => cursor(),
            None => {
                let corner = w.to_screen(page.right(), page.y);
                let gap = (12.0 * w.scale.get()).round() as i32;
                (corner.0 - size.0 - gap, corner.1 + gap)
            }
        };
        on_screen(w.hwnd, at, size)
    });
    if let Some(popup) = &popup {
        accessibility::say(w.hwnd, &popup.summary());
    }
    *w.login.borrow_mut() = popup;
}

pub fn hide_login(app: &App) {
    let open = app.window.login.borrow_mut().take();
    if let Some(popup) = open {
        popup.close(false);
    }
}

/// La fenêtre a bougé : le champ aussi. Seule la proposition d'enregistrer revient, à sa place.
fn follow_login(app: &App) {
    if app.window.login.borrow().is_some() {
        keeper::leave_field(app);
        keeper::show(app);
    }
}

/// Touche tapée dans la page pendant que la surface des mots de passe est ouverte. Vrai si elle
/// lui revient.
fn login_key(app: &App, key: u16, mods: Mods) -> bool {
    let open = app.window.login.borrow().clone();
    let Some(popup) = open.filter(|_| mods == Mods::default()) else {
        return false;
    };
    match key {
        VK_DOWN | VK_UP => popup.step(&app.window.gfx, key == VK_UP),
        VK_RETURN => match popup.chosen() {
            Some(line) => popup.choose_later(&app.window.gfx, line),
            None => return false,
        },
        VK_ESCAPE => app.post(Event::Command(Command::Vault(Act::NotNow))),
        _ => return false,
    }
    true
}

/// Un menu se ferme : son bouton reprend son aspect normal.
pub fn popup_closed(app: &App, popup: &Popup) {
    let w = &app.window;
    let login = (w.login.borrow().as_ref()).is_some_and(|p| p.hwnd == popup.hwnd);
    if login {
        *w.login.borrow_mut() = None;
        return;
    }
    let current = w
        .menu
        .borrow()
        .as_ref()
        .is_some_and(|p| p.hwnd == popup.hwnd);
    if !current {
        return;
    }
    *w.menu.borrow_mut() = None;
    w.closed.set((popup.anchor, now(), popup.origin.get()));
    w.view.borrow_mut().open = None;
    if let Some(hit) = popup.anchor {
        w.invalidate_hit(hit);
    }
}

fn hide_tip(app: &App) {
    // SAFETY: minuterie de cette fenêtre ; absente, l'appel est sans effet.
    unsafe { KillTimer(app.window.hwnd, TIMER_TIP) };
    let open = app.window.tip.borrow_mut().take();
    if let Some(popup) = open {
        popup.close(false);
    }
}

fn show_tip(app: &App) {
    let w = &app.window;
    let hover = w.view.borrow().hover;
    // Rien à expliquer sous un menu, ni sous l'onglet ou le favori que l'on tient.
    let idle = w.menu.borrow().is_none() && w.grip.get().is_none();
    let Some(hit) = hover.filter(|_| idle) else {
        return;
    };
    let rect = w.layout.borrow().rect(hit);
    let (Some(content), Some(r)) = (tip(&app.state.borrow(), hit), rect) else {
        return;
    };
    // Un titre déjà lisible en entier n'a pas besoin d'infobulle.
    let folded = w.layout.borrow().fold > 0.0;
    if let (Hit::Tab(id), false) = (hit, folded) {
        let state = app.state.borrow();
        if !state.tab(id).is_some_and(|t| title_is_cut(&w.gfx, t, r)) {
            return;
        }
    }
    let (side, scale) = (content.side, w.scale.get());
    let (width, height) = client_size(w.hwnd);
    let gap = |dip: f32| (dip * scale).round() as i32;
    let (left_edge, top_edge) = w.to_screen(0.0, 0.0);
    let sidebar_edge = w.layout.borrow().sidebar.right();
    let place = |(tip_w, tip_h): (i32, i32)| {
        if side {
            let (x, y) = w.to_screen(sidebar_edge + 14.0, r.center().1);
            (x, y - tip_h / 2)
        } else {
            let (x, y) = w.to_screen(r.center().0, r.bottom());
            let highest = left_edge + width - tip_w - gap(8.0);
            // Sous un bouton du bas de la fenêtre, elle en sortirait : elle passe au-dessus.
            let below = y + gap(8.0) + tip_h <= top_edge + height;
            let above = w.to_screen(0.0, r.y).1 - gap(8.0) - tip_h;
            (
                (x - tip_w / 2).min(highest).max(left_edge + gap(8.0)),
                if below { y + gap(8.0) } else { above },
            )
        }
    };
    *w.tip.borrow_mut() = open_popup(
        app,
        w.hwnd,
        Kind::Passive,
        Some(hit),
        Content::Tip(content),
        place,
    );
}

/// Message de passage. Une page en plein écran pourrait en provoquer un pour recouvrir aussitôt
/// l'avertissement qui la signale : il est alors ignoré.
pub fn notice(app: &App, text: &'static str) {
    if app.window.page_fullscreen.get().is_none() {
        toast(app, text);
    }
}

/// Message bref. Il arrive en anglais : c'est ici qu'il est traduit.
pub fn toast(app: &App, text: &'static str) {
    let (w, text) = (&app.window, tr(text));
    // Une page peut provoquer le même message en boucle : il reste simplement à l'écran.
    let shown = w.toast.borrow().as_ref().is_some_and(|p| p.is_toast(text));
    if !shown {
        hide_toast(app);
        let (width, height) = client_size(w.hwnd);
        let chat = w.layout.borrow().chat;
        // Le panneau de l'assistant garde son coin : le message passe dans celui de la page.
        let right = if chat.w > 0.0 {
            chat.x
        } else {
            width as f32 / w.scale.get()
        };
        let corner = w.to_screen(right, height as f32 / w.scale.get());
        let gap = (20.0 * w.scale.get()).round() as i32;
        let place = |(tw, th)| (corner.0 - tw - gap, corner.1 - th - gap);
        *w.toast.borrow_mut() = open_popup(
            app,
            w.hwnd,
            Kind::Passive,
            None,
            Content::Toast(text),
            place,
        );
        accessibility::say(w.hwnd, text);
    }
    // SAFETY: minuterie de cette fenêtre.
    unsafe { SetTimer(w.hwnd, TIMER_TOAST, TOAST_DURATION, None) };
}

fn hide_toast(app: &App) {
    // SAFETY: minuterie de cette fenêtre.
    unsafe { KillTimer(app.window.hwnd, TIMER_TOAST) };
    let open = app.window.toast.borrow_mut().take();
    if let Some(popup) = open {
        popup.close(false);
    }
}

/// Le thème a changé : redessine les surfaces ouvertes.
pub fn restyle_popups(app: &App) {
    let w = &app.window;
    let look = look(app);
    let open: Vec<_> = [&w.menu, &w.login, &w.question, &w.tip, &w.toast]
        .into_iter()
        .filter_map(|slot| slot.borrow().clone())
        .collect();
    for popup in open {
        popup.set_look(&w.gfx, look);
    }
}

// --- Commandes traitées par la fenêtre --------------------------------------------------

/// Exécute une commande qui ne concerne que la fenêtre. Faux si elle relève du modèle.
pub fn run(app: &App, command: &Command) -> bool {
    let w = &app.window;
    let rect = |hit| w.layout.borrow().rect(hit);
    match command {
        Command::Quit => return app.tabs.close_windows(app),
        Command::Answer(leave) => app.tabs.answer(app, *leave),
        Command::FocusAddress => begin_edit(app),
        Command::SearchWith(finder) => search_with(app, *finder),
        Command::CycleFocus { back } => cycle_focus(app, *back),
        Command::OpenMainMenu => {
            if let Some(r) = rect(Hit::Menu) {
                // Dans la sidebar, le menu s'ouvre au-dessus de la page.
                let inside = r.x < w.layout.borrow().sidebar.right();
                let (x, y) = w.to_screen(if inside { r.x } else { r.right() }, r.bottom() + 8.0);
                open_menu(
                    app,
                    Some(Hit::Menu),
                    menu::main_menu(app.state.borrow().private),
                    |(width, _)| (if inside { x } else { x - width }, y),
                );
            }
        }
        Command::OpenSpaceMenu => {
            if let Some(r) = rect(Hit::Space) {
                let at = w.to_screen(r.x, r.bottom() + 6.0);
                let menu = menu::space_menu(&app.state.borrow());
                open_menu(app, Some(Hit::Space), menu, |_| at);
            }
        }
        Command::OpenTabMenu(id) => {
            let menu = menu::tab_menu(&app.state.borrow(), *id);
            open_row_menu(app, Hit::Tab(*id), menu);
        }
        Command::OpenGroupMenu(id) => {
            let menu = menu::group_menu(&app.state.borrow(), *id);
            open_row_menu(app, Hit::Group(*id), menu);
        }
        Command::OpenFavoriteMenu(index) => {
            let menu = menu::favorite_menu(&app.state.borrow(), *index);
            if let Some(menu) = menu {
                open_row_menu(app, Hit::Favorite(*index), menu);
            }
        }
        Command::OpenListMenu => open_menu(app, None, menu::list_menu(), |_| cursor()),
        // Un sous-menu prend la place du menu d'onglet qui vient de se fermer.
        Command::OpenMoveMenu(id) => {
            let menu = menu::move_menu(&app.state.borrow(), *id);
            open_menu(app, None, menu, |_| w.closed.get().2);
        }
        Command::OpenSendMenu(index) => {
            let menu = menu::send_menu(&app.state.borrow(), *index);
            if let Some(menu) = menu {
                open_menu(app, None, menu, |_| w.closed.get().2);
            }
        }
        Command::OpenGroupingMenu(id) => {
            let menu = menu::grouping_menu(&app.state.borrow(), *id);
            open_menu(app, None, menu, |_| w.closed.get().2);
        }
        Command::OpenSiteMenu => {
            let certificate = app.tabs.certificate();
            let menu = (app.state.borrow().active()).map(|tab| {
                menu::site_menu(
                    tab,
                    certificate,
                    clipboard::has_text(),
                    protection(app, tab),
                )
            });
            if let (Some(menu), Some(r)) = (menu, rect(Hit::Address)) {
                let at = w.to_screen(r.x, r.bottom() + 6.0);
                open_menu(app, Some(Hit::Site), menu, |_| at);
            }
        }
        Command::OpenPageMenu(target) => {
            let page = w.layout.borrow().content;
            let (x, y) = (target.at.0 as f32, target.at.1 as f32);
            let at = w.to_screen(page.x + x, page.y + y);
            let menu = menu::page_menu(&app.state.borrow(), target);
            open_menu(app, None, menu, |_| at);
        }
        Command::AskName(named) => ask_name(app, *named),
        Command::CopyAddress => {
            let url = (app.state.borrow().active())
                .filter(|t| !t.is_blank())
                .map(|t| without_credentials(t.shown_url()));
            if let Some(url) = url {
                copy(app, &url);
            }
        }
        Command::CopyText(text) => copy(app, text),
        Command::PasteAndGo => {
            let finder = if w.view.borrow().editing {
                w.search.finder.get()
            } else {
                app.state.borrow().options.finder
            };
            let url = clipboard::read(w.hwnd).and_then(|text| aim(&text, finder));
            focus_page(app);
            if let Some(url) = url {
                controller::command(Command::Navigate(url));
            }
        }
        Command::Update(act) => fetch::run(app, *act),
        Command::OpenPrivate => {
            let program = std::env::current_exe();
            let opened =
                program.and_then(|exe| std::process::Command::new(exe).arg("--private").spawn());
            if opened.is_err() {
                toast(app, "The private window couldn’t be opened");
            }
        }
        Command::AskErase => show_menu(app, menu::erase_menu()),
        Command::MakeDefault => {
            if !system::choose_default(w.hwnd) {
                toast(app, "Windows Settings couldn’t be opened");
            }
        }
        Command::ToggleAssistant => {
            // Rien ne se montre à côté d'une vidéo en plein écran, ni d'une page de réponse.
            if w.page_fullscreen.get().is_some() || app.state.borrow().answering() {
                return true;
            }
            // En plein écran (F11), il revient avec la fenêtre, comme la barre d'adresse.
            let hidden = w.windowed.get().is_some();
            set_fullscreen(app, false);
            if !hidden || !app.state.borrow().chatting() {
                return false;
            }
            leave_shell(app, Focus::Chat);
        }
        Command::Page(act) => app.tabs.act(act),
        Command::Download(id, handling) => app.downloads.handle(app, *id, *handling),
        Command::ToggleFullscreen => {
            if !leave_page_fullscreen(app) {
                set_fullscreen(app, w.windowed.get().is_none());
            }
        }
        // SAFETY: fenêtre vivante, thread UI.
        Command::Minimize => unsafe {
            ShowWindow(w.hwnd, SW_MINIMIZE);
        },
        Command::ToggleMaximize => unsafe {
            ShowWindow(
                w.hwnd,
                if IsZoomed(w.hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_MAXIMIZE
                },
            );
        },
        _ => return false,
    }
    true
}

/// Menu d'une ligne de la liste : au clavier, il s'ouvre sous elle et non sous le pointeur.
fn open_row_menu(app: &App, row: Hit, menu: Menu) {
    let w = &app.window;
    let keyboard = w.view.borrow().focus.is_some();
    let r = w.layout.borrow().rect(row).filter(|_| keyboard);
    let at = r.map_or_else(cursor, |r| w.to_screen(r.x + 12.0, r.bottom()));
    open_menu(app, None, menu, |_| at);
}

fn copy(app: &App, text: &str) {
    let done = clipboard::write(app.window.hwnd, text, app.state.borrow().private);
    toast(
        app,
        if done {
            "Address copied"
        } else {
            "The clipboard is busy"
        },
    );
}

/// Une page demande ou quitte le plein écran.
pub fn page_fullscreen(app: &App, on: bool) {
    let w = &app.window;
    if on && w.page_fullscreen.get().is_none() {
        w.page_fullscreen.set(Some(w.windowed.get().is_some()));
        set_fullscreen(app, true);
        // Une page en plein écran peut imiter l'interface : l'utilisateur doit le savoir.
        toast(app, "Press Esc to leave full screen");
    } else if !on && w.page_fullscreen.take() == Some(false) {
        set_fullscreen(app, false);
    }
}

/// La page quitte le plein écran qu'elle avait demandé. Faux si elle n'en avait pas.
pub fn leave_page_fullscreen(app: &App) -> bool {
    let asked = app.window.page_fullscreen.get().is_some();
    if asked {
        app.tabs.exit_fullscreen();
        page_fullscreen(app, false);
    }
    asked
}

fn set_fullscreen(app: &App, on: bool) {
    let w = &app.window;
    if on == w.windowed.get().is_some() {
        return;
    }
    close_menu(app);
    hide_tip(app);
    // La coque disparaît : le clavier ne doit pas rester dans le champ d'adresse masqué.
    if w.focus.get() != Focus::Page {
        focus_page(app);
    }
    // SAFETY: fenêtre vivante ; le style complet est rétabli à la sortie.
    unsafe {
        if on {
            let Some(mut place) = placement_of(w.hwnd) else {
                return;
            };
            let (screen, work) = monitor_rects(w.hwnd);
            if place.showCmd == SW_SHOWNORMAL as u32 {
                // D'une fenêtre ancrée à un bord, Windows ne garde que la place d'avant.
                let rect = &mut place.rcNormalPosition;
                GetWindowRect(w.hwnd, rect);
                OffsetRect(rect, screen.left - work.left, screen.top - work.top);
            }
            if IsZoomed(w.hwnd) != 0 {
                ShowWindow(w.hwnd, SW_RESTORE);
            }
            let style = GetWindowLongPtrW(w.hwnd, GWL_STYLE);
            w.windowed.set(Some(Windowed { style, place }));
            w.view.borrow_mut().fullscreen = true;
            SetWindowLongPtrW(
                w.hwnd,
                GWL_STYLE,
                style & !((WS_CAPTION | WS_THICKFRAME) as isize),
            );
            move_window(w.hwnd, screen);
        } else if let Some(Windowed { style, mut place }) = w.windowed.take() {
            w.view.borrow_mut().fullscreen = false;
            SetWindowLongPtrW(w.hwnd, GWL_STYLE, style);
            // Une vidéo peut finir pendant que l'utilisateur travaille ailleurs : la fenêtre
            // reste réduite, ou ne passe pas devant.
            let maximized = place.showCmd == SW_SHOWMAXIMIZED as u32;
            if IsIconic(w.hwnd) != 0 {
                place.showCmd = SW_SHOWMINIMIZED as u32;
                place.flags = if maximized { WPF_RESTORETOMAXIMIZED } else { 0 };
            } else if !maximized {
                place.showCmd = SW_SHOWNOACTIVATE as u32;
            }
            let other = active_elsewhere(app);
            SetWindowPlacement(w.hwnd, &place);
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
            SetWindowPos(w.hwnd, ptr::null_mut(), 0, 0, 0, 0, flags);
            // Windows active toujours une fenêtre qu'il agrandit.
            if let Some(other) = other {
                SetActiveWindow(other);
            }
        }
    }
    relayout(app);
    w.invalidate_all();
}

fn move_window(hwnd: HWND, r: RECT) {
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
    // SAFETY: fenêtre vivante.
    unsafe {
        SetWindowPos(
            hwnd,
            ptr::null_mut(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            flags,
        );
    }
}

/// Seconde instance lancée : la fenêtre existante passe devant.
pub fn raise(app: &App) {
    let hwnd = app.window.hwnd;
    // SAFETY: fenêtre vivante, thread UI.
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        if !raise_question(app, hwnd) {
            SetForegroundWindow(hwnd);
        }
    }
}

/// Raccourci clavier, quel que soit le composant qui l'a reçu. Vrai s'il est consommé.
/// `repeat` : touche maintenue.
pub fn key(app: &App, key: u16, mods: Mods, repeat: bool) -> bool {
    hide_tip(app);
    // Alt+F4 maintenu ne ferme qu'une chose : ce qu'il visait au premier appui.
    if repeat && mods.alt && key == VK_F4 {
        return true;
    }
    if key == VK_SPACE
        && mods
            == (Mods {
                alt: true,
                ..Mods::default()
            })
    {
        // SAFETY: ouvre le menu système de la fenêtre, comme une barre de titre native.
        unsafe {
            PostMessageW(
                app.window.hwnd,
                WM_SYSCOMMAND,
                SC_KEYMENU as WPARAM,
                ' ' as LPARAM,
            )
        };
        return true;
    }
    // Ouverte pour un champ de la page, cette surface ne prend rien à ce qu'on tape à côté.
    if app.window.focus.get() != Focus::Chat && login_key(app, key, mods) {
        return true;
    }
    // CEF laisse à l'application la sortie d'un plein écran demandé par la page.
    let leaves_fullscreen = key == VK_ESCAPE && app.window.page_fullscreen.get().is_some();
    let command = if leaves_fullscreen {
        Some(Command::ToggleFullscreen)
    } else {
        shortcut(key, mods)
    };
    // Différé : la commande peut détruire le composant qui traite cette touche.
    command.is_some_and(|command| {
        // Comme dans Chrome, seul le parcours des onglets se répète.
        if !repeat || matches!(command, Command::Cycle { .. }) {
            app.post(Event::Command(command));
        }
        true
    })
}

// --- Souris et clavier ------------------------------------------------------------------

fn hover(app: &App, hit: Option<Hit>) {
    let w = &app.window;
    if !w.view.borrow_mut().set_hover(hit, w.time()) {
        return;
    }
    w.animate();
    hide_tip(app);
    if hit.is_some_and(|hit| tip(&app.state.borrow(), hit).is_some()) {
        // SAFETY: minuterie de cette fenêtre.
        unsafe { SetTimer(w.hwnd, TIMER_TIP, TIP_DELAY, None) };
    }
}

pub fn track_leave(hwnd: HWND, flags: u32) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE | flags,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: structure complète.
    unsafe { TrackMouseEvent(&mut track) };
}

fn press(app: &App, hit: Option<Hit>) {
    let w = &app.window;
    let before = std::mem::replace(&mut w.view.borrow_mut().pressed, hit);
    for hit in [before, hit].into_iter().flatten() {
        w.invalidate_hit(hit);
    }
}

fn mouse_down(app: &App, at: (i32, i32), double: bool) {
    let w = &app.window;
    let hit = w.hit(at);
    hide_tip(app);
    // Un clic rend le clavier à la page, sauf dans l'adresse en cours de saisie.
    let editing = w.view.borrow().editing;
    if w.focus.get() == Focus::Shell || editing && hit != Some(Hit::Address) {
        focus_page(app);
    }
    match hit {
        Some(Hit::ResizeSidebar) if double => {
            controller::command(Command::SetSidebarWidth(SIDEBAR_DEFAULT));
            app.save_prefs();
        }
        Some(Hit::ResizeSidebar) => {
            w.dragging.set(true);
            // SAFETY: capture rendue par `mouse_up` ou WM_CAPTURECHANGED.
            unsafe { SetCapture(w.hwnd) };
        }
        Some(hit) => {
            press(app, Some(hit));
            if matches!(hit, Hit::Tab(_) | Hit::Favorite(_)) {
                gestures::grip(app, hit, at);
            }
            // SAFETY: idem.
            unsafe { SetCapture(w.hwnd) };
        }
        None => {}
    }
}

fn mouse_up(app: &App, at: (i32, i32)) {
    let w = &app.window;
    let pressed = w.view.borrow().pressed;
    let dragged = w.dragging.replace(false);
    let dropped = gestures::release(app);
    press(app, None);
    // SAFETY: capture prise par `mouse_down`.
    unsafe { ReleaseCapture() };
    if dragged {
        app.save_prefs();
    } else if !dropped && pressed.is_some() && pressed == w.hit(at) {
        activate(app, pressed, mods().ctrl);
    }
}

/// Clic, touche Entrée ou Espace sur une zone.
fn activate(app: &App, hit: Option<Hit>, new_tab: bool) {
    match hit {
        Some(Hit::Favorite(index)) if new_tab => open_favorite_in_new_tab(app, index),
        Some(hit) => {
            if let Some(command) = hit.command() {
                controller::command(command);
            }
        }
        None => {}
    }
}

/// Menu du clic droit d'une zone.
fn row_menu(hit: Hit) -> Option<Command> {
    match hit {
        Hit::Tab(id) | Hit::CloseTab(id) => Some(Command::OpenTabMenu(id)),
        Hit::Group(id) => Some(Command::OpenGroupMenu(id)),
        Hit::Favorite(index) => Some(Command::OpenFavoriteMenu(index)),
        Hit::Space => Some(Command::OpenSpaceMenu),
        Hit::Address | Hit::Site => Some(Command::OpenSiteMenu),
        _ => None,
    }
}

fn favorite_url(app: &App, index: usize) -> Option<String> {
    let state = app.state.borrow();
    state.space().favorites.get(index).map(|f| f.url.clone())
}

fn open_favorite_in_new_tab(app: &App, index: usize) {
    if let Some(url) = favorite_url(app, index) {
        controller::command(Command::OpenInNewTab(url));
    }
}

fn mouse_move(app: &App, at: (i32, i32)) {
    let w = &app.window;
    if w.dragging.get() {
        controller::command(Command::SetSidebarWidth(w.dip(at).0));
        return;
    }
    if gestures::drag(app, at) {
        return;
    }
    gestures::reach_edge(app, at);
    hover(app, w.hit(at));
    track_leave(float::under(app, at), 0);
}

fn wheel(app: &App, delta: i16, at: (i32, i32)) {
    let w = &app.window;
    let (x, y) = w.dip(at);
    let (inside, scroll) = {
        let layout = w.layout.borrow();
        let next = layout.scroll - f32::from(delta) / 120.0 * WHEEL_STEP;
        (
            layout.sidebar.contains(x, y) && layout.scroll_max > 0.0,
            next.clamp(0.0, layout.scroll_max),
        )
    };
    if inside {
        // Un cran de molette glisse ; un pavé tactile envoie déjà un mouvement continu.
        let held = delta % 120 != 0;
        w.view.borrow_mut().wheel(scroll, held, w.time());
        relayout(app);
        let list = w.layout.borrow().list;
        w.invalidate(list);
        w.animate();
        hover(app, w.hit(at));
    }
}

/// Clavier de la coque. Vrai si la touche est consommée.
fn key_down_in_shell(app: &App, code: u16, repeat: bool) -> bool {
    let w = &app.window;
    let held = mods();
    if key(app, code, held, repeat) {
        return true;
    }
    if held.ctrl || held.alt {
        return false;
    }
    let focus = w.view.borrow().focus;
    let step = |back: bool, loops: bool| {
        let layout = w.layout.borrow();
        let end = layout.next_focus(None, !back);
        // Tab au-delà du dernier élément entre dans la page.
        if !loops && focus.is_some() && focus == end {
            None
        } else {
            layout.next_focus(focus, back)
        }
    };
    let target = match code {
        VK_TAB => step(held.shift, false),
        VK_DOWN | VK_RIGHT => step(false, true),
        VK_UP | VK_LEFT => step(true, true),
        // Une touche maintenue n'agit qu'une fois : fermer un onglet amène déjà le suivant.
        VK_RETURN | VK_SPACE | VK_DELETE | VK_APPS if repeat => return true,
        VK_RETURN | VK_SPACE if focus.is_some() => {
            let name = || describe(app, focus?).map(|node| node.name);
            let before = name();
            activate(app, focus, false);
            // Le bouton garde le clavier mais change de rôle : groupe replié, favori ajouté.
            let after = name().filter(|_| w.view.borrow().focus == focus);
            if let Some(after) = after.filter(|after| Some(after) != before.as_ref()) {
                accessibility::say(w.hwnd, &after);
            }
            return true;
        }
        VK_DELETE => {
            match focus {
                Some(Hit::Tab(id)) => controller::command(Command::CloseTab(id)),
                Some(Hit::Favorite(index)) => {
                    if let Some(url) = favorite_url(app, index) {
                        controller::command(Command::RemoveFavorite(url));
                    }
                }
                _ => {}
            }
            return true;
        }
        VK_APPS | VK_F10 if code == VK_APPS || held.shift => {
            if let Some(command) = focus.and_then(row_menu) {
                controller::command(command);
            }
            return true;
        }
        VK_ESCAPE => {
            if w.focus.get() == Focus::Chat {
                // Le panneau n'est pas encore prêt.
                let command = leave_chat(app);
                controller::command(command);
                return true;
            }
            // Rien n'est désigné dans la coque : la touche s'adresse à la page.
            if focus.is_none() {
                controller::command(Command::Stop);
            }
            focus_page(app);
            return true;
        }
        _ => return false,
    };
    match target {
        Some(hit) => focus_shell(app, hit),
        None => leave_shell(app, Focus::Page),
    }
    true
}

// --- Procédure de fenêtre ---------------------------------------------------------------

/// Épaisseur de la bordure de redimensionnement invisible de Windows, en pixels.
fn frame_thickness(hwnd: HWND) -> i32 {
    let dpi = (scale_of(hwnd) * 96.0).round() as u32;
    // SAFETY: lecture de métriques système.
    unsafe {
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

/// Supprime la barre de titre native en gardant bordures, ombre et animations de Windows.
fn nc_calc_size(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: `lparam` désigne un NCCALCSIZE_PARAMS quand `wparam` est non nul.
    unsafe {
        let rect = &mut (*(lparam as *mut NCCALCSIZE_PARAMS)).rgrc[0];
        let top = rect.top;
        let result = DefWindowProcW(hwnd, WM_NCCALCSIZE, wparam, lparam);
        rect.top = top;
        if IsZoomed(hwnd) != 0 {
            // Agrandie, la fenêtre déborde de l'écran de l'épaisseur de ses bordures.
            rect.top += frame_thickness(hwnd);
            spare_hidden_bars(hwnd, rect);
        }
        result
    }
}

/// Laisse deux pixels à une barre des tâches masquée automatiquement : Windows ne la fait plus
/// réapparaître si une fenêtre couvre tout l'écran.
fn spare_hidden_bars(hwnd: HWND, rect: &mut RECT) {
    const GAP: i32 = 2;
    let (screen, _) = monitor_rects(hwnd);
    let hidden = |edge| {
        let mut bar = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            uEdge: edge,
            rc: screen,
            ..Default::default()
        };
        // SAFETY: `cbSize`, `uEdge` et `rc` sont renseignés.
        unsafe { SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut bar) != 0 }
    };
    rect.left += GAP * i32::from(hidden(ABE_LEFT));
    rect.top += GAP * i32::from(hidden(ABE_TOP));
    rect.right -= GAP * i32::from(hidden(ABE_RIGHT));
    rect.bottom -= GAP * i32::from(hidden(ABE_BOTTOM));
}

fn nc_hit_test(app: &App, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let w = &app.window;
    // SAFETY: bordures gauche, droite et basse : réponse standard de Windows.
    let native = unsafe { DefWindowProcW(w.hwnd, WM_NCHITTEST, wparam, lparam) };
    if native != HTCLIENT as LRESULT || w.windowed.get().is_some() {
        return native;
    }
    let (x, y) = point(lparam);
    let mut at = POINT { x, y };
    // SAFETY: structure valide.
    let zoomed = unsafe {
        ScreenToClient(w.hwnd, &mut at);
        IsZoomed(w.hwnd) != 0
    };
    let (x, y) = w.dip((at.x, at.y));
    let layout = w.layout.borrow();
    let code = if y < TOP_BORDER && !zoomed {
        let width = layout.window.w;
        if x < 2.0 * TOP_BORDER {
            HTTOPLEFT
        } else if x > width - 2.0 * TOP_BORDER {
            HTTOPRIGHT
        } else {
            HTTOP
        }
    } else {
        match layout.caption(x, y) {
            Some(Hit::Close) => HTCLOSE,
            Some(Hit::Maximize) => HTMAXBUTTON,
            Some(Hit::Minimize) => HTMINBUTTON,
            _ if y < layout.content.y && layout.hit(x, y).is_none() => HTCAPTION,
            _ => HTCLIENT,
        }
    };
    code as LRESULT
}

/// Menu système au clic droit sur la barre : Windows ne l'ouvre pas pour un cadre personnalisé.
fn open_system_menu(hwnd: HWND, (x, y): (i32, i32)) {
    // SAFETY: menu système de cette fenêtre, qui reste sa propriété.
    unsafe {
        // Windows ne donne ce menu qu'aux fenêtres de style WS_SYSMENU (voir `create_window`).
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style | WS_SYSMENU as isize);
        let menu = GetSystemMenu(hwnd, 0);
        let zoomed = IsZoomed(hwnd) != 0;
        for (command, enabled) in [
            (SC_RESTORE, zoomed),
            (SC_MOVE, !zoomed),
            (SC_SIZE, !zoomed),
            (SC_MAXIMIZE, !zoomed),
        ] {
            EnableMenuItem(menu, command, if enabled { MF_ENABLED } else { MF_GRAYED });
        }
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            x,
            y,
            0,
            hwnd,
            ptr::null(),
        );
        SetWindowLongPtrW(hwnd, GWL_STYLE, style);
        if command != 0 {
            PostMessageW(hwnd, WM_SYSCOMMAND, command as WPARAM, 0);
        }
    }
}

/// Menu du champ de saisie. Il est dessiné par Windows : un menu d'AERO remplacerait la barre
/// de commande et ses suggestions.
pub fn field_menu(app: &App, field: HWND, (x, y): (i32, i32)) {
    const GO: u32 = 1;
    const ALL: u32 = 2;
    let naming = app.window.naming.get().is_some();
    let paste = clipboard::has_text();
    let text = !app.window.address.is_empty();
    let rows = [
        (WM_UNDO, "Undo", true),
        (0, "", true),
        (WM_CUT, "Cut", text),
        (WM_COPY, "Copy", text),
        (WM_PASTE, "Paste", paste),
        (GO, "Paste and go", paste && !naming),
        (0, "", true),
        (ALL, "Select all", text),
    ];
    // Touche Menu : Windows donne (-1, -1).
    let (x, y) = if (x, y) == (-1, -1) { cursor() } else { (x, y) };
    // SAFETY: menu créé, montré puis détruit ici ; messages standard d'un champ EDIT.
    let chosen = unsafe {
        let menu = CreatePopupMenu();
        for (id, label, enabled) in rows {
            let kind = if id == 0 { MF_SEPARATOR } else { MF_STRING };
            let state = if enabled { MF_ENABLED } else { MF_GRAYED };
            AppendMenuW(menu, kind | state, id as usize, wide(tr(label)).as_ptr());
        }
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, x, y, 0, field, ptr::null()) as u32;
        DestroyMenu(menu);
        if matches!(chosen, WM_UNDO | WM_CUT | WM_COPY | WM_PASTE) {
            SendMessageW(field, chosen, 0, 0);
        }
        chosen
    };
    match chosen {
        GO => controller::command(Command::PasteAndGo),
        ALL => app.window.address.select_all(),
        _ => {}
    }
}

/// Bouton de fenêtre désigné par un code de test de clic non client.
fn caption_button(code: WPARAM) -> Option<Hit> {
    match code as u32 {
        HTMINBUTTON => Some(Hit::Minimize),
        HTMAXBUTTON => Some(Hit::Maximize),
        HTCLOSE => Some(Hit::Close),
        _ => None,
    }
}

unsafe extern "system" fn main_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Messages reçus dès CreateWindowEx, avant que l'application existe.
    match msg {
        WM_NCCALCSIZE if wparam != 0 => return nc_calc_size(hwnd, wparam, lparam),
        WM_ERASEBKGND => return 1,
        // L'application est déjà détachée quand la fenêtre se détruit.
        WM_DESTROY => log_debug!("wm_destroy"),
        WM_NCDESTROY => {
            accessibility::release(hwnd);
            log_info!("window_destroyed");
        }
        _ => {}
    }
    let handled = controller::app().and_then(|app| handle(&app, msg, wparam, lparam));
    // SAFETY: traitement par défaut avec les arguments reçus.
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) })
}

fn reveal(app: &App) {
    if app.window.reveal() {
        app.tabs.hush(false);
    }
}

/// Le temps passe : le modèle décide des pages à interroger.
fn tick(app: &App) {
    controller::dispatch(Event::Tick {
        tight: memory_load() >= TIGHT,
        // SAFETY: lecture de l'état d'une fenêtre vivante.
        away: unsafe { IsIconic(app.window.hwnd) } != 0,
        sounding: app.state.borrow().listened() && audio::sounding(),
    });
}

/// `None` : laisser Windows traiter le message.
fn handle(app: &App, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    let w = &app.window;
    let hwnd = w.hwnd;
    match msg {
        WM_APP_EVENTS => app.drain(),
        // Une page a pu ouvrir une fenêtre au dernier moment : sa fermeture relancera l'arrêt.
        WM_APP_FINISH if app.tabs.idle() => controller::finish(),
        WM_PAINT => paint(app),
        WM_APP_REVEAL => reveal(app),
        WM_APP_FRAME if w.animating.get() => {
            frame(app);
            // `WM_PAINT` passe après tous les messages de CEF : l'image arriverait en retard.
            // SAFETY: fenêtre vivante.
            unsafe { UpdateWindow(hwnd) };
            float::update(app);
            clock::drawn(hwnd);
        }
        WM_TIMER => match wparam {
            TIMER_TIP => {
                // SAFETY: minuterie à un coup.
                unsafe { KillTimer(hwnd, TIMER_TIP) };
                show_tip(app);
            }
            // Sans nouvelles de l'installateur, plus de scène à attendre : les deux temps d'un coup.
            TIMER_REVEAL => {
                if !w.reveal() {
                    w.reveal();
                }
                app.tabs.hush(false);
            }
            TIMER_GUESS => {
                // SAFETY: minuterie à un coup.
                unsafe { KillTimer(hwnd, TIMER_GUESS) };
                ask_guesses(app);
            }
            TIMER_TOAST => hide_toast(app),
            TIMER_DRAG => gestures::drag_scroll(app),
            TIMER_PEEK => gestures::peek(app),
            TIMER_TICK => tick(app),
            TIMER_SAVE => {
                // SAFETY: minuterie à un coup.
                unsafe { KillTimer(hwnd, TIMER_SAVE) };
                app.save_session();
            }
            // Cette minuterie-là revient seule.
            TIMER_SPARE if now() < w.quiet.get() => {}
            TIMER_SPARE => {
                // SAFETY: minuterie à un coup.
                unsafe { KillTimer(hwnd, TIMER_SPARE) };
                // Ces préparatifs feraient hoqueter l'encre de l'accueil. Le quitter ramène ici.
                let page = app.state.borrow().active().and_then(Tab::page);
                if page != Some(Page::Welcome) {
                    app.tabs.prepare(app);
                    float::prepare(app);
                    if !w.rehearsed.replace(true) {
                        rehearse(app);
                        fetch::start(app);
                    }
                }
            }
            TIMER_PAINT => {
                // SAFETY: minuterie à un coup.
                unsafe { KillTimer(hwnd, TIMER_PAINT) };
                app.tabs.painted();
            }
            TIMER_PANEL => {
                // SAFETY: minuterie à un coup.
                unsafe { KillTimer(hwnd, TIMER_PANEL) };
                app.tabs.panel_painted();
            }
            _ => return None,
        },
        WM_GETOBJECT => return accessibility::answer(hwnd, wparam, lparam),
        WM_NCHITTEST => return Some(nc_hit_test(app, wparam, lparam)),
        WM_NCMOUSEMOVE => {
            if !key_down(VK_LBUTTON) && w.view.borrow().pressed.is_some() {
                press(app, None);
            }
            hover(app, caption_button(wparam));
            track_leave(hwnd, TME_NONCLIENT);
            return None;
        }
        WM_NCMOUSELEAVE | WM_MOUSELEAVE => {
            // Entre la barre et les boutons de fenêtre, ce message arrive parfois après le
            // survol suivant : on relit la position au lieu de tout effacer.
            let mut at = POINT { x: 0, y: 0 };
            // SAFETY: structures valides.
            let over = unsafe {
                GetCursorPos(&mut at);
                let over = WindowFromPoint(at);
                ScreenToClient(hwnd, &mut at);
                over == float::under(app, (at.x, at.y))
            };
            let (x, y) = w.dip((at.x, at.y));
            let under = {
                let layout = w.layout.borrow();
                layout.caption(x, y).or_else(|| layout.hit(x, y))
            };
            hover(app, under.filter(|_| over));
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if caption_button(wparam).is_some() => {
            press(app, caption_button(wparam));
        }
        WM_NCLBUTTONUP if caption_button(wparam).is_some() => {
            let pressed = w.view.borrow().pressed;
            press(app, None);
            if pressed == caption_button(wparam) {
                activate(app, pressed, false);
            }
        }
        WM_NCRBUTTONUP if wparam as u32 == HTCAPTION => {
            hide_tip(app);
            open_system_menu(hwnd, point(lparam));
        }
        WM_MOUSEMOVE => mouse_move(app, point(lparam)),
        WM_LBUTTONDOWN => mouse_down(app, point(lparam), false),
        WM_LBUTTONDBLCLK => mouse_down(app, point(lparam), true),
        WM_LBUTTONUP => mouse_up(app, point(lparam)),
        WM_CAPTURECHANGED => {
            w.dragging.set(false);
            gestures::release(app);
            press(app, None);
        }
        WM_MBUTTONUP => match w.hit(point(lparam)) {
            Some(hit @ (Hit::Tab(_) | Hit::CloseTab(_) | Hit::Favorite(_))) => {
                let tab = hit.tab(&app.state.borrow());
                match (tab, hit) {
                    (Some(id), _) => controller::command(Command::CloseTab(id)),
                    (None, Hit::Favorite(index)) => open_favorite_in_new_tab(app, index),
                    _ => {}
                }
            }
            _ => {}
        },
        WM_RBUTTONUP => {
            let at = point(lparam);
            let (x, y) = w.dip(at);
            match w.hit(at) {
                Some(hit) => {
                    if let Some(command) = row_menu(hit) {
                        controller::command(command);
                    }
                }
                None if w.layout.borrow().sidebar.contains(x, y) => {
                    controller::command(Command::OpenListMenu);
                }
                _ => {}
            }
        }
        WM_MOUSEWHEEL => {
            let (x, y) = point(lparam);
            let mut at = POINT { x, y };
            // SAFETY: structure valide.
            unsafe { ScreenToClient(hwnd, &mut at) };
            wheel(app, (wparam >> 16) as i16, (at.x, at.y));
        }
        // Le champ d'adresse transmet aussi ce message : il garde son propre curseur.
        WM_SETCURSOR if lparam as u16 == HTCLIENT as u16 && wparam as HWND == hwnd => {
            let shape = match w.view.borrow().hover {
                _ if w.dragging.get() => IDC_SIZEWE,
                Some(Hit::ResizeSidebar) => IDC_SIZEWE,
                Some(Hit::Address) => IDC_IBEAM,
                _ => IDC_ARROW,
            };
            // SAFETY: curseurs système partagés.
            unsafe { SetCursor(LoadCursorW(ptr::null_mut(), shape)) };
            return Some(1);
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if !key_down_in_shell(app, wparam as u16, lparam & REPEAT != 0) {
                return None;
            }
        }
        // Alt ou F10 seul : sans barre de menus, Windows entre dans un mode invisible qui avale
        // la touche suivante.
        WM_SYSCOMMAND if wparam as u32 & 0xFFF0 == SC_KEYMENU && lparam == 0 => {}
        WM_SYSCOMMAND if wparam as u32 & 0xFFF0 == SC_KEYMENU && lparam == ' ' as LPARAM => {
            let top = w.layout.borrow().content.y;
            open_system_menu(hwnd, w.to_screen(layout::GAP, top));
        }
        WM_SYSCHAR => {
            // Un raccourci déjà traité ne doit pas émettre le bip des menus.
            if wparam != b' ' as WPARAM && shortcut(char_key(wparam), mods()).is_none() {
                return None;
            }
        }
        WM_CHAR => {
            // Taper ou coller (0x16, Ctrl+V) dans la coque commence une adresse, sauf si la
            // lettre s'adressait à une page qui n'est pas encore prête.
            let starts = wparam > 0x20 && wparam != 0x7F || wparam == 0x16;
            let focus = w.view.borrow().focus;
            let shell = !matches!(w.focus.get(), Focus::Page | Focus::Chat);
            if starts && shell && matches!(focus, None | Some(Hit::Address)) {
                begin_edit(app);
                // Quand la page occupe tout l'écran, la saisie ne s'ouvre pas.
                if w.view.borrow().editing {
                    // SAFETY: transmet le caractère au champ qui vient de prendre le focus.
                    unsafe { PostMessageW(w.address.hwnd, WM_CHAR, wparam, lparam) };
                }
            }
        }
        WM_COMMAND if lparam == w.address.hwnd as LPARAM => {
            if (wparam >> 16) as u32 == EN_CHANGE && !w.address.is_quiet() {
                update_suggestions(app);
                // Un souffle par frappe ; la page ne reçoit rien de ce qui est tapé.
                if let Some((tab, _)) = w.covered.get() {
                    app.tabs.patch(tab, "window.home?.gust()");
                }
            }
        }
        WM_CTLCOLOREDIT => {
            let (ink, _, under) = field_inks(app);
            // SAFETY: DC fourni par le contrôle ; DC_BRUSH est un objet système.
            unsafe {
                let hdc = wparam as HDC;
                SetTextColor(hdc, ink.colorref());
                SetBkColor(hdc, under.colorref());
                SetDCBrushColor(hdc, under.colorref());
                return Some(GetStockObject(DC_BRUSH) as LRESULT);
            }
        }
        WM_SETFOCUS => match w.focus.get() {
            Focus::Page => app.tabs.focus(),
            Focus::Chat => app.tabs.focus_panel(false),
            // SAFETY: contrôle vivant.
            Focus::Address => unsafe {
                SetFocus(w.address.hwnd);
            },
            // Retour d'un menu ou d'une autre application.
            Focus::Shell => {
                let focus = w.view.borrow().focus;
                if let Some(hit) = focus {
                    accessibility::focused(hwnd, Id::Zone(hit));
                }
            }
        },
        WM_ACTIVATE => {
            let active = wparam as u16 != WA_INACTIVE as u16;
            // Ses menus et ses questions ne rendent pas la fenêtre inactive.
            if active || !popup::belongs_to(lparam as HWND, hwnd) {
                set_active(app, active);
            }
            // Un autre programme peut l'activer malgré sa question, à qui revient le clavier.
            // SAFETY: lecture d'un état.
            if active && unsafe { IsWindowEnabled(hwnd) } == 0 {
                app.tabs.announce(app);
            }
            return None;
        }
        WM_NCACTIVATE => {
            // Toujours actif pour Windows : le fond d'une fenêtre inactive deviendrait opaque.
            // Les boutons grisés de la coque montrent l'inactivité.
            // SAFETY: -1 demande à Windows de ne pas redessiner de cadre classique.
            return Some(unsafe { DefWindowProcW(hwnd, WM_NCACTIVATE, 1, -1) });
        }
        WM_SIZE => {
            // Le modèle le sait tout de suite : une réponse en route ne décharge pas la page revenue.
            if app.tabs.minimized(wparam as u32 == SIZE_MINIMIZED) {
                tick(app);
            }
            if wparam as u32 != SIZE_MINIMIZED {
                // En vol plané, la page affichée a pu partir pendant que la fenêtre était réduite.
                let gone = |t: &&Tab| t.life == Life::Parked;
                let gone = app.state.borrow().active().filter(gone).map(|t| t.id);
                if let Some(tab) = gone {
                    controller::command(Command::Activate(tab));
                }
                w.view.borrow_mut().maximized = wparam as u32 == SIZE_MAXIMIZED;
                hide_tip(app);
                hide_toast(app);
                relayout(app);
                follow_command_bar(app);
                follow_login(app);
                w.invalidate_all();
                // SAFETY: dessine sans attendre la fin du redimensionnement.
                unsafe { UpdateWindow(hwnd) };
            }
        }
        WM_MOVE => {
            app.tabs.window_moved();
            float::follow(app);
            hide_tip(app);
            hide_toast(app);
            follow_command_bar(app);
            follow_login(app);
        }
        WM_GETMINMAXINFO => {
            let (_, work) = monitor_rects(hwnd);
            let scale = w.scale.get();
            // SAFETY: `lparam` désigne un MINMAXINFO.
            let info = unsafe { &mut *(lparam as *mut MINMAXINFO) };
            info.ptMinTrackSize.x = ((MIN_WINDOW.0 * scale) as i32).min(work.right - work.left);
            info.ptMinTrackSize.y = ((MIN_WINDOW.1 * scale) as i32).min(work.bottom - work.top);
        }
        WM_DPICHANGED => {
            let dpi = wparam as u16;
            log_debug!("dpi_changed", dpi = dpi);
            w.scale.set(f32::from(dpi) / 96.0);
            w.address.set_scale(w.scale.get());
            set_icons(hwnd, &w.gfx, w.scale.get());
            // Une surface garde l'échelle de son ouverture : la barre de commande se rouvre à la nouvelle.
            close_suggestions(app);
            // SAFETY: `lparam` désigne le rectangle conseillé par Windows.
            move_window(hwnd, unsafe { *(lparam as *const RECT) });
            relayout(app);
            if w.view.borrow().editing {
                show_command_bar(app, Keep::First);
            }
            w.invalidate_all();
        }
        WM_SETTINGCHANGE => {
            if set_high_contrast(contrast_theme()) {
                set_flight(app, w.glide.get());
                restyle_popups(app);
                w.invalidate_all();
            }
            w.view.borrow_mut().motion = !w.glide.get() && animations_enabled();
            controller::dispatch(Event::SystemTheme {
                dark: system_dark(),
            });
            return None;
        }
        WM_CLOSE => {
            log_info!("wm_close", action = "request_close");
            controller::command(Command::Quit);
        }
        _ => return None,
    }
    Some(0)
}

/// Titre de la fenêtre, dans la barre des tâches et Alt+Tab.
pub fn window_title(state: &State) -> String {
    let aero = match state.private {
        true => fill("AERO ({})", &[tr("Private browsing")]),
        false => "AERO".to_string(),
    };
    match state.active() {
        Some(tab) if !tab.title.is_empty() => format!("{} — {aero}", tab.name()),
        _ => aero,
    }
}

/// Le site est protégé, et ce qui a été retiré de la page si le bloqueur est allumé. Rien si tout est
/// éteint partout.
fn protection(app: &App, tab: &Tab) -> Option<(bool, Option<u32>)> {
    let (rules, cookies) = (
        app.state.borrow().rules(),
        app.state.borrow().options.cookies,
    );
    let browser = app.tabs.live(tab.id);
    let stopped = browser.map_or(0, |b| guard::count(&b));
    (rules.ads || cookies).then(|| (!rules.spares(tab.shown_url()), rules.ads.then_some(stopped)))
}

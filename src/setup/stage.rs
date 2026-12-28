//! Fenêtre de l'installateur : la carte, ses textes et ses commandes, dans la marée (`show`).
//!
//! Deux fenêtres. Celle de la carte ne dessine rien : elle porte de vrais boutons Windows,
//! invisibles, qui apportent le clavier et les lecteurs d'écran. Une autre, posée devant elle sur
//! tout l'écran et traversée par les clics, dessine la carte et l'encre qui y coule. À la fin, la
//! carte s'envole et devient la vraie fenêtre d'AERO.

use std::cell::RefCell;
use std::io::{self, ErrorKind};
use std::process::{Child, Command};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1Effect};
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWM_TIMING_INFO, DWMWA_CLOAKED, DwmGetCompositionTimingInfo, DwmGetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Performance::QueryPerformanceFrequency;
use windows_sys::Win32::System::Threading::{
    CreateMutexW, GetCurrentThread, OpenProcess, PROCESS_SYNCHRONIZE, SetThreadPriority,
    THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_HIGHEST, WaitForSingleObject,
};
use windows_sys::Win32::UI::Controls::BST_CHECKED;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_TAB};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::install;
use super::pack::Pack;
use super::show::{self, Cue, LANDED, MARGIN, OPENED, Pad, RADIUS, Shore, Show};
use super::sound::Sound;
use super::tide::{self, Mirror, View};
use super::{Gauge, Tempo, say};
use crate::app::state::{self, Event, State};
use crate::navigation::Page;
use crate::pages::welcome;
use crate::ui::anim::{Anim, MICRO};
use crate::ui::icons::Icon;
use crate::ui::layout::{self, Input, Rect};
use crate::ui::render::{Align, Canvas, Font, Gfx, IconStyle};
use crate::ui::theme::{CLOSE, Rgba, rgb};
use crate::window::clock;
use crate::window::screen::Screen;
use crate::window::util::{
    animations_enabled, client_size, cursor, french, monitor_rects, now, scale_of, wide,
};
use crate::window::win32::{self, WM_APP_FRAME, WM_APP_REVEAL};

/// Carte, en DIP.
const CARD: Rect = Rect::new(0.0, 0.0, 880.0, 560.0);
const INSET: f32 = 48.0;
/// Hauteur des commandes, posées sur cette ligne.
const BUTTON: f32 = 40.0;
const LINE: f32 = CARD.h - 44.0 - BUTTON;

const WHITE: Rgba = rgb(0xFFFFFF);
const INK: Rgba = rgb(0x1A1E24);
const QUIET: Rgba = rgb(0x4A525E);
const SIGNAL: Rgba = rgb(0x2E63E7);

const TITLE: Font = Font::new(28.0, 600).tracked(-22);
const BODY: Font = Font::new(16.0, 400);
const LABEL: Font = Font::new(14.0, 600);
const DOING: Font = Font::new(15.0, 600);
const FIGURE: Font = Font::new(104.0, 600).tracked(-34);
const PERCENT: Font = Font::new(52.0, 600);
/// Place d'une ligne de texte.
const COLUMN: f32 = 640.0;

/// Les textes arrivent quand la vague s'est retirée, en secondes d'ouverture, l'un après l'autre.
const SPEAK: f32 = 1.25;
const NEXT: f32 = 0.09;
const ARRIVE: f32 = 0.55;
/// Apparition sans film, et effacement, en ms.
const APPEAR: f32 = 350.0;
const FADE: f32 = 200.0;
/// Encre qui s'en va avec AERO, en ms.
const DRAIN: f32 = 1800.0;
/// Le temps que le voile soit à l'écran, avec la photo du Bureau, en ms.
const COVERED: f64 = 60.0;
/// Le temps qu'AERO, qui vient de paraître dessous, s'ouvre et se peigne.
const PAINTED: f64 = 450.0;
/// Ce que coûte une image des autres scènes, comparée à celles de l'ouverture : mesuré.
const LIGHTER: f32 = 0.6;
/// Et ce que coûte l'envol, au plus fort.
const HEAVIER: f32 = 1.3;
/// L'accueil, peint, n'attend que quelques images de Windows.
const COMPOSED: f64 = 60.0;
/// Redevenu visible aux captures, le voile fait sauter une image à Windows : le temps qu'elle passe avant l'envol.
const CALM: f64 = 180.0;
/// Sans nouvelles d'AERO, l'installateur s'efface.
const PATIENCE: f64 = 12_000.0;
/// Sans progrès, la légende le dit.
const SLOW: f64 = 8_000.0;

/// Bouton enfoncé, d'après `BM_GETSTATE` (absent de windows-sys).
const BST_PUSHED: u32 = 4;

const MAIN: i32 = IDOK;
const SHUT: i32 = IDCANCEL;
const OTHER: i32 = 100;
const TICK: i32 = 101;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Job {
    Install,
    /// Identifiant de l'AERO qui se ferme.
    Update(u32),
    Remove,
}

#[derive(Clone, Debug, PartialEq)]
enum Scene {
    Offer,
    /// AERO est ouvert.
    Busy,
    Working,
    Opening,
    Failed(String),
    Ask,
    Removed,
}

/// Une commande : son texte, et sa place quand elle est montrée.
#[derive(Clone, Debug, Default, PartialEq)]
struct Order {
    label: &'static str,
    place: Option<Rect>,
}

/// Légende et commandes d'une scène.
#[derive(Clone, Debug, Default, PartialEq)]
struct Face {
    title: String,
    /// Le nom dessiné tient lieu de titre.
    name: bool,
    body: String,
    main: Order,
    other: Order,
    tick: Order,
    /// Le pourcentage est montré.
    figure: bool,
    /// La fenêtre peut se fermer.
    shuts: bool,
}

struct Control {
    id: i32,
    hwnd: HWND,
    glow: Anim,
}

/// AERO paraît sous le voile pendant que rien ne bouge ; ensuite seulement, la scène se joue, et
/// Windows n'a plus rien d'autre à faire.
struct Arrival {
    aero: HWND,
    pid: u32,
    /// C'est l'accueil qui attend, dont la page est connue d'avance.
    welcome: bool,
    /// Il s'est peint d'avance, sous son propre voile.
    early: bool,
    step: Step,
}

/// Chaque étape garde l'instant où elle a commencé.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    /// Le Bureau est regardé, sans l'installateur.
    Desk,
    /// Sa photo cache la place d'AERO.
    Covered(f64),
    /// AERO a reçu l'ordre de paraître dessous, puis il a paru.
    Asked(f64),
    Seen(f64),
    /// L'écran est regardé à nouveau : AERO y est en place.
    Aero,
    Film(f64),
}

/// L'installateur est absent des captures : à cet instant, l'écran est regardé.
struct Watch {
    at: f64,
    /// Sans miroir, une capture ordinaire se fait sur un autre fil.
    image: Option<Receiver<Option<View>>>,
}

/// Textes d'une scène, gardés pour arriver en se précisant, et ceux qu'ils remplacent.
#[derive(Default)]
struct Speech {
    title: String,
    body: String,
    lines: Vec<ID2D1Effect>,
    before: Vec<ID2D1Effect>,
}

struct Stage {
    /// La carte : elle a le clavier et la souris.
    hwnd: HWND,
    /// Ce qu'on voit, sur tout l'écran.
    veil: HWND,
    gfx: Gfx,
    screen: Screen,
    show: Show,
    image: ID2D1Bitmap,
    tempo: Tempo,
    /// Une image de l'ouverture, la scène la plus chère, en ms.
    cost: f32,
    /// Écran de la carte, en pixels.
    area: RECT,
    scale: f32,
    job: Job,
    scene: Scene,
    face: Face,
    speech: Speech,
    changed: f64,
    controls: [Control; 4],
    /// La touche Tab a servi : le contrôle qui a le clavier est entouré.
    keyboard: bool,
    pressed: Option<i32>,
    /// Faux si Windows réduit les animations, ou si la carte graphique ne suit pas.
    motion: bool,
    sound: Option<Sound>,
    /// Le son a été demandé à cet instant.
    cued: f64,
    /// Instant zéro du film d'ouverture, tenu par le son, ou de l'apparition.
    born: f64,
    film: bool,
    last: f64,
    /// Images de la scène, et la plus longue, en ms : mesures d'un essai.
    pace: (u32, f64),
    /// Retard de cette image sur la précédente, au-delà de ce que l'œil pardonne, en ms.
    lag: f64,
    /// L'encre est à refaire, quand elle ne bouge pas d'elle-même.
    stale: bool,
    /// Place de la carte à l'image d'avant.
    card: Rect,
    gauge: Gauge,
    real: Arc<AtomicU32>,
    /// Dernier progrès : sa valeur et son instant.
    moved: (f32, f64),
    outcome: Option<Receiver<io::Result<Option<(Child, f64)>>>>,
    ink: Anim,
    launched: Option<(Child, f64)>,
    arrival: Option<Arrival>,
    watching: Option<Watch>,
    /// Gardé d'un regard à l'autre : Windows met parfois 30 ms à le reprendre.
    mirror: Option<Mirror>,
    leaving: Option<f64>,
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
}

/// Absent pendant qu'une image se dessine : un message reçu à ce moment suit son cours ordinaire.
fn with<T>(act: impl FnOnce(&mut Stage) -> T) -> Option<T> {
    STAGE.with(|stage| stage.try_borrow_mut().ok()?.as_mut().map(act))
}

fn native(hwnd: HWND) -> windows::Win32::Foundation::HWND {
    windows::Win32::Foundation::HWND(hwnd)
}

/// Remplace AERO par la version que porte ce programme.
fn deploy(closing: Option<u32>, desktop: bool, each: impl Fn(f32)) -> io::Result<()> {
    if let Some(pid) = closing {
        // SAFETY: poignée fermée après l'attente ; nulle si le programme est déjà parti.
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !process.is_null() {
                WaitForSingleObject(process, 30_000);
                CloseHandle(process);
            }
        }
    }
    if !install::wait_until_free(if closing.is_some() { 30 } else { 0 }) {
        return Err(ErrorKind::ResourceBusy.into());
    }
    let pack = Pack::open(&std::env::current_exe()?)?.ok_or(ErrorKind::InvalidData)?;
    install::install(pack, desktop, each)
}

/// Ouvre AERO, caché derrière la carte. Windows examine d'abord ce programme tout neuf : jamais sur le fil
/// qui dessine.
fn launch() -> io::Result<(Child, f64)> {
    let mut aero = Command::new(install::exe());
    aero.arg(win32::CURTAIN).current_dir(install::folder());
    Ok((aero.spawn()?, now()))
}

/// Mise à jour sans fenêtre, quand AERO vient de se fermer.
pub fn update(pid: u32) -> io::Result<()> {
    let Some(_only) = Only::one() else {
        return Err(ErrorKind::ResourceBusy.into());
    };
    begin_com();
    deploy(Some(pid), false, |_| {})
}

fn begin_com() {
    // SAFETY: un appartement par thread, gardé jusqu'à la fin du thread.
    unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
}

/// Un seul installateur à la fois.
struct Only(windows_sys::Win32::Foundation::HANDLE);

impl Only {
    fn one() -> Option<Self> {
        let name = wide(r"Local\AERO.Setup");
        // SAFETY: nom terminé par zéro ; l'erreur est lue juste après l'appel.
        let (mutex, error) = unsafe {
            let mutex = CreateMutexW(ptr::null(), 0, name.as_ptr());
            (mutex, windows_sys::Win32::Foundation::GetLastError())
        };
        let only = Self(mutex);
        (error != windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS).then_some(only)
    }
}

impl Drop for Only {
    fn drop(&mut self) {
        // SAFETY: poignée de cette structure, fermée une fois.
        unsafe { CloseHandle(self.0) };
    }
}

/// Raison d'un échec, et ce qu'il faut faire.
fn reason(error: &io::Error) -> String {
    match error.kind() {
        ErrorKind::StorageFull => say(
            "There is not enough free space on this disk.",
            "Il n’y a pas assez d’espace libre sur ce disque.",
        )
        .into(),
        ErrorKind::InvalidData | ErrorKind::UnexpectedEof => say(
            "This file is damaged. Download the installer again.",
            "Ce fichier est endommagé. Téléchargez à nouveau l’installateur.",
        )
        .into(),
        ErrorKind::PermissionDenied => say(
            "Windows would not let the files be written. Restart the PC, then try again.",
            "Windows a refusé l’écriture des fichiers. Redémarrez le PC, puis réessayez.",
        )
        .into(),
        _ => error.to_string(),
    }
}

pub fn open(job: Job) -> Result<(), &'static str> {
    let Some(_only) = Only::one() else {
        let class = wide(win32::INSTALLER);
        // SAFETY: simple recherche ; une fenêtre absente est sans effet.
        unsafe { SetForegroundWindow(FindWindowW(class.as_ptr(), ptr::null())) };
        return Ok(());
    };
    begin_com();
    // SAFETY: ne change que ce fil : l'image passe avant les fichiers et avant Chromium.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    let hwnd = create_window(None)?;
    let veil = create_window(Some(hwnd))?;
    let stage = Stage::new(hwnd, veil, job).map_err(|error| {
        show::log(&format!("ouverture : {error}"));
        say(
            "The graphics card did not respond.",
            "La carte graphique ne répond pas.",
        )
    })?;
    STAGE.set(Some(stage));
    with(|s| {
        s.set(match job {
            Job::Install => Scene::Offer,
            Job::Remove => Scene::Ask,
            Job::Update(_) => Scene::Working,
        });
        if let Job::Update(pid) = job {
            s.work(Some(pid));
        }
        s.prepare();
        s.frame();
    });
    // SAFETY: fenêtres vivantes, boucle de messages de ce thread.
    unsafe {
        ShowWindow(hwnd, SW_SHOWNORMAL);
        ShowWindow(veil, SW_SHOWNOACTIVATE);
        SetForegroundWindow(hwnd);
        with(Stage::begin);
        clock::start(hwnd);
        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && msg.wParam == WPARAM::from(VK_TAB) {
                with(|s| s.keyboard = true);
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    clock::stop(hwnd);
    STAGE.set(None);
    Ok(())
}

/// La fenêtre de la carte, ou celle qui dessine, devant elle et tout le reste de son écran.
fn create_window(card: Option<HWND>) -> Result<HWND, &'static str> {
    let (class, title) = (
        wide(win32::INSTALLER),
        wide(say("AERO Setup", "Installation d’AERO")),
    );
    let veil = "AeroSetupVeil";
    let shape = |name: &[u16], act: WNDPROC| WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: act,
        lpszClassName: name.as_ptr(),
        // SAFETY: structure de nombres et de pointeurs, valide à zéro.
        ..unsafe { std::mem::zeroed() }
    };
    let name = if card.is_some() { wide(veil) } else { class };
    let (style, extended) = match card {
        // Les clics la traversent, elle n'est ni dans la barre des tâches ni activée.
        Some(_) => (
            WS_POPUP,
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        ),
        None => (WS_POPUP | WS_SYSMENU | WS_CLIPCHILDREN, WS_EX_APPWINDOW),
    };
    // SAFETY: chaînes terminées par zéro, procédures de la bonne signature.
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        let act: WNDPROC = if card.is_some() {
            Some(DefWindowProcW)
        } else {
            Some(procedure)
        };
        RegisterClassExW(&WNDCLASSEXW {
            hInstance: instance,
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            ..shape(&name, act)
        });
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | extended,
            name.as_ptr(),
            title.as_ptr(),
            style,
            0,
            0,
            0,
            0,
            card.unwrap_or_default(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        if card.is_some() && !hwnd.is_null() {
            // Aussi grande que l'écran, elle n'est pas pour autant une application en plein écran :
            // la barre des tâches reste où elle est.
            let calm = wide("NonRudeHWND");
            SetPropW(hwnd, calm.as_ptr(), 1 as _);
        }
        (!hwnd.is_null()).then_some(hwnd).ok_or_else(|| {
            say(
                "The window could not open.",
                "La fenêtre n’a pas pu s’ouvrir.",
            )
        })
    }
}

impl Control {
    fn new(parent: HWND, id: i32) -> Self {
        let class = wide("BUTTON");
        let style = WS_CHILD
            | WS_TABSTOP
            | match id {
                MAIN => BS_DEFPUSHBUTTON as u32,
                TICK => BS_AUTOCHECKBOX as u32,
                _ => BS_PUSHBUTTON as u32,
            };
        // SAFETY: classe de Windows, parent vivant ; l'identifiant tient lieu de menu.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                style,
                0,
                0,
                0,
                0,
                parent,
                id as usize as HMENU,
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            )
        };
        Self {
            id,
            hwnd,
            glow: Anim::fixed(0.0),
        }
    }

    fn has(&self, state: u32, message: u32) -> bool {
        // SAFETY: lecture de l'état d'un bouton vivant.
        unsafe { SendMessageW(self.hwnd, message, 0, 0) as u32 & state != 0 }
    }

    /// Texte et place, en pixels de la fenêtre ; sans place, le bouton disparaît.
    fn put(&self, command: &Order, scale: f32) {
        let label = wide(command.label);
        // SAFETY: bouton vivant, texte terminé par zéro.
        unsafe {
            let Some(r) = command.place else {
                ShowWindow(self.hwnd, SW_HIDE);
                return;
            };
            SetWindowTextW(self.hwnd, label.as_ptr());
            let px = |v: f32| (v * scale).round() as i32;
            let (x, y) = (px(r.x), px(r.y));
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            SetWindowPos(self.hwnd, ptr::null_mut(), x, y, px(r.w), px(r.h), flags);
        }
    }
}

impl Stage {
    fn new(hwnd: HWND, veil: HWND, job: Job) -> windows::core::Result<Self> {
        let gfx = Gfx::new()?;
        let (area, work) = monitor_rects(hwnd);
        let room = (
            (work.right - work.left) as f32,
            (work.bottom - work.top) as f32,
        );
        // Sur un petit écran, la carte entière reste visible.
        let fit = (room.0 / (CARD.w + INSET)).min(room.1 / (CARD.h + INSET));
        let scale = scale_of(hwnd).min(fit);
        let [w, h] = [CARD.w, CARD.h].map(|v| (v * scale).round() as i32);
        let x = work.left + (work.right - work.left - w) / 2;
        let y = work.top + (work.bottom - work.top - h) / 2;
        let size = (area.right - area.left, area.bottom - area.top);
        // SAFETY: fenêtres vivantes, encore cachées.
        unsafe {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(hwnd, ptr::null_mut(), x, y, w, h, flags);
            SetWindowPos(
                veil,
                ptr::null_mut(),
                area.left,
                area.top,
                size.0,
                size.1,
                flags,
            );
        }
        win32::set_icons(hwnd, &gfx, scale);
        let size = (size.0 as u32, size.1 as u32);
        let screen = Screen::new(&gfx, native(veil), size, true)?;
        let device = screen.device().clone();
        let dip = (size.0 as f32 / scale, size.1 as f32 / scale);
        let card = place(&area, scale, hwnd);
        let (show, cost, quick) = Show::new(&device, dip, size)?.rehearsed(&device, card)?;
        let motion = quick && animations_enabled();
        let time = now();
        Ok(Self {
            hwnd,
            veil,
            image: screen.bitmap(show.picture())?,
            tempo: Tempo::new(refresh(), cost),
            cost,
            gfx,
            screen,
            show,
            area,
            scale,
            job,
            scene: Scene::Offer,
            face: Face::default(),
            speech: Speech::default(),
            changed: time,
            controls: [TICK, MAIN, OTHER, SHUT].map(|id| Control::new(hwnd, id)),
            keyboard: false,
            pressed: None,
            motion,
            sound: None,
            cued: time,
            born: time,
            film: motion && job == Job::Install,
            last: time,
            pace: (0, 0.0),
            lag: 0.0,
            stale: true,
            card,
            gauge: Gauge::default(),
            real: Arc::default(),
            moved: (0.0, time),
            outcome: None,
            ink: Anim::fixed(1.0),
            launched: None,
            arrival: None,
            watching: None,
            mirror: None,
            leaving: None,
        })
    }

    /// Le flou des textes et leurs grands chiffres se préparent au premier usage : autant que ce soit
    /// ici, avant que la fenêtre paraisse, et non au milieu du film.
    fn warm(&mut self) {
        let face = self.compose();
        let size = (
            self.area.right - self.area.left,
            self.area.bottom - self.area.top,
        );
        let whole = RECT {
            left: 0,
            top: 0,
            right: size.0,
            bottom: size.1,
        };
        let size = (size.0 as u32, size.1 as u32);
        let Ok(line) = self
            .screen
            .mist(&self.gfx, self.scale, |c| line(c, &face, 0))
        else {
            return;
        };
        let _ = self
            .screen
            .paint(&self.gfx, size, native_rect(&whole), self.scale, |c, _| {
                c.mist(&line, 5.0, 1.0);
                let r = Rect::new(0.0, 0.0, 900.0, 104.0);
                c.text("0123456789", FIGURE, r, INK, Align::Left);
                c.text("%", PERCENT, r, INK, Align::Left);
                // Rien de tout cela ne doit paraître.
                c.clear();
            });
    }

    /// Avant que la fenêtre paraisse : sans film, l'encre est déjà là.
    fn prepare(&mut self) {
        if self.motion {
            self.warm();
        }
        if !self.film {
            // Sans mouvement, `draw` s'en charge.
            if self.motion {
                self.settle();
            }
            let _ = self.screen.pose(0.0, 0.0);
        }
    }

    /// La fenêtre vient de paraître : l'écran est regardé, puis le son part, une seule fois.
    fn begin(&mut self) {
        if self.film {
            self.raise(true);
            let device = self.screen.device();
            let desk = Mirror::new(device, native_rect(&self.area)).and_then(|mut mirror| {
                // La première image de Windows est vide : la suivante arrive aussitôt.
                (0..4).find_map(|_| mirror.look(device, 25).ok().flatten())
            });
            if let Some(desk) = desk.or_else(|| glimpse(device, self.area)) {
                self.show.watch(desk);
            }
            self.sound = Sound::play();
        }
        self.born = now();
        (self.cued, self.last) = (self.born, self.born);
        self.pace = (0, 0.0);
        if !self.film {
            self.changed = self.born;
        }
    }

    /// Refait ce que gardait la carte graphique : autre écran, ou carte réinitialisée.
    fn renew(&mut self) -> windows::core::Result<()> {
        self.area = monitor_rects(self.hwnd).0;
        let (x, y) = (self.area.left, self.area.top);
        let size = (self.area.right - x, self.area.bottom - y);
        // SAFETY: fenêtre vivante.
        unsafe {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(self.veil, ptr::null_mut(), x, y, size.0, size.1, flags);
        }
        let size = (size.0 as u32, size.1 as u32);
        let dip = (size.0 as f32 / self.scale, size.1 as f32 / self.scale);
        // Une seule image par fenêtre : l'ancienne part avant la nouvelle.
        self.screen.release();
        self.screen = Screen::new(&self.gfx, native(self.veil), size, true)?;
        self.show = self.show.again(self.screen.device(), dip, size)?;
        self.image = self.screen.bitmap(self.show.picture())?;
        self.speech = Speech::default();
        self.stale = true;
        Ok(())
    }

    /// Devant tout, barre des tâches comprise, le temps que la vague passe ; sinon juste devant la
    /// carte, et derrière le programme dont on se sert.
    fn raise(&self, up: bool) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: fenêtres vivantes ; Windows garde le voile devant la carte, qui le possède.
        unsafe {
            let level = if up { HWND_TOPMOST } else { HWND_NOTOPMOST };
            SetWindowPos(self.veil, level, 0, 0, 0, 0, flags);
            let front = GetForegroundWindow();
            if !up && !front.is_null() && front != self.hwnd {
                SetWindowPos(self.veil, front, 0, 0, 0, 0, flags);
            }
        }
    }

    /// Demande à regarder l'écran sans l'installateur. Faux si ce Windows ne sait pas faire.
    fn look(&mut self, time: f64) -> bool {
        // SAFETY: fenêtre de ce programme.
        let hidden = unsafe { SetWindowDisplayAffinity(self.veil, WDA_EXCLUDEFROMCAPTURE) } != 0;
        // Trois images : Windows compose la suivante sans elle.
        if hidden && self.mirror.is_none() {
            self.mirror = Mirror::new(self.screen.device(), native_rect(&self.area));
        }
        self.watching = hidden.then_some(Watch {
            at: time + 60.0,
            image: None,
        });
        hidden
    }

    fn ms(&self, duration: f32) -> f32 {
        if self.motion { duration } else { 0.0 }
    }

    fn ticked(&self) -> bool {
        self.controls[0].has(BST_CHECKED, BM_GETCHECK)
    }

    // --- Scènes ------------------------------------------------------------------------------

    fn set(&mut self, scene: Scene) {
        if scene == Scene::Offer {
            // SAFETY: bouton vivant.
            unsafe { SendMessageW(self.controls[0].hwnd, BM_SETCHECK, BST_CHECKED as WPARAM, 0) };
        }
        self.scene = scene;
        self.changed = now();
        self.moved = (0.0, self.changed);
        self.stale = true;
        self.speech.before = std::mem::take(&mut self.speech.lines);
        self.refresh();
    }

    /// Accorde la légende et les boutons à la scène, quand l'ouverture les laisse parler.
    fn refresh(&mut self) {
        if self.said(now()) < 0.0 {
            return;
        }
        let face = self.compose();
        if face == self.face {
            return;
        }
        let shut = Order {
            label: say("Close", "Fermer"),
            place: face.shuts.then_some(CORNER),
        };
        for (control, command) in
            (self.controls.iter()).zip([&face.tick, &face.main, &face.other, &shut])
        {
            control.put(command, self.scale);
        }
        // Ce que lit un lecteur d'écran : la légende est dessinée, pas écrite.
        let title = wide(&format!(
            "{}: {} {}",
            say("AERO Setup", "Installation d’AERO"),
            face.title,
            face.body
        ));
        // SAFETY: fenêtre vivante, texte terminé par zéro.
        unsafe { SetWindowTextW(self.hwnd, title.as_ptr()) };
        if face.main.place.is_some() && self.face.main != face.main {
            // SAFETY: le clavier revient au bouton principal.
            unsafe { SetFocus(self.controls[1].hwnd) };
        }
        self.face = face;
    }

    fn compose(&self) -> Face {
        let doing = match self.job {
            Job::Install => say("Installing AERO", "Installation d’AERO"),
            Job::Update(_) => say("Updating AERO", "Mise à jour d’AERO"),
            Job::Remove => say("Removing AERO", "Suppression d’AERO"),
        };
        let missed = match self.job {
            Job::Install => say("AERO was not installed", "AERO n’a pas été installé"),
            Job::Update(_) => say("AERO was not updated", "AERO n’a pas été mis à jour"),
            Job::Remove => say("AERO was not removed", "AERO n’a pas été supprimé"),
        };
        let slow = now() - self.moved.1 > SLOW;
        let erase = say("Also erase my data", "Effacer aussi mes données");
        let ask = [say("Remove", "Supprimer"), say("Cancel", "Annuler"), erase];
        let close = say("Close", "Fermer");
        let (title, body, [main, other, tick]) = match &self.scene {
            Scene::Offer => (
                say("This is AERO", "Voici AERO"),
                say(
                    "A fast, calm browser for Windows.",
                    "Un navigateur rapide et calme pour Windows.",
                ),
                [
                    say("Install", "Installer"),
                    "",
                    say("Desktop shortcut", "Raccourci sur le Bureau"),
                ],
            ),
            Scene::Busy => (
                say("AERO is open", "AERO est ouvert"),
                say("Close it to carry on.", "Fermez-le pour continuer."),
                [say("Close AERO", "Fermer AERO"), "", ""],
            ),
            Scene::Working if slow => (
                doing,
                say(
                    "This is taking longer than usual.",
                    "C’est plus long que d’habitude.",
                ),
                [""; 3],
            ),
            Scene::Working => (doing, "", [""; 3]),
            Scene::Opening => (say("Opening AERO", "Ouverture d’AERO"), "", [""; 3]),
            Scene::Failed(why) => (
                missed,
                why.as_str(),
                [say("Try again", "Réessayer"), "", ""],
            ),
            Scene::Ask => (
                say("Remove AERO?", "Supprimer AERO\u{A0}?"),
                if self.ticked() {
                    say(
                        "Favourites, history and passwords are erased for good.",
                        "Favoris, historique et mots de passe seront effacés définitivement.",
                    )
                } else {
                    say(
                        "Favourites, history and passwords stay on this PC.",
                        "Favoris, historique et mots de passe restent sur ce PC.",
                    )
                },
                ask,
            ),
            Scene::Removed => (
                say("AERO is removed", "AERO est supprimé"),
                if self.ticked() {
                    say("Nothing is left on this PC.", "Il ne reste rien sur ce PC.")
                } else {
                    say(
                        "Favourites, history and passwords are still on this PC.",
                        "Favoris, historique et mots de passe sont encore sur ce PC.",
                    )
                },
                [close, "", ""],
            ),
        };
        // De droite à gauche : le bouton principal, l'autre, la case.
        let mut right = CARD.w - INSET;
        let mut place = |label: &'static str, extra: f32, gap: f32| {
            let place = (!label.is_empty()).then(|| {
                let w = (self.gfx.measure(label, LABEL) + extra).ceil();
                right -= w;
                let r = Rect::new(right, LINE, w, BUTTON);
                right -= gap;
                r
            });
            Order { label, place }
        };
        Face {
            title: title.to_string(),
            name: self.scene == Scene::Offer,
            body: body.to_string(),
            main: place(main, 44.0, 12.0),
            other: place(other, 28.0, 16.0),
            tick: place(tick, 28.0, 0.0),
            figure: self.works() && self.job != Job::Remove,
            // L'échange des dossiers ne doit pas être coupé en deux.
            shuts: !self.works(),
        }
    }

    /// Des fichiers s'écrivent, ou AERO démarre.
    fn works(&self) -> bool {
        matches!(self.scene, Scene::Working | Scene::Opening)
    }

    fn press(&mut self, id: i32) {
        match (id, &self.scene) {
            (SHUT | OTHER, _) if !self.works() => self.leave(),
            (TICK, _) => self.refresh(),
            (MAIN, Scene::Removed) => self.leave(),
            (MAIN, Scene::Busy) => {
                for (hwnd, _) in windows_of(None) {
                    // SAFETY: fenêtre d'AERO ; il demande lui-même confirmation s'il le faut.
                    unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
                }
                self.set(Scene::Working);
                self.work(Some(0));
            }
            (MAIN, Scene::Offer | Scene::Failed(_) | Scene::Ask) => {
                self.set(Scene::Working);
                self.work(None);
            }
            _ => {}
        }
    }

    /// Lance le travail sur son propre thread. `closing` : AERO est en train de se fermer.
    fn work(&mut self, closing: Option<u32>) {
        let (done, outcome) = channel();
        self.outcome = Some(outcome);
        self.gauge = Gauge::default();
        self.real.store(0, Ordering::Relaxed);
        let (real, job, ticked) = (Arc::clone(&self.real), self.job, self.ticked());
        if job == Job::Remove {
            // L'encre s'en va avec lui.
            self.ink.retarget(0.0, now(), DRAIN);
        }
        thread::spawn(move || {
            begin_com();
            // SAFETY: ne change que ce fil : l'image passe avant les fichiers.
            unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
            let result = if job == Job::Remove {
                match install::wait_until_free(if closing.is_some() { 30 } else { 0 }) {
                    true => install::remove(ticked).map(|()| None),
                    false => Err(ErrorKind::ResourceBusy.into()),
                }
            } else {
                deploy(closing, ticked && job == Job::Install, |part| {
                    real.store(part.to_bits(), Ordering::Relaxed);
                })
                .and_then(|()| launch().map(Some))
            };
            let _ = done.send(result);
        });
    }

    fn finish(&mut self, result: io::Result<Option<(Child, f64)>>) {
        match result {
            Ok(None) => return self.set(Scene::Removed),
            Ok(launched) => {
                self.real.store(1.0_f32.to_bits(), Ordering::Relaxed);
                self.launched = launched;
                return;
            }
            Err(error) if error.kind() == ErrorKind::ResourceBusy => self.set(Scene::Busy),
            Err(error) => self.set(Scene::Failed(reason(&error))),
        }
        self.ink.retarget(1.0, now(), FADE);
    }

    fn leave(&mut self) {
        // Une mise à jour manquée laisse l'AERO d'avant : il se rouvre.
        if matches!(
            (self.job, &self.scene),
            (Job::Update(_), Scene::Failed(_) | Scene::Busy)
        ) {
            let _ = Command::new(install::exe()).spawn();
        }
        self.leaving.get_or_insert(now());
    }

    // --- Une image ---------------------------------------------------------------------------

    fn frame(&mut self) {
        let at = clock::beaten();
        // Les toutes premières images se font avant que l'horloge batte.
        let time = if at == 0.0 {
            now()
        } else {
            // Sans place, ce battement compte comme un retard dans `tempo`. Un écran éteint n'en
            // libère plus, et l'installateur doit pourtant finir.
            if !self.screen.free() && at - self.last < 100.0 {
                return;
            }
            let Some(time) = self.tempo.tick(at) else {
                return;
            };
            time
        };
        let mut dt = ((time - self.last) / 1000.0).clamp(0.0, 0.05) as f32;
        self.pace = (self.pace.0 + 1, self.pace.1.max(time - self.last));
        self.lag = (time - self.last - 34.0).max(0.0);
        self.last = time;
        if let Some(id) = self.pressed.take() {
            self.press(id);
        }
        let done = self
            .outcome
            .as_ref()
            .and_then(|outcome| outcome.try_recv().ok());
        if let Some(result) = done {
            self.outcome = None;
            self.finish(result);
        }
        if self.film && !self.listen(time) {
            dt = 0.0;
        }
        self.refresh();
        self.progress(time, dt);
        self.hover(time);
        self.follow_aero(time);
        self.follow_arrival(time);
        let moved = corners(&monitor_rects(self.hwnd).0) != corners(&self.area);
        let renewed = if moved && self.arrival.is_none() {
            self.renew()
        } else {
            Ok(())
        };
        if renewed.and_then(|()| self.draw(time, dt)).is_err() {
            let _ = self.renew();
            // Les photos de l'écran sont parties avec la carte graphique.
            if self.arrival.is_some() {
                self.give_up(time);
            }
        }
        self.pose(time);
    }

    /// Accorde le film au son. Faux tant que le premier échantillon n'est pas sorti.
    fn listen(&mut self, time: f64) -> bool {
        let heard = self
            .sound
            .as_ref()
            .map(|s| f64::from(s.heard().unwrap_or(0.0)) * 1000.0);
        match heard {
            Some(heard) if heard <= 0.0 && time - self.cued < 1500.0 => {
                self.born = time;
                return false;
            }
            // Une carte son débranchée en route ne retient pas le film.
            Some(heard) if heard > 0.0 && heard < 2600.0 && time - self.cued < 5000.0 => {
                let ahead = time - self.born - heard;
                // La position du son avance par paliers : suivie de trop près, elle ferait trembler le film.
                self.born += if ahead.abs() > 50.0 {
                    ahead
                } else {
                    ahead * 0.02
                };
            }
            _ => {}
        }
        if self.open(time) >= OPENED {
            self.tell("ouverture");
            self.tempo.pace(self.cost * LIGHTER);
            (self.film, self.sound) = (false, None);
            self.raise(false);
        }
        true
    }

    fn tell(&mut self, scene: &str) {
        let (images, longest) = std::mem::take(&mut self.pace);
        let every = self.tempo.every;
        show::log(&format!(
            "{scene} : {images} images, la plus longue {longest:.0} ms, une sur {every}"
        ));
    }

    /// Secondes d'ouverture.
    fn open(&self, time: f64) -> f32 {
        if self.film {
            ((time - self.born) / 1000.0) as f32
        } else {
            OPENED
        }
    }

    /// Secondes depuis que la légende parle ; négatif avant.
    fn said(&self, time: f64) -> f32 {
        let since = ((time - self.changed) / 1000.0) as f32;
        if !self.motion {
            10.0
        } else if self.film {
            since.min(self.open(time) - SPEAK)
        } else {
            since
        }
    }

    /// L'encre d'un instant sans film ni mouvement.
    fn settle(&mut self) {
        let (cue, pads) = (self.cue(now()), self.pads());
        let _ = self.show.settled(&cue, self.card, &pads);
    }

    fn pose(&mut self, time: f64) {
        let along = |since: f64, long: f32| ((time - since) as f32 / long.max(1.0)).clamp(0.0, 1.0);
        let come = if self.film || self.job == Job::Install && self.motion {
            1.0
        } else {
            along(self.born, self.ms(APPEAR))
        };
        let go = self
            .leaving
            .map_or(0.0, |since| along(since, self.ms(FADE)));
        let _ = self.screen.pose(0.0, come * (1.0 - go));
        if go >= 1.0 {
            // SAFETY: fin de la boucle de messages ; les fenêtres partent avec le programme.
            unsafe { PostQuitMessage(0) };
        }
    }

    fn progress(&mut self, time: f64, dt: f32) {
        if self.scene != Scene::Working {
            return;
        }
        let real = f32::from_bits(self.real.load(Ordering::Relaxed));
        if real > self.moved.0 {
            self.moved = (real, time);
        }
        self.gauge.follow(real, dt);
        if self.gauge.shown >= 1.0 && self.launched.is_some() {
            // Même légende, même nombre : seul le mot change.
            self.scene = Scene::Opening;
            self.moved = (1.0, time);
        }
    }

    fn hover(&mut self, time: f64) {
        let (x, y) = cursor();
        // SAFETY: simple lecture ; une fenêtre posée devant la nôtre prend le survol.
        let under = unsafe { WindowFromPoint(POINT { x, y }) };
        let length = self.ms(MICRO);
        for control in &mut self.controls {
            let on = f32::from(control.hwnd == under);
            control.glow.retarget(on, time, length);
        }
    }

    /// AERO est lancé, caché : quand sa page est là, il arrive, ou l'installateur s'efface.
    fn follow_aero(&mut self, time: f64) {
        let ready = self.scene == Scene::Opening && !self.film && time - self.moved.1 > 350.0;
        if !ready || self.arrival.is_some() || self.leaving.is_some() {
            return;
        }
        let Some((child, since)) = &mut self.launched else {
            return;
        };
        let gone = !matches!(child.try_wait(), Ok(None));
        let late = time - *since > PATIENCE;
        let pid = child.id();
        let Some((aero, page)) = windows_of(Some(pid)).pop() else {
            if gone || late {
                self.leaving = Some(time);
            }
            return;
        };
        if page == 0 && !late {
            return;
        }
        // SAFETY: simples lectures sur deux fenêtres.
        let here = unsafe {
            let of = |hwnd| MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            // Qui travaille ailleurs entre-temps n'est pas dérangé.
            let front = GetForegroundWindow();
            of(aero) == of(self.hwnd) && !shown(aero) && (front == self.hwnd || front == aero)
        };
        // Une première installation finit par la scène ; une mise à jour se fait discrète.
        if self.motion && self.job == Job::Install && page > 0 && here && self.look(time) {
            self.arrival = Some(Arrival {
                aero,
                pid,
                welcome: page > 1,
                // SAFETY: simple lecture ; voilée, sa fenêtre compte comme visible.
                early: unsafe { IsWindowVisible(aero) } != 0,
                step: Step::Desk,
            });
        } else {
            reveal(aero, pid);
            release(aero);
            self.leaving = Some(time);
        }
    }

    /// Ce que l'écran montrait sans l'installateur, quand la photo demandée est là.
    fn seen(&mut self, time: f64) -> Option<Option<View>> {
        let watch = self.watching.as_mut().filter(|watch| time >= watch.at)?;
        let (device, area) = (self.screen.device(), self.area);
        let mut seen = None;
        if let Some(image) = &watch.image {
            seen = image.try_recv().ok();
        } else if let Some(desk) = self
            .mirror
            .as_mut()
            .and_then(|m| m.look(device, 0).ok().flatten())
        {
            seen = Some(Some(desk));
        } else if self.mirror.is_none() || time > watch.at + 150.0 {
            let ((done, outcome), device) = (channel(), device.clone());
            thread::spawn(move || done.send(glimpse(&device, area)));
            (self.mirror, watch.image) = (None, Some(outcome));
        }
        if seen.is_some() {
            self.watching = None;
            // SAFETY: fenêtre de ce programme, de nouveau visible sur les captures d'écran.
            unsafe { SetWindowDisplayAffinity(self.veil, WDA_NONE) };
        }
        seen
    }

    /// Prépare l'arrivée d'AERO pendant que l'encre est calme, puis joue la scène d'un trait.
    fn follow_arrival(&mut self, time: f64) {
        let seen = self.seen(time);
        let Some(Arrival {
            aero,
            pid,
            welcome,
            early,
            step,
        }) = self.arrival
        else {
            return;
        };
        let next = match (step, seen) {
            (Step::Desk, Some(Some(desk))) => {
                let Some(mut shore) = self.shore(aero, welcome) else {
                    return self.give_up(time);
                };
                // Agrandi, il n'a pas encore sa place : tout l'écran attend.
                if !early {
                    let (w, h) = (
                        self.area.right - self.area.left,
                        self.area.bottom - self.area.top,
                    );
                    shore.window =
                        Rect::new(0.0, 0.0, w as f32 / self.scale, h as f32 / self.scale);
                }
                self.tell("installation");
                self.show.watch(desk);
                self.show.cover(shore);
                self.raise(true);
                Step::Covered(time)
            }
            (Step::Covered(at), _) if time - at > COVERED => {
                reveal(aero, pid);
                Step::Asked(time)
            }
            // L'accueil dit quand il est repeint ; s'il se tait, un délai large suffit.
            (Step::Asked(at), _)
                if shown(aero) && (!welcome || page_of(aero) > 2 || time - at > 1500.0) =>
            {
                Step::Seen(time)
            }
            (Step::Seen(at), _)
                if time - at > if early && welcome { COMPOSED } else { PAINTED } =>
            {
                if !self.look(time) {
                    return self.give_up(time);
                }
                Step::Aero
            }
            (Step::Aero, Some(Some(view))) => match self.shore(aero, welcome) {
                Some(shore) => {
                    self.show.land(view, shore);
                    // Plus rien à regarder : Windows cesse de recopier l'écran.
                    self.mirror = None;
                    self.tell("attente");
                    // Une cadence qui changerait en route se verrait.
                    self.tempo.pace(self.cost * HEAVIER);
                    Step::Film(time + CALM)
                }
                None => return self.give_up(time),
            },
            // Rien ne presse ici : après un arrêt, la scène reprend où elle était, sans sauter.
            (Step::Film(began), _) if time - began - self.lag < f64::from(LANDED) * 1000.0 => {
                Step::Film(began + self.lag)
            }
            (Step::Film(_), _) => {
                self.tell("arrivée");
                release(aero);
                // SAFETY: fin de la boucle de messages.
                unsafe { PostQuitMessage(0) };
                return;
            }
            (_, Some(None)) => return self.give_up(time),
            // AERO n'est pas venu : rien à découvrir.
            (Step::Asked(at), _) if time - at > 3000.0 => return self.give_up(time),
            _ => return,
        };
        if let Some(arrival) = &mut self.arrival {
            arrival.step = next;
        }
    }

    /// La scène ne peut pas se jouer : l'installateur s'efface sur AERO.
    fn give_up(&mut self, time: f64) {
        if let Some(Arrival {
            aero, pid, step, ..
        }) = self.arrival.take()
        {
            if matches!(step, Step::Desk | Step::Covered(_)) {
                reveal(aero, pid);
            }
            release(aero);
        }
        self.leaving.get_or_insert(time);
    }

    /// Relève la fenêtre d'AERO : la carte s'envole jusqu'à sa vraie page.
    fn shore(&self, aero: HWND, welcome: bool) -> Option<Shore> {
        let mut corner = POINT { x: 0, y: 0 };
        // SAFETY: point de sortie valide ; une fenêtre disparue rend faux.
        if unsafe { ClientToScreen(aero, &mut corner) } == 0 {
            return None;
        }
        let (w, h) = client_size(aero);
        let zoom = scale_of(aero);
        let size = (w as f32 / zoom, h as f32 / zoom);
        let k = zoom / self.scale;
        let x = (corner.x - self.area.left) as f32 / self.scale;
        let y = (corner.y - self.area.top) as f32 / self.scale;
        let at = |r: Rect| Rect::new(x + r.x * k, y + r.y * k, r.w * k, r.h * k);
        // ponytail: un profil déjà là peut avoir une colonne d'une autre largeur, et la charnière tombe
        // alors un peu à côté ; la fin reste juste, puisque la photo d'AERO est entière.
        let mut state = State::new(1);
        if welcome {
            state.update(Event::Command(state::Command::OpenPage(Page::Welcome)));
        }
        let plan = layout::compute(&Input {
            state: &state,
            size,
            fold: 0.0,
            sidebar_w: state.sidebar_width,
            chat: (0.0, 0.0),
            floating: false,
            scroll: 0.0,
            fullscreen: false,
            address_w: 80.0,
        });
        let content = plan.content;
        let page = Rect::new(
            content.x,
            plan.bar.y,
            content.w,
            content.bottom() - plan.bar.y,
        );
        let hello = welcome.then(|| {
            let [x, y, half] = welcome::seat(content.w, content.h);
            let seat = at(Rect::new(content.x + x, content.y + y, half, half));
            [seat.x, seat.y, seat.w]
        });
        let work = monitor_rects(aero).1;
        let edge = |v: i32, from: i32| (v - from) as f32 / self.scale;
        Some(Shore {
            work: [
                edge(work.left, self.area.left),
                edge(work.top, self.area.top),
                edge(work.right, self.area.left),
                edge(work.bottom, self.area.top),
            ],
            window: at(Rect::new(0.0, 0.0, size.0, size.1)),
            page: at(page),
            hello,
        })
    }

    fn cue(&self, time: f64) -> Cue {
        let (x, y) = cursor();
        let film = match self.arrival.as_ref().map(|a| a.step) {
            // La dernière image est celle d'AERO en place, même en retard.
            Some(Step::Film(began)) => (((time - began) / 1000.0) as f32).min(LANDED),
            _ => -1.0,
        };
        Cue {
            open: self.open(time),
            part: (self.works() && self.job != Job::Remove).then_some(self.gauge.shown),
            hush: self.scene == Scene::Opening,
            film,
            ink: self.ink.value(time),
            pointer: (
                (x - self.area.left) as f32 / self.scale,
                (y - self.area.top) as f32 / self.scale,
            ),
        }
    }

    /// L'encre s'écarte des textes et des boutons.
    fn pads(&self) -> [Pad; 2] {
        let face = &self.face;
        let wide = |text: &str, font| self.gfx.measure(text, font).min(COLUMN);
        let text = if face.figure {
            Rect::new(
                INSET,
                46.0,
                280.0,
                if face.body.is_empty() { 134.0 } else { 172.0 },
            )
        } else {
            let w = wide(&face.title, TITLE)
                .max(wide(&face.body, BODY))
                .max(NAME.0);
            Rect::new(INSET, 46.0, w, 72.0)
        };
        let row = [&face.tick, &face.other, &face.main];
        let left = row
            .iter()
            .filter_map(|order| order.place)
            .map(|r| r.x)
            .fold(CARD.w, f32::min);
        let row = Rect::new(left, LINE, CARD.w - INSET - left, BUTTON);
        let on = |r: Rect| Rect::new(self.card.x + r.x, self.card.y + r.y, r.w, r.h);
        [(on(text), !face.title.is_empty()), (on(row), left < CARD.w)]
    }

    // --- Dessin ------------------------------------------------------------------------------

    fn draw(&mut self, time: f64, dt: f32) -> windows::core::Result<()> {
        let card = place(&self.area, self.scale, self.hwnd);
        let still = (card.x, card.y) == (self.card.x, self.card.y);
        self.card = card;
        if !self.motion && self.stale {
            self.settle();
        }
        let cue = self.cue(time);
        let pads = self.pads();
        // La vague et l'envol prennent l'écran entier ; la carte seule, sinon.
        let everywhere = cue.open < OPENED || self.arrival.is_some();
        let size = (
            self.area.right - self.area.left,
            self.area.bottom - self.area.top,
        );
        let around = card.inset(-MARGIN, -MARGIN);
        let px = |v: f32, most: i32| ((v * self.scale).round() as i32).clamp(0, most);
        let area = if everywhere {
            windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: size.0,
                bottom: size.1,
            }
        } else {
            windows::Win32::Foundation::RECT {
                left: px(around.x, size.0),
                top: px(around.y, size.1),
                right: px(around.right(), size.0),
                bottom: px(around.bottom(), size.1),
            }
        };
        if self.motion || self.stale || !still {
            let dt = if self.motion { dt } else { 0.0 };
            self.show.frame(&cue, card, &pads, dt, Some(area))?;
            self.stale = false;
        }
        if (&self.speech.title, &self.speech.body) != (&self.face.title, &self.face.body) {
            let (screen, face, gfx) = (&self.screen, &self.face, &self.gfx);
            let lines = (0..2).map(|i| screen.mist(gfx, self.scale, |c| line(c, face, i)));
            self.speech.lines = lines.collect::<windows::core::Result<_>>()?;
            (self.speech.title, self.speech.body) = (face.title.clone(), face.body.clone());
        }
        // L'écran s'emprunte à part : le dessin lit le reste de la scène.
        let screen: *mut Screen = &mut self.screen;
        let this = &*self;
        let size = (size.0 as u32, size.1 as u32);
        let shown = |v: i32| v as f32 / this.scale;
        let zone = Rect::new(
            shown(area.left),
            shown(area.top),
            shown(area.right - area.left),
            shown(area.bottom - area.top),
        );
        // SAFETY: le dessin ne touche pas à `screen`, seul champ modifié pendant l'appel.
        // Refusée, une image est simplement remplacée par la suivante.
        let _ = unsafe { &mut *screen }.paint(&this.gfx, size, area, this.scale, |c, _| {
            c.picture(&this.image, zone);
            // Les textes partent les premiers.
            let k = 1.0 - (cue.film / 0.14).clamp(0.0, 1.0);
            if k > 0.0 {
                c.shifted(card.x, card.y, |c| c.faded(k, |c| this.caption(c, time, k)));
            }
        })?;
        Ok(())
    }

    fn caption(&self, c: &Canvas, time: f64, k: f32) {
        let (face, said) = (&self.face, self.said(time));
        let part = |late: f32, long: f32| {
            let t = ((said - late) / long).clamp(0.0, 1.0);
            1.0 - (1.0 - t).powi(3)
        };
        let gone = 1.0 - part(0.0, 0.16);
        if gone > 0.0 && said >= 0.0 {
            for old in &self.speech.before {
                c.mist(old, 7.0 * (1.0 - gone), k * gone);
            }
        }
        let late = if self.speech.before.is_empty() {
            0.0
        } else {
            0.10
        };
        for (i, drawing) in self.speech.lines.iter().enumerate() {
            let here = part(late + i as f32 * NEXT, ARRIVE);
            if here >= 1.0 {
                line(c, face, i);
            } else if here > 0.0 {
                c.mist(drawing, 9.0 * (1.0 - here), k * here);
            }
        }
        c.faded(part(late + NEXT, ARRIVE), |c| self.figure(c, face));
        c.faded(part(late + 2.0 * NEXT, ARRIVE), |c| {
            self.commands(c, face, time)
        });
    }

    fn figure(&self, c: &Canvas, face: &Face) {
        if !face.figure {
            return;
        }
        let figure = format!("{}", (self.gauge.shown * 100.0) as u32);
        let r = Rect::new(INSET - 4.0, 74.0, 300.0, 104.0);
        c.text(&figure, FIGURE, r, INK, Align::Left);
        // Même ligne de pied, à la moitié du corps ; le français met une espace.
        let gap = if french() { 13.0 } else { 4.0 };
        let after = Rect::new(
            r.x + c.measure(&figure, FIGURE) + gap,
            r.y + 21.5,
            80.0,
            r.h,
        );
        c.text("%", PERCENT, after, INK, Align::Left);
    }

    fn commands(&self, c: &Canvas, face: &Face, time: f64) {
        let [tick, main, other, shut] = &self.controls;
        let press = |control: &Control| {
            if control.has(BST_PUSHED, BM_GETSTATE) {
                0.82
            } else {
                1.0
            }
        };
        let glow = |control: &Control| control.glow.value(time);
        let half = BUTTON / 2.0;
        if let Some(r) = face.main.place {
            c.round(r, half, INK.lerp(SIGNAL, glow(main)).fade(press(main)));
            c.text(face.main.label, LABEL, r, WHITE, Align::Center);
        }
        if let Some(r) = face.other.place {
            c.round(r, half, INK.fade(0.08 * glow(other) * press(other)));
            c.text(face.other.label, LABEL, r, INK, Align::Center);
        }
        if let Some(r) = face.tick.place {
            let mark = Rect::new(r.x, r.y + 11.0, 18.0, 18.0);
            if self.ticked() {
                c.round(mark, 5.0, SIGNAL.fade(press(tick)));
                c.icon(Icon::Check, mark.center(), 14.0, WHITE);
            } else {
                c.round(mark, 5.0, WHITE);
                c.ring(mark, 5.0, 1.5, QUIET.lerp(SIGNAL, glow(tick)));
            }
            let label = Rect::new(r.x + 28.0, r.y, r.w - 28.0, r.h);
            c.text(
                face.tick.label,
                LABEL,
                label,
                QUIET.lerp(INK, glow(tick)),
                Align::Left,
            );
        }
        if face.shuts {
            // Le rouge épouse le coin de la carte.
            let r = CORNER;
            let corner = Rect::new(r.x - RADIUS, r.y, r.w + RADIUS, r.h + RADIUS);
            let red = CLOSE[usize::from(press(shut) < 1.0)].fade(glow(shut));
            c.clipped(r, |c| c.round(corner, RADIUS, red));
            let ink = QUIET.lerp(WHITE, glow(shut));
            c.text("\u{E8BB}", Font::symbol(10.0), r, ink, Align::Center);
        }
        if self.keyboard {
            // SAFETY: lecture du contrôle qui a le clavier.
            let focus = unsafe { GetFocus() };
            let shut_place = Order {
                label: "",
                place: face.shuts.then_some(CORNER),
            };
            let all = [&face.tick, &face.main, &face.other, &shut_place];
            for (control, command) in self.controls.iter().zip(all) {
                if let Some(r) = command.place.filter(|_| control.hwnd == focus) {
                    let (wide, tall, radius) = match control.id {
                        SHUT => (-3.0, -3.0, 6.0),
                        TICK => (7.0, 2.0, 10.0),
                        _ => (4.0, 4.0, half + 4.0),
                    };
                    c.ring(r.inset(-wide, -tall), radius, 2.0, SIGNAL);
                }
            }
        }
    }
}

/// Croix de fermeture.
const CORNER: Rect = Rect::new(CARD.w - 46.0, 0.0, 46.0, 38.0);
/// Le nom d'AERO, dessiné : largeur et hauteur.
const NAME: (f32, f32) = (120.6, 34.0);

/// Une ligne de la légende : le titre, puis la phrase.
fn line(c: &Canvas, face: &Face, i: usize) {
    let body = if face.figure { 190.0 } else { 92.0 };
    match i {
        0 if face.name => {
            let middle = (INSET + NAME.0 / 2.0, 46.0 + NAME.1 / 2.0);
            let filled = IconStyle {
                filled: true,
                ..IconStyle::default()
            };
            c.icon_with(Icon::AeroName, middle, NAME.0, INK, filled);
        }
        0 if face.figure => {
            let r = Rect::new(INSET + 2.0, 46.0, COLUMN, 22.0);
            c.text(&face.title, DOING, r, INK, Align::Left);
        }
        0 => c.text(
            &face.title,
            TITLE,
            Rect::new(INSET, 46.0, COLUMN, 38.0),
            INK,
            Align::Left,
        ),
        _ => c.text(
            &face.body,
            BODY,
            Rect::new(INSET, body, COLUMN, 24.0),
            QUIET,
            Align::Left,
        ),
    }
}

/// Entre deux images de l'écran, en ms ; zéro si Windows ne le dit pas.
fn refresh() -> f64 {
    let mut info = DWM_TIMING_INFO {
        cbSize: size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    let mut ticks = 0;
    // SAFETY: structures de sortie valides, taille renseignée.
    let known = unsafe {
        QueryPerformanceFrequency(&mut ticks);
        DwmGetCompositionTimingInfo(ptr::null_mut(), &mut info) >= 0
    };
    let period = info.qpcRefreshPeriod;
    if known && ticks > 0 {
        period as f64 * 1000.0 / ticks as f64
    } else {
        0.0
    }
}

fn native_rect(r: &RECT) -> windows::Win32::Foundation::RECT {
    windows::Win32::Foundation::RECT {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

/// Ce que Windows montre à cet endroit. L'image ne quitte pas la mémoire de ce programme.
/// Peut prendre un quart de seconde : à demander sur un autre fil quand quelque chose bouge.
fn glimpse(device: &ID3D11Device, area: RECT) -> Option<View> {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0; (w * h * 4) as usize];
    // SAFETY: `pixels` a la taille que décrit `info` ; chaque objet créé est rendu.
    unsafe {
        let screen = GetDC(ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let sheet = CreateCompatibleBitmap(screen, w, h);
        let before = SelectObject(memory, sheet);
        let taken = BitBlt(memory, 0, 0, w, h, screen, area.left, area.top, SRCCOPY);
        SelectObject(memory, before);
        let out = pixels.as_mut_ptr().cast();
        let read = GetDIBits(memory, sheet, 0, h as u32, out, &mut info, DIB_RGB_COLORS);
        DeleteObject(sheet);
        DeleteDC(memory);
        ReleaseDC(ptr::null_mut(), screen);
        // Refusée quand la session est verrouillée : une photo noire ne vaut rien.
        if taken == 0 || read == 0 {
            return None;
        }
    }
    let size = (w as u32, h as u32);
    tide::still(
        device,
        size,
        DXGI_FORMAT_B8G8R8A8_UNORM,
        &pixels,
        4 * size.0,
    )
    .ok()
}

fn corners(r: &RECT) -> [i32; 4] {
    [r.left, r.top, r.right, r.bottom]
}

/// Place de la carte, en points de son écran.
fn place(area: &RECT, scale: f32, hwnd: HWND) -> Rect {
    let mut card = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: structure de sortie valide, fenêtre vivante.
    unsafe { GetWindowRect(hwnd, &mut card) };
    let dip = |v: i32| v as f32 / scale;
    Rect::new(
        dip(card.left - area.left),
        dip(card.top - area.top),
        CARD.w,
        CARD.h,
    )
}

/// AERO paraît, et prend le premier plan que l'installateur a encore.
fn reveal(aero: HWND, pid: u32) {
    // SAFETY: fenêtre d'AERO, disparue ou non.
    unsafe {
        AllowSetForegroundWindow(pid);
        PostMessageW(aero, WM_APP_REVEAL, 0, 0);
    }
}

/// Rend l'écran à AERO : sa page peut s'animer.
fn release(aero: HWND) {
    // SAFETY: fenêtre d'AERO, disparue ou non.
    unsafe { PostMessageW(aero, WM_APP_REVEAL, 0, 0) };
}

/// Vrai si la fenêtre d'AERO est à l'écran : il la garde voilée jusque-là.
fn shown(aero: HWND) -> bool {
    let mut veiled = 0_u32;
    // SAFETY: simples lectures, valeur de sortie de la taille annoncée.
    unsafe {
        DwmGetWindowAttribute(aero, DWMWA_CLOAKED as u32, (&raw mut veiled).cast(), 4);
        IsWindowVisible(aero) != 0 && veiled == 0
    }
}

/// Où en est la première page d'AERO, d'après sa fenêtre : voir `READY`.
fn page_of(aero: HWND) -> usize {
    let ready = wide(win32::READY);
    // SAFETY: simple lecture, nom terminé par zéro ; une fenêtre disparue rend zéro.
    unsafe { GetPropW(aero, ready.as_ptr()) as usize }
}

/// Fenêtres d'AERO et leur page : celles de ce processus, ou de l'AERO installé.
fn windows_of(pid: Option<u32>) -> Vec<(HWND, usize)> {
    let class = wide(win32::CLASS);
    let mut found = Vec::new();
    let mut last = ptr::null_mut();
    loop {
        // SAFETY: parcours des fenêtres de cette classe, chaînes terminées par zéro.
        unsafe {
            last = FindWindowExW(ptr::null_mut(), last, class.as_ptr(), ptr::null());
            if last.is_null() {
                return found;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(last, &mut owner);
            let ours = match pid {
                Some(pid) => owner == pid,
                None => install::runs_from_here(owner),
            };
            if ours {
                found.push((last, page_of(last)));
            }
        }
    }
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_APP_FRAME => {
            with(Stage::frame);
            clock::drawn(hwnd);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        // On déplace la fenêtre par toute sa surface ; les boutons ont la leur.
        WM_NCHITTEST => return HTCAPTION as LRESULT,
        WM_NCLBUTTONDBLCLK => return 0,
        WM_COMMAND => {
            let (id, event) = ((wparam & 0xFFFF) as i32, (wparam >> 16) as u32);
            if event == BN_CLICKED {
                with(|s| s.pressed = Some(id));
            }
            return 0;
        }
        WM_CLOSE => {
            with(|s| s.pressed = Some(SHUT));
            return 0;
        }
        WM_DPICHANGED => {
            // SAFETY: Windows propose la nouvelle place dans `lparam`.
            let to = unsafe { *(lparam as *const RECT) };
            with(|s| s.rescale(to));
            return 0;
        }
        _ => {}
    }
    // SAFETY: traitement par défaut avec les arguments reçus.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

impl Stage {
    /// La fenêtre passe sur un écran d'une autre densité.
    fn rescale(&mut self, to: RECT) {
        self.scale = (to.right - to.left) as f32 / CARD.w;
        let (w, h) = (to.right - to.left, to.bottom - to.top);
        // SAFETY: fenêtre vivante ; la place vient de Windows.
        unsafe {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(self.hwnd, ptr::null_mut(), to.left, to.top, w, h, flags);
        }
        // L'image, faite pour l'autre densité, est refaite au battement suivant.
        self.area = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        self.face = Face::default();
        self.refresh();
    }
}

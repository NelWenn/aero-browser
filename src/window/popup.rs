//! Surfaces flottantes : menus, suggestions, questions, infobulles, notifications.
//!
//! Chaque surface est une fenêtre superposée (`WS_EX_LAYERED`) dont l'image est préparée en
//! mémoire. Windows compose l'ombre et le fondu au-dessus de la page CEF ; un fondu ne
//! redessine donc rien.

use std::cell::{Cell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ptr;
use std::rc::Rc;

use windows::Win32::UI::Accessibility::{
    UIA_ButtonControlTypeId, UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId,
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateBitmap,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush,
    HBITMAP, HDC, HGDIOBJ, MapWindowPoints, ScreenToClient, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetActiveWindow, SetActiveWindow, SetFocus, VK_DOWN, VK_END, VK_ESCAPE, VK_F4,
    VK_F10, VK_HOME, VK_LBUTTON, VK_LEFT, VK_MENU, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::accessibility::{self, Id, Node};
use super::clock;
use super::util::{REPEAT, cursor, key_down, now, point, scale_of, wide};
use super::win32::WM_APP_FRAME;
use crate::app::controller;
use crate::app::state::Command;
use crate::lang::tr;
use crate::logging::span;
use crate::ui::anim::{self, Anim};
use crate::ui::layout::{Hit, Rect};
use crate::ui::menu::{FIELD_ROW, MenuLayout, UNSAVED};
use crate::ui::popup::{Content, margin};
use crate::ui::render::Gfx;
use crate::ui::theme::ThemeMode;
use crate::ui::tiles::Tile;

const CLASS: &str = "AeroPopup";
/// Distance parcourue vers le haut à l'ouverture et vers le bas à la fermeture, en DIP.
const SLIDE: f32 = 8.0;
/// Une question ou des comptes peuvent s'ouvrir en pleine frappe ou sous un double clic, qui n'y
/// répondent pas (ms). Une page choisit où s'ouvrent les comptes : elle ne choisit pas pour vous.
const SETTLE: f64 = 500.0;
/// La barre de commande se déroule depuis son champ, puis suit sa liste (ms).
const UNROLL: f32 = 360.0;
const FOLLOW: f32 = 240.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Prend le clavier et se ferme dès qu'elle perd l'activation.
    Menu,
    /// Prend le clavier et désactive sa fenêtre jusqu'à la réponse.
    Question,
    /// Le clavier reste dans la barre d'adresse.
    Suggestions,
    /// Infobulles et notifications : transparentes à la souris.
    Passive,
}

/// Thème effectif et réglage affiché par le sélecteur « Apparence ».
pub type Look = (bool, ThemeMode);

/// Image 32 bits prémultipliée, en mémoire.
pub(super) struct Surface {
    pub(super) dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    /// Partie utilisée, depuis le haut.
    size: (u32, u32),
    room: (u32, u32),
    bits: *mut u32,
}

impl Surface {
    pub(super) fn new((width, height): (u32, u32)) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = ptr::null_mut();
        // SAFETY: en-tête complet ; le DC et le bitmap sont libérés ensemble par Drop.
        unsafe {
            let dc = CreateCompatibleDC(ptr::null_mut());
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            if dc.is_null() || bitmap.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            Some(Self {
                dc,
                bitmap,
                previous,
                size: (width, height),
                room: (width, height),
                bits: bits.cast(),
            })
        }
    }

    /// Change la hauteur utilisée. Faux si l'image est trop petite.
    fn fit(&mut self, size: (u32, u32)) -> bool {
        let fits = size.0 == self.room.0 && size.1 <= self.room.1;
        if fits {
            self.size = size;
        }
        fits
    }

    fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: image de `width × height` pixels de 32 bits, vivante autant que `self` ; GDI a
        // fini d'y écrire après GdiFlush.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.size.0 * self.size.1) as usize)
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: objets créés par `new` et jamais partagés.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// Icône Windows d'une pastille, coins transparents compris. À libérer par l'appelant.
pub fn icon(gfx: &Gfx, tile: &Tile, size: u32) -> Option<HICON> {
    let surface = Surface::new((size, size))?;
    let area = windows::Win32::Foundation::RECT {
        left: 0,
        top: 0,
        right: size as i32,
        bottom: size as i32,
    };
    gfx.paint(surface.dc, area, 1.0, |c| {
        let side = size as f32;
        c.clear();
        c.site(
            tile,
            None,
            Rect::new(0.0, 0.0, side, side),
            side * 0.25,
            side * 0.5,
        );
    })
    .ok()?;
    // Masque d'un bit par pixel, lignes alignées sur 16 bits : l'opacité vient de l'image.
    let mask = vec![0u8; size.div_ceil(16) as usize * 2 * size as usize];
    // SAFETY: le bitmap n'est plus sélectionné pendant la copie faite par CreateIconIndirect.
    let icon = unsafe {
        SelectObject(surface.dc, surface.previous);
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, mask.as_ptr().cast());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: surface.bitmap,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask);
        icon
    };
    (!icon.is_null()).then_some(icon)
}

pub struct Popup {
    pub hwnd: HWND,
    pub owner: HWND,
    pub kind: Kind,
    /// Bouton de la coque auquel la surface est rattachée.
    pub anchor: Option<Hit>,
    content: RefCell<Content>,
    /// Coin haut-gauche du panneau à l'écran, ombre exclue.
    pub origin: Cell<(i32, i32)>,
    scale: f32,
    /// Largeur de l'ombre autour du panneau, en pixels.
    margin: Cell<i32>,
    surface: RefCell<Option<Surface>>,
    look: Cell<Look>,
    fade: Cell<Anim>,
    closing: Cell<bool>,
    motion: bool,
    /// Lumière du champ, sa durée d'apparition et sa force dans la dernière image.
    glow: Cell<Anim>,
    dusk: f32,
    light: Cell<f32>,
    /// Hauteur du panneau qui se déroule, et celle de la dernière image.
    tall: Cell<Anim>,
    drawn: Cell<f32>,
    /// Instant de l'ouverture (ms).
    opened: Cell<f64>,
    /// Position de la souris au dernier changement de contenu, et dernier instant (ms) où un tel
    /// changement a mis autre chose sous elle.
    pointer: Cell<(i32, i32)>,
    stirred: Cell<f64>,
}

thread_local! {
    /// Surfaces dont la fenêtre existe encore, fondus de fermeture compris.
    static OPEN: RefCell<Vec<Rc<Popup>>> = const { RefCell::new(Vec::new()) };
}

pub fn find(hwnd: HWND) -> Option<Rc<Popup>> {
    OPEN.with_borrow(|open| open.iter().find(|p| p.hwnd == hwnd).cloned())
}

/// Vrai si `hwnd` est une surface flottante de la fenêtre `owner`.
pub fn belongs_to(hwnd: HWND, owner: HWND) -> bool {
    find(hwnd).is_some_and(|p| p.owner == owner)
}

impl Popup {
    /// Ouvre une surface. `place` reçoit la taille du panneau en pixels et renvoie son coin
    /// haut-gauche à l'écran.
    pub fn open(
        owner: HWND,
        gfx: &Gfx,
        (kind, anchor): (Kind, Option<Hit>),
        content: Content,
        look: Look,
        motion: bool,
        place: impl FnOnce((i32, i32)) -> (i32, i32),
    ) -> Option<Rc<Self>> {
        let class = wide(CLASS);
        let dusk = if motion { anim::STATE } else { 0.0 };
        let ex_style = WS_EX_LAYERED
            | WS_EX_TOOLWINDOW
            | match kind {
                Kind::Menu | Kind::Question => 0,
                Kind::Suggestions => WS_EX_NOACTIVATE,
                Kind::Passive => WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            };
        // SAFETY: classe enregistrée une fois (les suivantes échouent sans effet), fenêtre
        // possédée par `owner` et détruite avec elle.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(ptr::null());
            RegisterClassW(&WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: Some(popup_proc),
                hInstance: instance,
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                lpszClassName: class.as_ptr(),
                ..Default::default()
            });
            CreateWindowExW(
                ex_style,
                class.as_ptr(),
                ptr::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                owner,
                ptr::null_mut(),
                instance,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        let scale = scale_of(owner);
        let duration = if motion { anim::OVERLAY_IN } else { 0.0 };
        // La lumière arrive avec la barre : la page dessous porte déjà la sienne.
        let glow = Anim::fixed(f32::from(content.lit()));
        let full = content.size(gfx).1;
        let tall = if motion && content.entry().is_some() {
            Anim::new(FIELD_ROW, full, now(), UNROLL).along(anim::SPRING)
        } else {
            Anim::fixed(full)
        };
        let popup = Rc::new(Self {
            hwnd,
            owner,
            kind,
            anchor,
            content: RefCell::new(content),
            origin: Cell::new((0, 0)),
            scale,
            margin: Cell::new(0),
            surface: RefCell::new(None),
            look: Cell::new(look),
            fade: Cell::new(Anim::new(0.0, 1.0, now(), duration).along(anim::ENTER)),
            closing: Cell::new(false),
            motion,
            glow: Cell::new(glow),
            dusk,
            light: Cell::new(0.0),
            tall: Cell::new(tall),
            drawn: Cell::new(0.0),
            opened: Cell::new(now()),
            pointer: Cell::new(cursor()),
            stirred: Cell::new(f64::MIN),
        });
        OPEN.with_borrow_mut(|open| open.push(Rc::clone(&popup)));
        let size = popup.content.borrow().size(gfx);
        popup
            .origin
            .set(place((px(size.0, scale), px(size.1, scale))));
        popup.render(gfx);
        // SAFETY: fenêtre créée ci-dessus, thread UI.
        unsafe {
            if kind == Kind::Question {
                EnableWindow(owner, 0);
            }
            if popup.takes_keyboard() {
                ShowWindow(hwnd, SW_SHOW);
                SetActiveWindow(hwnd);
                SetFocus(hwnd);
            } else {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            if motion || !glow.done(now()) || !tall.done(now()) {
                clock::start(hwnd);
            }
        }
        Some(popup)
    }

    /// Vrai pour la barre de commande, qui entoure le champ Windows.
    fn is_bar(&self) -> bool {
        self.content.borrow().entry().is_some()
    }

    fn takes_keyboard(&self) -> bool {
        matches!(self.kind, Kind::Menu | Kind::Question)
    }

    /// Redessine le contenu puis le présente.
    fn render(&self, gfx: &Gfx) {
        let _span = span("popup");
        self.light.set(self.glow.get().value(now()));
        self.drawn.set(self.tall.get().value(now()));
        let drawn = compose(
            gfx,
            (&self.content.borrow(), self.drawn.get()),
            self.look.get(),
            self.light.get(),
            self.scale,
            &mut self.surface.borrow_mut(),
        );
        if let Some(side) = drawn {
            self.margin.set(side);
            self.present();
        }
    }

    /// Compose l'image en mémoire à l'opacité et à la position du moment.
    fn present(&self) {
        let slot = self.surface.borrow();
        let Some(surface) = slot.as_ref() else { return };
        let opacity = self.fade.get().value(now());
        // La barre de commande entoure un champ Windows, qui apparaît avec elle et ne bouge pas.
        let slide = if self.is_bar() {
            if let Some(app) = controller::app().filter(|_| !self.closing.get()) {
                app.window.address.fade(opacity);
            }
            0.0
        } else {
            (1.0 - opacity) * SLIDE * self.scale
        };
        let (x, y) = self.origin.get();
        let at = POINT {
            x: x - self.margin.get(),
            y: y - self.margin.get() + slide.round() as i32,
        };
        let size = SIZE {
            cx: surface.size.0 as i32,
            cy: surface.size.1 as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let from = POINT { x: 0, y: 0 };
        // SAFETY: DC et structures valides pendant l'appel.
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                ptr::null_mut(),
                &at,
                &size,
                surface.dc,
                &from,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }

    /// Remplace le contenu ; `origin` : coin haut-gauche du panneau à l'écran.
    pub fn set_content(&self, gfx: &Gfx, content: Content, origin: (i32, i32)) {
        let (pointer, before, lines) = (cursor(), self.under(), self.ids());
        let mut glow = self.glow.get();
        glow.retarget(f32::from(content.lit()), now(), self.dusk);
        self.glow.set(glow);
        let full = content.size(gfx).1;
        if self.tall.get().target() != full {
            let from = self.tall.get().value(now());
            self.tall.set(if self.motion && self.is_bar() {
                Anim::new(from, full, now(), FOLLOW).along(anim::SPRING)
            } else {
                Anim::fixed(full)
            });
        }
        *self.content.borrow_mut() = content;
        self.origin.set(origin);
        self.pointer.set(pointer);
        if self.under() != before {
            self.stirred.set(now());
        }
        self.render(gfx);
        if !glow.done(now()) || !self.tall.get().done(now()) {
            clock::start(self.hwnd);
        }
        if self.ids() != lines {
            accessibility::rearranged(self.hwnd);
        }
    }

    /// Largeur du panneau, en DIP.
    pub fn width(&self, gfx: &Gfx) -> f32 {
        self.content.borrow().size(gfx).0
    }

    /// Commande de la ligne qui se trouve sous la souris.
    fn under(&self) -> Option<Command> {
        let ((x, y), (left, top)) = (cursor(), self.origin.get());
        let side = self.margin.get();
        self.command(self.hit((x - left + side, y - top + side))?)
    }

    /// Une ligne est désignée par la personne, et non d'avance : ce qui arrive du réseau n'y touche pas.
    pub fn held(&self) -> bool {
        match &*self.content.borrow() {
            Content::Menu {
                layout,
                selected,
                hovered,
                ..
            } => hovered.is_some() || *selected != layout.step(None, false),
            _ => false,
        }
    }

    pub fn set_look(&self, gfx: &Gfx, look: Look) {
        self.look.set(look);
        self.render(gfx);
    }

    /// Ferme la surface après un court fondu. `reactivate` rend le clavier à sa fenêtre ;
    /// inutile quand c'est justement une autre qui l'a pris.
    pub fn close(&self, reactivate: bool) {
        if self.closing.replace(true) {
            return;
        }
        let opacity = self.fade.get().value(now());
        // Le champ Windows part d'un coup : un panneau qui s'attarde montrerait un trou.
        let motion = self.motion && (!self.is_bar() || self.content.borrow().glass());
        let duration = if motion { anim::OVERLAY_OUT } else { 0.0 };
        self.fade
            .set(Anim::new(opacity, 0.0, now(), duration).along(anim::LEAVE));
        // SAFETY: fenêtres vivantes, thread UI. Encore désactivée, `owner` refuserait le clavier.
        unsafe {
            if self.kind == Kind::Question {
                EnableWindow(self.owner, 1);
            }
            if reactivate && GetActiveWindow() == self.hwnd {
                SetActiveWindow(self.owner);
            }
            if motion {
                clock::start(self.hwnd);
            } else {
                DestroyWindow(self.hwnd);
            }
        }
    }

    /// Ligne que la touche Entrée choisit : celle du clavier ou, dans un menu, à défaut celle
    /// de la souris.
    pub fn chosen(&self) -> Option<usize> {
        match &*self.content.borrow() {
            Content::Menu {
                selected, hovered, ..
            } => selected.or(hovered.filter(|_| self.kind == Kind::Menu)),
            _ => None,
        }
    }

    fn command(&self, line: usize) -> Option<Command> {
        match &*self.content.borrow() {
            Content::Menu { layout, .. } => Some(layout.targets.get(line)?.command.clone()),
            _ => None,
        }
    }

    /// Commande de la ligne que la touche Entrée choisit.
    pub fn selected(&self) -> Option<Command> {
        self.command(self.chosen()?)
    }

    /// Ligne de `next` au même rang que celle que la touche Entrée choisit.
    pub fn same_rank(&self, next: &MenuLayout) -> Option<usize> {
        let line = self.chosen()?;
        match &*self.content.borrow() {
            Content::Menu { .. } => next.same_rank(line),
            _ => None,
        }
    }

    /// Désigne une ligne au clavier. Dans un menu, la souris perd la sienne.
    fn select(&self, gfx: &Gfx, next: impl FnOnce(&MenuLayout, Option<usize>) -> Option<usize>) {
        let (changed, target) = match &mut *self.content.borrow_mut() {
            Content::Menu {
                layout,
                selected,
                hovered,
                ..
            } => {
                let before = (*selected, *hovered);
                let mouse = match self.kind {
                    Kind::Menu => hovered.take(),
                    _ => None,
                };
                *selected = next(layout, selected.or(mouse));
                (before != (*selected, *hovered), *selected)
            }
            _ => (false, None),
        };
        if changed {
            self.render(gfx);
            if let Some(index) = target.filter(|_| self.takes_keyboard()) {
                self.announce(index);
            }
        }
    }

    /// La souris désigne une ligne, ou aucune, bouton enfoncé ou non. Dans un menu, la ligne du
    /// clavier s'efface devant la sienne.
    fn hover(&self, gfx: &Gfx, line: Option<usize>, down: bool) {
        let changed = match &mut *self.content.borrow_mut() {
            Content::Menu {
                selected,
                hovered,
                pressed,
                ..
            } => {
                let before = (*selected, *hovered, *pressed);
                if self.kind == Kind::Menu && line.is_some() {
                    *selected = None;
                }
                (*hovered, *pressed) = (line, down);
                before != (*selected, *hovered, *pressed)
            }
            _ => false,
        };
        if changed {
            self.render(gfx);
        }
    }

    pub fn is_toast(&self, text: &str) -> bool {
        matches!(&*self.content.borrow(), Content::Toast(shown) if *shown == text)
    }

    /// Déplace la sélection au clavier.
    pub fn step(&self, gfx: &Gfx, back: bool) {
        self.select(gfx, |layout, from| layout.step(from, back));
        // Le clavier reste dans le champ d'adresse : la suggestion choisie est lue à part.
        if let (Kind::Suggestions, Some(line)) = (self.kind, self.chosen()) {
            self.say(line);
        }
    }

    fn say(&self, line: usize) {
        if let Some(node) = self.describe(line) {
            accessibility::say(self.owner, &node.name);
        }
    }

    /// Texte lu quand une surface qui ne prend pas le clavier s'ouvre.
    pub fn summary(&self) -> String {
        match &*self.content.borrow() {
            Content::Menu { menu, .. } => menu.summary(),
            Content::Toast(text) => text.to_string(),
            _ => String::new(),
        }
    }

    /// Identité d'une ligne activable pour les lecteurs d'écran.
    pub fn id(&self, index: usize) -> Option<Id> {
        let mut hasher = DefaultHasher::new();
        format!("{:?}", self.command(index)?).hash(&mut hasher);
        Some(Id::Line(index, hasher.finish()))
    }

    pub fn ids(&self) -> Vec<Id> {
        (0..).map_while(|index| self.id(index)).collect()
    }

    /// Annonce la ligne qui vient de recevoir le clavier.
    pub fn announce(&self, index: usize) {
        if let Some(id) = self.id(index) {
            accessibility::focused(self.hwnd, id);
        }
    }

    pub fn describe(&self, index: usize) -> Option<Node> {
        let content = self.content.borrow();
        let Content::Menu {
            layout, selected, ..
        } = &*content
        else {
            return None;
        };
        let (target, keyboard) = (layout.targets.get(index)?, self.takes_keyboard());
        let (r, (x, y)) = (target.rect, self.origin.get());
        let mut name = target.name.clone();
        if target.command == Command::SetTheme(self.look.get().1) {
            name += tr(", selected");
        }
        Some(Node {
            name,
            help: target.help.into(),
            role: match self.kind {
                Kind::Menu => UIA_MenuItemControlTypeId,
                Kind::Question => UIA_ButtonControlTypeId,
                _ => UIA_ListItemControlTypeId,
            },
            rect: RECT {
                left: x + px(r.x, self.scale),
                top: y + px(r.y, self.scale),
                right: x + px(r.right(), self.scale),
                bottom: y + px(r.bottom(), self.scale),
            },
            visible: !self.closing.get(),
            enabled: target.enabled,
            focusable: keyboard && target.enabled,
            focused: keyboard && *selected == Some(index),
            selected: *selected == Some(index),
        })
    }

    /// Nom lu quand le clavier entre dans la surface.
    pub fn name(&self) -> String {
        match (self.kind, self.content.borrow().question()) {
            (_, Some(title)) => format!("{title} {}", UNSAVED.map(tr).join(" ")),
            (Kind::Menu, None) => "Menu".to_string(),
            _ => "Suggestions".to_string(),
        }
    }

    pub fn focus_line(&self, gfx: &Gfx, index: usize) {
        self.select(gfx, |_, _| Some(index));
    }

    /// Choisit une ligne au prochain tour de boucle, comme la touche Entrée.
    pub fn choose_later(&self, gfx: &Gfx, index: usize) {
        self.focus_line(gfx, index);
        // SAFETY: fenêtre vivante de ce thread.
        unsafe { PostMessageW(self.hwnd, WM_KEYDOWN, VK_RETURN as WPARAM, 0) };
    }

    /// Point de la fenêtre converti en DIP dans le repère du panneau.
    fn local(&self, (x, y): (i32, i32)) -> (f32, f32) {
        let side = self.margin.get();
        (
            (x - side) as f32 / self.scale,
            (y - side) as f32 / self.scale,
        )
    }

    fn hit(&self, at: (i32, i32)) -> Option<usize> {
        let (x, y) = self.local(at);
        match &*self.content.borrow() {
            Content::Menu { layout, .. } => layout.hit(x, y),
            _ => None,
        }
    }

    /// Vrai tant que la surface vient de s'ouvrir, ou de changer sous une souris qui n'a pas bougé
    /// depuis : la personne vise encore ce qu'elle voyait.
    fn settling(&self) -> bool {
        let fresh = |at: f64| now() - at < SETTLE;
        let moved = cursor() != self.pointer.get();
        matches!(self.kind, Kind::Question | Kind::Suggestions)
            && (fresh(self.opened.get()) || !moved && fresh(self.stirred.get()))
    }

    /// Exécute la commande d'une ligne.
    fn choose(&self, line: Option<usize>) {
        let Some((line, command)) = line.and_then(|line| Some((line, self.command(line)?))) else {
            return;
        };
        // Changer de destination garde la recherche en cours, et se corrige d'un geste : rien à craindre
        // d'un clic trop tôt.
        let finder = matches!(command, Command::SearchWith(_));
        if !finder && self.settling() {
            return;
        }
        // Changer d'apparence garde le menu ouvert pour comparer les thèmes.
        let theme = matches!(command, Command::SetTheme(_));
        // La réponse à une question la referme elle-même.
        if !theme && !finder && self.kind != Kind::Question {
            controller::popup_closed(self);
            self.close(true);
        }
        controller::command(command);
        if theme {
            self.say(line);
        }
    }

    /// Abandonne un menu ou une question.
    fn cancel(&self) {
        if self.kind == Kind::Question {
            controller::command(Command::Answer(false));
        } else {
            controller::popup_closed(self);
            self.close(true);
        }
    }
}

/// Dessine un contenu et son ombre, dont la largeur en pixels est renvoyée.
fn compose(
    gfx: &Gfx,
    (content, tall): (&Content, f32),
    look: Look,
    light: f32,
    scale: f32,
    slot: &mut Option<Surface>,
) -> Option<i32> {
    let size = (content.size(gfx).0, tall);
    let around = margin(content.shadows(look.0), scale);
    let side = px(around, scale);
    let total = (
        (px(size.0, scale) + 2 * side) as u32,
        (px(size.1, scale) + 2 * side) as u32,
    );
    if !slot.as_mut().is_some_and(|s| s.fit(total)) {
        // La liste de suggestions change de hauteur à chaque lettre : un peu de réserve.
        *slot = Surface::new((total.0, total.1.next_multiple_of(256)));
        slot.as_mut()?.fit(total);
    }
    let surface = slot.as_mut()?;
    content.shadow(surface.pixels(), total, side, scale, look.0);
    // La flèche d'une infobulle dépasse de son panneau.
    let edge = (side - px(8.0, scale)).max(0);
    let area = windows::Win32::Foundation::RECT {
        left: edge,
        top: edge,
        right: total.0 as i32 - edge,
        bottom: total.1 as i32 - edge,
    };
    // Un échec laisse l'ombre seule ; la cible Direct2D est recréée au prochain dessin.
    let _ = gfx.paint(surface.dc, area, scale, |c| {
        c.shifted(around, around, |c| {
            content.paint(c, size, look.0, look.1, light)
        });
    });
    Some(side)
}

/// Dessine un contenu sans l'afficher : polices, ombre et cible Direct2D seront prêtes quand il
/// s'ouvrira vraiment.
pub fn rehearse(gfx: &Gfx, content: &Content, look: Look, scale: f32) {
    let tall = content.size(gfx).1;
    compose(gfx, (content, tall), look, 1.0, scale, &mut None);
}

fn px(dip: f32, scale: f32) -> i32 {
    (dip * scale).round() as i32
}

unsafe extern "system" fn popup_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: appel par défaut avec les arguments reçus.
    let default = || unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    let Some(popup) = find(hwnd) else {
        return default();
    };
    let Some(app) = controller::app() else {
        return default();
    };
    let gfx = &app.window.gfx;
    let interactive = popup.kind != Kind::Passive && !popup.closing.get();
    let question = popup.kind == Kind::Question;
    // Sur le verre, le fond du champ est transparent et la souris le traverserait : la surface, qui la
    // reçoit, la lui rend.
    let glass = popup.content.borrow().glass();
    if interactive && glass {
        let entry = popup.content.borrow().entry();
        let over = |at| {
            let (x, y) = popup.local(at);
            entry.is_some_and(|row| row.contains(x, y))
        };
        match msg {
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP | WM_RBUTTONDOWN
            | WM_RBUTTONUP
                if over(point(lparam)) =>
            {
                let (x, y) = point(lparam);
                let (edit, mut at) = (app.window.address.hwnd, POINT { x, y });
                popup.hover(gfx, None, false);
                // SAFETY: fenêtres vivantes de ce thread ; le point passe d'un repère à l'autre.
                unsafe {
                    MapWindowPoints(hwnd, edit, &mut at, 1);
                    let at = (at.y as u16 as u32) << 16 | at.x as u16 as u32;
                    return SendMessageW(edit, msg, wparam, at as i32 as LPARAM);
                }
            }
            WM_SETCURSOR => {
                let mut at = POINT::default();
                // SAFETY: structure valide ; curseurs du système.
                unsafe {
                    GetCursorPos(&mut at);
                    ScreenToClient(hwnd, &mut at);
                    let shape = if over((at.x, at.y)) {
                        IDC_IBEAM
                    } else {
                        IDC_ARROW
                    };
                    SetCursor(LoadCursorW(ptr::null_mut(), shape));
                }
                return 1;
            }
            _ => {}
        }
    }
    match msg {
        WM_MOUSEACTIVATE if !popup.takes_keyboard() => MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => {
            let (x, y) = point(lparam);
            let mut at = POINT { x, y };
            // SAFETY: structure valide.
            unsafe { ScreenToClient(hwnd, &mut at) };
            let (x, y) = popup.local((at.x, at.y));
            let (width, height) = popup.content.borrow().size(gfx);
            // L'ombre laisse passer les clics vers ce qu'elle recouvre, et la lumière vers le champ.
            // ponytail: Windows ne pose cette question qu'à nos fenêtres. Un autre programme qui demande
            // ce qui est sous la souris trouve la liste au lieu du champ éclairé ; le contrôle devrait
            // porter lui-même la lumière (`WM_CTLCOLOREDIT`) pour que le trou reste vide.
            let field = popup.content.borrow().field().filter(|_| !glass);
            let inside = interactive
                && Rect::new(0.0, 0.0, width, height).contains(x, y)
                && !field.is_some_and(|field| field.contains(x, y));
            if inside {
                HTCLIENT as LRESULT
            } else {
                HTTRANSPARENT as LRESULT
            }
        }
        WM_MOUSEMOVE if interactive => {
            // Windows envoie aussi ce message quand la surface s'ouvre ou change sous une souris immobile.
            if cursor() != popup.pointer.get() {
                let down = key_down(VK_LBUTTON);
                popup.hover(gfx, popup.hit(point(lparam)), down);
                super::win32::track_leave(hwnd, 0);
            }
            0
        }
        WM_MOUSELEAVE if interactive => {
            popup.hover(gfx, None, false);
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if interactive => {
            popup.hover(gfx, popup.hit(point(lparam)), true);
            0
        }
        WM_LBUTTONUP if interactive => {
            let line = popup.hit(point(lparam));
            popup.hover(gfx, line, false);
            popup.choose(line);
            0
        }
        WM_KEYDOWN if interactive => {
            let settling = popup.settling();
            match wparam as u16 {
                VK_UP | VK_LEFT => popup.step(gfx, true),
                VK_DOWN | VK_RIGHT => popup.step(gfx, false),
                VK_TAB => popup.step(gfx, super::util::mods().shift),
                VK_HOME => popup.select(gfx, |layout, _| layout.step(None, false)),
                VK_END => popup.select(gfx, |layout, _| layout.step(None, true)),
                VK_RETURN | VK_SPACE if !settling => {
                    // La touche qui a ouvert ce menu est peut-être encore enfoncée.
                    if lparam & REPEAT == 0 {
                        popup.choose(popup.chosen());
                    }
                }
                VK_ESCAPE => popup.cancel(),
                // Une phrase en cours de frappe ne doit pas répondre par son prochain espace.
                _ if settling => popup.opened.set(now()),
                _ => {}
            }
            0
        }
        // Alt+F4 maintenu : la touche qui vient d'ouvrir la question ne la referme pas.
        WM_SYSKEYDOWN if question && wparam as u16 == VK_F4 && lparam & REPEAT != 0 => 0,
        WM_SYSKEYDOWN if interactive && matches!(wparam as u16, VK_MENU | VK_F10) => {
            if lparam & REPEAT == 0 && !question {
                popup.cancel();
            }
            0
        }
        // Alt+F4.
        WM_CLOSE if question => {
            if interactive {
                popup.cancel();
            }
            0
        }
        WM_ACTIVATE if question => {
            let how = u32::from(wparam as u16);
            // Revenue devant sans clic, elle peut encore tomber en pleine frappe.
            if how == WA_ACTIVE {
                popup.opened.set(now());
            }
            // La fenêtre principale a l'aspect d'une fenêtre active tant que sa question l'est.
            if popup.owner == app.window.hwnd && lparam as HWND != popup.owner {
                let active = how != WA_INACTIVE;
                super::win32::set_active(&app, active);
                // SAFETY: fenêtre propriétaire vivante, même thread.
                unsafe { SendMessageW(popup.owner, WM_NCACTIVATE, active.into(), 0) };
            }
            default()
        }
        WM_ACTIVATE if popup.kind == Kind::Menu && wparam as u16 == WA_INACTIVE as u16 => {
            controller::popup_closed(&popup);
            popup.close(false);
            if lparam as HWND != popup.owner {
                // Une autre application passe devant : la fenêtre principale, déjà inactive
                // pour Windows, n'en est pas informée.
                super::win32::set_active(&app, false);
                // SAFETY: fenêtre propriétaire vivante, même thread.
                unsafe { SendMessageW(popup.owner, WM_NCACTIVATE, 0, 0) };
            }
            0
        }
        // L'écran de la question peut disparaître, alors que sa fenêtre désactivée l'attend.
        WM_DISPLAYCHANGE if question => {
            let (width, height) = popup.content.borrow().size(gfx);
            let size = (px(width, popup.scale), px(height, popup.scale));
            let at = super::win32::on_screen(popup.owner, popup.origin.get(), size);
            popup.origin.set(at);
            popup.present();
            0
        }
        WM_APP_FRAME => {
            let (time, glow) = (now(), popup.glow.get());
            let tall = popup.tall.get();
            let done = popup.fade.get().done(time) && glow.done(time) && tall.done(time);
            if glow.value(time) == popup.light.get() && tall.value(time) == popup.drawn.get() {
                popup.present();
            } else {
                popup.render(gfx);
            }
            if !done {
                clock::drawn(hwnd);
                return 0;
            }
            clock::stop(hwnd);
            if popup.closing.get() {
                // SAFETY: fenêtre de cette surface, invisible désormais.
                unsafe { DestroyWindow(hwnd) };
            }
            0
        }
        WM_GETOBJECT if interactive => {
            accessibility::answer(hwnd, wparam, lparam).unwrap_or_else(default)
        }
        WM_NCDESTROY => {
            clock::stop(hwnd);
            if popup.kind != Kind::Passive {
                accessibility::release(hwnd);
            }
            OPEN.with_borrow_mut(|open| open.retain(|p| p.hwnd != hwnd));
            default()
        }
        _ => default(),
    }
}

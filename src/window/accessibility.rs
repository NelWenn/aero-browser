//! Coque lisible par les lecteurs d'écran (UI Automation).
//!
//! Direct2D ne publie ni nom ni rôle : chaque zone activable de la fenêtre et chaque ligne de menu
//! devient ici un élément nommé, activable et atteignable au clavier. La page et le champ d'adresse
//! publient les leurs eux-mêmes. Un élément ne retient que sa fenêtre et son identifiant ; le reste
//! est relu à chaque question, il ne peut donc pas désigner un onglet détruit.
//!
//! ponytail: liste à plat, sans conteneur d'onglets ; seules les surfaces flottantes annoncent leurs
//! changements de structure. Périmètre complet prévu à l'étape 5 de `docs/UI_DESIGN.md`.

// Noms des constantes de Windows, employées comme motifs.
#![allow(non_upper_case_globals)]

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ptr;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::core::{BOOL, BSTR, Error, HRESULT, IUnknown, Result, implement};
use windows_core::IUnknownImpl;
use windows_sys::Win32::Foundation::{HWND as Window, RECT};

use super::popup::{self, Kind};
use super::win32;
use crate::app::controller::{self, App};
use crate::app::state::Event;
use crate::lang::tr;
use crate::ui::layout::Hit;

/// Zone de la fenêtre principale ou ligne d'une surface flottante.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    Zone(Hit),
    /// Rang d'une ligne et empreinte de ce qu'elle fait (`Popup::id`) : des prédictions qui arrivent
    /// prennent la place d'autres lignes, et un outil garde celles qu'il a lues.
    Line(usize, u64),
}

/// Ce qu'un élément annonce.
pub struct Node {
    pub name: String,
    /// Raccourci ou domaine, lu après le nom.
    pub help: String,
    pub role: UIA_CONTROLTYPE_ID,
    /// À l'écran, en pixels.
    pub rect: RECT,
    pub visible: bool,
    pub enabled: bool,
    pub focusable: bool,
    pub focused: bool,
    pub selected: bool,
}

/// Les objets vivent sur le thread de la fenêtre : COM y ramène chaque appel.
const OPTIONS: ProviderOptions =
    ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0);

fn error(code: u32) -> Error {
    HRESULT(code as i32).into()
}

fn ids(window: Window) -> Vec<Id> {
    if let Some(popup) = popup::find(window) {
        return popup.ids();
    }
    let app = controller::app().filter(|app| app.window.hwnd == window);
    app.map_or_else(Vec::new, |app| {
        win32::zones(&app).into_iter().map(Id::Zone).collect()
    })
}

fn node(window: Window, id: Id) -> Option<Node> {
    match id {
        Id::Zone(hit) => win32::describe(&*controller::app()?, hit),
        Id::Line(index, _) => {
            let popup = popup::find(window).filter(|popup| popup.id(index) == Some(id))?;
            popup.describe(index)
        }
    }
}

/// Réponse à `WM_GETOBJECT`. `None` : laisser Windows répondre.
pub fn answer(window: Window, wparam: usize, lparam: isize) -> Option<isize> {
    if lparam as i32 != UiaRootObjectId {
        return None;
    }
    let root: IRawElementProviderSimple = Root(window).into();
    // SAFETY: fenêtre vivante de ce thread ; UI Automation prend sa propre référence.
    let answer =
        unsafe { UiaReturnRawElementProvider(HWND(window), WPARAM(wparam), LPARAM(lparam), &root) };
    Some(answer.0)
}

/// La fenêtre disparaît : UI Automation oublie ses éléments.
pub fn release(window: Window) {
    // SAFETY: appel documenté pour `WM_DESTROY`, sans effet si rien n'a été publié.
    unsafe { UiaReturnRawElementProvider(HWND(window), WPARAM(0), LPARAM(0), None) };
}

/// Annonce l'élément qui vient de recevoir le clavier.
pub fn focused(window: Window, id: Id) {
    // SAFETY: appels documentés, sans effet quand aucun outil n'écoute.
    unsafe {
        if UiaClientsAreListening().as_bool() {
            let element: IRawElementProviderSimple = Element { window, id }.into();
            let _ = UiaRaiseAutomationEvent(&element, UIA_AutomationFocusChangedEventId);
        }
    }
}

/// Annonce que d'autres lignes ont pris la place de celles d'une surface.
pub fn rearranged(window: Window) {
    // SAFETY: comme `focused` ; ce changement-là ne nomme aucun élément.
    unsafe {
        if UiaClientsAreListening().as_bool() {
            let root: IRawElementProviderSimple = Root(window).into();
            let change = StructureChangeType_ChildrenInvalidated;
            let _ = UiaRaiseStructureChangedEvent(&root, change, ptr::null_mut(), 0);
        }
    }
}

/// Fait lire un texte qui ne prend pas le clavier : notification, suggestion choisie.
pub fn say(window: Window, text: &str) {
    // SAFETY: comme `focused`.
    unsafe {
        if UiaClientsAreListening().as_bool() {
            let root: IRawElementProviderSimple = Root(window).into();
            let _ = UiaRaiseNotificationEvent(
                &root,
                NotificationKind_ActionCompleted,
                NotificationProcessing_MostRecent,
                &BSTR::from(text),
                &BSTR::from("aero"),
            );
        }
    }
}

/// Racine : la fenêtre elle-même. Windows y ajoute ses fenêtres enfants (page, champ d'adresse).
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot,
    IRawElementProviderHwndOverride,
    Agile = false
)]
struct Root(Window);

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(Error::empty())
    }

    /// La fenêtre principale garde le nom et le rôle que Windows lui donne.
    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let popup = popup::find(self.0);
        let kind = popup.as_ref().map(|popup| popup.kind);
        Ok(match (kind, property) {
            (Some(Kind::Menu), UIA_ControlTypePropertyId) => UIA_MenuControlTypeId.0.into(),
            (Some(Kind::Question), UIA_ControlTypePropertyId) => UIA_WindowControlTypeId.0.into(),
            (Some(Kind::Question), UIA_IsDialogPropertyId) => true.into(),
            (Some(_), UIA_ControlTypePropertyId) => UIA_ListControlTypeId.0.into(),
            (Some(_), UIA_NamePropertyId) => {
                popup.map(|p| p.name()).unwrap_or_default().as_str().into()
            }
            // Un seul élément a le clavier : pas la fenêtre et sa zone à la fois.
            (_, UIA_HasKeyboardFocusPropertyId) if self.find(|n| n.focused).is_some() => {
                false.into()
            }
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        // SAFETY: échoue proprement si la fenêtre n'existe plus.
        unsafe { UiaHostProviderFromHwnd(HWND(self.0)) }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let ids = ids(self.0);
        let id = match direction {
            NavigateDirection_FirstChild => ids.first(),
            NavigateDirection_LastChild => ids.last(),
            _ => None,
        };
        id.map(|&id| fragment(self.0, id)).ok_or_else(Error::empty)
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(ptr::null_mut())
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.to_interface())
    }
}

impl Root_Impl {
    /// Dernier élément correspondant : une croix de fermeture passe avant son onglet.
    fn find(&self, test: impl Fn(&Node) -> bool) -> Option<IRawElementProviderFragment> {
        let found = |id: &Id| node(self.0, *id).is_some_and(|n| test(&n));
        let id = ids(self.0).into_iter().rev().find(found)?;
        Some(fragment(self.0, id))
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let (x, y) = (x as i32, y as i32);
        let under = |n: &Node| {
            let r = &n.rect;
            n.visible && (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
        };
        Ok(self.find(under).unwrap_or_else(|| self.to_interface()))
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        self.find(|n| n.focused).ok_or_else(Error::empty)
    }
}

impl IRawElementProviderHwndOverride_Impl for Root_Impl {
    /// Windows publie le champ d'adresse sans nom : AERO ne complète que celui-ci.
    fn GetOverrideProviderForHwnd(&self, child: HWND) -> Result<IRawElementProviderSimple> {
        let address = controller::app().map(|app| app.window.address.hwnd);
        if address == Some(child.0) {
            Ok(AddressName.into())
        } else {
            Err(Error::empty())
        }
    }
}

#[implement(IRawElementProviderSimple, Agile = false)]
struct AddressName;

impl IRawElementProviderSimple_Impl for AddressName_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS | ProviderOptions_OverrideProvider)
    }

    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(Error::empty())
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match property {
            UIA_NamePropertyId => tr("Address and search").into(),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        Err(Error::empty())
    }
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IInvokeProvider,
    ISelectionItemProvider,
    Agile = false
)]
struct Element {
    window: Window,
    id: Id,
}

fn fragment(window: Window, id: Id) -> IRawElementProviderFragment {
    Element { window, id }.into()
}

impl Element_Impl {
    fn node(&self) -> Result<Node> {
        node(self.window, self.id).ok_or_else(|| error(UIA_E_ELEMENTNOTAVAILABLE))
    }

    fn app(&self) -> Result<std::rc::Rc<App>> {
        controller::app().ok_or_else(|| error(UIA_E_ELEMENTNOTAVAILABLE))
    }
}

impl IRawElementProviderSimple_Impl for Element_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        match pattern {
            UIA_InvokePatternId => Ok(self.to_interface::<IInvokeProvider>().into()),
            UIA_SelectionItemPatternId
                if matches!(self.id, Id::Zone(Hit::Tab(_) | Hit::Favorite(_))) =>
            {
                Ok(self.to_interface::<ISelectionItemProvider>().into())
            }
            _ => Err(Error::empty()),
        }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let node = self.node()?;
        Ok(match property {
            UIA_NamePropertyId => node.name.as_str().into(),
            UIA_HelpTextPropertyId => node.help.as_str().into(),
            UIA_ControlTypePropertyId => node.role.0.into(),
            UIA_IsEnabledPropertyId => node.enabled.into(),
            UIA_IsKeyboardFocusablePropertyId => node.focusable.into(),
            UIA_HasKeyboardFocusPropertyId => node.focused.into(),
            UIA_IsOffscreenPropertyId => (!node.visible).into(),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        Err(Error::empty())
    }
}

impl IRawElementProviderFragment_Impl for Element_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        if direction == NavigateDirection_Parent {
            return Ok(Root(self.window).into());
        }
        let ids = ids(self.window);
        let at = ids.iter().position(|id| *id == self.id);
        let next = match direction {
            NavigateDirection_NextSibling => at.map(|at| at + 1),
            NavigateDirection_PreviousSibling => at.and_then(|at| at.checked_sub(1)),
            _ => None,
        };
        next.and_then(|at| ids.get(at))
            .map(|&id| fragment(self.window, id))
            .ok_or_else(Error::empty)
    }

    /// Identité stable d'un élément dans sa fenêtre.
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let mut hasher = DefaultHasher::new();
        self.id.hash(&mut hasher);
        let hash = hasher.finish();
        let parts = [UiaAppendRuntimeId as i32, (hash >> 32) as i32, hash as i32];
        // SAFETY: tableau de trois entiers, indices valides ; l'appelant le libère.
        unsafe {
            let array = SafeArrayCreateVector(VT_I4, 0, parts.len() as u32);
            for (index, part) in (0i32..).zip(&parts) {
                SafeArrayPutElement(array, &index, ptr::from_ref(part).cast())?;
            }
            Ok(array)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let r = self.node()?.rect;
        Ok(UiaRect {
            left: r.left.into(),
            top: r.top.into(),
            width: (r.right - r.left).into(),
            height: (r.bottom - r.top).into(),
        })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        let app = self.app()?;
        if self.node()?.focusable {
            match self.id {
                Id::Zone(hit) => win32::focus_shell(&app, hit),
                Id::Line(index, _) => {
                    if let Some(popup) = popup::find(self.window) {
                        popup.focus_line(&app.window.gfx, index);
                    }
                }
            }
        }
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root(self.window).into())
    }
}

impl IInvokeProvider_Impl for Element_Impl {
    /// UI Automation exige une réponse immédiate : l'action attend son tour dans la file.
    fn Invoke(&self) -> Result<()> {
        let app = self.app()?;
        if !self.node()?.enabled {
            return Err(error(UIA_E_ELEMENTNOTENABLED));
        }
        match self.id {
            Id::Zone(hit) => {
                if let Some(command) = hit.command() {
                    app.post(Event::Command(command));
                }
            }
            Id::Line(index, _) => {
                if let Some(popup) = popup::find(self.window) {
                    popup.choose_later(&app.window.gfx, index);
                }
            }
        }
        Ok(())
    }
}

impl ISelectionItemProvider_Impl for Element_Impl {
    fn Select(&self) -> Result<()> {
        IInvokeProvider_Impl::Invoke(self)
    }

    fn AddToSelection(&self) -> Result<()> {
        IInvokeProvider_Impl::Invoke(self)
    }

    /// Un onglet est toujours actif.
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(error(UIA_E_INVALIDOPERATION))
    }

    fn IsSelected(&self) -> Result<BOOL> {
        Ok(self.node()?.selected.into())
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Err(Error::empty())
    }
}

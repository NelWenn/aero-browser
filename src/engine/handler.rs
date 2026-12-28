//! Gestionnaires CEF d'un navigateur (`CefClient`).
//!
//! Les rappels ne modifient jamais le modèle : ils déposent un événement dans la file du
//! contrôleur. Seul `do_close` détruit sur place la surface de son onglet, comme CEF le prévoit.

use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use cef::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_F4};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetWindowTextW, PostMessageW, SetWindowTextW, WM_CLOSE,
};

use crate::ai::brain::ENTER;
use crate::app::assistant;
use crate::app::controller::{self, App as Shell};
use crate::app::shortcuts::{Mods, shortcut};
use crate::app::state::{Command, Event, Favicon, PageAct, TabId, Target};
use crate::lang::tr;
use crate::logging::sanitize_url;
use crate::navigation::{
    CRASHED, DANGER, Page, display_parts, is_internal_scheme, is_web, keep_end, parse_internal,
    query_param,
};
use crate::pages::actions::{command, is_action};
use crate::ui::menu::question;
use crate::ui::theme::dominant;
use crate::window::util::{REPEAT, wide};
use crate::window::win32;
use crate::{log_debug, log_info, log_warn};

use super::forms;
use super::guard;
use super::tabs::{Origin, PANEL, steps};

/// Côté minimal demandé pour un favicon : net à 200 % dans une pastille de 20 DIP.
const FAVICON_SIZE: f32 = 40.0;
const FAVICON_MAX: u32 = 64;

fn text(value: Option<&CefString>) -> String {
    value.map(CefString::to_string).unwrap_or_default()
}

/// L'application et l'onglet de ce navigateur, s'il est encore rattaché.
fn attached(key: u32) -> Option<(Rc<Shell>, TabId)> {
    debug_assert_ne!(currently_on(ThreadId::UI), 0);
    let app = controller::app()?;
    let tab = app.tabs.tab_of(key)?;
    Some((app, tab))
}

/// Une page d'AERO demande une action. La clé ne quitte pas ces pages : elles seules agissent.
fn act(app: &Shell, tab: TabId, query: Option<&str>) {
    let options = app.state.borrow().options;
    match query.and_then(|query| command(query, &app.key, options)) {
        Some(command) => app.post(Event::PageAction { tab, command }),
        None => {
            log_warn!("internal_action_blocked");
            // La page montre déjà ce qu'elle demandait : elle revient à ce qui est vrai.
            app.refresh_page(tab);
        }
    }
}

// Demande du script de l'accueil, reçue sur un autre fil (`scheme`).
wrap_task! {
    pub struct Asked {
        browser: i32,
        url: String,
    }

    impl Task {
        fn execute(&self) {
            let Some(app) = controller::app() else { return };
            if let Some(tab) = app.tabs.tab_in(self.browser) {
                act(&app, tab, parse_internal(&self.url).and_then(|(_, query)| query));
            }
        }
    }
}

/// Modificateurs tenus pendant une touche (`cef_event_flags_t`).
fn mods_of(event: &KeyEvent) -> Mods {
    let held = |bit: u32| event.modifiers & (1 << bit) != 0;
    Mods {
        shift: held(1),
        ctrl: held(2),
        alt: held(3),
    }
}

/// Vrai pour le panneau de l'assistant, avec l'application.
fn panel(key: u32) -> Option<Rc<Shell>> {
    attached(key)
        .filter(|(_, tab)| *tab == PANEL)
        .map(|(app, _)| app)
}

/// Ouvre un lien du panneau à côté de la page affichée, comme un lien de cette page : lui-même ne
/// quitte jamais sa conversation.
fn beside(app: &Shell, url: String, background: bool) {
    let tab = app.state.borrow().active_id();
    if let Some(tab) = tab.filter(|_| is_web(&url)) {
        app.post(Event::OpenedByPage {
            tab,
            url,
            background,
            browser: None,
        });
    }
}

fn notify(key: u32, event: impl FnOnce(TabId) -> Event) {
    if let Some((app, tab)) = attached(key) {
        app.post(event(tab));
    }
}

/// Titre d'une fenêtre indépendante ouverte par une page. Il commence par le site, sans quoi la
/// page pourrait se faire passer pour un autre. `title` est absent quand seule l'adresse change.
fn name_window(browser: Option<&mut Browser>, url: &str, title: Option<&str>) {
    let Some((app, host)) = controller::app().zip(browser.and_then(|b| b.host())) else {
        return;
    };
    // SAFETY: fenêtre CEF vivante pendant le rappel.
    let window = unsafe { GetAncestor(host.window_handle().0.cast(), GA_ROOT) };
    // Un onglet qui vient d'être détaché appartient encore à la fenêtre principale.
    if window == app.window.hwnd {
        return;
    }
    // Assez court pour la plus petite largeur accordée à ces fenêtres.
    let mut site = keep_end(&display_parts(url).0, 24);
    if site.is_empty() {
        site.push_str(tr("Unknown address"));
    } else if url.starts_with("http://") {
        site.push_str(tr(" (not secure)"));
    }
    let mut current = [0u16; 128];
    // SAFETY: tampon de la taille annoncée.
    let len = unsafe { GetWindowTextW(window, current.as_mut_ptr(), current.len() as i32) };
    let current = String::from_utf16_lossy(&current[..len.max(0) as usize]);
    let name = match title.map(str::trim) {
        Some(title) if !title.is_empty() => format!("{site} – {title}"),
        None if current == site || current.starts_with(&format!("{site} – ")) => return,
        _ => site,
    };
    // SAFETY: chaîne terminée par zéro.
    unsafe { SetWindowTextW(window, wide(&name).as_ptr()) };
}

fn is_main(frame: Option<&mut Frame>) -> bool {
    frame.is_some_and(|f| f.is_main() == 1)
}

wrap_client! {
    pub struct AeroClient {
        key: u32,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(AeroDisplayHandler::new(self.key))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(AeroLifeSpanHandler::new(self.key))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(AeroLoadHandler::new(self.key))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(AeroRequestHandler::new(self.key))
        }

        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(AeroKeyboardHandler::new(self.key))
        }

        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(AeroFocusHandler::new(self.key))
        }

        fn jsdialog_handler(&self) -> Option<JsdialogHandler> {
            Some(AeroDialogHandler::new(self.key))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(AeroDownloadHandler::new(self.key))
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(AeroMenuHandler::new(self.key))
        }

        fn audio_handler(&self) -> Option<AudioHandler> {
            Some(AeroAudioHandler::new(self.key))
        }

        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(AeroPermissionHandler::new())
        }

        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> i32 {
            let sent = frame.zip(message).filter(|_| source_process == ProcessId::RENDERER);
            let Some((frame, message)) = sent else { return 1 };
            if guard::named(frame, message) {
            } else if forms::is_draft(message) {
                notify(self.key, Event::Draft);
            } else if let Some(form) = forms::read(frame, message) {
                notify(self.key, |tab| Event::Form { tab, form });
            }
            1
        }
    }
}

wrap_audio_handler! {
    struct AeroAudioHandler {
        key: u32,
    }

    impl AudioHandler {
        /// Appelé chaque fois que la page se fait entendre. Zéro : AERO n'enregistre pas le son,
        /// ce qui le couperait.
        fn audio_parameters(
            &self,
            _browser: Option<&mut Browser>,
            _params: Option<&mut AudioParameters>,
        ) -> i32 {
            notify(self.key, Event::Heard);
            0
        }
    }
}

wrap_display_handler! {
    struct AeroDisplayHandler {
        key: u32,
    }

    impl DisplayHandler {
        fn on_address_change(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            if !is_main(frame) {
                return;
            }
            let url = text(url);
            log_debug!("address_change", url = sanitize_url(&url));
            if attached(self.key).is_none() {
                return name_window(browser, &url, None);
            }
            notify(self.key, |tab| Event::Address { tab, url });
        }

        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let title = text(title);
            // Ne jamais journaliser le contenu du titre : seulement sa présence.
            log_debug!("title_change", present = !title.trim().is_empty());
            if attached(self.key).is_none() {
                let frame = browser.as_ref().and_then(|b| b.main_frame());
                let url = frame.map(|f| CefString::from(&f.url()).to_string()).unwrap_or_default();
                return name_window(browser, &url, Some(&title));
            }
            notify(self.key, |tab| Event::Title { tab, title });
        }

        /// L'accueil n'a que ce mot à dire à AERO ; rien d'autre n'est lu ni gardé.
        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: i32,
        ) -> i32 {
            if let Some((app, _)) = attached(self.key) {
                if app.state.borrow().arriving() && text(message) == "aero:painted" {
                    app.window.painted();
                }
            }
            0
        }

        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let url = icon_urls.and_then(|list| std::mem::take(list).into_iter().next());
            if let (Some(url), Some(host)) = (url, browser.and_then(|b| b.host())) {
                notify(self.key, Event::IconDue);
                let mut callback = FaviconCallback::new(self.key);
                host.download_image(Some(&CefString::from(url.as_str())), 1, FAVICON_MAX, 0, Some(&mut callback));
            }
        }

        fn on_media_access_change(&self, _browser: Option<&mut Browser>, video: i32, audio: i32) {
            if let Some(app) = controller::app() {
                app.tabs.capturing(self.key, video != 0 || audio != 0);
            }
        }

        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: i32) {
            if let Some((app, _)) = attached(self.key).filter(|(app, _)| app.tabs.is_shown(self.key)) {
                win32::page_fullscreen(&app, fullscreen != 0);
            }
        }
    }
}

wrap_download_image_callback! {
    struct FaviconCallback {
        key: u32,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(
            &self,
            _image_url: Option<&CefString>,
            _http_status_code: i32,
            image: Option<&mut Image>,
        ) {
            let icon = image.and_then(|image| decode(image, None)).map(Rc::new);
            notify(self.key, |tab| Event::Icon { tab, icon });
        }
    }
}

/// Relit une icône gardée. `app::icons` a vérifié la taille qu'elle annonce.
pub fn revive(png: &[u8]) -> Option<Favicon> {
    let image = image_create()?;
    (image.add_png(1.0, Some(png)) != 0).then(|| decode(&image, Some(png)))?
}

/// Contenu d'une valeur de CEF.
fn bytes(value: &BinaryValue) -> &[u8] {
    let data = value.raw_data().cast::<u8>();
    if data.is_null() {
        return &[];
    }
    // SAFETY: le tampon vit autant que `value` et contient `size` octets.
    unsafe { std::slice::from_raw_parts(data, value.size()) }
}

/// `png` : la même image, si elle est déjà compressée.
fn decode(image: &Image, png: Option<&[u8]>) -> Option<Favicon> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let scale = (FAVICON_SIZE / image.width().max(1) as f32).max(1.0);
    let (mut width, mut height) = (0, 0);
    let bitmap = image.as_bitmap(
        scale,
        ColorType::BGRA_8888,
        AlphaType::PREMULTIPLIED,
        Some(&mut width),
        Some(&mut height),
    )?;
    let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    let size = width as usize * height as usize * 4;
    let bgra = bytes(&bitmap)
        .get(..size)
        .filter(|b| !b.is_empty())?
        .to_vec();
    let png = png.map(<[u8]>::to_vec).or_else(|| {
        let png = image.as_png(scale, 1, None, None)?;
        Some(bytes(&png).to_vec())
    });
    Some(Favicon {
        id: NEXT.fetch_add(1, Ordering::Relaxed),
        width,
        height,
        tint: dominant(&bgra),
        bgra,
        png: png.unwrap_or_default(),
    })
}

wrap_life_span_handler! {
    struct AeroLifeSpanHandler {
        key: u32,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: i32,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: i32,
            popup_features: Option<&PopupFeatures>,
            window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            let Some(app) = controller::app() else { return 1 };
            let url = text(target_url);
            let from = browser.and_then(|b| b.main_frame()).map(|f| CefString::from(&f.url()).to_string());
            let danger = guard::refuses(&url);
            let ad = !danger && guard::stops_popup(&url, &from.unwrap_or_default());
            if user_gesture == 0 || ad || is_internal_scheme(&url) {
                log_info!("popup_blocked", user_gesture = user_gesture != 0);
                if app.tabs.is_shown(self.key) {
                    app.post(Event::Notice("Pop-up window blocked"));
                }
                return 1;
            }
            if app.tabs.is_panel(self.key) {
                beside(&app, url, target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB);
                return 1;
            }
            let Some(tab) = app.tabs.tab_of(self.key) else {
                // Lien d'une fenêtre indépendante : il s'ouvre dans la fenêtre principale.
                if is_web(&url) {
                    app.post(Event::Command(Command::OpenInNewTab(url)));
                }
                return 1;
            };
            let background = target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB;
            // Refusée sitôt créée, elle resterait vide : un onglet d'AERO sait avertir.
            if danger {
                app.post(Event::OpenedByPage { tab, url, background, browser: None });
                return 1;
            }
            let origin = if target_disposition == WindowOpenDisposition::NEW_POPUP {
                Origin::Window
            } else {
                Origin::Tab { opener: tab, url, background }
            };
            let (new_client, new_window) = app.tabs.expect(origin);
            // Sans client dédié, la nouvelle page enverrait ses événements à cet onglet.
            if let Some(slot) = client {
                *slot = Some(new_client);
            }
            match (window_info, new_window, popup_features) {
                (Some(slot), Some(info), _) => *slot = info,
                (Some(slot), None, Some(f)) => {
                    // CEF prendrait pour des pixels les dimensions données par la page.
                    let given = |set: i32, value: i32| (set != 0).then_some(value);
                    let size = (given(f.width_set, f.width), given(f.height_set, f.height));
                    let at = (given(f.x_set, f.x), given(f.y_set, f.y));
                    let r = win32::page_window(&app, size, at);
                    slot.bounds = Rect { x: r.x as i32, y: r.y as i32, width: r.w as i32, height: r.h as i32 };
                }
                _ => {}
            }
            0
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let (Some(app), Some(browser)) = (controller::app(), browser) {
                app.tabs.created(&app, self.key, browser);
            }
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> i32 {
            match (controller::app(), browser) {
                (Some(app), Some(browser)) => app.tabs.closing(&app, self.key, browser).into(),
                _ => 0,
            }
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                guard::forget(browser);
            }
            if let Some(app) = controller::app() {
                app.tabs.closed(&app, self.key);
            }
        }
    }
}

wrap_load_handler! {
    struct AeroLoadHandler {
        key: u32,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: i32,
            can_go_back: i32,
            can_go_forward: i32,
        ) {
            let (loading, mut browser) = (is_loading != 0, browser);
            // CEF compte les pages d'erreur comme des visites.
            let (back, forward) = browser.as_deref_mut().map_or((None, None), |b| steps(b));
            let (can_back, can_forward) = (can_go_back != 0 && back.is_some(), can_go_forward != 0 && forward.is_some());
            log_info!("loading_state", loading = loading, can_go_back = can_back, can_go_forward = can_forward);
            if let Some((app, tab)) = attached(self.key).filter(|_| !loading) {
                let arriving = app.state.borrow().arriving();
                if app.window.announce(arriving) {
                    app.tabs.hush(true);
                }
                app.tabs.loaded(&app, self.key);
                if let Some(frame) = browser.and_then(|b| b.main_frame()) {
                    if assistant::enters(&app, tab, &CefString::from(&frame.url()).to_string()) {
                        frame.execute_java_script(Some(&CefString::from(ENTER)), None, 0);
                    }
                }
            }
            notify(self.key, |tab| Event::Loading { tab, loading, can_back, can_forward });
        }

        fn on_load_start(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _transition_type: TransitionType,
        ) {
            if let (Some(browser), Some(frame)) = (browser, frame.as_deref()) {
                guard::cover(browser, frame);
            }
            let url = frame.filter(|f| f.is_main() == 1).map(|f| CefString::from(&f.url()).to_string());
            if let (Some(url), Some(app)) = (url, controller::app()) {
                app.tabs.ready(&app, self.key, parse_internal(&url).map(|(page, _)| page));
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            let code = sys::cef_errorcode_t::from(error_code);
            let url = text(failed_url);
            let number = code as i32;
            if code == sys::cef_errorcode_t::ERR_ABORTED {
                log_debug!("load_error_aborted", code = number, url = sanitize_url(&url));
                return;
            }
            let error = text(error_text);
            // Une iframe en échec garde sa propre page d'erreur Chromium.
            if !is_main(frame) {
                log_debug!("load_error_subframe", code = number, error = error, url = sanitize_url(&url));
                return;
            }
            log_warn!("load_error_main_frame", code = number, error = error, url = sanitize_url(&url));
            notify(self.key, |tab| Event::LoadFailed { tab, code: number, url });
        }
    }
}

wrap_request_handler! {
    struct AeroRequestHandler {
        key: u32,
    }

    impl RequestHandler {
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            is_redirect: i32,
        ) -> i32 {
            let (Some(frame), Some(request)) = (frame, request) else { return 0 };
            let url = CefString::from(&request.url()).to_string();
            let from = CefString::from(&frame.url()).to_string();
            let by_shell = started_by_shell(request.transition_type());
            if let (false, Some((Page::Error, Some(query)))) = (by_shell, parse_internal(&from)) {
                // « Réessayer » a le même effet que F5.
                if query_param(query, "url").as_deref() == Some(url.as_str()) {
                    if let Some((app, _)) = attached(self.key) {
                        app.post(Event::Command(Command::Reload { hard: false }));
                    }
                    return 1;
                }
            }
            // Partout, cadres et fenêtres compris : cette adresse ne s'ouvre jamais.
            let main = attached(self.key).filter(|_| frame.is_main() == 1);
            if assistant::agreed(main.map(|(_, tab)| tab), &from, &url) {
                return 1;
            }
            if let Some(app) = panel(self.key) {
                // Ses actions passent ; tout autre départ s'ouvre ailleurs ou se perd : lien d'une
                // source, réglages d'AERO, fichier lâché par mégarde.
                match parse_internal(&url) {
                    Some((page, None)) if page != Page::Chat && !by_shell => {
                        app.post(Event::Command(Command::OpenPage(page)));
                        return 1;
                    }
                    Some((page, query)) if page == Page::Chat || query.is_some_and(is_action) => {}
                    _ => {
                        beside(&app, url, false);
                        return 1;
                    }
                }
            }
            if frame.is_main() == 1 {
                if guard::refuses(&url) {
                    log_info!("danger_blocked");
                    match (attached(self.key), controller::app()) {
                        (Some((app, tab)), _) => app.post(Event::LoadFailed { tab, code: DANGER, url }),
                        // Une fenêtre indépendante laisse la place à un onglet, qui sait avertir.
                        (None, Some(app)) => {
                            app.post(Event::Unclaimed(self.key));
                            app.post(Event::Command(Command::OpenInNewTab(url)));
                        }
                        _ => {}
                    }
                    return 1;
                }
                if let Some(browser) = browser {
                    guard::forget(browser);
                }
            }
            if !is_internal_scheme(&url) {
                // Un favori choisi sur une page d'AERO ouvre son onglet, pas une copie.
                let listed = matches!(parse_internal(&from), Some((Page::NewTab | Page::Favorites, _)));
                if let Some((app, _)) = attached(self.key).filter(|_| listed && !by_shell) {
                    let index = {
                        let state = app.state.borrow();
                        state.space().favorites.iter().position(|f| f.url == url)
                    };
                    if let Some(index) = index {
                        app.post(Event::Command(Command::OpenFavorite(index)));
                        return 1;
                    }
                }
                return 0;
            }
            let trusted = by_shell || is_internal_scheme(&from);
            // Aucune page interne ne redirige : une redirection vient toujours d'un serveur.
            if frame.is_main() != 1 || is_redirect != 0 || !trusted {
                log_warn!("internal_page_blocked", main_frame = frame.is_main() == 1);
                return 1;
            }
            let Some((app, tab)) = attached(self.key) else { return 1 };
            if let Some((_, Some(query))) = parse_internal(&url).filter(|(_, q)| q.is_some_and(is_action)) {
                act(&app, tab, Some(query).filter(|_| !by_shell));
                return 1;
            }
            assistant::open(&app, tab, &url);
            app.refresh_pages(tab, parse_internal(&url).map(|(page, _)| page));
            0
        }

        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: i32,
        ) -> i32 {
            if target_disposition == WindowOpenDisposition::CURRENT_TAB {
                return 0;
            }
            // AERO rouvre lui-même ce lien : Chromium ne contrôle donc plus son schéma.
            let url = text(target_url);
            if user_gesture != 0 && is_web(&url) {
                let background = target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB;
                if let Some(app) = panel(self.key) {
                    beside(&app, url, background);
                    return 1;
                }
                notify(self.key, |tab| Event::OpenedByPage { tab, url, background, browser: None });
            }
            1
        }

        fn on_render_process_terminated(
            &self,
            _browser: Option<&mut Browser>,
            status: TerminationStatus,
            error_code: i32,
            _error_string: Option<&CefString>,
        ) {
            log_warn!("render_process_terminated", status = status.get_raw(), code = error_code);
            if let Some(app) = controller::app() {
                app.tabs.crashed(&app, self.key);
            }
            notify(self.key, |tab| Event::LoadFailed { tab, code: CRASHED, url: String::new() });
        }
    }
}

/// Navigation demandée par la coque, rechargement ou historique : jamais par une page web,
/// dont Chromium impose le type « lien ».
fn started_by_shell(transition: TransitionType) -> bool {
    const SOURCE_MASK: u32 = 0xFF;
    const FORWARD_BACK: u32 = 0x0100_0000;
    let raw = transition.get_raw() as u32;
    raw & FORWARD_BACK != 0
        || raw & SOURCE_MASK == TransitionType::EXPLICIT.get_raw() as u32
        || raw & SOURCE_MASK == TransitionType::RELOAD.get_raw() as u32
}

wrap_keyboard_handler! {
    struct AeroKeyboardHandler {
        key: u32,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            os_event: Option<&mut sys::MSG>,
            _is_keyboard_shortcut: Option<&mut i32>,
        ) -> i32 {
            let Some(event) = event else { return 0 };
            if event.type_ != KeyEventType::RAWKEYDOWN {
                return 0;
            }
            let mods = mods_of(event);
            let code = event.windows_key_code as u16;
            let repeat = os_event.is_some_and(|msg| msg.lParam as isize & REPEAT != 0);
            if let Some((app, _)) = attached(self.key) {
                return win32::key(&app, code, mods, repeat).into();
            }
            // Une fenêtre indépendante n'a pas de coque : seuls y ont un sens sa fermeture et la
            // sortie du plein écran, que CEF laisse à l'application.
            let window = controller::app().is_some_and(|app| app.tabs.is_window(self.key));
            let host = browser.filter(|_| window).and_then(|b| b.host());
            match (shortcut(code, mods), host) {
                (Some(Command::CloseActive), Some(host)) => {
                    // SAFETY: fenêtre vivante pendant le rappel ; même message que son bouton
                    // Fermer, traité plus tard.
                    unsafe { PostMessageW(host.window_handle().0.cast(), WM_CLOSE, 0, 0) };
                    1
                }
                (_, Some(host)) if code == VK_ESCAPE && host.is_fullscreen() != 0 => {
                    host.exit_fullscreen(0);
                    1
                }
                // Alt+F4 maintenu ne repose pas la question à laquelle il vient de répondre.
                (_, Some(_)) if repeat && mods.alt && code == VK_F4 => 1,
                _ => 0,
            }
        }

        /// Touche dont la page n'a rien fait. Échap arrête alors le chargement et Ctrl+P imprime,
        /// comme dans Chrome. Dans le panneau, Échap arrête la réponse, puis le ferme.
        fn on_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut sys::MSG>,
        ) -> i32 {
            const P: u16 = b'P' as u16;
            let ctrl = Mods { ctrl: true, ..Mods::default() };
            let pressed = event.filter(|e| e.type_ == KeyEventType::RAWKEYDOWN);
            let command = match pressed.map(|e| (e.windows_key_code as u16, mods_of(e))) {
                Some((VK_ESCAPE, mods)) if mods == Mods::default() => match panel(self.key) {
                    Some(app) => win32::leave_chat(&app),
                    None => Command::Stop,
                },
                Some((P, mods)) if mods == ctrl => Command::Page(PageAct::Print),
                _ => return 0,
            };
            notify(self.key, |_| Event::Command(command));
            1
        }
    }
}

wrap_focus_handler! {
    struct AeroFocusHandler {
        key: u32,
    }

    impl FocusHandler {
        fn on_take_focus(&self, _browser: Option<&mut Browser>, next: i32) {
            if let Some((app, _)) = attached(self.key) {
                win32::leave(&app, None, next == 0);
            }
        }

        fn on_set_focus(&self, _browser: Option<&mut Browser>, _source: FocusSource) -> i32 {
            // Une page qui se charge ne vole ni la saisie d'adresse ni l'onglet affiché.
            let Some((app, _)) = attached(self.key) else { return 0 };
            let allowed = if app.tabs.is_panel(self.key) {
                win32::chat_focus_allowed(&app)
            } else {
                app.tabs.is_shown(self.key) && win32::page_focus_allowed(&app)
            };
            i32::from(!allowed)
        }

        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            if let Some((app, tab)) = attached(self.key) {
                win32::page_focused(&app, tab == PANEL);
            }
        }
    }
}

wrap_permission_handler! {
    struct AeroPermissionHandler;

    impl PermissionHandler {
        /// Un cadre demande ses cookies : une connexion, des commentaires, un document partagé. Il ne
        /// le peut qu'après un clic en lui, et si son site a déjà été ouvert pour lui-même. Tout le
        /// reste garde la réponse de Chromium.
        fn on_show_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            _prompt_id: u64,
            _requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> i32 {
            let cookies = [PermissionRequestTypes::STORAGE_ACCESS, PermissionRequestTypes::TOP_LEVEL_STORAGE_ACCESS];
            let cookies = cookies.iter().fold(0, |all, kind| all | kind.get_raw() as u32);
            let Some(callback) = callback.filter(|_| requested_permissions & !cookies == 0) else { return 0 };
            log_info!("embedded_cookies_allowed");
            callback.cont(PermissionRequestResult::ACCEPT);
            1
        }
    }
}

wrap_jsdialog_handler! {
    struct AeroDialogHandler {
        key: u32,
    }

    impl JsdialogHandler {
        fn on_jsdialog(
            &self,
            _browser: Option<&mut Browser>,
            _origin_url: Option<&CefString>,
            _dialog_type: JsdialogType,
            _message_text: Option<&CefString>,
            _default_prompt_text: Option<&CefString>,
            _callback: Option<&mut JsdialogCallback>,
            suppress_message: Option<&mut i32>,
        ) -> i32 {
            // Le message d'un onglet masqué semblerait venir de la page affichée.
            let hidden = attached(self.key).is_some_and(|(app, _)| !app.tabs.is_shown(self.key));
            if let Some(suppress) = suppress_message {
                *suppress = hidden.into();
            }
            0
        }

        fn on_before_unload_dialog(
            &self,
            browser: Option<&mut Browser>,
            _message_text: Option<&CefString>,
            is_reload: i32,
            callback: Option<&mut JsdialogCallback>,
        ) -> i32 {
            let Some((browser, callback)) = browser.zip(callback) else { return 0 };
            let open = controller::app()
                .filter(|a| a.tabs.is_window(self.key) || a.tabs.tab_of(self.key).is_some());
            log_info!("unload_prompt", open = open.is_some());
            match open {
                Some(app) => {
                    let url = browser.main_frame().map(|f| CefString::from(&f.url()).to_string());
                    // Assez court pour que la fin du domaine reste visible dans le titre.
                    let site = keep_end(&display_parts(&url.unwrap_or_default()).0, 26);
                    let menu = question(&site, is_reload != 0);
                    app.tabs.ask(&app, self.key, browser, menu, callback);
                }
                // Chromium a déjà fermé cette page, trop lente : la question n'a plus d'objet.
                None => callback.cont(1, None),
            }
            1
        }

        fn on_reset_dialog_state(&self, _browser: Option<&mut Browser>) {
            if let Some(app) = controller::app() {
                app.tabs.withdraw(&app, self.key);
            }
        }
    }
}

wrap_download_handler! {
    struct AeroDownloadHandler {
        key: u32,
    }

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> i32 {
            let Some(app) = controller::app() else { return 0 };
            if app.tabs.is_panel(self.key) {
                return 0;
            }
            let allowed = app.downloads.allowed(&app);
            if !allowed {
                app.post(Event::Notice("Too many downloads at once"));
            }
            allowed.into()
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> i32 {
            let (Some(app), Some(item), Some(callback)) = (controller::app(), item, callback) else {
                return 0;
            };
            app.downloads.begin(&app, (self.key, item.id()), &text(suggested_name), callback);
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            if let (Some(app), Some(item)) = (controller::app(), item) {
                app.downloads.update(&app, app.tabs.tab_of(self.key), item, callback);
            }
        }
    }
}

wrap_context_menu_handler! {
    struct AeroMenuHandler {
        key: u32,
    }

    impl ContextMenuHandler {
        /// Le panneau et les fenêtres indépendantes gardent le menu de Chromium pour copier et
        /// coller. Afficher la source écrirait la page dans un fichier que personne n'efface ; le
        /// panneau n'a pas non plus de page à imprimer.
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            let Some(model) = model else { return };
            model.remove(MenuId::VIEW_SOURCE.get_raw());
            if panel(self.key).is_some() {
                for id in [MenuId::BACK, MenuId::FORWARD, MenuId::PRINT] {
                    model.remove(id.get_raw());
                }
                // Hors du texte, il ne resterait qu'un trait : pas de menu du tout.
                if (0..model.count()).all(|at| model.type_at(at) == MenuItemType::SEPARATOR) {
                    model.clear();
                }
            }
        }

        /// Le menu d'AERO remplace celui de Chromium, sauf dans une fenêtre indépendante.
        fn run_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            _model: Option<&mut MenuModel>,
            callback: Option<&mut RunContextMenuCallback>,
        ) -> i32 {
            let shown = attached(self.key).filter(|(app, _)| app.tabs.is_shown(self.key));
            let (Some((app, _)), Some(params), Some(callback)) = (shown, params, callback) else {
                return 0;
            };
            let read = |value: CefStringUserfree| CefString::from(&value).to_string();
            let mut words = CefStringList::new();
            params.dictionary_suggestions(Some(&mut words));
            let image = params.media_type() == ContextMenuMediaType::IMAGE;
            let edits = params.edit_state_flags().as_ref().0 as u32;
            app.post(Event::Command(Command::OpenPageMenu(Box::new(Target {
                at: (params.xcoord(), params.ycoord()),
                link: read(params.link_url()),
                image: if image { read(params.source_url()) } else { String::new() },
                selection: read(params.selection_text()),
                editable: params.is_editable() != 0,
                // Annuler, rétablir, couper, copier, coller, tout sélectionner
                // (`cef_context_menu_edit_state_flags_t`).
                can: [0, 1, 2, 3, 4, 6].map(|bit| edits & (1 << bit) != 0),
                misspelled: read(params.misspelled_word()),
                corrections: words.into_iter().collect(),
            }))));
            callback.cancel();
            1
        }
    }
}

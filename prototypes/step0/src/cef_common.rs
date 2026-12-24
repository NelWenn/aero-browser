//! Socle CEF commun aux prototypes C/D/E/F : schéma `aero://`, en-têtes stricts,
//! routeur de messages, client CEF et cycle de vie multi-processus.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use cef::wrapper::message_router::*;
use cef::*;

use crate::util::{self, arg_value, arg_usize, default_local_dir, has_flag, write_file, Json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtoMode {
    Shell,
    Bridge,
    Bench,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub mode: ProtoMode,
    pub out: Option<std::path::PathBuf>,
    pub dpi_scale: f32,
    pub hold_ms: u64,
    pub auto_exit_ms: u64,
    pub tabs: usize,
    pub cycles: usize,
    pub k_warm: usize,
    pub all_live: bool,
    pub native_titlebar: bool,
    pub demo: bool,
}

impl Options {
    pub fn from_args() -> Self {
        let mode = match arg_value("mode").unwrap_or_else(|| "bridge".to_string()).as_str() {
            "shell" => ProtoMode::Shell,
            "bench" => ProtoMode::Bench,
            _ => ProtoMode::Bridge,
        };
        Self {
            mode,
            out: arg_value("out").map(std::path::PathBuf::from),
            dpi_scale: util::arg_f32("dpi-scale", 1.0).clamp(0.5, 4.0),
            hold_ms: arg_usize("hold-ms", 0) as u64,
            auto_exit_ms: arg_usize("auto-exit-ms", 0) as u64,
            tabs: arg_usize("tabs", 10).clamp(1, 60),
            cycles: arg_usize("cycles", 3).clamp(1, 10),
            k_warm: arg_usize("k-warm", 2),
            all_live: has_flag("all-live"),
            native_titlebar: has_flag("native-titlebar"),
            demo: has_flag("demo"),
        }
    }
}

/// Callbacks fournis par chaque mode (coque, pont, banc).
/// Toutes les méthodes sont appelées sur le thread UI du processus navigateur.
pub trait ModeHooks: Send + Sync {
    /// Crée la fenêtre et le navigateur initial. Retourne le client CEF à conserver.
    fn on_context_initialized(&self, shared: &Arc<Shared>) -> Option<Client>;

    fn on_after_created(&self, _shared: &Arc<Shared>, _browser: &mut Browser) {}
    /// Appelé par `DoClose` (Alloy). Retourner `true` signifie que le mode a
    /// traité la fermeture lui-même (par exemple en détruisant le HWND CEF de
    /// l'onglet) et empêche CEF de poster `WM_CLOSE` à la fenêtre racine.
    fn on_do_close(&self, _shared: &Arc<Shared>, _browser: &mut Browser) -> bool {
        false
    }
    fn on_before_close(&self, _shared: &Arc<Shared>, _browser: &mut Browser) {}
    fn on_load_end(
        &self,
        _shared: &Arc<Shared>,
        _browser: &mut Browser,
        _frame: &mut Frame,
        _http_status: i32,
    ) {
    }
    fn on_console(&self, _shared: &Arc<Shared>, _browser: Option<&mut Browser>, _message: &str) {}

    /// Retourne `true` pour autoriser la navigation.
    fn on_before_browse(
        &self,
        _shared: &Arc<Shared>,
        _browser: Option<&mut Browser>,
        _frame: Option<&mut Frame>,
        _current_url: &str,
        _target_url: &str,
        _is_main: bool,
    ) -> bool {
        true
    }

    /// Retourne `true` si la requête `cefQuery` est prise en charge.
    fn on_query_str(
        &self,
        _shared: &Arc<Shared>,
        _browser: Option<Browser>,
        _frame: Option<Frame>,
        _query_id: i64,
        _request: &str,
        _persistent: bool,
        _callback: Arc<Mutex<dyn BrowserSideCallback>>,
    ) -> bool {
        false
    }

    /// Retourne `true` pour consommer l'événement clavier.
    fn on_pre_key_event(
        &self,
        _shared: &Arc<Shared>,
        _browser: Option<&mut Browser>,
        _windows_key_code: i32,
        _modifiers: u32,
    ) -> bool {
        false
    }
}

/// Accès prototype au contexte partagé depuis les procédures de fenêtre (thread UI).
pub static ACTIVE_SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

#[derive(Clone, Debug)]
pub struct ConsoleLine {
    pub t_ms: u128,
    pub line: String,
}

#[derive(Clone, Debug)]
pub struct SchemeDenial {
    pub url: String,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct NavBlock {
    pub from: String,
    pub to: String,
    pub reason: String,
}

/// État partagé entre le processus navigateur, les handlers CEF et les modes.
pub struct Shared {
    pub opts: Options,
    pub hooks: Arc<dyn ModeHooks>,
    pub router: Arc<BrowserSideRouter>,
    pub render_router: Arc<RendererSideRouter>,
    pub token: String,
    pub started: Instant,
    pub http_port: u16,
    pub console: Mutex<Vec<ConsoleLine>>,
    pub scheme_denials: Mutex<Vec<SchemeDenial>>,
    pub nav_blocks: Mutex<Vec<NavBlock>>,
    pub bridge: Mutex<crate::bridge_mode::BridgeCore>,
    pub events: Mutex<Vec<String>>,
}

impl Shared {
    pub fn new(opts: Options, hooks: Arc<dyn ModeHooks>, http_port: u16) -> Arc<Self> {
        let router = BrowserSideRouter::new(MessageRouterConfig::default());
        let render_router = RendererSideRouter::new(MessageRouterConfig::default());
        let token = util::random_token_hex(32).unwrap_or_else(|_| "0".repeat(64));
        let shared = Arc::new(Self {
            opts: opts.clone(),
            hooks,
            router,
            render_router,
            token,
            started: Instant::now(),
            http_port,
            console: Mutex::new(Vec::new()),
            scheme_denials: Mutex::new(Vec::new()),
            nav_blocks: Mutex::new(Vec::new()),
            bridge: Mutex::new(crate::bridge_mode::BridgeCore::new()),
            events: Mutex::new(Vec::new()),
        });
        shared
    }

    /// À appeler sur le thread UI du processus navigateur, après initialisation CEF.
    pub fn install_query_handler(self: &Arc<Self>) {
        let handler = Arc::new(ProtoQueryHandler::new(Arc::clone(self)));
        self.router.add_handler(handler, false);
    }

    pub fn log_console(&self, line: &str) {
        if let Ok(mut log) = self.console.lock() {
            if log.len() < 2000 {
                log.push(ConsoleLine {
                    t_ms: self.started.elapsed().as_millis(),
                    line: line.to_string(),
                });
            }
        }
    }

    pub fn record_scheme_denial(&self, url: &str, reason: &str) {
        if let Ok(mut list) = self.scheme_denials.lock() {
            if list.len() < 200 {
                list.push(SchemeDenial {
                    url: sanitize_url_for_log(url),
                    reason: reason.to_string(),
                });
            }
        }
    }

    pub fn record_nav_block(&self, from: &str, to: &str, reason: &str) {
        if let Ok(mut list) = self.nav_blocks.lock() {
            if list.len() < 200 {
                list.push(NavBlock {
                    from: sanitize_url_for_log(from),
                    to: sanitize_url_for_log(to),
                    reason: reason.to_string(),
                });
            }
        }
    }

    pub fn log_event(&self, event: &str) {
        if let Ok(mut list) = self.events.lock() {
            if list.len() < 2000 {
                list.push(format!("{} {}", self.started.elapsed().as_millis(), event));
            }
        }
    }
}

pub fn sanitize_url_for_log(url: &str) -> String {
    let mut out: String = url.chars().take(160).map(|c| if c.is_control() { '?' } else { c }).collect();
    if url.chars().count() > 160 {
        out.push('…');
    }
    out
}

pub fn userfree_to_string(v: &CefStringUserfree) -> String {
    let s: CefStringUtf16 = v.into();
    s.to_string()
}

pub fn js_string_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// ---------------------------------------------------------------------------
// Schéma aero:// : origine exacte, chemins en liste blanche, CSP, jeton.
// ---------------------------------------------------------------------------

/// Analyse stricte `aero://<hôte>/<chemin>[?<requête>]`.
/// Refuse identifiants, port, encodage, antislashes et caractères de contrôle.
pub fn parse_aero_url(url: &str) -> Option<(&str, &str, Option<&str>)> {
    if url.len() > 4096 {
        return None;
    }
    if url.bytes().any(|b| b < 0x20 || b == 0x7f || b == b'\\' || b == b'%' || b == b'@' || b == b' ' || b == b'#') {
        return None;
    }
    let rest = url.strip_prefix("aero://")?;
    let (authority, path_query) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => return None,
    };
    if authority != "ui" && authority != "bench" {
        return None;
    }
    if authority.contains(':') {
        return None;
    }
    let (path, query) = match path_query.find('?') {
        Some(i) => (&path_query[..i], Some(&path_query[i + 1..])),
        None => (path_query, None),
    };
    if !path.starts_with('/') || path.contains("//") || path.contains("..") || path.contains('.') && (path.contains("/./") || path.ends_with("/.")) {
        return None;
    }
    Some((authority, path, query))
}

pub fn is_aero_ui_index_or_bridge(url: &str) -> bool {
    match parse_aero_url(url) {
        Some(("ui", "/index.html", None)) | Some(("ui", "/bridge.html", None)) => true,
        _ => false,
    }
}

pub fn is_aero_ui_origin(url: &str) -> bool {
    matches!(parse_aero_url(url), Some(("ui", _, None)))
}

const CSP_UI_PAGE: &str = "default-src 'none'; script-src aero://ui; style-src aero://ui; img-src aero://ui data:; connect-src aero://ui; frame-src aero://ui/iframe.html; frame-ancestors 'none'; base-uri 'none'; form-action 'none'; object-src 'none'";
const CSP_IFRAME: &str = "default-src 'none'; script-src aero://ui; style-src aero://ui; frame-ancestors aero://ui; base-uri 'none'; form-action 'none'";
const CSP_BENCH: &str = "default-src 'none'; script-src aero://bench; style-src aero://bench; img-src data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

const INDEX_HTML: &str = include_str!("../web/index.html");
const BRIDGE_HTML: &str = include_str!("../web/bridge.html");
const IFRAME_HTML: &str = include_str!("../web/iframe.html");
const APP_JS: &str = include_str!("../web/app.js");
const BRIDGE_JS: &str = include_str!("../web/bridge.js");
const IFRAME_JS: &str = include_str!("../web/iframe.js");
const STYLE_CSS: &str = include_str!("../web/style.css");
const TAB_CSS: &str = include_str!("../web/tab.css");
const TAB_JS: &str = include_str!("../web/tab.js");

struct Served {
    status: i32,
    status_text: &'static str,
    mime: &'static str,
    csp: &'static str,
    body: Vec<u8>,
}

fn forbidden(reason: &str) -> Served {
    Served {
        status: 403,
        status_text: "Forbidden",
        mime: "text/plain",
        csp: "default-src 'none'; frame-ancestors 'none'",
        body: format!("Forbidden: {reason}\n").into_bytes(),
    }
}

fn not_found() -> Served {
    Served {
        status: 404,
        status_text: "Not Found",
        mime: "text/plain",
        csp: "default-src 'none'; frame-ancestors 'none'",
        body: b"Not Found\n".to_vec(),
    }
}

fn ok_text(mime: &'static str, csp: &'static str, body: &str) -> Served {
    Served {
        status: 200,
        status_text: "OK",
        mime,
        csp,
        body: body.as_bytes().to_vec(),
    }
}

fn frame_url(frame: &Frame) -> String {
    if frame.is_valid() == 1 {
        userfree_to_string(&frame.url())
    } else {
        String::new()
    }
}

/// Validation côté handler de schéma : la factory reçoit la frame demandeuse,
/// ce qui permet de refuser une requête émise par un site externe ou une iframe.
fn serve_request(shared: &Arc<Shared>, frame: Option<&Frame>, url: &str) -> Served {
    let url = url.to_string();
    {
        let (furl, fmain, fvalid) = match frame {
            Some(f) => (sanitize_url_for_log(&frame_url(f)), f.is_main(), f.is_valid()),
            None => ("<none>".to_string(), -1, -1),
        };
        shared.log_event(&format!(
            "scheme_req url={} frame={} main={} valid={}",
            sanitize_url_for_log(&url),
            furl,
            fmain,
            fvalid
        ));
    }
    let Some((host, path, query)) = parse_aero_url(&url) else {
        shared.record_scheme_denial(&url, "url_non_allowlistee");
        return forbidden("url");
    };
    let Some(frame) = frame else {
        shared.record_scheme_denial(&url, "frame_absente");
        return forbidden("frame");
    };
    let is_main = frame.is_main() == 1 && frame.parent().is_none();
    let cur = frame_url(frame);
    let cur_origin_ui = is_aero_ui_origin(&cur);
    let cur_bench = matches!(parse_aero_url(&cur), Some(("bench", "/tab.html", _)));

    match host {
        "ui" => {
            // session.js : jeton par chargement, uniquement pour la frame principale
            // d'une page interne autorisée. Jamais pour une iframe ni un site externe.
            if path == "/session.js" {
                if !is_main || !is_aero_ui_index_or_bridge(&cur) || query.is_some() {
                    shared.record_scheme_denial(&url, "session_js_hors_frame_principale");
                    return forbidden("session.js");
                }
                let probe = if shared.http_port != 0 {
                    format!("http://127.0.0.1:{}/", shared.http_port)
                } else {
                    String::new()
                };
                let body = format!(
                    "window.__AERO_TOKEN = {};\nwindow.__AERO_CONFIG = {{ externalProbe: {} }};\n",
                    js_string_literal(&shared.token),
                    js_string_literal(&probe)
                );
                return ok_text("application/javascript", CSP_UI_PAGE, &body);
            }
            if query.is_some() {
                shared.record_scheme_denial(&url, "requete_interdite_sur_ui");
                return forbidden("query");
            }
            match path {
                "/index.html" | "/bridge.html" => {
                    if !is_main {
                        shared.record_scheme_denial(&url, "page_ui_en_sous_frame");
                        return forbidden("frame");
                    }
                    // Navigation initiale (frame vide/about:blank) ou depuis une page aero://ui.
                    // Toute navigation depuis une origine externe est refusée ici aussi.
                    if !(cur.is_empty() || cur == "about:blank" || cur_origin_ui) {
                        shared.record_scheme_denial(&url, "navigation_externe_vers_ui");
                        return forbidden("origin");
                    }
                    if path == "/index.html" {
                        ok_text("text/html", CSP_UI_PAGE, INDEX_HTML)
                    } else {
                        ok_text("text/html", CSP_UI_PAGE, BRIDGE_HTML)
                    }
                }
                "/iframe.html" => {
                    if is_main {
                        shared.record_scheme_denial(&url, "iframe_en_frame_principale");
                        return forbidden("frame");
                    }
                    let parent_ok = frame
                        .parent()
                        .map(|p| is_aero_ui_origin(&frame_url(&p)))
                        .unwrap_or(false);
                    if !parent_ok {
                        shared.record_scheme_denial(&url, "iframe_depuis_origine_externe");
                        return forbidden("parent");
                    }
                    ok_text("text/html", CSP_IFRAME, IFRAME_HTML)
                }
                "/style.css" => {
                    let owner_ok = (is_main && cur_origin_ui) || (!is_main && cur_origin_ui);
                    if !owner_ok {
                        shared.record_scheme_denial(&url, "sous_ressource_depuis_origine_externe");
                        return forbidden("origin");
                    }
                    ok_text("text/css", "default-src 'none'", STYLE_CSS)
                }
                "/app.js" | "/bridge.js" => {
                    if !is_main || !cur_origin_ui {
                        shared.record_scheme_denial(&url, "script_depuis_frame_non_autorisee");
                        return forbidden("origin");
                    }
                    let body = if path == "/app.js" { APP_JS } else { BRIDGE_JS };
                    ok_text("application/javascript", "default-src 'none'", body)
                }
                "/iframe.js" => {
                    if is_main || cur != "aero://ui/iframe.html" {
                        shared.record_scheme_denial(&url, "script_iframe_hors_iframe");
                        return forbidden("origin");
                    }
                    ok_text("application/javascript", "default-src 'none'", IFRAME_JS)
                }
                _ => not_found(),
            }
        }
        "bench" => match path {
            "/tab.html" => {
                if !is_main {
                    shared.record_scheme_denial(&url, "onglet_bench_en_sous_frame");
                    return forbidden("frame");
                }
                if !(cur.is_empty() || cur == "about:blank" || cur_bench || cur.starts_with("aero://bench/tab.html")) {
                    shared.record_scheme_denial(&url, "navigation_externe_vers_bench");
                    return forbidden("origin");
                }
                let query = query.unwrap_or("");
                let mut kind: Option<&str> = None;
                let mut index: Option<u32> = None;
                let mut count = 0;
                for part in query.split('&') {
                    let (k, v) = match part.split_once('=') {
                        Some(kv) => kv,
                        None => return forbidden("query"),
                    };
                    count += 1;
                    match k {
                        "kind" if kind.is_none() => {
                            if !matches!(v, "light" | "medium" | "heavy") {
                                return forbidden("kind");
                            }
                            kind = Some(v);
                        }
                        "i" if index.is_none() => {
                            let Ok(n) = v.parse::<u32>() else {
                                return forbidden("i");
                            };
                            if n > 999 {
                                return forbidden("i");
                            }
                            index = Some(n);
                        }
                        _ => {
                            shared.record_scheme_denial(&url, "parametre_bench_interdit");
                            return forbidden("query");
                        }
                    }
                }
                let (Some(kind), Some(index)) = (kind, index) else {
                    return forbidden("query");
                };
                if count != 2 {
                    return forbidden("query");
                }
                let html = format!(
                    "<!doctype html>\n<html lang=\"fr\"><head><meta charset=\"utf-8\"><title>AERO bench — onglet {index} ({kind})</title><link rel=\"stylesheet\" href=\"aero://bench/tab.css\"></head>\n<body class=\"tab-page\" data-kind=\"{kind}\" data-index=\"{index}\">\n<div class=\"tab-head\"><span class=\"tab-badge {kind}\">onglet {index} · {kind}</span><span>aero://bench/tab.html?kind={kind}&amp;i={index}</span></div>\n<div id=\"rows\" class=\"rows\"></div>\n<div class=\"ballast\">Page de banc reproductible — profil mémoire {kind}.</div>\n<script src=\"aero://bench/tab.js\"></script></body></html>\n"
                );
                ok_text("text/html", CSP_BENCH, &html)
            }
            "/tab.css" => {
                if query.is_some() || !(cur_bench || (!is_main && cur == "aero://bench/tab.html")) {
                    shared.record_scheme_denial(&url, "css_bench_non_autorise");
                    return forbidden("origin");
                }
                ok_text("text/css", "default-src 'none'", TAB_CSS)
            }
            "/tab.js" => {
                if query.is_some() || !cur_bench {
                    shared.record_scheme_denial(&url, "js_bench_non_autorise");
                    return forbidden("origin");
                }
                ok_text("application/javascript", "default-src 'none'", TAB_JS)
            }
            _ => not_found(),
        },
        _ => forbidden("host"),
    }
}

wrap_resource_handler! {
    struct AeroResource {
        status: i32,
        status_text: String,
        mime: String,
        csp: String,
        body: Arc<Vec<u8>>,
        offset: Arc<Mutex<usize>>,
    }
    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle_request: Option<&mut i32>,
            _callback: Option<&mut Callback>,
        ) -> i32 {
            if let Some(h) = handle_request {
                *h = 1;
            }
            1
        }
        fn response_headers(
            &self,
            response: Option<&mut Response>,
            response_length: Option<&mut i64>,
            _redirect_url: Option<&mut CefString>,
        ) {
            let Some(response) = response else { return };
            response.set_status(self.status);
            let st = CefString::from(self.status_text.as_str());
            response.set_status_text(Some(&st));
            let mt = CefString::from(self.mime.as_str());
            response.set_mime_type(Some(&mt));
            let cs = CefString::from("utf-8");
            response.set_charset(Some(&cs));
            let header = |name: &str, value: &str| {
                let n = CefString::from(name);
                let v = CefString::from(value);
                response.set_header_by_name(Some(&n), Some(&v), 1);
            };
            header("Content-Security-Policy", &self.csp);
            header("X-Content-Type-Options", "nosniff");
            header("Cache-Control", "no-store");
            header("Referrer-Policy", "no-referrer");
            header("Cross-Origin-Resource-Policy", "same-origin");
            if let Some(len) = response_length {
                *len = self.body.len() as i64;
            }
        }
        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: i32,
            bytes_read: Option<&mut i32>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> i32 {
            let mut offset = match self.offset.lock() {
                Ok(o) => o,
                Err(_) => return 0,
            };
            let remaining = self.body.len().saturating_sub(*offset);
            if remaining == 0 || bytes_to_read <= 0 || data_out.is_null() {
                if let Some(n) = bytes_read {
                    *n = 0;
                }
                return 0;
            }
            let take = remaining.min(bytes_to_read as usize);
            // SAFETY: `data_out` fournit au moins `bytes_to_read` octets ; `take` est borné.
            unsafe {
                ptr::copy_nonoverlapping(self.body.as_ptr().add(*offset), data_out, take);
            }
            *offset += take;
            if let Some(n) = bytes_read {
                *n = take as i32;
            }
            i32::from(*offset >= self.body.len())
        }
    }
}

impl AeroResource {
    fn from_served(s: Served) -> ResourceHandler {
        AeroResource::new(
            s.status,
            s.status_text.to_string(),
            s.mime.to_string(),
            s.csp.to_string(),
            Arc::new(s.body),
            Arc::new(Mutex::new(0usize)),
        )
    }
}

wrap_scheme_handler_factory! {
    struct AeroSchemeFactory {
        shared: Arc<Shared>,
    }
    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            scheme_name: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let scheme = scheme_name.map(|s| s.to_string()).unwrap_or_default();
            if scheme != "aero" {
                return None;
            }
            let request = request?;
            let url = userfree_to_string(&request.url());
            let served = serve_request(&self.shared, frame.as_deref(), &url);
            Some(AeroResource::from_served(served))
        }
    }
}

// ---------------------------------------------------------------------------
// App CEF, router et client.
// ---------------------------------------------------------------------------

fn register_aero_scheme(registrar: Option<&mut SchemeRegistrar>) {
    if let Some(reg) = registrar {
        let name = CefString::from("aero");
        let options = SchemeOptions::STANDARD.get_raw()
            | SchemeOptions::SECURE.get_raw()
            | SchemeOptions::FETCH_ENABLED.get_raw();
        let _ = reg.add_custom_scheme(Some(&name), options);
    }
}

wrap_app! {
    pub struct ProtoApp {
        shared: Arc<Shared>,
    }
    impl App {
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            register_aero_scheme(registrar);
        }
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(ProtoBrowserProcessHandler::new(
                Arc::clone(&self.shared),
                RefCell::new(None),
            ))
        }
        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(ProtoRenderProcessHandler::new(
                Arc::clone(&self.shared.render_router),
            ))
        }
    }
}

wrap_app! {
    pub struct ProtoSubprocessApp {
        router: Option<Arc<RendererSideRouter>>,
    }
    impl App {
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            register_aero_scheme(registrar);
        }
        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            self.router
                .as_ref()
                .map(|r| ProtoRenderProcessHandler::new(Arc::clone(r)))
        }
    }
}

wrap_render_process_handler! {
    struct ProtoRenderProcessHandler {
        router: Arc<RendererSideRouter>,
    }
    impl RenderProcessHandler {
        fn on_context_created(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            MessageRouterRendererSideHandlerCallbacks::on_context_created(
                self.router.as_ref(),
                browser.cloned(),
                frame.cloned(),
                context.cloned(),
            );
        }
        fn on_context_released(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            MessageRouterRendererSideHandlerCallbacks::on_context_released(
                self.router.as_ref(),
                browser.cloned(),
                frame.cloned(),
                context.cloned(),
            );
        }
        fn on_process_message_received(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> i32 {
            let handled = MessageRouterRendererSideHandlerCallbacks::on_process_message_received(
                self.router.as_ref(),
                browser.cloned(),
                frame.cloned(),
                Some(source_process),
                message.cloned(),
            );
            i32::from(handled)
        }
    }
}

wrap_browser_process_handler! {
    struct ProtoBrowserProcessHandler {
        shared: Arc<Shared>,
        client: RefCell<Option<Client>>,
    }
    impl BrowserProcessHandler {
        fn on_already_running_app_relaunch(
            &self,
            _command_line: Option<&mut CommandLine>,
            _current_directory: Option<&CefString>,
        ) -> i32 {
            1
        }
        fn on_context_initialized(&self) {
            self.shared.install_query_handler();
            let mut factory = AeroSchemeFactory::new(Arc::clone(&self.shared));
            let scheme = CefString::from("aero");
            let registered = register_scheme_handler_factory(Some(&scheme), None, Some(&mut factory));
            self.shared.log_event(&format!("scheme_factory_registered={registered}"));
            let client = self.shared.hooks.on_context_initialized(&self.shared);
            *self.client.borrow_mut() = client;
        }
        fn default_client(&self) -> Option<Client> {
            self.client.borrow().clone()
        }
    }
}

wrap_client! {
    pub struct ProtoClient {
        shared: Arc<Shared>,
    }
    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(ProtoLifeSpanHandler::new(Arc::clone(&self.shared)))
        }
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(ProtoLoadHandler::new(Arc::clone(&self.shared)))
        }
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(ProtoDisplayHandler::new(Arc::clone(&self.shared)))
        }
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(ProtoRequestHandler::new(Arc::clone(&self.shared)))
        }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(ProtoStringKeyboardHandler::new(Arc::clone(&self.shared)))
        }
        fn on_process_message_received(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> i32 {
            let handled = MessageRouterBrowserSideHandlerCallbacks::on_process_message_received(
                self.shared.router.as_ref(),
                browser.cloned(),
                frame.cloned(),
                source_process,
                message.cloned(),
            );
            i32::from(handled)
        }
    }
}

wrap_life_span_handler! {
    struct ProtoLifeSpanHandler {
        shared: Arc<Shared>,
    }
    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                self.shared.hooks.on_after_created(&self.shared, browser);
            }
        }
        fn do_close(&self, browser: Option<&mut Browser>) -> i32 {
            if let Some(browser) = browser {
                if self.shared.hooks.on_do_close(&self.shared, browser) {
                    return 1;
                }
            }
            0
        }
        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                let cloned = browser.clone();
                MessageRouterBrowserSideHandlerCallbacks::on_before_close(
                    self.shared.router.as_ref(),
                    Some(cloned),
                );
                self.shared.hooks.on_before_close(&self.shared, browser);
            }
        }
    }
}

wrap_load_handler! {
    struct ProtoLoadHandler {
        shared: Arc<Shared>,
    }
    impl LoadHandler {
        fn on_load_end(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            http_status_code: i32,
        ) {
            if let (Some(browser), Some(frame)) = (browser, frame) {
                self.shared
                    .hooks
                    .on_load_end(&self.shared, browser, frame, http_status_code);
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
            let is_main = frame.as_ref().map(|f| f.is_main() == 1).unwrap_or(false);
            if is_main {
                let code = sys::cef_errorcode_t::from(error_code) as i32;
                let url = failed_url.map(|s| sanitize_url_for_log(&s.to_string())).unwrap_or_default();
                let text = error_text.map(|s| s.to_string()).unwrap_or_default();
                self.shared
                    .log_event(&format!("load_error code={code} url={url} text={text}"));
            }
        }
    }
}

wrap_display_handler! {
    struct ProtoDisplayHandler {
        shared: Arc<Shared>,
    }
    impl DisplayHandler {
        fn on_console_message(
            &self,
            browser: Option<&mut Browser>,
            level: LogSeverity,
            message: Option<&CefString>,
            source: Option<&CefString>,
            line: i32,
        ) -> i32 {
            let text = message.map(|m| m.to_string()).unwrap_or_default();
            let src = source.map(|s| sanitize_url_for_log(&s.to_string())).unwrap_or_default();
            let lvl = format!("{level:?}");
            self.shared
                .log_console(&format!("[{lvl}] {src}:{line} {text}"));
            self.shared.hooks.on_console(&self.shared, browser, &text);
            0
        }
    }
}

wrap_request_handler! {
    struct ProtoRequestHandler {
        shared: Arc<Shared>,
    }
    impl RequestHandler {
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            _is_redirect: i32,
        ) -> i32 {
            let Some(frame) = frame else { return 0 };
            let Some(request) = request else { return 0 };
            let target = userfree_to_string(&request.url());
            let current = if frame.is_valid() == 1 {
                userfree_to_string(&frame.url())
            } else {
                String::new()
            };
            let is_main = frame.is_main() == 1;
            let browser_id = browser.as_ref().map(|b| b.identifier());
            let browser_for_router = browser.as_ref().map(|b| (*b).clone());
            let allowed = self.shared.hooks.on_before_browse(
                &self.shared,
                browser,
                Some(frame),
                &current,
                &target,
                is_main,
            );
            if !allowed {
                self.shared.record_nav_block(&current, &target, "politique_prototype");
                return 1;
            }
            if is_main {
                if let (Some(browser_id), Ok(mut b)) = (browser_id, self.shared.bridge.lock()) {
                    b.invalidate(browser_id);
                }
            }
            MessageRouterBrowserSideHandlerCallbacks::on_before_browse(
                self.shared.router.as_ref(),
                browser_for_router,
                Some(frame.clone()),
            );
            0
        }
    }
}

wrap_keyboard_handler! {
    struct ProtoStringKeyboardHandler {
        shared: Arc<Shared>,
    }
    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut cef::sys::MSG>,
            _is_keyboard_shortcut: Option<&mut i32>,
        ) -> i32 {
            let Some(event) = event else { return 0 };
            let down = event.type_ == KeyEventType::KEYDOWN || event.type_ == KeyEventType::RAWKEYDOWN;
            if !down {
                return 0;
            }
            let consumed = self.shared.hooks.on_pre_key_event(
                &self.shared,
                browser,
                event.windows_key_code,
                event.modifiers,
            );
            i32::from(consumed)
        }
    }
}

struct ProtoQueryHandler {
    shared: Arc<Shared>,
}

impl ProtoQueryHandler {
    fn new(shared: Arc<Shared>) -> Self {
        Self { shared }
    }
}

impl BrowserSideHandler for ProtoQueryHandler {
    fn on_query_str(
        &self,
        browser: Option<Browser>,
        frame: Option<Frame>,
        query_id: i64,
        request: &str,
        persistent: bool,
        callback: Arc<Mutex<dyn BrowserSideCallback>>,
    ) -> bool {
        self.shared.hooks.on_query_str(
            &self.shared,
            browser,
            frame,
            query_id,
            request,
            persistent,
            callback,
        )
    }
}

/// Point d'entrée CEF pour les modes shell, bridge et bench.
/// Exécute un sous-processus Chromium (renderer, GPU, réseau, utilitaire).
/// Appelé avant toute initialisation applicative ; les sous-processus n'héritent
/// pas toujours de `--mode`, donc ce chemin ne dépend pas du mode.
pub fn run_subprocess(main_args: &MainArgs, sandbox_info: *mut u8) -> i32 {
    let is_renderer = std::env::args().any(|a| a == "--type=renderer");
    // Tous les sous-processus doivent enregistrer le schéma `aero` de façon
    // identique (surtout le service réseau) ; seul le renderer a besoin du routeur.
    let router = if is_renderer {
        Some(RendererSideRouter::new(MessageRouterConfig::default()))
    } else {
        None
    };
    let mut app = ProtoSubprocessApp::new(router);
    let code = execute_process(Some(main_args), Some(&mut app), sandbox_info);
    code.max(0)
}

pub fn run(options: Options, main_args: &MainArgs, sandbox_info: *mut u8) -> i32 {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a.starts_with("--type=")) {
        return run_subprocess(main_args, sandbox_info);
    }

    let http_port = if options.mode == ProtoMode::Bridge {
        crate::bridge_mode::start_http_server()
    } else {
        0
    };
    let hooks: Arc<dyn ModeHooks> = match options.mode {
        ProtoMode::Shell => crate::shell_mode::make_hooks(),
        ProtoMode::Bridge => crate::bridge_mode::make_hooks(),
        ProtoMode::Bench => crate::bench_mode::make_hooks(),
    };
    let shared = Shared::new(options.clone(), hooks, http_port);
    let _ = ACTIVE_SHARED.set(Arc::clone(&shared));
    let mut app = ProtoApp::new(Arc::clone(&shared));

    let exit_code = execute_process(Some(main_args), Some(&mut app), sandbox_info);
    if exit_code != -1 {
        eprintln!("AERO-STEP0: execute_process code inattendu {exit_code}");
        return exit_code;
    }

    let profile_dir = default_local_dir("profile");
    let log_dir = default_local_dir("logs");
    let _ = std::fs::create_dir_all(&profile_dir);
    let _ = std::fs::create_dir_all(&log_dir);
    let log_file = log_dir.join("cef-step0.log");
    let settings = Settings {
        no_sandbox: 0,
        root_cache_path: CefString::from(profile_dir.to_string_lossy().as_ref()),
        log_file: CefString::from(log_file.to_string_lossy().as_ref()),
        log_severity: LogSeverity::WARNING,
        locale: CefString::from("fr-FR"),
        accept_language_list: CefString::from("fr-FR,fr,en-US,en"),
        ..Default::default()
    };
    let initialized = initialize(Some(main_args), Some(&settings), Some(&mut app), sandbox_info);
    if initialized != 1 {
        let cef_exit = get_exit_code();
        eprintln!("AERO-STEP0: initialize a echoue ({initialized}, cef={cef_exit})");
        if options.mode == ProtoMode::Bridge {
            crate::bridge_mode::finish_bridge_report(&shared, &format!("cef_init_failed:{initialized}"));
        }
        return 1;
    }
    let _ = write_file(
        &log_dir.join("session-start.txt"),
        &format!("mode={:?} port={} token_len={}\n", shared.opts.mode, shared.http_port, shared.token.len()),
    );
    run_message_loop();
    shutdown();
    let _code = get_exit_code();
    0
}

/// Navigue la frame principale et journalise.
pub fn navigate_main(browser: &mut Browser, url: &str) {
    if let Some(frame) = browser.main_frame() {
        let cef_url = CefString::from(url);
        frame.load_url(Some(&cef_url));
    }
}

/// Exécute un script dans la frame principale sans remonter d'erreur JavaScript.
pub fn execute_js(frame: &Frame, script: &str) {
    let code = CefString::from(script);
    frame.execute_java_script(Some(&code), None, 0);
}

/// Construit un objet JSON de tokens de thème (prototype).
pub fn theme_tokens_json() -> Json {
    Json::obj()
        .set("bg", "#ffffff")
        .set("sidebar", "#eceae4")
        .set("chrome", "#f8f7f3")
        .set("sunken", "#e7e4dd")
        .set("text", "#1a1e24")
        .set("textSecondary", "#4b535f")
        .set("accent", "#2e63e7")
        .set("accentSubtle", "#e3ebfc")
        .set("border", "#ddd9d0")
        .set("danger", "#b5302b")
}

pub fn decisions_to_json(list: &[crate::bridge_mode::Decision]) -> Json {
    Json::Arr(
        list.iter()
            .map(|d| {
                Json::obj()
                    .set("seq", d.seq)
                    .set("accepted", d.accepted)
                    .set("code", d.code)
                    .set("reason", d.reason.clone())
                    .set("command", d.command.clone())
                    .set("origin", d.origin.clone())
                    .set("query_len", d.query_len)
            })
            .collect(),
    )
}

pub fn console_to_json(shared: &Shared) -> Json {
    let lines = shared.console.lock().map(|l| l.clone()).unwrap_or_default();
    Json::Arr(
        lines
            .iter()
            .map(|c| {
                Json::obj()
                    .set("t_ms", c.t_ms as i64)
                    .set("line", c.line.clone())
            })
            .collect(),
    )
}

pub fn hashmap_placeholder<T>(_m: &HashMap<String, T>) {}


// ---------------------------------------------------------------------------
// Aides Win32 pour les fenêtres des prototypes (thread UI, CEF pompe les messages).
// ---------------------------------------------------------------------------

pub fn register_window_class(name: &str, wndproc: windows_sys::Win32::UI::WindowsAndMessaging::WNDPROC) -> windows_sys::Win32::Foundation::HINSTANCE {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDC_ARROW, LoadCursorW, RegisterClassW, WNDCLASSW};
    let hinstance = unsafe { GetModuleHandleW(ptr::null()) };
    let class_w = util::wide(name);
    let wc = WNDCLASSW {
        // CS_DBLCLKS : sans ce style, Windows n'envoie jamais WM_*BUTTONDBLCLK
        // (double-clic sur la légende personnalisée -> restaurer/agrandir).
        style: 0x0008,
        lpfnWndProc: wndproc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: ptr::null_mut(),
        hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: class_w.as_ptr(),
    };
    unsafe { RegisterClassW(&wc) };
    hinstance
}

pub fn create_host_window(
    class: &str,
    title: &str,
    style: u32,
    ex_style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    hinstance: windows_sys::Win32::Foundation::HINSTANCE,
) -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::UI::WindowsAndMessaging::CreateWindowExW;
    let class_w = util::wide(class);
    let title_w = util::wide(title);
    unsafe {
        CreateWindowExW(
            ex_style,
            class_w.as_ptr(),
            title_w.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        )
    }
}

pub fn window_client_size(hwnd: windows_sys::Win32::Foundation::HWND) -> (i32, i32) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
    let mut r = RECT { left: 0, top: 0, right: 1, bottom: 1 };
    unsafe { GetClientRect(hwnd, &mut r) };
    ((r.right - r.left).max(1), (r.bottom - r.top).max(1))
}

pub fn cef_parent_handle(hwnd: windows_sys::Win32::Foundation::HWND) -> sys::cef_window_handle_t {
    sys::HWND(hwnd.cast())
}

pub fn cef_bounds(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, width: w, height: h }
}

pub fn show_window(hwnd: windows_sys::Win32::Foundation::HWND, cmd: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow;
    unsafe { ShowWindow(hwnd, cmd) };
}

pub fn refresh_window(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Graphics::Gdi::UpdateWindow;
    unsafe { UpdateWindow(hwnd) };
}

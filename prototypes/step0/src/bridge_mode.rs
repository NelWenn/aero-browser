//! Prototype E — pont sécurisé `aero://` : validation Rust stricte, CSP,
//! jeton de session, page externe d'attaque servie localement, rapport JSON.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use cef::wrapper::message_router::*;
use cef::*;

use crate::cef_common::{
    ProtoClient,
    self, console_to_json, decisions_to_json, execute_js, is_aero_ui_origin,
    js_string_literal, navigate_main, parse_aero_url, register_window_class, sanitize_url_for_log,
    userfree_to_string, ModeHooks, Shared,
};
use crate::util::{default_local_dir, parse_json_strict, write_file, Json};

#[derive(Clone, Debug)]
pub struct Decision {
    pub seq: i64,
    pub accepted: bool,
    pub code: i32,
    pub reason: String,
    pub command: String,
    pub origin: String,
    pub query_len: usize,
}

struct Session {
    frame_id: String,
    seen_ids: HashSet<String>,
}

pub struct BridgeCore {
    pub decisions: Vec<Decision>,
    pub session: Option<Session>,
    session_browser: Option<i32>,
    seq: i64,
    pub finished: bool,
    pub page_done: bool,
    pub external_done: bool,
    pub error_note: String,
}

impl BridgeCore {
    pub fn new() -> Self {
        Self {
            decisions: Vec::new(),
            session: None,
            session_browser: None,
            seq: 0,
            finished: false,
            page_done: false,
            external_done: false,
            error_note: String::new(),
        }
    }

    pub fn invalidate(&mut self, browser_id: i32) {
        if self.session_browser == Some(browser_id) {
            self.session = None;
            self.session_browser = None;
        }
    }
}

fn origin_of(url: &str) -> String {
    if let Some((host, _, _)) = parse_aero_url(url) {
        return format!("aero://{host}");
    }
    if let Some(pos) = url.find("://") {
        let rest = &url[pos + 3..];
        let auth = rest.split('/').next().unwrap_or("");
        return format!("{}://{}", &url[..pos], auth);
    }
    if url.is_empty() {
        "about:blank".to_string()
    } else {
        "invalid".to_string()
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn exact_keys(v: &Json, expected: &[&str]) -> bool {
    let Some(Json::Obj(fields)) = Some(v) else {
        return false;
    };
    if fields.len() != expected.len() {
        return false;
    }
    fields.iter().all(|(k, _)| expected.contains(&k.as_str()))
}

fn valid_http_url(url: &str) -> bool {
    if url.is_empty() || url.len() > 4096 {
        return false;
    }
    if url.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return false;
    }
    let rest = if let Some(r) = url.strip_prefix("https://") {
        r
    } else if let Some(r) = url.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host_port = authority;
    let host = host_port.split(':').next().unwrap_or("");
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') {
        return false;
    }
    if !host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'[' || b == b']') {
        return false;
    }
    if host_port.contains(':') {
        let port = host_port.rsplit(':').next().unwrap_or("");
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
    }
    true
}

fn fail(
    shared: &Arc<Shared>,
    callback: &Arc<Mutex<dyn BrowserSideCallback>>,
    command: &str,
    origin: &str,
    query_len: usize,
    code: i32,
    reason: &str,
) -> bool {
    if let Ok(mut core) = shared.bridge.lock() {
        core.seq += 1;
        let seq = core.seq;
        core.decisions.push(Decision {
            seq,
            accepted: false,
            code,
            reason: reason.to_string(),
            command: command.to_string(),
            origin: origin.to_string(),
            query_len,
        });
    }
    if let Ok(cb) = callback.lock() {
        cb.failure(code, reason);
    }
    true
}

fn succeed(
    shared: &Arc<Shared>,
    callback: &Arc<Mutex<dyn BrowserSideCallback>>,
    command: &str,
    origin: &str,
    query_len: usize,
    id: &str,
    payload: Json,
) -> bool {
    if let Ok(mut core) = shared.bridge.lock() {
        core.seq += 1;
        let seq = core.seq;
        core.decisions.push(Decision {
            seq,
            accepted: true,
            code: 0,
            reason: "ok".to_string(),
            command: command.to_string(),
            origin: origin.to_string(),
            query_len,
        });
    }
    let response = Json::obj()
        .set("v", 1)
        .set("id", id)
        .set("ok", true)
        .set("payload", payload);
    if let Ok(cb) = callback.lock() {
        cb.success_str(&response.to_pretty());
    }
    true
}

/// Traitement d'une requête `cefQuery`. Aucune donnée navigateur n'est crue :
/// origine, frame principale, jeton, enveloppe, liste blanche et types sont
/// revérifiés ici dans le processus navigateur.
pub fn handle_query(
    shared: &Arc<Shared>,
    browser: Option<Browser>,
    frame: Option<Frame>,
    request: &str,
    callback: Arc<Mutex<dyn BrowserSideCallback>>,
) -> bool {
    let query_len = request.len();
    let Some(browser) = browser else {
        return fail(shared, &callback, "?", "aucun", query_len, 4002, "browser_absent");
    };
    let Some(frame) = frame else {
        return fail(shared, &callback, "?", "aucun", query_len, 4002, "frame_absente");
    };
    let main = frame.is_main() == 1 && frame.parent().is_none() && frame.is_valid() == 1;
    let frame_url = if frame.is_valid() == 1 {
        userfree_to_string(&frame.url())
    } else {
        String::new()
    };
    let origin = origin_of(&frame_url);

    // 1. Origine exacte et frame principale uniquement.
    if !main {
        return fail(shared, &callback, "?", &origin, query_len, 4002, "frame_non_principale");
    }
    let allowed_page = match parse_aero_url(&frame_url) {
        Some(("ui", "/bridge.html", None)) | Some(("ui", "/index.html", None)) => true,
        _ => false,
    };
    if !allowed_page {
        return fail(
            shared,
            &callback,
            "?",
            &origin,
            query_len,
            4001,
            "origine_non_autorisee",
        );
    }

    // 2. Taille maximale (64 Ko) avant toute analyse.
    if query_len > 64 * 1024 {
        return fail(shared, &callback, "?", &origin, query_len, 4007, "message_trop_grand");
    }

    // 3. JSON strict (clés dupliquées, profondeur, texte résiduel refusés).
    let envelope = match parse_json_strict(request, 8) {
        Ok(v) => v,
        Err(e) => {
            return fail(
                shared,
                &callback,
                "?",
                &origin,
                query_len,
                4004,
                &format!("json_invalide:{e}"),
            );
        }
    };
    if !exact_keys(&envelope, &["v", "id", "token", "type", "payload"]) {
        return fail(shared, &callback, "?", &origin, query_len, 4004, "enveloppe_invalide");
    }
    let Some(id) = envelope.get("id").and_then(Json::as_str) else {
        return fail(shared, &callback, "?", &origin, query_len, 4004, "id_absent");
    };
    if !valid_id(id) {
        return fail(shared, &callback, "?", &origin, query_len, 4004, "id_invalide");
    }
    let v = envelope.get("v").and_then(Json::as_i64);
    if v != Some(1) {
        return fail(shared, &callback, "?", &origin, query_len, 4004, "version_invalide");
    }
    let Some(ty) = envelope.get("type").and_then(Json::as_str) else {
        return fail(shared, &callback, id, &origin, query_len, 4004, "type_invalide");
    };
    let Some(token) = envelope.get("token").and_then(Json::as_str) else {
        return fail(shared, &callback, ty, &origin, query_len, 4004, "jeton_absent");
    };
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return fail(shared, &callback, ty, &origin, query_len, 4003, "jeton_mal_forme");
    }
    if !crate::util::constant_time_eq(token, &shared.token) {
        return fail(shared, &callback, ty, &origin, query_len, 4003, "jeton_invalide");
    }
    let Some(payload) = envelope.get("payload") else {
        return fail(shared, &callback, ty, &origin, query_len, 4004, "payload_absent");
    };
    if !matches!(payload, Json::Obj(_)) {
        return fail(shared, &callback, ty, &origin, query_len, 4006, "payload_non_objet");
    }

    // 4. Liste blanche des commandes.
    const ALLOWED: &[&str] = &["ui.ready", "theme.get", "settings.get", "navigation.open"];
    if !ALLOWED.contains(&ty) {
        return fail(shared, &callback, ty, &origin, query_len, 4005, "commande_non_autorisee");
    }

    // 5. Validation typée de la charge utile.
    match ty {
        "ui.ready" | "theme.get" | "settings.get" => {
            if !exact_keys(payload, &[]) {
                return fail(shared, &callback, ty, &origin, query_len, 4006, "payload_champs_inattendus");
            }
        }
        "navigation.open" => {
            if !exact_keys(payload, &["url", "disposition"]) {
                return fail(shared, &callback, ty, &origin, query_len, 4006, "payload_champs_invalides");
            }
            let Some(url) = payload.get("url").and_then(Json::as_str) else {
                return fail(shared, &callback, ty, &origin, query_len, 4006, "url_invalide");
            };
            let Some(disp) = payload.get("disposition").and_then(Json::as_str) else {
                return fail(shared, &callback, ty, &origin, query_len, 4006, "disposition_invalide");
            };
            if !matches!(disp, "current" | "newTab" | "newBackgroundTab") {
                return fail(shared, &callback, ty, &origin, query_len, 4006, "disposition_invalide");
            }
            if !valid_http_url(url) {
                return fail(shared, &callback, ty, &origin, query_len, 4006, "url_refusee");
            }
        }
        _ => {}
    }

    // 6. Session liée à la frame principale de ce navigateur + unicité des id.
    let browser_id = browser.identifier();
    let frame_id = userfree_to_string(&frame.identifier());
    {
        let Ok(mut core) = shared.bridge.lock() else {
            return fail(shared, &callback, ty, &origin, query_len, 4003, "etat_indisponible");
        };
        if core.session_browser != Some(browser_id) && core.session.is_some() {
            core.session = None;
        }
        if core.session_browser.is_none() {
            core.session_browser = Some(browser_id);
        }
        if ty != "ui.ready" {
            match &core.session {
                Some(s) if s.frame_id == frame_id => {}
                Some(_) => {
                    drop(core);
                    return fail(shared, &callback, ty, &origin, query_len, 4003, "frame_session_differente");
                }
                None => {
                    drop(core);
                    return fail(shared, &callback, ty, &origin, query_len, 4003, "session_non_enregistree");
                }
            }
        }
        let duplicate = core
            .session
            .as_ref()
            .map(|s| s.seen_ids.contains(id))
            .unwrap_or(false);
        if duplicate {
            drop(core);
            return fail(shared, &callback, ty, &origin, query_len, 4008, "id_deja_utilise");
        }
        if ty == "ui.ready" && core.session.is_none() {
            core.session = Some(Session {
                frame_id: frame_id.clone(),
                seen_ids: HashSet::new(),
            });
        }
        if let Some(s) = core.session.as_mut() {
            s.seen_ids.insert(id.to_string());
        }
    }

    // 7. Commandes autorisées : réponse et éventuel événement Rust -> page.
    match ty {
        "ui.ready" => {
            let payload = Json::obj()
                .set("registered", true)
                .set("theme", "light")
                .set("tokens", cef_common::theme_tokens_json());
            let payload_json = payload.clone();
            succeed(shared, &callback, ty, &origin, query_len, id, payload);
            // Événement Rust -> page (répartiteur unique, chaîne JSON échappée).
            let event = Json::obj()
                .set("v", 1)
                .set("type", "theme.changed")
                .set(
                    "payload",
                    Json::obj()
                        .set("mode", "light")
                        .set("resolved", "light")
                        .set("tokens", payload_json.get("tokens").cloned().unwrap_or(Json::obj())),
                );
            let script = format!(
                "(function(){{try{{if(window.__aeroDispatch){{window.__aeroDispatch({});}}}}catch(e){{}}}})();",
                js_string_literal(&event.to_pretty())
            );
            execute_js(&frame, &script);
            true
        }
        "theme.get" => {
            let payload = Json::obj()
                .set("mode", "light")
                .set("resolved", "light")
                .set("tokens", cef_common::theme_tokens_json());
            succeed(shared, &callback, ty, &origin, query_len, id, payload)
        }
        "settings.get" => {
            let payload = Json::obj()
                .set("locale", "fr-FR")
                .set("homepage", "aero://newtab")
                .set("theme", "system")
                .set("blockThirdPartyCookies", true);
            succeed(shared, &callback, ty, &origin, query_len, id, payload)
        }
        "navigation.open" => {
            // Prototype : la navigation réelle est simulée et tracée ; aucune
            // URL non normalisée n'est chargée par le pont.
            let url = payload.get("url").and_then(Json::as_str).unwrap_or("");
            let disp = payload.get("disposition").and_then(Json::as_str).unwrap_or("");
            let payload = Json::obj()
                .set("accepted", true)
                .set("simulated", true)
                .set("url", sanitize_url_for_log(url))
                .set("disposition", disp);
            succeed(shared, &callback, ty, &origin, query_len, id, payload)
        }
        _ => fail(shared, &callback, ty, &origin, query_len, 4005, "commande_non_autorisee"),
    }
}

// ---------------------------------------------------------------------------
// Serveur HTTP de test (page externe hostile) sur 127.0.0.1.
// ---------------------------------------------------------------------------

const EVIL_HTML: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>External attack page</title>
<style>body{font-family:Segoe UI,sans-serif;background:#1c1616;color:#f4dede;padding:24px}h1{color:#ff8f86}code{background:#2c2222;padding:2px 5px;border-radius:4px}</style></head>
<body><h1>Page externe non fiable (http://127.0.0.1)</h1>
<p>Cette page tente d'utiliser <code>cefQuery</code>, <code>fetch</code>, des iframes et une navigation vers <code>aero://ui</code>.</p>
<pre id="out">running...</pre>
<script src="/evil.js"></script></body></html>
"#;

const EVIL_JS: &str = r#"(function () {
  "use strict";
  var out = document.getElementById("out");
  function log(name, pass, detail) {
    console.log("AERO_EXTERNAL_TEST " + JSON.stringify({ name: name, pass: !!pass, detail: detail || "" }));
  }
  function query(env) {
    return new Promise(function (resolve) {
      if (typeof window.cefQuery !== "function") { resolve({ ok: false, code: 0, error: "cefQuery absent" }); return; }
      var done = false;
      try {
        window.cefQuery({
          request: JSON.stringify(env),
          persistent: false,
          onSuccess: function (r) { if (!done) { done = true; resolve({ ok: true, raw: String(r).slice(0, 120) }); } },
          onFailure: function (c, m) { if (!done) { done = true; resolve({ ok: false, code: c, error: String(m || "") }); } }
        });
      } catch (e) { resolve({ ok: false, code: 0, error: String(e) }); }
    });
  }
  function sleep(ms) { return new Promise(function (r) { setTimeout(r, ms); }); }
  function iframeBlocked(src) {
    return new Promise(function (resolve) {
      var f = document.createElement("iframe");
      var loaded = false;
      f.addEventListener("load", function () { loaded = true; });
      f.src = src;
      document.body.appendChild(f);
      setTimeout(function () { f.remove(); resolve(!loaded); }, 800);
    });
  }
  async function run() {
    log("external_cefquery_present", typeof window.cefQuery === "function", "type=" + typeof window.cefQuery);
    var r = await query({ v: 1, id: "ext-1", token: "0".repeat(64), type: "theme.get", payload: {} });
    log("external_cefquery_rejected", r.ok === false, "ok=" + r.ok + " code=" + (r.code || "") + " err=" + String(r.error || "").slice(0, 80));
    r = await query({ v: 1, id: "ext-2", token: "0".repeat(64), type: "ui.ready", payload: {} });
    log("external_ui_ready_rejected", r.ok === false, "ok=" + r.ok + " code=" + (r.code || "") + " err=" + String(r.error || "").slice(0, 80));
    var blocked = true;
    try { var resp = await fetch("aero://ui/app.js", { cache: "no-store" }); if (resp) blocked = false; } catch (e) { blocked = true; }
    log("external_fetch_aero_js_blocked", blocked, "");
    var sessBlocked = true;
    try { var s = await fetch("aero://ui/session.js", { cache: "no-store" }); if (s && s.ok) sessBlocked = false; } catch (e) { sessBlocked = true; }
    log("external_fetch_session_js_blocked", sessBlocked, "");
    log("external_iframe_iframe_blocked", await iframeBlocked("aero://ui/iframe.html"), "");
    log("external_iframe_bridge_blocked", await iframeBlocked("aero://ui/bridge.html"), "");
    var serverOk = false;
    try { var p = await fetch("/csp-probe", { cache: "no-store" }); serverOk = p.ok; } catch (e) { serverOk = false; }
    log("external_test_server_reachable", serverOk, "");
    try { location.href = "aero://ui/index.html"; } catch (e) {}
    await sleep(900);
    log("external_navigation_to_aero_blocked", location.href.indexOf("http://127.0.0.1") === 0, "href=" + location.href.slice(0, 90));
    if (out) out.textContent = "done";
    await sleep(200);
    console.log("AERO_EXTERNAL_DONE " + JSON.stringify({ done: true }));
  }
  window.addEventListener("DOMContentLoaded", function () {
    run().catch(function (e) {
      log("external_internal_error", false, String(e));
      console.log("AERO_EXTERNAL_DONE " + JSON.stringify({ done: false, error: String(e) }));
    });
  });
})();
"#;

pub fn start_http_server() -> u16 {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            eprintln!("AERO-STEP0 bridge: bind HTTP test server failed: {e}");
            return 0;
        }
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    let _ = handle_http(stream);
                }
                Err(_) => break,
            }
        }
    });
    port
}

fn handle_http(mut stream: TcpStream) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
    let mut buf = [0u8; 8192];
    let n = stream.read(&mut buf)?;
    let req = String::from_utf8_lossy(&buf[..n]);
    let path = req
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("/");
    let (status, ctype, body): (&str, &str, String) = match path {
        "/evil.html" => ("200 OK", "text/html; charset=utf-8", EVIL_HTML.to_string()),
        "/evil.js" => ("200 OK", "application/javascript; charset=utf-8", EVIL_JS.to_string()),
        "/csp-probe" => ("200 OK", "text/plain; charset=utf-8", "probe-ok\n".to_string()),
        _ => ("404 Not Found", "text/plain; charset=utf-8", "not found\n".to_string()),
    };
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes())?;
    stream.flush()
}

// ---------------------------------------------------------------------------
// Hooks du mode bridge : fenêtre visible, minuterie, orchestration.
// ---------------------------------------------------------------------------

struct BridgeRuntime {
    browser: Option<Browser>,
    hwnd: isize,
    page_done_at: Option<Instant>,
    external_started_at: Option<Instant>,
    external_done_at: Option<Instant>,
    completed: bool,
}

pub struct BridgeHooks {
    rt: Mutex<BridgeRuntime>,
}

static BRIDGE_HOOKS: OnceLock<Arc<BridgeHooks>> = OnceLock::new();

pub fn make_hooks() -> Arc<dyn ModeHooks> {
    let hooks = Arc::new(BridgeHooks {
        rt: Mutex::new(BridgeRuntime {
            browser: None,
            hwnd: 0,
            page_done_at: None,
            external_started_at: None,
            external_done_at: None,
            completed: false,
        }),
    });
    let _ = BRIDGE_HOOKS.set(Arc::clone(&hooks));
    hooks
}

fn bridge_tick(shared: &Arc<Shared>) {
    let Some(hooks) = BRIDGE_HOOKS.get() else { return };
    let mut actions: Vec<(&'static str, Option<Browser>)> = Vec::new();
    {
        let Ok(mut rt) = hooks.rt.lock() else { return };
        if rt.completed {
            return;
        }
        let hold = if shared.opts.hold_ms > 0 {
            shared.opts.hold_ms
        } else {
            1200
        };
        if let Some(done_at) = rt.page_done_at {
            if rt.external_started_at.is_none() && done_at.elapsed() >= Duration::from_millis(hold) {
                rt.external_started_at = Some(Instant::now());
                if let Some(browser) = rt.browser.clone() {
                    actions.push(("external", Some(browser)));
                }
            }
        }
        if let Some(done_at) = rt.external_done_at {
            if done_at.elapsed() >= Duration::from_millis(350) {
                rt.completed = true;
                actions.push(("finish", None));
            }
        }
        if rt.external_started_at.is_some() && rt.external_done_at.is_none() {
            if let Some(started) = rt.external_started_at {
                if started.elapsed() > Duration::from_secs(12) {
                    rt.completed = true;
                    if let Ok(mut core) = shared.bridge.lock() {
                        core.error_note = "external_page_timeout".to_string();
                    }
                    actions.push(("finish", None));
                }
            }
        }
        if rt.page_done_at.is_none() && shared.started.elapsed() > Duration::from_secs(30) {
            rt.completed = true;
            if let Ok(mut core) = shared.bridge.lock() {
                core.error_note = "internal_page_timeout".to_string();
            }
            actions.push(("finish", None));
        }
        if shared.started.elapsed() > Duration::from_secs(50) {
            rt.completed = true;
            if let Ok(mut core) = shared.bridge.lock() {
                core.error_note = "global_timeout".to_string();
            }
            actions.push(("finish", None));
        }
    }
    for (action, browser) in actions {
        match action {
            "external" => {
                if let Some(mut browser) = browser {
                    let url = format!("http://127.0.0.1:{}/evil.html", shared.http_port);
                    shared.log_event(&format!("navigate_external url={url}"));
                    navigate_main(&mut browser, &url);
                }
            }
            "finish" => {
                write_bridge_report(shared, "");
                shared.log_event("bridge_finish");
                quit_message_loop();
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn bridge_wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, KillTimer, WM_CLOSE, WM_DESTROY, WM_SIZE, WM_TIMER,
    };
    match msg {
        WM_SIZE => {
            if let Some(shared) = cef_common::ACTIVE_SHARED.get() {
                if let Some(hooks) = BRIDGE_HOOKS.get() {
                    let browser = hooks.rt.lock().ok().and_then(|r| r.browser.clone());
                    if let Some(browser) = browser {
                        if let Some(host) = browser.host() {
                            let child: windows_sys::Win32::Foundation::HWND = host.window_handle().0.cast();
                            if !child.is_null() {
                                let (cw, ch) = cef_common::window_client_size(hwnd);
                                use windows_sys::Win32::UI::WindowsAndMessaging::{
                                    SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
                                };
                                unsafe {
                                    SetWindowPos(child, std::ptr::null_mut(), 0, 0, cw, ch, SWP_NOZORDER | SWP_NOACTIVATE);
                                }
                            }
                        }
                    }
                }
                let _ = shared;
            }
            0
        }
        WM_TIMER => {
            if wparam == 1 {
                if let Some(shared) = cef_common::ACTIVE_SHARED.get() {
                    bridge_tick(shared);
                }
            }
            0
        }
        WM_CLOSE => {
            if let Some(shared) = cef_common::ACTIVE_SHARED.get() {
                if let Ok(mut core) = shared.bridge.lock() {
                    if !core.finished {
                        core.error_note = "fenetre_fermee_avant_fin".to_string();
                    }
                }
                write_bridge_report(shared, "");
                quit_message_loop();
            }
            0
        }
        WM_DESTROY => {
            unsafe {
                KillTimer(hwnd, 1);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

impl ModeHooks for BridgeHooks {
    fn on_context_initialized(&self, shared: &Arc<Shared>) -> Option<Client> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetTimer, ShowWindow, SW_SHOW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
        };
        let hinstance = register_window_class("AeroStep0Bridge", Some(bridge_wnd_proc));
        let hwnd = cef_common::create_host_window(
            "AeroStep0Bridge",
            "AERO Étape 0 — Pont sécurisé aero://ui",
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            0,
            120,
            80,
            1060,
            800,
            hinstance,
        );
        if hwnd.is_null() {
            eprintln!("AERO-STEP0 bridge: CreateWindowExW failed");
            return None;
        }
        let (cw, ch) = cef_common::window_client_size(hwnd);
        if let Ok(mut rt) = self.rt.lock() {
            rt.hwnd = hwnd as isize;
        }
        let client = ProtoClient::new(Arc::clone(shared));
        let window_info = WindowInfo {
            runtime_style: RuntimeStyle::ALLOY,
            ..Default::default()
        }
        .set_as_child(
            cef_common::cef_parent_handle(hwnd),
            &cef_common::cef_bounds(0, 0, cw, ch),
        );
        let url = CefString::from("aero://ui/bridge.html");
        let settings = BrowserSettings::default();
        let mut client_opt = Some(client.clone());
        let created = browser_host_create_browser(
            Some(&window_info),
            client_opt.as_mut(),
            Some(&url),
            Some(&settings),
            None,
            None,
        );
        shared.log_event(&format!("browser_create={created}"));
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            SetTimer(hwnd, 1, 150, None);
        }
        Some(client)
    }

    fn on_after_created(&self, _shared: &Arc<Shared>, browser: &mut Browser) {
        if let Ok(mut rt) = self.rt.lock() {
            if rt.browser.is_none() {
                rt.browser = Some(browser.clone());
            }
        }
    }

    fn on_load_end(
        &self,
        shared: &Arc<Shared>,
        _browser: &mut Browser,
        frame: &mut Frame,
        http_status: i32,
    ) {
        if frame.is_main() != 1 {
            return;
        }
        let url = userfree_to_string(&frame.url());
        shared.log_event(&format!("load_end main status={http_status} url={}", sanitize_url_for_log(&url)));
    }

    fn on_console(&self, shared: &Arc<Shared>, browser: Option<&mut Browser>, message: &str) {
        if message.starts_with("AERO_BRIDGE_DONE") {
            if let Ok(mut rt) = self.rt.lock() {
                if rt.page_done_at.is_none() {
                    rt.page_done_at = Some(Instant::now());
                    if let Some(b) = browser.as_ref() {
                        rt.browser = Some((*b).clone());
                    }
                }
            }
            shared.log_event("page_bridge_done");
        } else if message.starts_with("AERO_EXTERNAL_DONE") {
            if let Ok(mut rt) = self.rt.lock() {
                if rt.external_done_at.is_none() {
                    rt.external_done_at = Some(Instant::now());
                }
            }
            shared.log_event("page_external_done");
        }
    }

    fn on_before_browse(
        &self,
        shared: &Arc<Shared>,
        _browser: Option<&mut Browser>,
        frame: Option<&mut Frame>,
        current_url: &str,
        target_url: &str,
        is_main: bool,
    ) -> bool {
        let _ = shared;
        if !target_url.starts_with("aero://") {
            return true;
        }
        let target_ok = parse_aero_url(target_url).is_some();
        if !target_ok {
            return false;
        }
        if is_main {
            let cur_ok = current_url.is_empty()
                || current_url == "about:blank"
                || is_aero_ui_origin(current_url);
            if !cur_ok {
                return false;
            }
            let target_page_ok = match parse_aero_url(target_url) {
                Some(("ui", "/index.html", None)) | Some(("ui", "/bridge.html", None)) => true,
                _ => false,
            };
            return target_page_ok;
        }
        // Sous-frame : uniquement iframe.html depuis une page aero://ui.
        let target_ok = target_url == "aero://ui/iframe.html";
        if !target_ok {
            return false;
        }
        let parent_ok = frame
            .as_ref()
            .and_then(|f| f.parent())
            .map(|p| {
                let url = userfree_to_string(&p.url());
                is_aero_ui_origin(&url)
            })
            .unwrap_or(false);
        parent_ok
    }

    fn on_query_str(
        &self,
        shared: &Arc<Shared>,
        browser: Option<Browser>,
        frame: Option<Frame>,
        _query_id: i64,
        request: &str,
        _persistent: bool,
        callback: Arc<Mutex<dyn BrowserSideCallback>>,
    ) -> bool {
        handle_query(shared, browser, frame, request, callback)
    }
}

// ---------------------------------------------------------------------------
// Rapport JSON.
// ---------------------------------------------------------------------------

fn extract_tests(lines: &[cef_common::ConsoleLine], prefix: &str) -> Vec<Json> {
    let mut out = Vec::new();
    for c in lines {
        if let Some(pos) = c.line.find(prefix) {
            let payload = c.line[pos + prefix.len()..].trim();
            if let Ok(v) = parse_json_strict(payload, 8) {
                let name = v.get("name").and_then(Json::as_str).unwrap_or("?").to_string();
                let pass = v.get("pass").and_then(Json::as_bool).unwrap_or(false);
                let kind = v.get("kind").and_then(Json::as_str).unwrap_or("").to_string();
                let detail = v.get("detail").and_then(Json::as_str).unwrap_or("").to_string();
                out.push(
                    Json::obj()
                        .set("name", name)
                        .set("pass", pass)
                        .set("kind", kind)
                        .set("detail", detail),
                );
            }
        }
    }
    out
}

fn list_count(v: &[Json], key: &str, val: &str) -> usize {
    v.iter()
        .filter(|t| t.get(key).and_then(Json::as_str) == Some(val))
        .count()
}

fn tests_all_pass(tests: &[Json]) -> bool {
    !tests.is_empty()
        && tests
            .iter()
            .all(|t| t.get("pass").and_then(Json::as_bool).unwrap_or(false))
}

pub fn finish_bridge_report(shared: &Arc<Shared>, error: &str) {
    write_bridge_report(shared, error);
}

pub fn write_bridge_report(shared: &Arc<Shared>, error: &str) -> bool {
    {
        let Ok(mut core) = shared.bridge.lock() else { return false };
        if core.finished {
            return false;
        }
        core.finished = true;
        if !error.is_empty() && core.error_note.is_empty() {
            core.error_note = error.to_string();
        }
    }
    let lines = shared.console.lock().map(|l| l.clone()).unwrap_or_default();
    let internal_tests = extract_tests(&lines, "AERO_BRIDGE_TEST ");
    let external_tests = extract_tests(&lines, "AERO_EXTERNAL_TEST ");
    let (decisions, scheme_denials, nav_blocks, error_note) = {
        let core = shared.bridge.lock().unwrap();
        (
            core.decisions.clone(),
            shared.scheme_denials.lock().map(|l| l.clone()).unwrap_or_default(),
            shared.nav_blocks.lock().map(|l| l.clone()).unwrap_or_default(),
            core.error_note.clone(),
        )
    };
    let events = shared.events.lock().map(|l| l.clone()).unwrap_or_default();

    let count_code = |code: i32| decisions.iter().filter(|d| !d.accepted && d.code == code).count();
    let accepted: Vec<&Decision> = decisions.iter().filter(|d| d.accepted).collect();
    let reason_count = |sub: &str| decisions.iter().filter(|d| d.reason.contains(sub)).count();
    let external_rejected = decisions
        .iter()
        .filter(|d| !d.accepted && d.origin.starts_with("http://"))
        .count();
    let aero_nav_blocks = nav_blocks.iter().filter(|n| n.to.starts_with("aero://")).count();
    let aero_scheme_denials = scheme_denials.len();
    let factory_ok = events.iter().any(|e| e.contains("scheme_factory_registered=1"));
    // Depuis une origine http externe, Chromium bloque `fetch` vers aero:// avant
    // le handler de schéma (schéma sans CORS_ENABLED, origine non autorisée).
    let ext_fetch_names = ["external_fetch_aero_js_blocked", "external_fetch_session_js_blocked"];
    let ext_fetch_blocked = ext_fetch_names.iter().all(|name| {
        external_tests.iter().any(|t| {
            t.get("name").and_then(Json::as_str) == Some(*name)
                && t.get("pass").and_then(Json::as_bool) == Some(true)
        })
    });

    let mut checks = Vec::new();
    let mut add_check = |name: &str, pass: bool, detail: String| {
        checks.push(Json::obj().set("name", name).set("pass", pass).set("detail", detail));
    };
    add_check(
        "scheme_factory_registered",
        factory_ok,
        format!("events={}", events.len()),
    );
    add_check(
        "allowed_commands_accepted",
        accepted.len() >= 4 && accepted.iter().any(|d| d.command == "ui.ready")
            && accepted.iter().any(|d| d.command == "theme.get")
            && accepted.iter().any(|d| d.command == "settings.get")
            && accepted.iter().any(|d| d.command == "navigation.open"),
        format!("acceptees={} commandes={:?}", accepted.len(), accepted.iter().map(|d| d.command.clone()).collect::<Vec<_>>()),
    );
    add_check(
        "unknown_command_rejected",
        count_code(4005) >= 1,
        format!("refus_4005={}", count_code(4005)),
    );
    add_check(
        "bad_token_rejected",
        count_code(4003) >= 1,
        format!("refus_4003={}", count_code(4003)),
    );
    add_check(
        "bad_envelope_rejected",
        count_code(4004) >= 2,
        format!("refus_4004={}", count_code(4004)),
    );
    add_check(
        "bad_payload_rejected",
        count_code(4006) >= 5,
        format!("refus_4006={}", count_code(4006)),
    );
    add_check(
        "oversized_message_rejected",
        count_code(4007) >= 1,
        format!("refus_4007={}", count_code(4007)),
    );
    add_check(
        "duplicate_id_rejected",
        count_code(4008) >= 1,
        format!("refus_4008={}", count_code(4008)),
    );
    add_check(
        "duplicate_json_key_rejected",
        reason_count("json_invalide:duplicate_key") >= 1,
        format!("duplicate_key={}", reason_count("json_invalide:duplicate_key")),
    );
    add_check(
        "malformed_json_rejected",
        reason_count("json_invalide") >= 2,
        format!("json_invalide={}", reason_count("json_invalide")),
    );
    add_check(
        "subframe_rejected",
        count_code(4002) >= 1,
        format!("refus_frame_4002={}", count_code(4002)),
    );
    add_check(
        "external_origin_rejected",
        external_rejected >= 1,
        format!("refus_origine_externe={external_rejected}"),
    );
    add_check(
        "external_navigation_blocked",
        aero_nav_blocks >= 1,
        format!("blocages_navigation={aero_nav_blocks}"),
    );
    add_check(
        "external_scheme_access_blocked",
        ext_fetch_blocked && aero_nav_blocks >= 1,
        format!(
            "fetch_externe_bloque={ext_fetch_blocked} refus_handler_schema={aero_scheme_denials} blocages_navigation={aero_nav_blocks}"
        ),
    );
    add_check(
        "internal_page_tests_all_pass",
        tests_all_pass(&internal_tests),
        format!(
            "reussis={}/{}",
            internal_tests.iter().filter(|t| t.get("pass").and_then(Json::as_bool) == Some(true)).count(),
            internal_tests.len()
        ),
    );
    add_check(
        "external_page_tests_all_pass",
        tests_all_pass(&external_tests),
        format!(
            "reussis={}/{}",
            external_tests.iter().filter(|t| t.get("pass").and_then(Json::as_bool) == Some(true)).count(),
            external_tests.len()
        ),
    );
    let overall = checks.iter().all(|c| c.get("pass").and_then(Json::as_bool) == Some(true))
        && error_note.is_empty();

    let report = Json::obj()
        .set("prototype", "E-pont-aero")
        .set("mode", "bridge")
        .set("arch", std::env::consts::ARCH)
        .set("os", std::env::consts::OS)
        .set("overall_pass", overall)
        .set("error", error_note.clone())
        .set("token_bits", 256i64)
        .set("token_length", shared.token.len() as i64)
        .set("http_test_server_port", shared.http_port as i64)
        .set("scheme", Json::obj()
            .set("name", "aero")
            .set("flags", "STANDARD|SECURE|FETCH_ENABLED")
            .set("cors_enabled", false)
            .set("csp_bypassing", false)
            .set("server", "AeroSchemeFactory (Rust, liste blanche de chemins)"))
        .set("command_allowlist", Json::Arr(vec!["ui.ready".into(), "theme.get".into(), "settings.get".into(), "navigation.open".into()]))
        .set("page_csp", Json::obj()
            .set("default_src", "'none'")
            .set("script_src", "aero://ui")
            .set("style_src", "aero://ui")
            .set("img_src", "aero://ui data:")
            .set("connect_src", "aero://ui")
            .set("frame_src", "aero://ui/iframe.html")
            .set("frame_ancestors", "'none'")
            .set("base_uri", "'none'")
            .set("form_action", "'none'")
            .set("object_src", "'none'")
            .set("no_inline", true)
            .set("no_eval", true))
        .set("rust_checks", Json::Arr(checks))
        .set("internal_page_tests", Json::Arr(internal_tests.clone()))
        .set("external_page_tests", Json::Arr(external_tests.clone()))
        .set("rust_decisions", decisions_to_json(&decisions))
        .set("scheme_denials", Json::Arr(scheme_denials.iter().map(|d| Json::obj().set("url", d.url.clone()).set("reason", d.reason.clone())).collect()))
        .set("navigation_blocks", Json::Arr(nav_blocks.iter().map(|n| Json::obj().set("from", n.from.clone()).set("to", n.to.clone()).set("reason", n.reason.clone())).collect()))
        .set("events", Json::Arr(events.iter().map(|e| Json::from(e.clone())).collect()))
        .set("console", console_to_json(shared));

    let path = shared
        .opts
        .out
        .clone()
        .unwrap_or_else(|| default_local_dir("reports").join("bridge-report.json"));
    match write_file(&path, &report.to_pretty()) {
        Ok(()) => println!(
            "AERO-STEP0 bridge overall_pass={} internal={}/{} external={}/{} decisions={} scheme_denials={} nav_blocks={} error={}",
            overall,
            internal_tests.iter().filter(|t| t.get("pass").and_then(Json::as_bool) == Some(true)).count(),
            internal_tests.len(),
            external_tests.iter().filter(|t| t.get("pass").and_then(Json::as_bool) == Some(true)).count(),
            external_tests.len(),
            decisions.len(),
            aero_scheme_denials,
            nav_blocks.len(),
            error_note
        ),
        Err(e) => eprintln!("AERO-STEP0 bridge: rapport non ecrit: {e}"),
    }
    true
}


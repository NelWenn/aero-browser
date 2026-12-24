//! Journalisation applicative structurée (logfmt), sans dépendance externe.
//!
//! - Fichier principal : `%LOCALAPPDATA%\AERO\logs\aero.log` (ajout ; rotation au
//!   démarrage au-delà de 5 Mio, un seul ancien fichier `aero.log.old` conservé).
//! - Niveau par défaut : `INFO`, ajustable avec `AERO_LOG=debug|info|warn|error`.
//! - Seul le processus navigateur ouvre ce fichier ; les sous-processus CEF restent
//!   gérés par le journal CEF (`aero-cef.log`).
//! - Une erreur d'ouverture ou d'écriture ne bloque jamais le navigateur : le
//!   journal fichier est simplement désactivé pour le reste de la session. Les
//!   erreurs de rotation sont ignorées et le fichier courant reste utilisé en ajout.
//! - Toute URL doit passer par [`sanitize_url`] avant d'être journalisée.

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Seuil de rotation de `aero.log` (5 Mio).
pub const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

/// Longueur maximale conservée pour l'hôte d'une URL journalisée.
const MAX_URL_HOST_CHARS: usize = 80;
/// Longueur maximale conservée pour un nom de fichier `file:`.
const MAX_FILE_NAME_CHARS: usize = 64;

/// Niveaux de journalisation, du plus verbeux au plus critique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Level {
    Debug = 0,
    Info = 1,
    Warn = 2,
    Error = 3,
}

const DEFAULT_LEVEL: Level = Level::Info;

static MAX_LEVEL: AtomicU8 = AtomicU8::new(DEFAULT_LEVEL as u8);

static SINK: OnceLock<Mutex<Sink>> = OnceLock::new();

struct Sink {
    /// `None` lorsque le fichier n'a pas pu être ouvert ou que l'écriture a échoué.
    file: Option<File>,
}

/// Indique si un événement de ce niveau doit être traité.
///
/// Les macros `log_*` appellent cette fonction avant d'évaluer leurs arguments :
/// un événement `DEBUG` filtré ne coûte ni allocation ni formatage.
#[inline]
pub fn enabled(level: Level) -> bool {
    (level as u8) >= MAX_LEVEL.load(Ordering::Relaxed)
}

/// Libellé textuel d'un niveau pour le journal.
pub const fn level_label(level: Level) -> &'static str {
    match level {
        Level::Debug => "DEBUG",
        Level::Info => "INFO",
        Level::Warn => "WARN",
        Level::Error => "ERROR",
    }
}

/// Analyse une valeur de niveau (`debug`, `info`, `warn`, `error`), sans tenir
/// compte de la casse ni des espaces autour.
pub fn parse_level(raw: &str) -> Option<Level> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "debug" => Some(Level::Debug),
        "info" => Some(Level::Info),
        "warn" => Some(Level::Warn),
        "error" => Some(Level::Error),
        _ => None,
    }
}

/// Initialise le journal applicatif et retourne le niveau actif.
///
/// Ne bloque jamais le démarrage : toute erreur de création du répertoire, de
/// rotation ou d'ouverture est tolérée. Si le fichier est indisponible, un
/// message unique est écrit sur `stderr` puis le journal fichier reste désactivé.
pub fn init(app_log_file: &Path, log_dir: &Path) -> Level {
    let (level, invalid_env) = match std::env::var("AERO_LOG") {
        Ok(raw) => match parse_level(&raw) {
            Some(level) => (level, false),
            None => (DEFAULT_LEVEL, true),
        },
        Err(std::env::VarError::NotPresent) => (DEFAULT_LEVEL, false),
        Err(std::env::VarError::NotUnicode(_)) => (DEFAULT_LEVEL, true),
    };

    MAX_LEVEL.store(level as u8, Ordering::Relaxed);

    let _ = fs::create_dir_all(log_dir);
    let file = open_log_file(app_log_file);
    let file_opened = file.is_some();
    let _ = SINK.set(Mutex::new(Sink { file }));

    if invalid_env {
        crate::log_warn!("log_level_invalid", fallback = "info");
    }
    if !file_opened {
        let file_name = app_log_file
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("aero.log");
        let _ = writeln!(
            std::io::stderr(),
            "AERO: journal applicatif indisponible ({file_name}) ; journal fichier désactivé"
        );
    }
    level
}

/// Ouvre `aero.log` en ajout après une rotation best-effort.
fn open_log_file(path: &Path) -> Option<File> {
    rotate_if_needed(path);
    OpenOptions::new().create(true).append(true).open(path).ok()
}

/// Rotation best-effort : au-delà du seuil, `aero.log` est renommé `aero.log.old`
/// (l'ancien `aero.log.old` est supprimé au préalable). Toute erreur est ignorée :
/// le fichier courant reste alors utilisé en ajout.
fn rotate_if_needed(path: &Path) {
    let Ok(metadata) = fs::metadata(path) else {
        return;
    };
    if metadata.len() < MAX_LOG_BYTES {
        return;
    }
    let Some(file_name) = path.file_name() else {
        return;
    };
    let mut old_name = file_name.to_os_string();
    old_name.push(".old");
    let old_path: PathBuf = path.with_file_name(old_name);
    let _ = fs::remove_file(&old_path);
    let _ = fs::rename(path, &old_path);
}

/// Écrit un événement structuré (une ligne logfmt terminée par `\n`).
///
/// Les valeurs sont échappées (guillemets, espaces, caractères de contrôle) pour
/// qu'un événement occupe toujours exactement une ligne. En cas d'erreur
/// d'écriture, le journal fichier est désactivé sans panique.
pub fn write(level: Level, module: &str, event: &str, fields: &[(&str, String)]) {
    if !enabled(level) {
        return;
    }
    let Some(sink) = SINK.get() else {
        return;
    };

    let mut line = String::with_capacity(160);
    push_timestamp(&mut line, SystemTime::now());
    let _ = write!(
        line,
        " {:<5} pid={} mod={} event={}",
        level_label(level),
        std::process::id(),
        module,
        event
    );
    for (key, value) in fields {
        push_field(&mut line, key, value);
    }
    line.push('\n');

    let mut guard = sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(file) = guard.file.as_mut() else {
        return;
    };
    let written = file.write_all(line.as_bytes()).is_ok() && file.flush().is_ok();
    if !written {
        guard.file = None;
    }
}

/// Ajoute un champ `clé=valeur` en respectant la syntaxe logfmt.
fn push_field(out: &mut String, key: &str, value: &str) {
    out.push(' ');
    out.push_str(key);
    out.push('=');
    if !needs_quoting(value) {
        out.push_str(value);
        return;
    }
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn needs_quoting(value: &str) -> bool {
    value.is_empty()
        || value
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '=' | '\\'))
}

/// Écrit un horodatage UTC ISO 8601 (`AAAA-MM-JJTHH:MM:SS.mmmZ`).
fn push_timestamp(out: &mut String, now: SystemTime) {
    let duration = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = duration.as_secs();
    let millis = duration.subsec_millis();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let _ = write!(
        out,
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year,
        month,
        day,
        rem / 3_600,
        (rem % 3_600) / 60,
        rem % 60,
        millis
    );
}

/// Convertit un nombre de jours depuis l'époque Unix (1970-01-01) en date
/// grégorienne UTC `(année, mois, jour)`.
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    (year, month as u32, day as u32)
}

/// Assainit une URL avant journalisation.
///
/// - `http` / `https` : `https://hote[:port]` uniquement. Les identifiants
///   (`utilisateur:motdepasse@`), le chemin (y compris `;jsessionid=…`), la
///   requête (`?…`) et le fragment (`#…`) sont toujours supprimés ; `/`, `\`,
///   `;`, `?` et `#` terminent l'autorité.
/// - `file:` : `file:nom-du-fichier` (aucun répertoire personnel)
/// - `data:` : `data:` (aucun contenu)
/// - `about:` : `about:blank` ou `about:`
/// - `chrome:` : `chrome:`
/// - autre schéma : `schema:` ; texte brut, schéma invalide ou autorité
///   malformée (hôte hors `[A-Za-z0-9._-]`, IPv6 invalide, port non numérique
///   ou hors 1–65535, espace ou caractère de contrôle) : `<masque>`
pub fn sanitize_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    if starts_with_ignore_ascii_case(trimmed, "data:") {
        return "data:".to_string();
    }
    if starts_with_ignore_ascii_case(trimmed, "about:") {
        return if trimmed.eq_ignore_ascii_case("about:blank") {
            "about:blank".to_string()
        } else {
            "about:".to_string()
        };
    }
    if starts_with_ignore_ascii_case(trimmed, "chrome:") {
        return "chrome:".to_string();
    }
    if starts_with_ignore_ascii_case(trimmed, "file:") {
        return sanitize_file_url(trimmed);
    }

    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return "<masque>".to_string();
    };
    let scheme_lower = scheme.to_ascii_lowercase();
    if !matches!(scheme_lower.as_str(), "http" | "https") {
        return if is_valid_scheme(scheme) {
            format!("{scheme_lower}:")
        } else {
            "<masque>".to_string()
        };
    }

    let authority_end = rest
        .find(|c| matches!(c, '/' | '\\' | ';' | '?' | '#'))
        .unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let Some(authority) = sanitize_authority(authority) else {
        return "<masque>".to_string();
    };

    format!("{scheme_lower}://{authority}")
}

/// Valide et normalise l'autorité `hôte[:port]` d'une URL HTTP(S).
///
/// Supprime d'éventuels identifiants `utilisateur:motdepasse@`. Retourne `None`
/// pour une autorité vide ou malformée (caractère hors hôte, IPv6 invalide,
/// port non numérique ou hors plage, espace ou caractère de contrôle).
fn sanitize_authority(authority: &str) -> Option<String> {
    let host_port = match authority.rfind('@') {
        Some(pos) => &authority[pos + 1..],
        None => authority,
    };
    if host_port.is_empty()
        || host_port
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }

    let (host, port) = if let Some(rest) = host_port.strip_prefix('[') {
        let end = rest.find(']')?;
        let inside = &rest[..end];
        if inside.is_empty()
            || !inside
                .chars()
                .all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '.'))
        {
            return None;
        }
        let after = &rest[end + 1..];
        let port = if after.is_empty() {
            None
        } else {
            Some(after.strip_prefix(':')?)
        };
        (format!("[{inside}]"), port)
    } else {
        match host_port.rsplit_once(':') {
            Some((host, port)) => {
                if host.contains(':') {
                    return None;
                }
                (host.to_string(), Some(port))
            }
            None => (host_port.to_string(), None),
        }
    };

    let host_valid = match host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        Some(inner) => !inner.is_empty(),
        None => {
            !host.is_empty()
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
        }
    };
    if !host_valid {
        return None;
    }

    if let Some(port) = port {
        if port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let value: u32 = port.parse().ok()?;
        if value == 0 || value > 65_535 {
            return None;
        }
    }

    let mut out = host;
    if let Some(port) = port {
        out.push(':');
        out.push_str(port);
    }
    Some(out.chars().take(MAX_URL_HOST_CHARS).collect())
}

/// Réduit une URL `file:` à son nom de fichier (sans répertoire ni hôte).
fn sanitize_file_url(raw: &str) -> String {
    let after_scheme = &raw[5..];
    let after_slashes = after_scheme.trim_start_matches('/');
    let end = after_slashes
        .find(|c| matches!(c, '?' | '#'))
        .unwrap_or(after_slashes.len());
    let path = &after_slashes[..end];
    let name = path.rsplit(['/', '\\']).next().unwrap_or("");
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_FILE_NAME_CHARS)
        .collect();
    if name.is_empty() {
        "file:".to_string()
    } else {
        format!("file:{name}")
    }
}

fn is_valid_scheme(scheme: &str) -> bool {
    let bytes = scheme.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 16
        && bytes[0].is_ascii_alphabetic()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

fn starts_with_ignore_ascii_case(value: &str, prefix: &str) -> bool {
    value.len() >= prefix.len()
        && value.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// Durée d'une étape, journalisée en `DEBUG` quand cette valeur est détruite (`AERO_LOG=debug`).
#[must_use]
pub struct Span(Option<(&'static str, Instant)>);

pub fn span(step: &'static str) -> Span {
    Span(enabled(Level::Debug).then(|| (step, Instant::now())))
}

impl Drop for Span {
    fn drop(&mut self) {
        if let Some((step, start)) = self.0 {
            crate::log_debug!("span", step = step, us = start.elapsed().as_micros());
        }
    }
}

/// Journalise un événement `DEBUG` (filtré avant tout formatage).
#[macro_export]
macro_rules! log_debug {
    ($event:expr $(, $key:ident = $value:expr )* $(,)?) => {
        if $crate::logging::enabled($crate::logging::Level::Debug) {
            $crate::logging::write(
                $crate::logging::Level::Debug,
                module_path!(),
                $event,
                &[$( (stringify!($key), format!("{}", $value)) ),*],
            );
        }
    };
}

/// Journalise un événement `INFO` (filtré avant tout formatage).
#[macro_export]
macro_rules! log_info {
    ($event:expr $(, $key:ident = $value:expr )* $(,)?) => {
        if $crate::logging::enabled($crate::logging::Level::Info) {
            $crate::logging::write(
                $crate::logging::Level::Info,
                module_path!(),
                $event,
                &[$( (stringify!($key), format!("{}", $value)) ),*],
            );
        }
    };
}

/// Journalise un événement `WARN` (filtré avant tout formatage).
#[macro_export]
macro_rules! log_warn {
    ($event:expr $(, $key:ident = $value:expr )* $(,)?) => {
        if $crate::logging::enabled($crate::logging::Level::Warn) {
            $crate::logging::write(
                $crate::logging::Level::Warn,
                module_path!(),
                $event,
                &[$( (stringify!($key), format!("{}", $value)) ),*],
            );
        }
    };
}

/// Journalise un événement `ERROR` (filtré avant tout formatage).
#[macro_export]
macro_rules! log_error {
    ($event:expr $(, $key:ident = $value:expr )* $(,)?) => {
        if $crate::logging::enabled($crate::logging::Level::Error) {
            $crate::logging::write(
                $crate::logging::Level::Error,
                module_path!(),
                $event,
                &[$( (stringify!($key), format!("{}", $value)) ),*],
            );
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn parses_levels_case_insensitively() {
        assert_eq!(parse_level("debug"), Some(Level::Debug));
        assert_eq!(parse_level(" INFO "), Some(Level::Info));
        assert_eq!(parse_level("Warn"), Some(Level::Warn));
        assert_eq!(parse_level("error"), Some(Level::Error));
        assert_eq!(parse_level("trace"), None);
        assert_eq!(parse_level(""), None);
    }

    #[test]
    fn formats_utc_timestamp() {
        let time = UNIX_EPOCH + Duration::from_millis(1_797_734_202_817);
        let mut out = String::new();
        push_timestamp(&mut out, time);
        assert_eq!(out, "2026-12-20T02:36:42.817Z");
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_807), (2026, 12, 20));
    }

    #[test]
    fn sanitizes_urls_and_hides_sensitive_parts() {
        assert_eq!(
            sanitize_url("https://user:secret@example.com:8443/path/page?token=abc&q=secret#frag"),
            "https://example.com:8443"
        );
        assert_eq!(
            sanitize_url("https://duckduckgo.com/?q=rust+cef+browser"),
            "https://duckduckgo.com"
        );
        assert_eq!(
            sanitize_url("data:text/html;charset=utf-8,<h1>secret</h1>"),
            "data:"
        );
        assert_eq!(
            sanitize_url("file:///C:/Users/moi/AppData/Local/Temp/test/iframe.html?x=1"),
            "file:iframe.html"
        );
        assert_eq!(sanitize_url("about:blank"), "about:blank");
        assert_eq!(sanitize_url("about:version"), "about:");
        assert_eq!(sanitize_url("chrome://settings"), "chrome:");
        assert_eq!(sanitize_url("ftp://user:pass@host/file"), "ftp:");
        assert_eq!(sanitize_url("javascript:alert(1)"), "<masque>");
        assert_eq!(sanitize_url("   "), "");
    }

    #[test]
    fn sanitizes_http_urls_without_any_path_or_secret() {
        let cases = [
            (
                "https://user:PASS_SECRET@inexistant.invalid/reset/SUPER_SECRET_PATH?token=QUERY_SECRET#FRAG_SECRET",
                "https://inexistant.invalid",
            ),
            (
                "https://inexistant.invalid\\secret\\BACKSLASH_SECRET?token=QUERY_SECRET",
                "https://inexistant.invalid",
            ),
            (
                "https://example.com/path;jsessionid=SESSION_SECRET?x=1",
                "https://example.com",
            ),
            (
                "https://example.com;jsessionid=SESSION_SECRET",
                "https://example.com",
            ),
            (
                "HTTPS://Example.COM:8443/secret",
                "https://Example.COM:8443",
            ),
            ("https://user:pass@[::1]:8443/secret", "https://[::1]:8443"),
            ("https:///secret", "<masque>"),
            ("https://example.com%2FENCODED_PATH_SECRET?x=1", "<masque>"),
            ("https://example.com:NOT_A_PORT/path", "<masque>"),
            ("https://example.com:65536/path", "<masque>"),
            ("https://example.com:0/path", "<masque>"),
            ("https://exa mple.com/secret", "<masque>"),
            ("http://localhost:8080/secret", "http://localhost:8080"),
        ];
        let markers = [
            "PASS_SECRET",
            "SUPER_SECRET_PATH",
            "QUERY_SECRET",
            "FRAG_SECRET",
            "BACKSLASH_SECRET",
            "SESSION_SECRET",
            "ENCODED_PATH_SECRET",
            "NOT_A_PORT",
            "jsessionid",
            "secret",
        ];
        for (input, expected) in cases {
            let out = sanitize_url(input);
            assert_eq!(out, expected, "input={input}");
            for marker in markers {
                assert!(!out.contains(marker), "{marker} in {out}");
            }
            let authority = out.split_once("://").map(|(_, rest)| rest).unwrap_or("");
            assert!(!authority.contains('/'), "path in {out}");
            assert!(!authority.contains('\\'), "backslash in {out}");
            assert!(!authority.contains(';'), "matrix param in {out}");
        }
    }

    #[test]
    fn escapes_logfmt_values() {
        let mut out = String::new();
        push_field(&mut out, "url", "https://example.com/a b");
        assert_eq!(out, " url=\"https://example.com/a b\"");
        let mut out = String::new();
        push_field(&mut out, "error", "a\nb\"c\\d");
        assert_eq!(out, " error=\"a\\nb\\\"c\\\\d\"");
    }

    #[test]
    fn rotates_log_file_when_threshold_reached() {
        let dir = std::env::temp_dir().join(format!(
            "aero-logging-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("aero.log");
        let file = File::create(&path).expect("create log file");
        file.set_len(MAX_LOG_BYTES + 1).expect("set length");
        drop(file);

        rotate_if_needed(&path);

        assert!(!path.exists());
        assert!(dir.join("aero.log.old").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

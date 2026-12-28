//! Agendas de l'accueil : leurs adresses, et la lecture d'un fichier iCalendar (RFC 5545).
//!
//! Module pur. Une adresse ouvre tout l'agenda à qui la connaît : c'est un `Secret`, que ni la page, ni
//! le journal, ni un fichier lisible ne reçoivent. D'un événement ne sortent que son titre et ses
//! heures : ni description, ni invités, ni lieu.

use std::collections::HashMap;
use std::sync::Arc;

use super::dates::{DAY, day_of};
use super::home::{is_public, list, tidy};
use crate::json::quote;
use crate::vault::Secret;

pub const MAX_NAME: usize = 80;
const MAX_ADDRESS: usize = 2048;
const MAX_TITLE: usize = 200;
const MAX_ID: usize = 500;
const MAX_RULE: usize = 500;
/// Événements gardés par agenda, et dates ajoutées ou retirées par événement.
const MOST_ENTRIES: usize = 600;
const MOST_DATES: usize = 400;
/// Un événement plus lointain attend.
const AHEAD: i64 = 400 * DAY;
/// Un événement fini se voit encore ce temps-là : la page montre le mois d'avant.
const BEHIND: i64 = 70 * DAY;
/// Écart entre deux horloges du monde : une date sans fuseau connu ici n'est sûre qu'à cela près.
const ZONES: i64 = 14 * 3600;

/// Un événement, dans les mots d'iCalendar : la page calcule elle-même ses répétitions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub start: String,
    /// Fuseau de `start` et de `end`, par son nom IANA ; vide s'il n'est pas connu.
    pub zone: String,
    pub end: String,
    pub lasts: String,
    pub rule: String,
    pub more: Vec<String>,
    pub except: Vec<String>,
    pub id: String,
    /// Occurrence de `id` que celui-ci remplace.
    pub instead: String,
}

impl Entry {
    pub fn json(&self, calendar: usize) -> String {
        let dates = |all: &[String]| list(all.iter().map(|date| quote(date)));
        format!(
            "{{\"calendar\":{calendar},\"title\":{},\"start\":{},\"zone\":{},\"end\":{},\"lasts\":{},\
             \"rule\":{},\"more\":{},\"except\":{},\"id\":{},\"instead\":{}}}",
            quote(&self.title),
            quote(&self.start),
            quote(&self.zone),
            quote(&self.end),
            quote(&self.lasts),
            quote(&self.rule),
            dates(&self.more),
            dates(&self.except),
            quote(&self.id),
            quote(&self.instead)
        )
    }
}

/// Un agenda tel que la page le voit, sans son adresse.
#[derive(Clone, Debug, PartialEq)]
pub struct Calendar {
    pub id: u32,
    pub name: String,
    pub host: String,
    /// La dernière demande a échoué : ses événements sont ceux d'avant.
    pub failed: bool,
    /// Lu au moins une fois depuis l'ouverture d'AERO : sans quoi, vide ne veut pas dire libre.
    pub read: bool,
    pub entries: Arc<Vec<Entry>>,
}

/// Contenu d'un agenda. `name` est vide s'il ne le dit pas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feed {
    pub name: String,
    pub entries: Vec<Entry>,
}

/// Ce qu'a donné une adresse.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Feed(Feed),
    /// Ce n'est pas un agenda.
    Wrong,
    Large,
    Offline,
}

/// Adresse tapée, telle qu'AERO la demandera. Rien si elle n'est pas chiffrée ou pas sur le web.
pub fn address(typed: &str) -> Option<Secret> {
    let typed = typed.trim();
    let sound = |b: u8| b.is_ascii_graphic() && b != b'\\';
    if typed.len() > MAX_ADDRESS || !typed.bytes().all(sound) {
        return None;
    }
    let (scheme, rest) = typed.split_once("://")?;
    let rest = rest.split('#').next()?;
    let (server, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let server = server.to_ascii_lowercase();
    let (host, port) = server.split_once(':').unwrap_or((&server, "443"));
    // Ni nom d'utilisateur, ni adresse IPv6 : `@` et `[` n'en sont pas.
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.');
    let valid = ["https", "webcal"]
        .iter()
        .any(|s| scheme.eq_ignore_ascii_case(s))
        && host.bytes().all(plain)
        && is_public(host)
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|port| port > 0);
    let slash = if path.starts_with('/') { "" } else { "/" };
    valid.then(|| Secret::from(format!("https://{server}{slash}{path}")))
}

/// Une ligne longue se poursuit sur la suivante, après un blanc. La coupure peut tomber au milieu d'une
/// lettre accentuée : les octets d'abord, le texte ensuite.
fn unfold(body: &[u8]) -> String {
    let mut out = Vec::with_capacity(body.len() + 1);
    for line in body.split(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if let [b' ' | b'\t', rest @ ..] = line {
            out.extend_from_slice(rest);
        } else {
            out.push(b'\n');
            out.extend_from_slice(line);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Nom, paramètres et valeur d'une ligne. Un paramètre entre guillemets peut contenir `:` et `;`.
fn property(line: &str) -> Option<(&str, &str, &str)> {
    let mut quoted = false;
    let at = line.find(|c| {
        quoted ^= c == '"';
        c == ':' && !quoted
    })?;
    let (head, value) = (&line[..at], &line[at + 1..]);
    let (name, params) = head.split_once(';').unwrap_or((head, ""));
    Some((name, params, value.trim()))
}

fn param<'a>(params: &'a str, name: &str) -> &'a str {
    let mut quoted = false;
    let parts = params.split(|c| {
        quoted ^= c == '"';
        c == ';' && !quoted
    });
    let mut pairs = parts.filter_map(|part| part.split_once('='));
    let found = pairs.find(|(key, _)| key.eq_ignore_ascii_case(name));
    found.map_or("", |(_, value)| value.trim_matches('"'))
}

/// Texte d'iCalendar, sans ses `\` et sur une ligne.
fn plain(value: &str, most: usize) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        out.extend(match c {
            '\\' => chars
                .next()
                .map(|c| if matches!(c, 'n' | 'N') { ' ' } else { c }),
            c => Some(c),
        });
    }
    tidy(&out, most)
}

/// Instant d'une date (`20261227`) ou d'une heure (`20261227T090000`, `…Z`), lue en temps universel.
fn when(value: &str) -> Option<i64> {
    let part = |from: usize, to: usize| -> Option<i64> {
        let digits = value.get(from..to)?;
        let sound = digits.bytes().all(|b| b.is_ascii_digit());
        sound.then(|| digits.parse().ok())?
    };
    let day = day_of(part(0, 4)?, part(4, 6)? as usize, part(6, 8)?)? * DAY;
    let time = match &value[8..] {
        "" => 0,
        rest if rest.starts_with('T') && matches!(&rest[1..].len(), 6 | 7) => {
            let (hours, minutes, seconds) = (part(9, 11)?, part(11, 13)?, part(13, 15)?);
            let sound =
                hours < 24 && minutes < 60 && seconds <= 60 && matches!(&value[15..], "" | "Z");
            sound.then_some(hours * 3600 + minutes * 60 + seconds)?
        }
        _ => return None,
    };
    Some(day + time)
}

/// Une date bien écrite. D'une période (`début/fin`), son début.
fn date(value: &str) -> Option<String> {
    let value = value.split('/').next()?.trim();
    when(value).map(|_| value.into())
}

/// Durée en secondes (`P1DT2H30M`). Rien si elle est mal écrite, ou négative.
fn seconds(lasts: &str) -> Option<i64> {
    let (mut all, mut digits, mut last, mut time) = (0_i64, None, i64::MAX, false);
    for c in lasts.strip_prefix('P')?.chars() {
        let unit = match (c, time) {
            ('0'..='9', _) => {
                let more = i64::from(c as u8 - b'0');
                digits = Some(digits.unwrap_or(0_i64).checked_mul(10)?.checked_add(more)?);
                continue;
            }
            ('T', false) if digits.is_none() => {
                time = true;
                continue;
            }
            ('W', false) => 7 * DAY,
            ('D', false) => DAY,
            ('H', true) => 3600,
            ('M', true) => 60,
            ('S', true) => 1,
            _ => return None,
        };
        if unit >= last {
            return None;
        }
        all = all.checked_add(digits.take()?.checked_mul(unit)?)?;
        last = unit;
    }
    // Ni `P`, ni `P1DT`, que la page refuserait.
    let whole = digits.is_none() && last < if time { DAY } else { i64::MAX };
    whole.then_some(all)
}

/// Règle de répétition. À la seconde ou à l'heure, elle occuperait la page sans fin : aucun agenda n'en
/// écrit.
fn rule(value: &str) -> Option<String> {
    let value = value.to_ascii_uppercase();
    let field = |name: &str| {
        let mut parts = value.split(';').filter_map(|part| part.split_once('='));
        parts.find(|(key, _)| *key == name).map(|(_, value)| value)
    };
    let sound = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b"=;,+-".contains(&b);
    let valid = value.len() <= MAX_RULE
        && value.bytes().all(sound)
        && ["DAILY", "WEEKLY", "MONTHLY", "YEARLY"].contains(&field("FREQ")?)
        && field("INTERVAL").is_none_or(|n| n.parse::<u32>().is_ok_and(|n| n > 0));
    valid.then_some(value)
}

/// Premiers mots des noms IANA.
const AREAS: [&str; 13] = [
    "Africa",
    "America",
    "Antarctica",
    "Arctic",
    "Asia",
    "Atlantic",
    "Australia",
    "Canada",
    "Etc",
    "Europe",
    "Indian",
    "Pacific",
    "US",
];

/// Noms sans région, et ceux qu'écrivent Outlook et Exchange (`windowsZones` du CLDR), un par ligne.
const OTHERS: &str = include_str!("zones.txt");

/// Nom IANA d'un fuseau. Un éditeur peut mettre le sien devant : `/exemple.org/Europe/Paris`.
fn zone(name: &str) -> String {
    let sound = |b: u8| b.is_ascii_alphanumeric() || b"/_+-.".contains(&b);
    let parts: Vec<&str> = name.split('/').collect();
    let area = parts.iter().position(|part| AREAS.contains(part));
    match area {
        Some(at) if at + 1 < parts.len() && name.len() <= 100 && name.bytes().all(sound) => {
            parts[at..].join("/")
        }
        _ => {
            let mut others = OTHERS.lines().filter_map(|line| line.split_once('='));
            let known = others.find(|(other, _)| *other == name.trim_start_matches('/'));
            known.map_or("", |(_, iana)| iana).into()
        }
    }
}

/// Date ou heure d'une ligne, et son fuseau si elle en dépend.
fn moment(params: &str, value: &str) -> (String, String) {
    let value = date(value).unwrap_or_default();
    // Ni un jour entier, ni une heure universelle.
    let zone = if value.len() == 15 {
        zone(param(params, "TZID"))
    } else {
        String::new()
    };
    (value, zone)
}

/// Un événement en cours de lecture.
#[derive(Default)]
struct Draft {
    entry: Entry,
    /// Fuseau de la fin, qui peut être un autre : un vol, par exemple.
    end_zone: String,
    cancelled: bool,
}

/// Un événement lu : le montrer ou non, et l'instant où il commence.
type Read = (bool, i64, Entry);

impl Draft {
    fn take(&mut self, name: &str, params: &str, value: &str) {
        let entry = &mut self.entry;
        let dates = || value.split(',').filter_map(date);
        match name {
            "SUMMARY" => entry.title = plain(value, MAX_TITLE),
            "UID" => entry.id = plain(value, MAX_ID),
            "STATUS" => self.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            "DTSTART" => (entry.start, entry.zone) = moment(params, value),
            "DTEND" => (entry.end, self.end_zone) = moment(params, value),
            "DURATION" if seconds(value).is_some() => entry.lasts = value.into(),
            "RRULE" => entry.rule = rule(value).unwrap_or_default(),
            "RDATE" => entry.more.extend(dates()),
            "EXDATE" => entry.except.extend(dates()),
            "RECURRENCE-ID" => entry.instead = date(value).unwrap_or_default(),
            _ => {}
        }
    }

    fn finish(self, now: i64) -> Option<Read> {
        let mut entry = self.entry;
        let start = when(&entry.start)?;
        // Une fin d'un autre fuseau ne se compare pas au début, et la page n'en connaît qu'un.
        let alike = entry.end.len() == entry.start.len() && self.end_zone == entry.zone;
        let universal = entry.end.ends_with('Z') && entry.start.len() > 8;
        if !(universal || alike) || alike && entry.end <= entry.start {
            entry.end.clear();
        }
        if !entry.end.is_empty() {
            entry.lasts.clear();
        }
        let length = match (when(&entry.end), seconds(&entry.lasts)) {
            (Some(end), _) => (end - start).max(0),
            (None, Some(lasts)) => lasts,
            (None, None) if entry.start.len() == 8 => DAY,
            (None, None) => 0,
        };
        // Le début de sa dernière occurrence. Un jour d'arrêt en fait encore partie.
        let until = entry
            .rule
            .split(';')
            .find_map(|part| part.strip_prefix("UNTIL="));
        let until = until.and_then(|day| Some(when(day)? + if day.len() == 8 { DAY } else { 0 }));
        let last = match entry.rule.as_str() {
            "" => start,
            _ => until.unwrap_or(i64::MAX),
        };
        let last = entry
            .more
            .iter()
            .filter_map(|day| when(day))
            .fold(last, i64::max);
        let over = last.saturating_add(length) < now - BEHIND - ZONES;
        let kept = !self.cancelled && !over && start < now + AHEAD;
        Some((kept, start, entry))
    }
}

/// Lit un agenda. Rien si ce n'en est pas un.
pub fn read(body: &[u8], now: i64) -> Option<Feed> {
    let text = unfold(body);
    let text = text.trim_start_matches(['\n', '\u{feff}']);
    let head = text.get(..15)?;
    if !head.eq_ignore_ascii_case("BEGIN:VCALENDAR") {
        return None;
    }
    let (mut depth, mut name, mut draft) = (0_usize, String::new(), None::<Draft>);
    let (mut kept, mut lost) = (Vec::new(), Vec::new());
    for (key, params, value) in text.lines().filter_map(property) {
        match (key.to_ascii_uppercase().as_str(), &mut draft) {
            ("BEGIN", _) => {
                depth += 1;
                if depth == 2 && value.eq_ignore_ascii_case("VEVENT") {
                    draft = Some(Draft::default());
                }
            }
            ("END", _) => {
                depth = depth.saturating_sub(1);
                if let Some(read) = draft.take_if(|_| depth < 2).and_then(|d| d.finish(now)) {
                    if read.0 {
                        kept.push(read)
                    } else {
                        lost.push(read)
                    }
                }
            }
            ("X-WR-CALNAME", None) if depth == 1 => name = plain(value, MAX_NAME),
            // Une alarme, plus profonde, a sa propre description et sa propre durée.
            (key, Some(draft)) if depth == 2 => draft.take(key, params, value),
            _ => {}
        }
    }
    // Ceux qui se répètent d'abord, puis les plus proches à venir, puis les derniers passés.
    let once = |e: &Entry| e.rule.is_empty() && e.more.is_empty() && e.instead.is_empty();
    kept.sort_by_key(|(_, start, entry)| {
        let past = once(entry) && *start < now - 2 * DAY;
        (once(entry), past, if past { -*start } else { *start })
    });
    lost.extend(kept.split_off(kept.len().min(MOST_ENTRIES)));

    // Une occurrence déplacée ou annulée qui n'est pas montrée ne doit pas revenir à sa première place.
    let mut gone: HashMap<String, Vec<String>> = HashMap::new();
    for (.., entry) in lost
        .into_iter()
        .filter(|(.., e)| !e.instead.is_empty() && !e.id.is_empty())
    {
        gone.entry(entry.id).or_default().push(entry.instead);
    }
    for dates in gone.values_mut() {
        dates.sort();
        dates.dedup();
        // Recopiées dans chaque évènement du même nom : sans limite, un agenda hostile remplirait la mémoire.
        dates.drain(..dates.len().saturating_sub(MOST_DATES));
    }
    let settle = |(.., mut entry): Read| {
        if entry.instead.is_empty() {
            entry
                .except
                .extend(gone.get(&entry.id).into_iter().flatten().cloned());
        }
        for dates in [&mut entry.more, &mut entry.except] {
            dates.sort();
            dates.dedup();
            // Les plus anciennes ne se montrent plus.
            dates.drain(..dates.len().saturating_sub(MOST_DATES));
        }
        entry
    };
    Some(Feed {
        name,
        entries: kept.into_iter().map(settle).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 27 décembre 2026, 05:45 UTC.
    const NOW: i64 = 1_798_350_300;

    fn feed(events: &str) -> Feed {
        let text = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{events}END:VCALENDAR\r\n");
        read(text.as_bytes(), NOW).expect("agenda")
    }

    fn event(lines: &[&str]) -> String {
        format!("BEGIN:VEVENT\r\n{}\r\nEND:VEVENT\r\n", lines.join("\r\n"))
    }

    fn one(lines: &[&str]) -> Entry {
        let mut entries = feed(&event(lines)).entries;
        assert_eq!(entries.len(), 1, "{lines:?}");
        entries.remove(0)
    }

    fn shown(lines: &[&str]) -> bool {
        !feed(&event(lines)).entries.is_empty()
    }

    #[test]
    fn only_a_public_encrypted_address_is_asked() {
        let read = |typed: &str| address(typed).map(|address| address.text().to_string());
        for (typed, asked) in [
            (
                " webcal://Agenda.Exemple.fr/a.ics\n",
                "https://agenda.exemple.fr/a.ics",
            ),
            (
                "HTTPS://a.fr:8443/Privé?x".trim_end_matches("é?x"),
                "https://a.fr:8443/Priv",
            ),
            ("https://a.fr", "https://a.fr/"),
            ("https://a.fr?cle=B#c", "https://a.fr/?cle=B"),
            (
                "https://calendar.google.com/calendar/ical/moi%40a.fr/private-0123/basic.ics",
                "https://calendar.google.com/calendar/ical/moi%40a.fr/private-0123/basic.ics",
            ),
        ] {
            assert_eq!(read(typed).as_deref(), Some(asked), "{typed}");
        }
        let long = format!("https://a.fr/{}", "a".repeat(MAX_ADDRESS));
        for bad in [
            "",
            "a.fr/a.ics",
            "http://a.fr/a.ics",
            "file:///C:/a.ics",
            "aero://settings/",
            "https://",
            "https:///a.ics",
            "https://localhost/a.ics",
            "https://a.localhost/a.ics",
            "https://intranet/a.ics",
            "https://nas.LOCAL/a.ics",
            "https://192.168.1.1/a.ics",
            "https://127.1/a.ics",
            "https://127.0x1/a.ics",
            "https://2130706433/a.ics",
            "https://[::1]/a.ics",
            "https://a.fr./a.ics",
            "https://.fr/a.ics",
            "https://moi:secret@a.fr/a.ics",
            "https://a.fr@127.0.0.1/a.ics",
            "https://a.fr:0/a.ics",
            "https://a.fr:99999/a.ics",
            "https://a.fr:+443/a.ics",
            "https://a.fr\\@b.fr/a.ics",
            "https://a.fr/deux mots.ics",
            "https://a.fr/a\r\nHost: b.fr",
            "https://é.fr/a.ics",
            &long,
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn folded_and_escaped_lines_are_put_back() {
        let mut text = b"\xEF\xBB\xBFbegin:vcalendar\nX-WR-CALNAME:Famille\\, amis\nBEGIN:VEVENT\n\
            DTSTART;X-NOTE=\"a;b:c\";TZID=\"Europe/Paris\":20261228T0900\n\t00\n\
            SUMMARY;LANGUAGE=fr:D\xC3"
            .to_vec();
        // La coupure sépare les deux octets d'un « é ».
        text.extend_from_slice(b"\r\n \xA9jeuner\\; caf\r\n  \xC3\xA9\\\\th\xC3\xA9\\nchez\x07 L\xC3\xA9a\nEND:VEVENT\nEND:VCALENDAR");
        let feed = read(&text, NOW).unwrap();
        assert_eq!(feed.name, "Famille, amis");
        let Entry {
            title, start, zone, ..
        } = &feed.entries[0];
        assert_eq!(title, "Déjeuner; caf é\\thé chez Léa");
        assert_eq!(
            (start.as_str(), zone.as_str()),
            ("20261228T090000", "Europe/Paris")
        );

        let long = format!("SUMMARY:{}", "é".repeat(MAX_TITLE + 50));
        assert_eq!(
            one(&["DTSTART:20261228", &long]).title,
            "é".repeat(MAX_TITLE)
        );
        for bad in [
            "",
            "<html>BEGIN:VCALENDAR",
            "BEGIN:VEVENT\nDTSTART:20261228\nEND:VEVENT",
            "BEGIN:VCALENDé",
        ] {
            assert_eq!(read(bad.as_bytes(), NOW), None, "{bad}");
        }
        assert_eq!(
            read(b"BEGIN:VCALENDAR\nEND:VCALENDAR", NOW),
            Some(Feed::default())
        );
    }

    #[test]
    fn only_what_the_page_shows_leaves_the_file() {
        let secret = "DESCRIPTION:secret\r\nLOCATION:secret\r\nATTENDEE;CN=secret:mailto:secret@a.fr\r\n\
            ORGANIZER:secret\r\nURL:https://secret.fr/\r\nCOMMENT:secret";
        let alarm =
            "BEGIN:VALARM\r\nSUMMARY:secret\r\nDURATION:PT5M\r\nTRIGGER:-PT10M\r\nEND:VALARM";
        let mut text = event(&[
            "UID:a",
            secret,
            alarm,
            "DTSTART:20261228T090000Z",
            "DTEND:20261228T100000Z",
        ]);
        text += "BEGIN:VTODO\r\nSUMMARY:secret\r\nDTSTART:20261228\r\nEND:VTODO\r\n";
        text += "BEGIN:VTIMEZONE\r\nTZID:secret\r\nBEGIN:STANDARD\r\nDTSTART:20261228\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n";
        let feed = feed(&text);
        assert_eq!(feed.entries.len(), 1);
        assert!(!format!("{feed:?}").contains("secret"));
        assert_eq!(
            feed.entries[0].json(2),
            "{\"calendar\":2,\"title\":\"\",\"start\":\"20261228T090000Z\",\"zone\":\"\",\
             \"end\":\"20261228T100000Z\",\"lasts\":\"\",\"rule\":\"\",\"more\":[],\"except\":[],\"id\":\"a\",\
             \"instead\":\"\"}"
        );
    }

    #[test]
    fn a_moved_or_cancelled_occurrence_does_not_come_back() {
        let weekly = event(&[
            "UID:a",
            "DTSTART;TZID=Europe/Paris:20260105T090000",
            "RRULE:FREQ=WEEKLY;BYDAY=MO",
            "EXDATE;TZID=Europe/Paris:20261228T090000,20270104T090000",
            "EXDATE;TZID=Europe/Paris:20270111T090000",
        ]);
        let instead = |id: &str, day: &str, to: &str, status: &str| {
            let (id, day) = (
                format!("UID:{id}"),
                format!("RECURRENCE-ID;TZID=Europe/Paris:{day}T090000"),
            );
            event(&[
                &id,
                &day,
                &format!("DTSTART;TZID=Europe/Paris:{to}"),
                status,
            ])
        };
        let text = [
            instead("a", "20270118", "20270118T090000", "STATUS:CANCELLED"),
            weekly,
            // Avancée à un jour passé depuis longtemps, puis repoussée au-delà de ce qui est montré.
            instead("a", "20270125", "20260901T090000", "STATUS:CONFIRMED"),
            instead("a", "20270201", "20290101T090000", ""),
            instead("a", "20270208", "20270209T140000", ""),
            instead("b", "20270215", "20270215T090000", "STATUS:CANCELLED"),
            event(&["UID:c", "DTSTART:20261228", "STATUS:CANCELLED"]),
        ];
        let entries = feed(&text.concat()).entries;
        let ids: Vec<_> = entries.iter().map(|e| (&*e.id, &*e.instead)).collect();
        assert_eq!(ids, [("a", ""), ("a", "20270208T090000")]);
        let days = [
            "20261228", "20270104", "20270111", "20270118", "20270125", "20270201",
        ];
        assert_eq!(entries[0].except, days.map(|day| format!("{day}T090000")));
        assert_eq!(entries[0].rule, "FREQ=WEEKLY;BYDAY=MO");
        assert!(entries[1].except.is_empty());
    }

    #[test]
    fn what_is_over_or_far_away_is_left_out() {
        for (lines, expected) in [
            (&["DTSTART:20261228"][..], true),
            // Un jour entier finit le lendemain.
            (&["DTSTART;VALUE=DATE:20261226"], true),
            (
                &["DTSTART;VALUE=DATE:20261220", "DTEND;VALUE=DATE:20261231"],
                true,
            ),
            (&["DTSTART;VALUE=DATE:20261220", "DURATION:P2W"], true),
            (
                &["DTSTART;VALUE=DATE:20260920", "DTEND;VALUE=DATE:20260922"],
                false,
            ),
            (&["DTSTART:20261226T200000Z"], true),
            // La page montre encore le mois dernier.
            (&["DTSTART:20261110T200000Z", "DURATION:PT1H"], true),
            (&["DTSTART:20261001T200000Z", "DURATION:PT1H"], false),
            (&["DTSTART:20200101", "RRULE:FREQ=YEARLY"], true),
            (
                &["DTSTART:20200101", "RRULE:FREQ=DAILY;UNTIL=20261226"],
                true,
            ),
            (
                &[
                    "DTSTART:20200101",
                    "RRULE:FREQ=DAILY;UNTIL=20261001T000000Z",
                ],
                false,
            ),
            (
                &[
                    "DTSTART:20200101",
                    "RRULE:FREQ=DAILY;UNTIL=20261001",
                    "RDATE:20270101",
                ],
                true,
            ),
            (
                &[
                    "DTSTART:20200101",
                    "RDATE;VALUE=PERIOD:20270101T080000Z/PT1H",
                ],
                true,
            ),
            (&["DTSTART:20200101", "RDATE:20200102"], false),
            (&["DTSTART:20280101"], true),
            (&["DTSTART:20280301"], false),
            (&["DTSTART:20280301", "RRULE:FREQ=DAILY"], false),
            (&["DTSTART:20261328"], false),
            (&["DTSTART:20261228T250000"], false),
            (&["DTSTART:2026-12-28"], false),
            (&["DTSTART:20261228T0900é"], false),
            (&["SUMMARY:sans date"], false),
        ] {
            assert_eq!(shown(lines), expected, "{lines:?}");
        }
    }

    #[test]
    fn a_page_is_given_only_what_it_can_read() {
        let start = "DTSTART;TZID=Europe/Paris:20261228T090000";
        for (line, end, lasts) in [
            (
                "DTEND;TZID=Europe/Paris:20261228T100000",
                "20261228T100000",
                "",
            ),
            ("DTEND:20261228T090000Z", "20261228T090000Z", ""),
            // Un vol arrive à l'heure d'ailleurs.
            ("DTEND;TZID=America/New_York:20261228T110000", "", ""),
            ("DTEND;TZID=Europe/Paris:20261228T080000", "", ""),
            ("DTEND:20261229", "", ""),
            ("DURATION:P1DT2H30M", "", "P1DT2H30M"),
            ("DURATION:P1W", "", "P1W"),
            ("DURATION:P", "", ""),
            ("DURATION:P1DT", "", ""),
            ("DURATION:PT", "", ""),
            ("DURATION:P1H", "", ""),
            ("DURATION:PT1M1H", "", ""),
            ("DURATION:-PT1H", "", ""),
            ("DURATION:PT99999999999999999999H", "", ""),
        ] {
            let entry = one(&[start, line]);
            assert_eq!((&*entry.end, &*entry.lasts), (end, lasts), "{line}");
        }
        assert_eq!(seconds("P1DT2H30M"), Some(DAY + 9000));
        for (line, rule) in [
            (
                "RRULE:freq=monthly;byday=-1FR;until=20270101T000000Z",
                "FREQ=MONTHLY;BYDAY=-1FR;UNTIL=20270101T000000Z",
            ),
            ("RRULE:FREQ=SECONDLY", ""),
            ("RRULE:FREQ=DAILY;INTERVAL=0", ""),
            ("RRULE:FREQ=DAILY;X=\"</script>\"", ""),
            ("RRULE:COUNT=3", ""),
        ] {
            assert_eq!(one(&[start, line]).rule, rule, "{line}");
        }
        for (name, iana) in [
            ("Europe/Paris", "Europe/Paris"),
            ("/Europe/Paris", "Europe/Paris"),
            (
                "/exemple.org/20050126_1/America/Argentina/Buenos_Aires",
                "America/Argentina/Buenos_Aires",
            ),
            ("Romance Standard Time", "Europe/Paris"),
            ("Singapore Standard Time", "Asia/Singapore"),
            ("tzone://Microsoft/Utc", "UTC"),
            ("Heure de chez moi", ""),
            ("Europe", ""),
            ("Europe/<b>", ""),
        ] {
            assert_eq!(zone(name), iana, "{name}");
        }
        // Une heure universelle ou un jour entier n'ont pas de fuseau.
        for start in [
            "DTSTART;TZID=Europe/Paris:20261228T090000Z",
            "DTSTART;TZID=Europe/Paris:20261228",
        ] {
            assert_eq!(one(&[start]).zone, "");
        }
    }

    #[test]
    fn a_huge_calendar_keeps_what_repeats_and_what_comes_first() {
        let day = |i: usize| {
            format!(
                "DTSTART:2027{:02}{:02}T{:02}0000Z",
                12 - i / 700,
                28 - i / 24 % 28,
                i % 24
            )
        };
        let mut text: String = (0..1000).map(|i| event(&[&day(i)])).collect();
        text += &event(&["UID:r", "DTSTART:20270101", "RRULE:FREQ=DAILY"]);
        let date_of = |i: usize| {
            format!(
                "{:04}{:02}{:02}",
                i / 336 + 1900,
                i / 28 % 12 + 1,
                i % 28 + 1
            )
        };
        let dates: Vec<_> = (0..2000).map(date_of).collect();
        text += &event(&["DTSTART:20270102", &format!("RDATE:{}", dates.join(","))]);
        let entries = feed(&text).entries;
        assert_eq!(entries.len(), MOST_ENTRIES);
        assert_eq!((&*entries[0].id, &*entries[1].start), ("r", "20270102"));
        assert_eq!(entries[1].more.len(), MOST_DATES);
        assert!(entries[2..].is_sorted_by_key(|e| &e.start));
        // Une imbrication sans fin ne coûte rien.
        assert!(feed(&"BEGIN:X\r\n".repeat(100_000)).entries.is_empty());
    }
}

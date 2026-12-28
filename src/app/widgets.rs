//! Météo et agendas de l'accueil : les demandes, hors du thread de l'interface, et le fichier des
//! adresses.
//!
//! Le modèle décide quand demander (`state::widgets`). Le journal ne dit que l'étape et si elle a
//! réussi : ni ville, ni serveur, ni titre.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use super::calendar::{self, Reply};
use super::controller::App;
use super::dates::unix_now;
use super::prefs;
use super::state::Event;
use super::weather::{self, City};
use crate::lang;
use crate::net::{self, Call};
use crate::vault::{Secret, seal};
use crate::window::win32;
use crate::{log_info, log_warn};

/// Agendas suivis, chiffrés par Windows pour ce compte, à côté des préférences.
const FILE: &str = "calendars.dat";
/// Usage du chiffrement : ce bloc ne s'ouvre pas comme un mot de passe enregistré.
const SEAL: (&str, &str) = ("AERO home", "calendars");
/// Plus long silence accepté d'un service, en secondes.
const QUICK: Option<i32> = Some(12);
/// Le même pour un agenda, que son serveur écrit parfois en entier avant de répondre.
const PATIENT: Option<i32> = Some(25);
const LONGEST: Option<Duration> = Some(Duration::from_secs(60));
// Plus longues réponses lues, en octets.
const MOST_CITIES: usize = 64 << 10;
const MOST_WEATHER: usize = 256 << 10;
const MOST_CALENDAR: usize = 32 << 20;

/// Le fichier existe et n'a pas pu être lu : ne rien écrire par-dessus.
static LOCKED: AtomicBool = AtomicBool::new(false);

pub fn load(prefs: &Path) -> Option<Secret> {
    let path = prefs.with_file_name(FILE);
    let old = path.with_extension("old");
    let open = |sealed: &Vec<u8>| seal::open(SEAL.0, SEAL.1, sealed);
    let held = |sealed: &std::io::Result<Vec<u8>>| matches!(sealed, Err(error) if error.kind() != ErrorKind::NotFound);
    // Un antivirus ou une sauvegarde peut le tenir un instant.
    let mut sealed = fs::read(&path);
    for _ in 0..5 {
        if !held(&sealed) {
            break;
        }
        thread::sleep(Duration::from_millis(60));
        sealed = fs::read(&path);
    }
    let mut text = sealed.as_ref().ok().and_then(open);
    if text.is_none() && !held(&sealed) {
        // Celui qu'on a mis de côté, un jour où Windows ne savait plus l'ouvrir, sert de nouveau.
        text = fs::read(&old).ok().as_ref().and_then(open);
        if text.is_some() {
            let _ = fs::rename(&old, &path);
        }
    }
    if text.is_none() && (sealed.is_ok() || held(&sealed)) {
        log_warn!("calendars_locked");
        // Chiffré pour un autre compte, il est mis de côté : les prochains agendas ont leur propre fichier.
        // Un premier fichier de côté n'est jamais remplacé.
        let aside = sealed.is_ok() && !old.exists() && fs::rename(&path, &old).is_ok();
        LOCKED.store(!aside, Ordering::Relaxed);
    }
    text
}

/// Sans agenda, le fichier disparaît.
pub fn save(app: &App, prefs: &Path, calendars: Option<Secret>) {
    let path = prefs.with_file_name(FILE);
    let done = match calendars {
        _ if LOCKED.load(Ordering::Relaxed) => false,
        Some(text) => seal::seal(SEAL.0, SEAL.1, &text)
            .is_some_and(|sealed| prefs::write(&path, sealed).is_ok()),
        None => fs::remove_file(&path).is_ok() || !path.exists(),
    };
    if !done {
        log_warn!("calendars_save_failed");
        win32::toast(app, "Your calendars couldn’t be saved");
    }
}

pub fn find(app: &App, name: String) {
    let french = lang::french();
    app.work(
        move || {
            let call = Call {
                url: &weather::search(&name, french),
                patience: QUICK,
                whole: LONGEST,
                ..Call::default()
            };
            weather::cities(&net::text(call, MOST_CITIES)?)
        },
        |app, cities| {
            log_info!("home_cities", done = cities.is_some());
            app.post(Event::Cities(cities));
        },
    );
}

pub fn forecast(app: &App, city: City) {
    app.work(
        move || {
            let call = Call {
                url: &city.forecast(),
                patience: QUICK,
                whole: LONGEST,
                ..Call::default()
            };
            let reply = net::text(call, MOST_WEATHER);
            let weather = reply.and_then(|reply| weather::read(&reply, unix_now()));
            (city, weather)
        },
        |app, (city, weather)| {
            log_info!("home_weather", done = weather.is_some());
            app.post(Event::Weather { city, weather });
        },
    );
}

pub fn read(app: &App, address: Secret) {
    app.work(
        move || {
            let reply = ask(&address);
            (address, reply)
        },
        |app, (address, reply)| {
            log_info!("home_calendar", done = matches!(reply, Reply::Feed(_)));
            app.post(Event::Calendar { address, reply });
        },
    );
}

fn ask(address: &Secret) -> Reply {
    let (mut body, mut long) = (Vec::new(), false);
    let call = Call {
        url: address.text(),
        patience: PATIENT,
        whole: LONGEST,
        ..Call::default()
    };
    let code = net::send(call, |_, bytes| {
        body.extend_from_slice(bytes);
        long = body.len() > MOST_CALENDAR;
        !long
    });
    match code {
        _ if long => Reply::Large,
        Some(200) => calendar::read(&body, unix_now()).map_or(Reply::Wrong, Reply::Feed),
        // Le serveur est là, mais ne peut pas répondre maintenant.
        None | Some(429 | 500..) => Reply::Offline,
        Some(_) => Reply::Wrong,
    }
}

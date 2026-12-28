//! Météo et agendas de l'accueil dans le modèle : ce qui est suivi, ce qui en est revenu, et quand le
//! redemander.
//!
//! Rien ne part tout seul : seul un nouvel onglet affiché et chargé fait demander, une chose à la fois
//! par sorte. Les réponses ne vivent qu'en mémoire.

use std::sync::Arc;

use super::*;
use crate::app::calendar::{self, Calendar, Entry, Reply};
use crate::app::home::{Widget, list, tidy};
use crate::app::weather::City;
use crate::json::{Json, quote};
use crate::vault::Secret;

const MOST_CALENDARS: usize = 4;
/// Âge, en secondes, auquel une réponse se redemande.
const WEATHER: i64 = 20 * 60;
const CALENDAR: i64 = 15 * 60;
/// Attente après un échec.
const PAUSE: i64 = 2 * 60;
/// Au-delà, une météo ne dit plus le temps qu'il fait.
const STALE: i64 = 3 * 60 * 60;

/// Dernier succès et dernier échec.
#[derive(Clone, Copy, Default)]
struct Clock {
    done: i64,
    missed: i64,
}

impl Clock {
    /// L'heure de Windows a pu reculer : un instant à venir ne retient rien.
    fn due(self, every: i64, now: i64) -> bool {
        let since = |then: i64, wait: i64| (then..then + wait).contains(&now);
        !since(self.done, every) && !since(self.missed, PAUSE)
    }

    /// Un succès efface l'échec d'avant, même noté par une horloge en avance.
    fn note(&mut self, good: bool, now: i64) {
        if good {
            (self.done, self.missed) = (now, 0);
        } else {
            self.missed = now;
        }
    }

    fn failed(self) -> bool {
        self.missed != 0
    }
}

struct Followed {
    id: u32,
    name: String,
    address: Secret,
    entries: Arc<Vec<Entry>>,
    clock: Clock,
}

#[derive(Default)]
pub struct Widgets {
    /// Météo de `Home::city`, en JSON.
    weather: Option<String>,
    clock: Clock,
    calendars: Vec<Followed>,
    /// Adresses à essayer, avec l'onglet qui attend la réponse.
    trying: Vec<(TabId, Secret)>,
    /// Dernier nom de ville tapé, pas encore cherché.
    typed: Option<(TabId, String)>,
    // Demandes en route.
    weathering: bool,
    reading: bool,
    finding: Option<TabId>,
}

/// Appelle `window.home` dans la page d'un onglet, si c'est encore la nôtre.
fn tell(tab: TabId, call: &str, value: &str) -> Effect {
    Effect::Tell(
        tab,
        format!("if(location.protocol==='aero:')window.home?.{call}({value})"),
    )
}

impl State {
    /// Agendas enregistrés, lus dans leur fichier scellé.
    pub fn restore_calendars(&mut self, text: &str) {
        let saved = Json::parse(text);
        for calendar in saved.iter().flat_map(Json::list).take(MOST_CALENDARS) {
            let address = calendar.str("address").and_then(calendar::address);
            if let (Some(address), Some(name)) = (address, calendar.str("name")) {
                self.follow(
                    address,
                    tidy(name, calendar::MAX_NAME),
                    Vec::new(),
                    Clock::default(),
                );
            }
        }
    }

    /// Ce que garde ce fichier. Rien s'il n'a plus de raison d'être.
    pub fn saved_calendars(&self) -> Option<Secret> {
        let calendars = &self.widgets.calendars;
        let saved = calendars.iter().map(|c| {
            format!(
                "{{\"name\":{},\"address\":{}}}",
                quote(&c.name),
                quote(c.address.text())
            )
        });
        (!calendars.is_empty()).then(|| Secret::from(list(saved)))
    }

    fn follow(&mut self, address: Secret, name: String, entries: Vec<Entry>, clock: Clock) {
        let (id, entries) = (self.new_id(), Arc::new(entries));
        let name = if name.is_empty() {
            host_of(address.text()).into()
        } else {
            name
        };
        self.widgets.calendars.push(Followed {
            id,
            name,
            address,
            entries,
            clock,
        });
    }

    /// Ce que l'accueil montre de la météo, en JSON.
    pub fn weather(&self, now: i64) -> Option<String> {
        let Widgets { weather, clock, .. } = &self.widgets;
        let on = self.home.widgets.contains(&Widget::Weather);
        let known = weather
            .as_ref()
            .filter(|_| now - clock.done < STALE)
            .cloned();
        let failed = || clock.failed().then(|| "{\"failed\":true}".into());
        known.or_else(failed).filter(|_| on)
    }

    /// Les agendas, sans leurs adresses. Leurs événements ne quittent le modèle que pour être montrés.
    pub fn calendars(&self) -> Vec<Calendar> {
        let on = self.home.widgets.contains(&Widget::Calendar);
        let shown = |c: &Followed| Calendar {
            id: c.id,
            name: c.name.clone(),
            host: host_of(c.address.text()).into(),
            failed: c.clock.failed(),
            read: c.clock.done != 0,
            entries: if on {
                Arc::clone(&c.entries)
            } else {
                Arc::default()
            },
        };
        self.widgets.calendars.iter().map(shown).collect()
    }

    pub(super) fn set_city(&mut self, city: Option<City>) {
        if self.home.city != city {
            self.home.city = city;
            (self.widgets.weather, self.widgets.clock) = Default::default();
        }
    }

    pub(super) fn find_city(&mut self, tab: TabId, name: String) {
        self.widgets.typed = Some((tab, name));
    }

    pub(super) fn cities_found(&mut self, cities: Option<String>, fx: &mut Vec<Effect>) {
        let tab = self.widgets.finding.take();
        // Un autre nom a été tapé depuis : cette réponse n'est plus celle qu'on attend.
        if let (Some(tab), None) = (tab, &self.widgets.typed) {
            fx.push(tell(tab, "cities", cities.as_deref().unwrap_or("null")));
        }
    }

    pub(super) fn weather_came(&mut self, city: &City, weather: Option<String>, now: i64) {
        let widgets = &mut self.widgets;
        widgets.weathering = false;
        // La ville a pu changer en route.
        if self.home.city.as_ref() == Some(city) {
            widgets.clock.note(weather.is_some(), now);
            widgets.weather = weather.or(widgets.weather.take());
        }
    }

    pub(super) fn add_calendar(&mut self, tab: TabId, typed: &Secret, fx: &mut Vec<Effect>) {
        let Widgets {
            calendars, trying, ..
        } = &mut self.widgets;
        let Some(address) = calendar::address(typed.text()) else {
            return fx.push(tell(tab, "calendar", "\"wrong\""));
        };
        // Un second clic, parfois d'un autre onglet : la réponse va venir, et ira au dernier.
        if let Some(asked) = trying.iter_mut().find(|(_, a)| *a == address) {
            asked.0 = tab;
            return;
        }
        if calendars.iter().any(|c| c.address == address) {
            return fx.push(tell(tab, "calendar", "\"known\""));
        }
        if calendars.len() + trying.len() >= MOST_CALENDARS {
            return fx.push(tell(tab, "calendar", "\"full\""));
        }
        trying.push((tab, address));
    }

    pub(super) fn drop_calendar(&mut self, id: u32, fx: &mut Vec<Effect>) {
        self.widgets.calendars.retain(|c| c.id != id);
        fx.push(Effect::KeepCalendars);
    }

    /// Réponse d'une adresse : un agenda déjà suivi, ou un nouveau qu'on essaie.
    pub(super) fn calendar_came(
        &mut self,
        address: &Secret,
        reply: Reply,
        now: i64,
        fx: &mut Vec<Effect>,
    ) {
        let widgets = &mut self.widgets;
        widgets.reading = false;
        if let Some(known) = widgets.calendars.iter_mut().find(|c| c.address == *address) {
            known.clock.note(matches!(reply, Reply::Feed(_)), now);
            if let Reply::Feed(feed) = reply {
                known.entries = Arc::new(feed.entries);
                if !feed.name.is_empty() && known.name != feed.name {
                    known.name = feed.name;
                    fx.push(Effect::KeepCalendars);
                }
            }
            return;
        }
        // Retiré entre-temps, il n'est plus nulle part.
        let Some(at) = widgets.trying.iter().position(|(_, a)| a == address) else {
            return;
        };
        let (tab, address) = widgets.trying.remove(at);
        match reply {
            Reply::Feed(feed) => {
                self.follow(
                    address,
                    feed.name,
                    feed.entries,
                    Clock {
                        done: now,
                        missed: 0,
                    },
                );
                fx.extend([Effect::KeepCalendars, Effect::Refresh(tab)]);
            }
            Reply::Wrong => fx.push(tell(tab, "calendar", "\"wrong\"")),
            Reply::Large => fx.push(tell(tab, "calendar", "\"large\"")),
            Reply::Offline => fx.push(tell(tab, "calendar", "\"offline\"")),
        }
    }

    /// Demande ce qui est attendu ou trop vieux. Appelé après chaque événement : un onglet qui s'ouvre,
    /// une réponse qui arrive, le temps qui passe.
    pub(super) fn freshen(&mut self, now: i64, fx: &mut Vec<Effect>) {
        if self.private {
            return;
        }
        let ready = |t: &Tab| {
            t.page() == Some(Page::NewTab) && !t.failed && t.life == Life::Live && !t.loading
        };
        let shown = !self.away && self.active().is_some_and(ready);
        let on = |widget| shown && self.home.widgets.contains(&widget);
        let (sky, days) = (on(Widget::Weather), on(Widget::Calendar));
        let widgets = &mut self.widgets;
        if widgets.finding.is_none() {
            if let Some((tab, name)) = widgets.typed.take() {
                widgets.finding = Some(tab);
                fx.push(Effect::FindCity(name));
            }
        }
        let city = self
            .home
            .city
            .as_ref()
            .filter(|_| sky && !widgets.weathering);
        if let Some(city) = city.filter(|_| widgets.clock.due(WEATHER, now)) {
            widgets.weathering = true;
            fx.push(Effect::Weather(city.clone()));
        }
        // Ce que la personne vient d'ajouter passe d'abord.
        let due = widgets
            .calendars
            .iter()
            .find(|c| days && c.clock.due(CALENDAR, now));
        let next = widgets.trying.first().map(|(_, address)| address);
        let next = next
            .or(due.map(|c| &c.address))
            .filter(|_| !widgets.reading)
            .cloned();
        if let Some(address) = next {
            widgets.reading = true;
            fx.push(Effect::Calendar(address));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::calendar::Feed;

    const SECRET: &str = "https://agenda.fr/secret/basic.ics";

    fn city(name: &str) -> City {
        City::read(
            &Json::parse(&format!(
                "{{\"name\":\"{name}\",\"lat\":45.76,\"lon\":4.84}}"
            ))
            .unwrap(),
        )
        .unwrap()
    }

    /// Un nouvel onglet affiché, avec ses deux widgets.
    fn opened() -> (State, TabId) {
        let mut state = State::new(2);
        state.home.widgets = Widget::ALL.into();
        state.update(Event::Command(Command::NewTab));
        let tab = state.active_id().unwrap();
        state.update(Event::Loading {
            tab,
            loading: false,
            can_back: false,
            can_forward: false,
        });
        (state, tab)
    }

    fn act(state: &mut State, tab: TabId, command: Command) -> Vec<Effect> {
        let fx = state.update(Event::PageAction { tab, command });
        fx.into_iter()
            .filter(|fx| *fx != Effect::Refresh(tab))
            .collect()
    }

    fn due(state: &mut State, now: i64) -> Vec<Effect> {
        let mut fx = Vec::new();
        state.freshen(now, &mut fx);
        fx
    }

    fn add(address: &str) -> Command {
        Command::AddCalendar(Secret::from(address.to_string()))
    }

    fn asked(address: &str) -> Effect {
        Effect::Calendar(Secret::from(address.to_string()))
    }

    fn came(state: &mut State, address: &str, reply: Reply) -> Vec<Effect> {
        state.update(Event::Calendar {
            address: Secret::from(address.to_string()),
            reply,
        })
    }

    fn feed(name: &str) -> Reply {
        let entries = vec![Entry {
            title: "Dentiste".into(),
            ..Entry::default()
        }];
        Reply::Feed(Feed {
            name: name.into(),
            entries,
        })
    }

    #[test]
    fn the_weather_is_asked_when_shown_and_old_enough() {
        let now = unix_now();
        let lyon = city("Lyon");
        let ask = [Effect::Weather(lyon.clone())];
        let mut state = State::new(2);
        (state.home.widgets, state.home.city) = (Widget::ALL.into(), Some(lyon.clone()));
        // Rien avant que la première page ne soit affichée et chargée.
        assert!(due(&mut state, now).is_empty());
        let fx = state.update(Event::Command(Command::NewTab));
        assert!(!fx.contains(&ask[0]));
        let tab = state.active_id().unwrap();
        let ready = Event::Loading {
            tab,
            loading: false,
            can_back: false,
            can_forward: false,
        };
        assert!(state.update(ready).contains(&ask[0]));
        // Une seule à la fois.
        assert!(due(&mut state, now + DAY).is_empty());

        state.weather_came(&lyon, Some("{}".into()), now);
        assert_eq!(state.weather(now).as_deref(), Some("{}"));
        assert!(due(&mut state, now + WEATHER - 1).is_empty());
        assert_eq!(due(&mut state, now + WEATHER), ask);

        // Un échec garde un moment ce qu'on savait, et attend deux minutes.
        let now = now + WEATHER;
        state.weather_came(&lyon, None, now);
        assert_eq!(state.weather(now).as_deref(), Some("{}"));
        assert_eq!(
            state.weather(now + STALE).as_deref(),
            Some("{\"failed\":true}")
        );
        assert!(due(&mut state, now + PAUSE - 1).is_empty());

        // Ni fenêtre réduite, ni autre page, ni widget retiré.
        let later = now + PAUSE;
        state.away = true;
        assert!(due(&mut state, later).is_empty());
        state.away = false;
        state.home.widgets.clear();
        assert!(due(&mut state, later).is_empty() && state.weather(now).is_none());
        state.home.widgets = Widget::ALL.into();
        state.update(Event::Command(Command::OpenInNewTab(
            "https://a.fr/".into(),
        )));
        assert!(due(&mut state, later).is_empty());
        state.update(Event::Command(Command::Activate(tab)));
        state.widgets.weathering = false;
        assert_eq!(due(&mut state, later), ask);
        // L'horloge de Windows recule d'un an : l'échec d'avant ne tient plus dès la première réponse.
        state.widgets.weathering = false;
        assert_eq!(due(&mut state, now - 365 * DAY), ask);
        assert!(state.widgets.clock.failed());
        state.weather_came(&lyon, Some("{}".into()), now - 365 * DAY);
        assert!(!state.widgets.clock.failed());
    }

    const DAY: i64 = 86_400;

    #[test]
    fn another_city_forgets_the_weather_of_the_last_one() {
        let (mut state, tab) = opened();
        let (lyon, brest) = (city("Lyon"), city("Brest"));
        assert_eq!(
            act(&mut state, tab, Command::SetCity(Some(lyon.clone()))),
            [Effect::Weather(lyon.clone())]
        );
        // Changée en route : la réponse d'avant ne compte pas, et la suivante part à son arrivée.
        assert!(act(&mut state, tab, Command::SetCity(Some(brest.clone()))).is_empty());
        let fx = state.update(Event::Weather {
            city: lyon,
            weather: Some("{}".into()),
        });
        assert_eq!(
            (fx, state.weather(unix_now())),
            (vec![Effect::Weather(brest.clone())], None)
        );
        state.update(Event::Weather {
            city: brest,
            weather: None,
        });
        assert_eq!(
            state.weather(unix_now()).as_deref(),
            Some("{\"failed\":true}")
        );

        // La page règle le reste sans toucher à la ville.
        act(
            &mut state,
            tab,
            Command::SetHome(
                Home {
                    themed: true,
                    ..Home::default()
                },
                0,
            ),
        );
        assert!(state.home.themed && state.home.city.is_some());
        act(&mut state, tab, Command::SetCity(None));
        assert_eq!((&state.home.city, state.weather(unix_now())), (&None, None));
    }

    #[test]
    fn only_the_last_name_typed_gets_its_cities() {
        let (mut state, tab) = opened();
        let find = |name: &str| Command::FindCity(name.into());
        assert_eq!(
            act(&mut state, tab, find("ly")),
            [Effect::FindCity("ly".into())]
        );
        assert!(act(&mut state, tab, find("lyo")).is_empty());
        assert!(act(&mut state, tab, find("lyon")).is_empty());
        assert_eq!(
            state.update(Event::Cities(Some("[1]".into()))),
            [Effect::FindCity("lyon".into())]
        );
        let told = |fx: Vec<Effect>, call: &str| matches!(&fx[..], [Effect::Tell(to, s)] if *to == tab && s.ends_with(call));
        assert!(told(
            state.update(Event::Cities(Some("[2]".into()))),
            "window.home?.cities([2])"
        ));
        act(&mut state, tab, find("brest"));
        assert!(told(
            state.update(Event::Cities(None)),
            "window.home?.cities(null)"
        ));
    }

    #[test]
    fn a_calendar_is_followed_once_read() {
        let (mut state, tab) = opened();
        let says = |fx: &[Effect], what: &str| {
            let call = format!("window.home?.calendar(\"{what}\")");
            matches!(fx, [Effect::Tell(to, s)] if *to == tab && s.ends_with(&call))
        };
        assert!(says(
            &act(&mut state, tab, add("https://localhost/a.ics")),
            "wrong"
        ));
        assert_eq!(
            act(&mut state, tab, add("webcal://agenda.fr/secret/basic.ics")),
            [asked(SECRET)]
        );
        // Un second clic, et une autre adresse en attendant la première.
        assert!(act(&mut state, tab, add(SECRET)).is_empty());
        assert!(act(&mut state, tab, add("https://b.fr/b.ics")).is_empty());
        let fx = came(&mut state, SECRET, feed("Famille"));
        assert_eq!(
            fx,
            [
                Effect::KeepCalendars,
                Effect::Refresh(tab),
                asked("https://b.fr/b.ics")
            ]
        );
        assert!(says(
            &came(&mut state, "https://b.fr/b.ics", Reply::Wrong),
            "wrong"
        ));
        act(&mut state, tab, add("https://b.fr/b.ics"));
        assert!(says(
            &came(&mut state, "https://b.fr/b.ics", Reply::Offline),
            "offline"
        ));
        act(&mut state, tab, add("https://b.fr/b.ics"));
        assert!(says(
            &came(&mut state, "https://b.fr/b.ics", Reply::Large),
            "large"
        ));

        assert!(says(&act(&mut state, tab, add(SECRET)), "known"));

        for i in 0..3 {
            let address = format!("https://site{i}.fr/a.ics");
            act(&mut state, tab, add(&address));
            came(&mut state, &address, feed(""));
        }
        assert!(says(
            &act(&mut state, tab, add("https://b.fr/b.ics")),
            "full"
        ));
        let calendars = state.calendars();
        let shown = calendars
            .iter()
            .map(|c| (&*c.name, &*c.host, c.entries.len()));
        assert_eq!(
            shown.collect::<Vec<_>>(),
            [
                ("Famille", "agenda.fr", 1),
                ("site0.fr", "site0.fr", 1),
                ("site1.fr", "site1.fr", 1),
                ("site2.fr", "site2.fr", 1)
            ]
        );

        // Le même agenda deux fois : le second clic ne retire pas son voisin.
        let id = calendars[1].id;
        for _ in 0..2 {
            assert_eq!(
                act(&mut state, tab, Command::DropCalendar(id)),
                [Effect::KeepCalendars]
            );
        }
        assert_eq!(state.calendars().len(), 3);

        // Le fichier rend les mêmes, sans leurs événements.
        let mut back = State::new(2);
        back.restore_calendars(state.saved_calendars().unwrap().text());
        let names = |state: &State| {
            state
                .calendars()
                .into_iter()
                .map(|c| (c.name, c.host))
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&back), names(&state));
        assert!(back.calendars().iter().all(|c| c.entries.is_empty()));
        back.restore_calendars("[{\"name\":\"a\",\"address\":\"http://a.fr/\"},7]");
        assert_eq!(back.calendars().len(), 3);
        assert_eq!(State::new(2).saved_calendars(), None);
    }

    #[test]
    fn calendars_are_read_again_one_at_a_time() {
        let now = unix_now();
        let (mut state, _) = opened();
        let saved = format!(
            "[{{\"name\":\"A\",\"address\":\"{SECRET}\"}},{{\"name\":\"B\",\"address\":\"https://b.fr/\"}}]"
        );
        state.restore_calendars(&saved);
        let mut reply = |address: &str, reply, at| {
            let mut fx = Vec::new();
            state.calendar_came(&Secret::from(address.to_string()), reply, at, &mut fx);
            state.freshen(at, &mut fx);
            fx
        };
        // Une réponse que personne n'attend ne change rien.
        assert_eq!(reply("https://c.fr/", feed("C"), now), [asked(SECRET)]);
        assert_eq!(
            reply(SECRET, feed("A2"), now),
            [Effect::KeepCalendars, asked("https://b.fr/")]
        );
        assert!(reply("https://b.fr/", Reply::Offline, now).is_empty());
        assert!(due(&mut state, now + PAUSE - 1).is_empty());
        assert_eq!(due(&mut state, now + PAUSE), [asked("https://b.fr/")]);
        assert!(due(&mut state, now + CALENDAR).is_empty());
        let calendars: [Calendar; 2] = state.calendars().try_into().unwrap();
        assert_eq!(
            (
                &*calendars[0].name,
                calendars[0].failed,
                calendars[1].failed
            ),
            ("A2", false, true)
        );
        assert_eq!(calendars.map(|c| c.read), [true, false]);
        state.widgets.reading = false;
        assert_eq!(due(&mut state, now + CALENDAR), [asked(SECRET)]);

        // Un échec garde les événements d'avant.
        let mut fx = Vec::new();
        state.calendar_came(
            &Secret::from(SECRET.to_string()),
            Reply::Wrong,
            now + CALENDAR,
            &mut fx,
        );
        assert!(
            fx.is_empty() && state.calendars()[0].failed && state.calendars()[0].entries.len() == 1
        );
        state.home.widgets.clear();
        assert!(due(&mut state, now + DAY).is_empty() && state.calendars()[0].entries.is_empty());
    }

    #[test]
    fn a_private_window_asks_for_nothing() {
        let mut state = State::new(2);
        let home = Home {
            land: "roofs",
            themed: true,
            widgets: Widget::ALL.into(),
            city: Some(city("Lyon")),
            ..Home::default()
        };
        state.restore_home(&home.json());
        state.go_private();
        assert_eq!(
            state.home,
            Home {
                land: "roofs",
                themed: true,
                ..Home::default()
            }
        );
        state.update(Event::Command(Command::NewTab));
        let tab = state.active_id().unwrap();
        state.update(Event::Loading {
            tab,
            loading: false,
            can_back: false,
            can_forward: false,
        });
        for command in [
            Command::SetHome(home, 0),
            Command::SetCity(Some(city("Lyon"))),
            Command::FindCity("lyon".into()),
            add(SECRET),
        ] {
            assert!(act(&mut state, tab, command).is_empty());
        }
    }

    #[test]
    fn an_address_is_never_written_in_clear_by_accident() {
        let (mut state, tab) = opened();
        let command = add(SECRET);
        let mut seen = format!("{command:?}");
        seen += &format!("{:?}", act(&mut state, tab, command));
        let reply = Event::Calendar {
            address: Secret::from(SECRET.to_string()),
            reply: feed("Famille"),
        };
        seen += &format!("{reply:?}{:?}", state.update(reply.clone()));
        seen += &format!("{:?}{:?}", state.calendars(), state.saved_calendars());
        seen += &(state.home.json() + &state.session());
        assert!(!seen.contains("basic.ics") && seen.contains("Famille"));
        assert!(state.saved_calendars().unwrap().text().contains(SECRET));
    }
}

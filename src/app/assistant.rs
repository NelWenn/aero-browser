//! L'assistant : pose les questions, suit les réponses et tient les pages à jour.
//!
//! Ce qui suit chaque étape se décide dans `ai::talk`. Le réseau travaille sur d'autres threads
//! (`net`) et rend ses morceaux par `deliver`. Les conversations ne vivent qu'en mémoire. Ni les
//! questions, ni les pages lues, ni les réponses, ni la clé n'entrent dans le journal.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::controller::{self, App};
use super::dates::{DAY, date, unix_now};
use super::prefs;
use super::state::{Command, Event, Space, Tab, TabId};
use crate::ai::brain::{self, Door};
use crate::ai::talk::{self, Bit, Reading, Stream, Talk, Task, Trouble, Turn};
use crate::ai::web::{self, Service, Source, cut};
use crate::ai::{self, Act, CHATGPT, Desk, Mind};
use crate::engine::chatgpt;
use crate::engine::tabs::PANEL;
use crate::logging::sanitize_url;
use crate::navigation::{Page, host_of, is_web};
use crate::net::{self, Call};
use crate::update::fetch::digest;
use crate::vault::{Secret, origin, seal};
use crate::window::util::utc_offset;
use crate::window::{clipboard, win32};
use crate::{log_info, log_warn};

/// Clé du service, chiffrée par Windows pour ce compte, à côté des préférences.
const FILE: &str = "ai.dat";
/// Usage du chiffrement : ce bloc ne s'ouvre pas comme un mot de passe enregistré.
const SEAL: (&str, &str) = ("https://openrouter.ai", "api key");
/// Longueur d'une question, en caractères.
const LONGEST: usize = 4000;
/// Au-delà, la page passe pour illisible.
const READING: Duration = Duration::from_secs(4);
/// Rythme auquel la réponse arrive à l'écran.
const PACE: Duration = Duration::from_millis(70);
/// Plus long silence accepté d'un service, en secondes. Celui d'un modèle dépend de l'essai.
const QUICK: Option<i32> = Some(12);
/// Un essai manqué avant ce délai en mérite un autre. Un modèle rapide qui se tait peut en prendre
/// seize : les en-têtes, puis rien.
const SOON: Duration = Duration::from_secs(20);
/// Pause acceptée au milieu d'une réponse commencée : plus personne ne peut prendre le relais.
const HICCUP: Duration = Duration::from_secs(30);
const FAILED: &str = "The account couldn’t be connected. Try again.";
/// Plus longue réponse lue, en octets.
const ANSWER: usize = 4 << 20;

/// Tient une demande en cours : la lâcher l'arrête.
struct Leash(Arc<AtomicBool>);

impl Drop for Leash {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Thread {
    talk: Talk,
    /// La page lue pour la dernière question.
    reading: Option<Reading>,
    leash: Option<Leash>,
    /// Conversations d'avant de cet onglet : Précédent les retrouve.
    past: Vec<Talk>,
}

impl Thread {
    /// Arrête la demande d'avant. Rend ce qui arrêtera la suivante.
    fn leash(&mut self) -> Arc<AtomicBool> {
        let stop = Arc::new(AtomicBool::new(false));
        self.leash = Some(Leash(stop.clone()));
        stop
    }

    fn stop(&mut self) {
        self.leash = None;
        self.talk.stop();
    }

    /// La page est lue, ou le délai est passé : le second des deux ne change rien.
    fn start(&mut self, page: Option<Reading>) -> Task {
        if !self.talk.reading() {
            return Task::Rest;
        }
        self.reading = page.filter(|_| !self.talk.blind);
        self.talk.start(self.reading.as_ref())
    }
}

/// Accord demandé à la personne, dans un onglet du service.
struct Linking {
    /// Où revenir ensuite.
    from: TabId,
    /// Absent tant que l'onglet n'est pas ouvert.
    tab: Option<TabId>,
    /// Elle a choisi Google : la page d'inscription n'a plus rien à lui demander.
    google: bool,
    page: String,
    state: String,
    /// Seul AERO le connaît : sans lui, le code rendu par le service ne vaut rien.
    verifier: Secret,
}

#[derive(Default)]
pub struct Assistant {
    threads: RefCell<Threads>,
    mind: Cell<Mind>,
    /// La clé, telle qu'elle est sur le disque : elle n'est ouverte que le temps d'un appel.
    sealed: RefCell<Option<Vec<u8>>>,
    /// Absent dans une démonstration : rien n'est écrit.
    path: Option<PathBuf>,
    linking: RefCell<Option<Linking>>,
    /// Dernière question posée, tous onglets confondus.
    last: Cell<u32>,
    /// Question que la personne vient d'envoyer par la barre, jusqu'à ce que sa page s'ouvre.
    sent: RefCell<Option<String>>,
    /// Ce que montre le panneau : onglet, page ouverte, compte.
    followed: RefCell<Option<Followed>>,
}

type Threads = HashMap<TabId, Thread>;
type Followed = (TabId, Option<(String, String)>, Mind, bool);

impl Assistant {
    pub fn load(folder: Option<&Path>) -> Self {
        let path = folder.map(|folder| folder.join(FILE));
        let sealed = path.as_ref().and_then(|path| fs::read(path).ok());
        let sealed = sealed.filter(|bytes| !bytes.is_empty());
        let mind = sealed.as_ref().map(|_| Mind::Ready(None));
        Self {
            path,
            mind: Cell::new(mind.unwrap_or_default()),
            sealed: RefCell::new(sealed),
            ..Self::default()
        }
    }

    pub fn mind(&self) -> Mind {
        self.mind.get()
    }

    /// Ce que montrent la page de réponse et le panneau, pour cet onglet.
    pub fn desk(&self, tab: Option<&Tab>) -> Desk {
        let threads = self.threads.borrow();
        let talk = tab.and_then(|t| threads.get(&t.id)).map(|t| t.talk.clone());
        Desk {
            talk: talk.unwrap_or_default(),
            page: tab.and_then(page_of),
            mind: self.mind(),
        }
    }
}

/// Titre et adresse de la page ouverte dans cet onglet, si l'assistant peut la lire.
fn page_of(tab: &Tab) -> Option<(String, String)> {
    let readable = is_web(&tab.url) && !tab.failed;
    readable.then(|| (tab.name().to_string(), tab.url.clone()))
}

/// Vrai si le panneau dit qu'il lit la page de cet onglet : une question l'emporte alors toujours, ou
/// échoue. Partir sans elle répondrait à côté.
fn readable(app: &App, tab: TabId) -> bool {
    app.state.borrow().tab(tab).and_then(page_of).is_some()
}

/// Demande venue de la page de réponse ou du panneau. `tab` : l'onglet de la conversation.
pub fn run(app: &App, tab: TabId, act: &Act) {
    match act {
        Act::Say(question) => say(app, tab, question, readable(app, tab)),
        Act::Stop => edit(app, tab, Thread::stop),
        Act::Again => again(app, tab),
        Act::Clear => edit(app, tab, |thread| {
            (thread.reading, thread.leash) = (None, None);
            thread.talk = Talk {
                blind: thread.talk.blind,
                ..Talk::default()
            };
        }),
        Act::Read(on) => edit(app, tab, |thread| thread.talk.blind = !on),
        Act::Copy(at) => copy(app, tab, *at),
        Act::Link(google) => link(app, tab, *google),
        Act::Unlink => {
            forget(app);
            win32::toast(app, "Account disconnected");
        }
    }
}

/// Question que porte l'adresse d'une page de réponse.
fn asked(url: &str) -> Option<String> {
    ai::question(url).map(|question| cut(&question, LONGEST))
}

/// La personne envoie l'onglet affiché, ou un nouveau, à cette adresse.
pub fn heading(app: &App, url: &str, here: bool) {
    let ai = &app.assistant;
    ai.sent.replace(asked(url));
    // Partie de la page d'accord, elle y renonce : le compte peut être demandé de nouveau.
    let active = app.state.borrow().active_id().filter(|_| here);
    let left =
        |linking: &mut Linking| active.is_some() && linking.tab == active && linking.page != url;
    if ai.linking.borrow_mut().take_if(left).is_some() {
        set_mind(app, Mind::Missing);
    }
}

/// Cette adresse s'ouvre dans cet onglet. Une page de réponse ne pose sa question que si la personne
/// vient de l'envoyer : Précédent, un site ou un onglet repris au démarrage ne le peuvent pas.
pub fn open(app: &App, tab: TabId, url: &str) {
    let Some(question) = asked(url) else { return };
    let sent = app
        .assistant
        .sent
        .borrow_mut()
        .take_if(|sent| *sent == question)
        .is_some();
    let mut threads = app.assistant.threads.borrow_mut();
    let thread = threads.entry(tab).or_default();
    if thread.talk.open(&question, sent, &mut thread.past) {
        (thread.reading, thread.leash) = (None, None);
    }
    drop(threads);
    if sent {
        // L'onglet peut encore montrer un site, qu'il quitte : rien n'en est lu.
        say(app, tab, &question, false);
    }
}

// --- Une question -----------------------------------------------------------------------

/// Change une conversation, puis la montre.
fn edit(app: &App, tab: TabId, change: impl FnOnce(&mut Thread)) {
    change(app.assistant.threads.borrow_mut().entry(tab).or_default());
    app.show_talk(tab);
}

fn next_id(app: &App) -> u32 {
    let id = app.assistant.last.get().wrapping_add(1);
    app.assistant.last.set(id);
    id
}

/// La conversation de cette question, si personne ne l'a arrêtée, remplacée ni oubliée.
fn current(threads: &mut Threads, tab: TabId, id: u32) -> Option<&mut Thread> {
    let thread = threads.get_mut(&tab)?;
    (thread.talk.id == id && thread.talk.busy()).then_some(thread)
}

/// Pose une question, avec la page ouverte ou non. Celle qui attendait encore sa réponse s'arrête
/// là.
fn say(app: &App, tab: TabId, question: &str, page: bool) {
    let question = cut(question.trim(), LONGEST);
    if question.is_empty() {
        return;
    }
    let id = next_id(app);
    let task = {
        let mut threads = app.assistant.threads.borrow_mut();
        let thread = threads.entry(tab).or_default();
        thread.stop();
        thread.reading = None;
        let page = page && !thread.talk.blind;
        thread.talk.say(id, &question, page)
    };
    go(app, tab, id, task);
}

/// Repose la dernière question, si elle n'attend plus rien.
fn again(app: &App, tab: TabId) {
    let id = next_id(app);
    let task = {
        let mut threads = app.assistant.threads.borrow_mut();
        let Some(thread) = threads.get_mut(&tab).filter(|t| !t.talk.busy()) else {
            return;
        };
        // Arrêtée avant d'avoir lu ou cherché, ou lue avec une page que la personne a retirée ou
        // qu'AERO n'a plus : tout est à refaire.
        let lost = thread.talk.blind || thread.reading.is_none();
        let fresh = |turn: &mut Turn| match turn.page {
            Some(_) => lost,
            None => turn.searched.is_none(),
        };
        match thread.talk.turns.pop_if(fresh) {
            Some(turn) => Err((turn, thread.talk.id != 0)),
            None => Ok(thread.talk.again(id)),
        }
    };
    match task {
        Ok(task) => go(app, tab, id, task),
        // Posée sur une page, même jamais lue, elle ne devient pas une recherche parce que l'onglet
        // l'a quittée. Sans page, elle aurait déjà cherché ; retrouvée au démarrage, elle n'a pas
        // de numéro.
        Err((turn, posed)) => {
            let page = posed || readable(app, tab);
            say(app, tab, &turn.question, page);
        }
    }
}

/// Montre où en est la réponse, puis fait la suite.
fn go(app: &App, tab: TabId, id: u32, task: Task) {
    app.show_talk(tab);
    match task {
        Task::Read => {
            let heard = move |app: &App, page| advance(app, tab, id, |t| t.start(page));
            if !app.tabs.read(tab, heard) {
                return advance(app, tab, id, |t| t.start(None));
            }
            // ponytail: un thread dort par page lue ; une minuterie si leur nombre comptait un jour.
            app.work(
                || std::thread::sleep(READING),
                move |app, ()| advance(app, tab, id, |t| t.start(None)),
            );
        }
        Task::Search { query, earlier } => {
            let mut threads = app.assistant.threads.borrow_mut();
            let stop = threads.entry(tab).or_default().leash();
            app.work(
                move || search(&query, earlier.as_deref(), &stop),
                move |app, found| advance(app, tab, id, |t| t.talk.found(found)),
            );
        }
        Task::Write => ask(app, tab, id, 0),
        Task::Rest => {}
    }
}

/// Une étape est finie. Sans effet si elle vient trop tard.
fn advance(app: &App, tab: TabId, id: u32, next: impl FnOnce(&mut Thread) -> Task) {
    let task = {
        let mut threads = app.assistant.threads.borrow_mut();
        let Some(thread) = current(&mut threads, tab, id) else {
            return;
        };
        next(thread)
    };
    go(app, tab, id, task);
}

/// Adresse d'un serveur d'essai, pour une compilation de développement.
fn trial(name: &str) -> Option<String> {
    let base = cfg!(debug_assertions).then(|| std::env::var(name).ok());
    base.flatten().filter(|base| !base.is_empty())
}

fn base() -> String {
    trial("AERO_AI").unwrap_or_else(|| brain::BASE.into())
}

/// Cherche sur le web, hors du thread de l'interface : le premier service qui trouve suffit.
fn search(query: &str, earlier: Option<&str>, stop: &AtomicBool) -> Vec<Source> {
    let trial = trial("AERO_AI_SEARCH");
    for service in Service::ALL {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let ours = trial
            .as_ref()
            .map(|base| format!("{base}/{}", service.name()));
        let call = Call {
            url: ours.as_deref().unwrap_or(service.url()),
            headers: web::HEADERS,
            body: Some(&service.request(query, earlier)),
            patience: QUICK,
            ..Call::default()
        };
        let began = Instant::now();
        let reply = net::text(call, ANSWER);
        let found = reply.map_or(Vec::new(), |reply| service.read(&reply));
        log_info!(
            "assistant_search",
            service = service.name(),
            found = found.len(),
            ms = began.elapsed().as_millis()
        );
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

/// Demande la réponse. Sans compte, la question s'arrête à ses sources. `nth` : le rang de
/// l'essai.
fn ask(app: &App, tab: TabId, id: u32, nth: usize) {
    let Some(sealed) = app.assistant.sealed.borrow().clone() else {
        return advance(app, tab, id, |t| t.talk.end(Some(Trouble::Unlinked)));
    };
    let today = date((unix_now() + utc_offset()) / DAY, false);
    let (body, stop, silence, next) = {
        let mut threads = app.assistant.threads.borrow_mut();
        let thread = threads.entry(tab).or_default();
        let tries = brain::tries(thread.talk.private);
        let Some(attempt) = tries.get(nth) else {
            return;
        };
        let Some(turn) = thread.talk.turns.last() else {
            return;
        };
        let body = talk::request(
            attempt.choice,
            &thread.talk.turns,
            thread.reading.as_ref().filter(|_| turn.page.is_some()),
            turn.searched.is_none() && !thread.talk.lent(),
            brain::ROOM,
            &today,
        );
        (body, thread.leash(), attempt.silence, tries.get(nth + 1))
    };
    let used = sealed.clone();
    let say = move |text: String| {
        controller::deliver(move |app| {
            let shown = {
                let mut threads = app.assistant.threads.borrow_mut();
                current(&mut threads, tab, id).is_some_and(|t| t.talk.write(&text))
            };
            if shown {
                app.show_talk(tab);
            }
        });
    };
    app.work(
        move || listen(&sealed, &body, silence, &stop, say),
        move |app, (trouble, passing)| {
            if let Some(next) = next.filter(|_| passing) {
                let pause = || std::thread::sleep(Duration::from_millis(next.pause));
                return app.work(pause, move |app, ()| retry(app, tab, id, nth + 1));
            }
            // La clé a pu être remplacée pendant la réponse.
            let same = app.assistant.sealed.borrow().as_ref() == Some(&used);
            if trouble == Some(Trouble::Unlinked) && same {
                forget(app);
            } else if trouble != Some(Trouble::Offline) {
                count(app);
            }
            advance(app, tab, id, |t| t.talk.end(trouble));
        },
    );
}

/// Autre essai, refait avec ce qui est vrai maintenant : la page retirée depuis ne repart pas, ni la
/// clé d'un compte déconnecté.
fn retry(app: &App, tab: TabId, id: u32, nth: usize) {
    let kept = {
        let mut threads = app.assistant.threads.borrow_mut();
        current(&mut threads, tab, id).map(|t| !t.talk.withdrawn())
    };
    match kept {
        Some(true) => ask(app, tab, id, nth),
        Some(false) => advance(app, tab, id, |t| t.talk.end(Some(Trouble::Busy))),
        None => {}
    }
}

/// En-têtes qui portent la clé. Rien si Windows ne l'ouvre plus.
fn bearer(sealed: &[u8]) -> Option<Secret> {
    let key = seal::open(SEAL.0, SEAL.1, sealed)?;
    Some(Secret::from(format!(
        "Authorization: Bearer {}\r\nContent-Type: application/json\r\n",
        key.text()
    )))
}

/// Reçoit la réponse, hors du thread de l'interface, et la rend à `say` par petits paquets. Le
/// résultat dit ce qui l'a empêchée ou coupée, et si un autre essai peut y changer quelque chose.
fn listen(
    sealed: &[u8],
    body: &str,
    silence: i32,
    stop: &AtomicBool,
    say: impl Fn(String),
) -> (Option<Trouble>, bool) {
    let Some(headers) = bearer(sealed) else {
        return (Some(Trouble::Unlinked), false);
    };
    let call = Call {
        url: &brain::url(&base(), Door::Ask),
        headers: headers.text(),
        body: Some(body),
        patience: Some(silence),
        ..Call::default()
    };
    let (began, silence) = (Instant::now(), Duration::from_secs(silence as u64));
    let (mut stream, mut waiting, mut said) = (Stream::default(), String::new(), None);
    let (mut heard, mut first) = (began, Duration::ZERO);
    let (mut status, mut size, mut refusal) = (0, 0, Vec::new());
    // Qui a refusé, pour le journal.
    let mut by = String::from("-");
    // Ce qui a fini la réponse : `Some(None)` quand elle est complète.
    let mut over: Option<Option<Trouble>> = None;
    let whole = net::send(call, |code, bytes| {
        (status, size) = (code, size + bytes.len());
        if stop.load(Ordering::Relaxed) || size > ANSWER {
            return false;
        }
        if code != 200 {
            refusal.extend_from_slice(bytes);
            return refusal.len() < 1 << 16;
        }
        stream.feed(bytes, |bit| match bit {
            _ if over.is_some() => {}
            Bit::Text(text) => {
                waiting += &text;
                heard = Instant::now();
                if first.is_zero() {
                    first = began.elapsed();
                }
            }
            Bit::Cut => over = Some(Some(Trouble::Refused)),
            Bit::Broken(code, who) => (over, by) = (Some(Some(brain::broken(code))), who),
            Bit::End => over = Some(None),
        });
        let due = said.is_none_or(|at: Instant| at.elapsed() >= PACE);
        if due && !waiting.is_empty() {
            said = Some(Instant::now());
            say(std::mem::take(&mut waiting));
        }
        // Un service qui fait patienter sans fin envoie quand même de quoi garder la ligne.
        let patience = if first.is_zero() { silence } else { HICCUP };
        if over.is_none() && heard.elapsed() >= patience {
            (over, by) = (Some(Some(Trouble::Busy)), "silence".into());
        }
        over.is_none()
    });
    // Pas même de quoi garder la ligne : WinHTTP a renoncé.
    // ponytail: une connexion impossible y ressemble, et « hors ligne » attend alors le dernier essai,
    // trente secondes ; lire le code d'erreur de WinHTTP si cela se voit.
    if over.is_none() && whole.is_none() && heard.elapsed() >= silence {
        (over, by) = (Some(Some(Trouble::Busy)), "silence".into());
    }
    let mute = said.is_none() && waiting.is_empty();
    if !waiting.is_empty() {
        say(waiting);
    }
    let status = whole.unwrap_or(status);
    let refusal = String::from_utf8_lossy(&refusal);
    if over.is_none() && status != 200 {
        by = brain::refuser(&refusal);
    }
    log_info!(
        "assistant_answer",
        status = status,
        by = by,
        first = first.as_millis(),
        ms = began.elapsed().as_millis()
    );
    if stop.load(Ordering::Relaxed) {
        return (None, false);
    }
    let trouble = match (over, status) {
        (Some(end), _) => end,
        // Fini sans le dire, ou coupé en route.
        (None, 200) => whole.is_none().then_some(Trouble::Offline),
        (None, 0) => Some(Trouble::Offline),
        (None, code) => Some(brain::trouble(code, &refusal)),
    };
    // Finie sans un mot : une réponse vide est un refus.
    let trouble = trouble.or(mute.then_some(Trouble::Refused));
    let passing = match trouble {
        // La limite par minute du compte vaut pour tous les modèles.
        Some(Trouble::Busy) => by != "minute" && began.elapsed() < SOON,
        // Interdit par le compte, retiré du service, ou question refusée : le suivant peut répondre.
        Some(Trouble::Blocked | Trouble::Refused) => true,
        _ => false,
    };
    (trouble, passing && mute)
}

fn copy(app: &App, tab: TabId, at: usize) {
    let text = {
        let threads = app.assistant.threads.borrow();
        let turn = threads.get(&tab).and_then(|t| t.talk.turns.get(at));
        turn.map(Turn::plain).filter(|text| !text.is_empty())
    };
    let Some(text) = text else { return };
    if clipboard::write(app.window.hwnd, &text.replace('\n', "\r\n"), false) {
        win32::toast(app, "Answer copied");
    } else {
        win32::toast(app, "The clipboard is busy");
    }
}

// --- Le compte --------------------------------------------------------------------------

fn set_mind(app: &App, mind: Mind) {
    // Les pages de réponse suivent dans `follow`.
    if app.assistant.mind.replace(mind) != mind {
        // La page d'accord est devant : les Paramètres ou l'accueil attendent dans un autre onglet.
        app.refresh_all(&[Page::Settings, Page::Welcome]);
    }
}

/// Compte les questions gratuites restantes, sans rien retarder.
pub fn count(app: &App) {
    let Some(sealed) = app.assistant.sealed.borrow().clone() else {
        return;
    };
    app.work(
        move || {
            let headers = bearer(&sealed)?;
            let call = Call {
                url: &brain::url(&base(), Door::State),
                headers: headers.text(),
                patience: QUICK,
                ..Call::default()
            };
            brain::left(&net::text(call, 1 << 16)?)
        },
        |app, left| {
            if left.is_some() && matches!(app.assistant.mind(), Mind::Ready(_)) {
                set_mind(app, Mind::Ready(left));
            }
        },
    );
}

/// Vrai si cette adresse est chez le service, dont voici une page.
fn at_service(url: &str, page: &str) -> bool {
    let inside = host_of(url).strip_suffix(host_of(page));
    inside.is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
}

/// Revient à l'onglet où la personne donne son accord, dans quelque espace qu'il soit.
fn return_to(app: &App, tab: TabId, page: &str) {
    let (space, strayed) = {
        let state = app.state.borrow();
        let holds = |space: &Space| space.tabs.iter().any(|t| t.id == tab);
        // Une inscription peut finir ailleurs sur le site, sans rien à accepter. Une page de connexion,
        // elle, attend la personne.
        let strayed = |t: &Tab| {
            let path = origin(page).and_then(|site| t.shown_url().strip_prefix(&site));
            path.is_some_and(|path| !path.starts_with("/auth") && !path.starts_with("/sign"))
        };
        (
            state.spaces.iter().position(holds),
            state.tab(tab).is_some_and(strayed),
        )
    };
    let again = strayed.then(|| Command::Navigate(page.into()));
    let steps = [
        space.map(Command::SelectSpace),
        Some(Command::Activate(tab)),
        again,
    ];
    for command in steps.into_iter().flatten() {
        app.post(Event::Command(command));
    }
}

/// Ouvre la page du service où la personne donne son accord, ou y revient.
fn link(app: &App, from: TabId, google: bool) {
    let waiting = app
        .assistant
        .linking
        .borrow()
        .as_ref()
        .map(|l| (l.tab, l.page.clone()));
    match (waiting, app.assistant.mind()) {
        (Some((Some(tab), page)), _) => return return_to(app, tab, &page),
        (None, Mind::Missing) => {}
        _ => return,
    }
    let (mut secret, mut state) = ([0; 32], [0; 16]);
    let ready = seal::random(&mut secret) && seal::random(&mut state);
    let verifier = Secret::from(brain::plain(&secret));
    crate::vault::wipe(&mut secret);
    let challenge = digest(verifier.text().as_bytes()).filter(|_| ready);
    let Some(challenge) = challenge else {
        return win32::toast(app, FAILED);
    };
    let state = brain::plain(&state);
    let mut page = brain::consent(&brain::plain(&challenge), &state);
    if let Some(other) = trial("AERO_AI").and_then(|base| origin(&base)) {
        page = page.replacen("https://openrouter.ai", &other, 1);
    }
    app.assistant.linking.replace(Some(Linking {
        from,
        tab: None,
        google,
        page: page.clone(),
        state,
        verifier,
    }));
    set_mind(app, Mind::Linking);
    app.post(Event::Command(Command::OpenInNewTab(page)));
}

/// Vrai si la personne relie son compte dans cet onglet.
pub fn links(app: &App, tab: TabId) -> bool {
    let linking = app.assistant.linking.borrow();
    linking.as_ref().is_some_and(|l| l.tab == Some(tab))
}

/// Une page est chargée dans cet onglet. Vrai si c'est celle du service et que la personne, qui a
/// choisi Google, n'y est pas encore passée.
pub fn enters(app: &App, tab: TabId, url: &str) -> bool {
    let linking = app.assistant.linking.borrow();
    let ours = linking.as_ref().filter(|l| l.tab == Some(tab));
    ours.is_some_and(|l| l.google && at_service(url, &l.page))
}

/// Vrai si cette adresse est celle où revient le service : elle ne doit jamais s'ouvrir, quoi qu'il
/// arrive. Elle n'est écoutée que venant de la page d'accord ouverte par AERO, dans son onglet :
/// un autre site pourrait sinon brancher son propre compte. `from` : la page qui y mène.
pub fn agreed(tab: Option<TabId>, from: &str, url: &str) -> bool {
    let app = controller::app();
    if !url.starts_with(brain::BACK) {
        // L'onglet quitte le service, pour Google par exemple : s'il y revient, la personne a la main.
        if let Some(app) = app.filter(|_| tab.is_some() && url.starts_with("http")) {
            let mut linking = app.assistant.linking.borrow_mut();
            if let Some(linking) = linking.as_mut().filter(|l| l.tab == tab) {
                linking.google &= at_service(url, &linking.page);
            }
        }
        return false;
    }
    let Some(app) = app else {
        return true;
    };
    let ours = |linking: &mut Linking| {
        linking.tab.is_some() && linking.tab == tab && at_service(from, &linking.page)
    };
    let Some(linking) = app.assistant.linking.borrow_mut().take_if(ours) else {
        log_warn!("assistant_link_refused", from = sanitize_url(from));
        // Une page d'accord d'une autre session, par exemple : la personne attend une suite.
        if tab.is_some() && at_service(from, brain::BASE) {
            app.post(Event::Notice(FAILED));
        }
        return true;
    };
    let (back, consent) = (linking.from, tab.unwrap_or_default());
    // Rien si la personne a refusé.
    let code = brain::agreed(url, &linking.state);
    app.work(
        move || {
            let body = Secret::from(brain::trade(&code?, linking.verifier.text()));
            let call = Call {
                url: &brain::url(&base(), Door::Trade),
                headers: "Content-Type: application/json\r\n",
                body: Some(body.text()),
                patience: Some(30),
                ..Call::default()
            };
            let reply = Secret::from(net::text(call, 1 << 16)?);
            let key = Secret::from(brain::key(reply.text())?);
            seal::seal(SEAL.0, SEAL.1, &key)
        },
        move |app, sealed| linked(app, back, consent, sealed),
    );
    true
}

/// L'échange est fini : garde la clé, s'il y en a une, et revient à la question.
fn linked(app: &App, back: TabId, consent: TabId, sealed: Option<Vec<u8>>) {
    log_info!("assistant_linked", done = sealed.is_some());
    app.post(Event::Command(Command::Activate(back)));
    app.post(Event::Command(Command::CloseTab(consent)));
    let Some(sealed) = sealed else {
        set_mind(app, Mind::Missing);
        return win32::toast(app, FAILED);
    };
    if let Some(Err(error)) = app
        .assistant
        .path
        .as_ref()
        .map(|p| prefs::write(p, &sealed))
    {
        // Elle sert au moins jusqu'à la fermeture.
        log_warn!("ai_key_save_failed", kind = format!("{:?}", error.kind()));
    }
    app.assistant.sealed.replace(Some(sealed));
    set_mind(app, Mind::Ready(None));
    win32::toast(app, "Your account is connected");
    count(app);
}

/// Oublie la clé, ici et sur le disque.
fn forget(app: &App) {
    app.assistant.sealed.take();
    if let Some(Err(error)) = app.assistant.path.as_ref().map(fs::remove_file) {
        if error.kind() != std::io::ErrorKind::NotFound {
            log_warn!("ai_key_kept", kind = format!("{:?}", error.kind()));
        }
    }
    set_mind(app, Mind::Missing);
}

// --- Ce qui se passe autour -------------------------------------------------------------

/// Après chaque série d'événements : le panneau suit l'onglet affiché, un onglet fermé perd sa
/// conversation, et une question qui attendait le compte repart.
pub fn follow(app: &App) {
    let ai = &app.assistant;
    let (now, given_up) = {
        let state = app.state.borrow();
        // Lâchée ici, une réponse en cours s'arrête aussi.
        ai.threads
            .borrow_mut()
            .retain(|tab, _| state.tab(*tab).is_some());
        let mut linking = ai.linking.borrow_mut();
        let given_up = linking.as_mut().is_some_and(|linking| {
            if linking.tab.is_none() {
                let mut tabs = state.all_tabs();
                linking.tab = tabs.find(|t| t.shown_url() == linking.page).map(|t| t.id);
            }
            linking.tab.is_none_or(|tab| state.tab(tab).is_none())
        });
        if given_up {
            *linking = None;
        }
        let mind = if given_up { Mind::Missing } else { ai.mind() };
        let now = state
            .active()
            .map(|t| (t.id, page_of(t), mind, state.chatting()));
        (now, given_up)
    };
    if given_up {
        set_mind(app, Mind::Missing);
    }
    let Some((tab, ..)) = now else { return };
    if ai.followed.replace(now.clone()) != now {
        app.show_talk(tab);
    }
    let waits = ai
        .threads
        .borrow()
        .get(&tab)
        .is_some_and(|t| t.talk.unlinked());
    if waits && ai.sealed.borrow().is_some() {
        again(app, tab);
    }
}

/// Une page vient de finir de se charger.
pub fn arrived(app: &App, tab: TabId) {
    let (active, page, chatgpt) = {
        let state = app.state.borrow();
        let shown = state.tab(tab);
        let host = shown.map_or("", |t| host_of(&t.url));
        let page = shown.and_then(Tab::page);
        (state.active_id(), page, host == host_of(CHATGPT))
    };
    if chatgpt {
        chatgpt::look();
    }
    // Servie avec ce qu'on savait en l'ouvrant : la réponse a pu avancer depuis.
    match active {
        Some(active) if tab == PANEL => app.show_talk(active),
        _ if page == Some(Page::Ask) => app.show_talk(tab),
        _ => {}
    }
}

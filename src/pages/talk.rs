//! La conversation avec l'IA : page de réponse (`aero://ask`) et panneau (`aero://chat`).
//!
//! Les deux montrent le même fil, écrit d'emblée dans la langue de la personne : `french::page` ne
//! relit pas une réponse. `talk.js` garde la page en place pendant que les mots arrivent.

use std::fmt::Write as _;

use super::actions::{LONGEST, href};
use super::{Snapshot, tile, tiles_css};
use crate::ai::talk::{Heard, Step, Trouble, Turn};
use crate::ai::{Finder, Mind, brain, prose};
use crate::app::dates::DAY;
use crate::app::state::Flight;
use crate::json::quote;
use crate::navigation::{Page, escape_html, host_of, is_web, query_param};
use crate::ui::icons::Icon;

/// La lumière de l'IA, et ce qu'annonce un lecteur d'écran. Hors du contenu : une mise à jour ne les
/// remplace pas.
pub const SCENE: &str = "<div class=\"light\" aria-hidden=\"true\"><i></i><i></i><i></i><i></i></div>\
                         <p class=\"told\" role=\"status\"></p>";

/// Glide : la lumière ne bouge pas, rien n'est flouté, tout est opaque.
pub const STILL: &str = ".light,.light i,.dock,.dock *,.card{animation:none!important;transition:none!important}\
                         .dock,.pill,main::after,.top::before{backdrop-filter:none}\
                         .dock,.pill{background:var(--raised)}\
                         main::after{background:linear-gradient(transparent,var(--ground) 55%)}\
                         .top::before{background:var(--ground)}";

/// Titre de la page de réponse : la première question.
pub fn title(data: &Snapshot, query: &str) -> Option<String> {
    let first = data.desk.talk.turns.first();
    first.map_or_else(|| asked(query), |turn| Some(turn.question.clone()))
}

/// La question que porte l'adresse, tant que la conversation n'a pas commencé.
fn asked(query: &str) -> Option<String> {
    query_param(query, "q").filter(|q| !q.trim().is_empty())
}

/// Le contenu, un morceau par enfant de `<main>` : le script ne relit que ceux qui ont changé.
pub fn parts(page: Page, data: &Snapshot, query: &str, tiles: &mut Vec<String>) -> Vec<String> {
    match page {
        Page::Chat => chat(data, tiles),
        _ => ask(data, query, tiles),
    }
}

fn ask(data: &Snapshot, query: &str, tiles: &mut Vec<String>) -> Vec<String> {
    let turns = &data.desk.talk.turns;
    if !turns.is_empty() {
        return thread(data, Page::Ask, turns, tiles);
    }
    if let Some(question) = asked(query) {
        let turn = Turn {
            question,
            step: Step::Stopped,
            ..Turn::default()
        };
        return thread(data, Page::Ask, &[turn], tiles);
    }
    vec![format!(
        "<div class=\"hello\"><h1>{}</h1><p>{}</p></div>",
        data.say("What do you want to know?", &[]),
        data.say(
            "AERO searches the web, reads the best pages and answers with its sources.",
            &[]
        )
    )]
}

fn chat(data: &Snapshot, tiles: &mut Vec<String>) -> Vec<String> {
    let desk = &data.desk;
    let mut out = vec![top(data, tiles)];
    if !desk.talk.turns.is_empty() {
        let title = data.say("Assistant", &[]);
        out.push(format!("<h1 class=\"told\">{title}</h1>"));
        out.extend(thread(data, Page::Chat, &desk.talk.turns, tiles));
        return out;
    }
    let read = desk.page.as_ref().filter(|_| !desk.talk.blind);
    let title = match read {
        Some(_) => "What do you want to know about this page?",
        None => "What do you want to know?",
    };
    let then = if !matches!(desk.mind, Mind::Ready(_)) {
        connect(data)
    } else if let Some((title, url)) = read {
        questions(
            data,
            &openers(url, title).map(|opener| data.say(opener, &[])),
        )
    } else {
        String::new()
    };
    out.push(format!(
        "<div class=\"hello\"><h1>{}</h1>{then}</div>",
        data.say(title, &[])
    ));
    out
}

/// Trois façons de commencer, d'après l'adresse et le titre seulement : rien n'est lu ni envoyé.
fn openers(url: &str, title: &str) -> [&'static str; 3] {
    let url = url.to_lowercase();
    let host = host_of(&url);
    let path = url.split_once(host).map_or("", |(_, path)| path);
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let on = |sites: &[&str]| host.split('.').any(|part| sites.contains(&part));
    // Un mot entier : « /p/ » est une fiche, « /press/ » n'en est pas une.
    let under = |names: &[&str]| {
        path.split(['/', '-', '_', '.'])
            .any(|part| names.contains(&part))
    };
    let dated = path.split('/').any(|part| {
        part.len() == 4 && part.starts_with("20") && part.bytes().all(|b| b.is_ascii_digit())
    });
    let docs = [
        "docs",
        "developer",
        "developers",
        "learn",
        "readthedocs",
        "man",
        "api",
    ];
    let manual = [
        "docs",
        "doc",
        "documentation",
        "reference",
        "manual",
        "api",
        "tutorial",
    ];
    let shops = ["shop", "store", "boutique"];
    let goods = [
        "dp", "p", "product", "products", "produit", "produits", "item", "itm", "buy",
    ];
    let press = ["wikipedia", "news", "blog", "medium", "substack"];
    let papers = [
        "article",
        "articles",
        "news",
        "blog",
        "story",
        "actualites",
        "test",
        "review",
        "wiki",
    ];
    if on(&docs) || under(&manual) || title.to_lowercase().contains("documentation") {
        [
            "What is this page for?",
            "Show me a simple example",
            "What are the usual mistakes?",
        ]
    } else if on(&shops) || under(&shops) || under(&goods) {
        [
            "What are the main features?",
            "Compare it with similar products",
            "What do the reviews say?",
        ]
    } else if dated || on(&press) || under(&papers) {
        [
            "Summarise this article",
            "What should I remember?",
            "Explain it in simple words",
        ]
    } else {
        [
            "Summarise this page",
            "What can I do here?",
            "What should I remember?",
        ]
    }
}

/// Le champ, hors du contenu : ce qu'on y tape survit à chaque mise à jour.
pub fn dock(page: Page, data: &Snapshot) -> String {
    let desk = &data.desk;
    let reads = page == Page::Chat && desk.page.is_some() && !desk.talk.blind;
    let start = desk.talk.turns.is_empty();
    let field = match start {
        true => "Ask a question",
        false => "Ask another question",
    };
    let note = match page {
        Page::Chat if !reads && !matches!(desk.mind, Mind::Ready(_)) => {
            "Your question goes to a web search."
        }
        Page::Chat if reads => "Goes to {} with this page.",
        Page::Chat => "Goes to a web search, then to {}.",
        _ => "",
    };
    let note = match note {
        "" => String::new(),
        note => format!("<p>{}</p>", data.say(note, &[brain::NAME])),
    };
    format!(
        "<form class=\"dock\" method=\"get\" action=\"{action}\">\
         <input type=\"hidden\" name=\"do\" value=\"say\"><input type=\"hidden\" name=\"key\" value=\"{key}\">\
         <textarea name=\"v\" rows=\"1\" maxlength=\"{LONGEST}\" placeholder=\"{field}\" aria-label=\"{field}\"{focus}></textarea>\
         <button class=\"send\" title=\"{send}\" aria-label=\"{send}\">{up}</button>\
         <a class=\"stop\" role=\"button\" title=\"{stop}\" aria-label=\"{stop}\" href=\"{halt}\"><i></i></a>{note}</form>",
        action = page.url(),
        key = data.key,
        field = data.say(field, &[]),
        focus = if start { " autofocus" } else { "" },
        send = data.say("Send", &[]),
        up = Icon::ArrowUp.svg(20),
        stop = data.say("Stop", &[]),
        halt = href(&data.key, "stop", ""),
    )
}

/// Met la conversation à jour sur place.
///
/// Le script commence toujours par vérifier la page : elle a pu changer entre-temps, et une
/// conversation ne doit jamais entrer dans un site.
pub fn push(page: Page, data: &Snapshot) -> String {
    let mut tiles = Vec::new();
    let parts = parts(page, data, "", &mut tiles);
    let parts: Vec<String> = parts.iter().map(|part| quote(part)).collect();
    let title = match page {
        Page::Ask => title(data, ""),
        _ => None,
    };
    // ponytail: toute la conversation part à chaque fois, trente échanges au plus ; n'envoyer que le
    // dernier si elle devait s'allonger.
    let state = format!(
        r#"{{"talk":{},"begins":{},"lang":"{}","still":{},"title":{},"tiles":{},"parts":[{}],"dock":{}}}"#,
        data.desk.talk.first,
        matches!(&data.desk.talk.turns[..], [turn] if !turn.step.over()),
        if data.french { "fr" } else { "en" },
        data.options.flight == Flight::Glide,
        quote(&title.unwrap_or_else(|| data.say(page.title(), &[]))),
        quote(&tiles_css(&tiles)),
        parts.join(","),
        quote(&dock(page, data)),
    );
    let state = quote(&state).replace('<', "\\u003c");
    format!("(()=>{{if(location.protocol!=='aero:')return;window.talk?.({state})}})()")
}

/// Haut du panneau : la page qui accompagne les questions, puis ses deux boutons.
fn top(data: &Snapshot, tiles: &mut Vec<String>) -> String {
    let talk = &data.desk.talk;
    let button = |action: &str, label: &'static str, icon: Icon| {
        let label = data.say(label, &[]);
        format!(
            "<a class=\"tool\" role=\"button\" title=\"{label}\" aria-label=\"{label}\" href=\"{}\">{}</a>",
            href(&data.key, action, ""),
            icon.svg(18)
        )
    };
    let page = match &data.desk.page {
        None => "<span class=\"pill none\"></span>".to_string(),
        Some(_) if talk.blind => format!(
            "<a class=\"pill add\" role=\"button\" href=\"{}\">{}{}</a>",
            href(&data.key, "read", "1"),
            Icon::Plus.svg(16),
            data.say("Add this page", &[])
        ),
        Some((title, url)) => {
            let drop = data.say("Stop reading this page", &[]);
            format!(
                "<div class=\"pill\">{}<p><b translate=\"no\" title=\"{title}\">{title}</b>{}</p>\
                 <a role=\"button\" title=\"{drop}\" aria-label=\"{drop}\" href=\"{}\">{}</a></div>",
                tile(url, tiles),
                data.say("Reads this page", &[]),
                href(&data.key, "read", "0"),
                Icon::X.svg(16),
                title = escape_html(if title.trim().is_empty() {
                    host_of(url)
                } else {
                    title
                }),
            )
        }
    };
    let anew = match talk.turns.is_empty() {
        true => String::new(),
        false => button("clear-talk", "New conversation", Icon::SquarePen),
    };
    let close = button("close-chat", "Close", Icon::X);
    format!("<div class=\"top\">{page}{anew}{close}</div>")
}

fn thread(data: &Snapshot, page: Page, turns: &[Turn], tiles: &mut Vec<String>) -> Vec<String> {
    let last = turns.len().saturating_sub(1);
    (0..turns.len())
        .map(|at| exchange(data, page, &turns[..=at], at == last, tiles))
        .collect()
}

/// La question qui termine `turns`, et sa réponse. `last` : c'est la dernière de la conversation.
fn exchange(
    data: &Snapshot,
    page: Page,
    turns: &[Turn],
    last: bool,
    tiles: &mut Vec<String>,
) -> String {
    let Some((turn, before)) = turns.split_last() else {
        return String::new();
    };
    let at = before.len();
    let title = if at == 0 && page == Page::Ask {
        "h1"
    } else {
        "h2"
    };
    let size = match turn.question.chars().count() {
        0..=80 => "",
        81..=200 => " long",
        _ => " longer",
    };
    let answer = answer(turn);
    let over = turn.step.over();
    let lit = !over && answer.is_empty();
    let mut out = format!(
        "<article class=\"turn\"{}{}><{title} class=\"asked{size}\" translate=\"no\">{}</{title}>",
        if over { "" } else { " data-busy" },
        if lit { " data-lit" } else { "" },
        escape_html(&turn.question),
    );
    let step = step(data, turn, at == 0 && data.desk.talk.first == 0);
    let step = format!("<p class=\"step\">{step}</p>");
    // La même question part ailleurs dès la première seconde, sans attendre la réponse.
    out += &match page {
        Page::Ask => {
            let way = if last {
                onward(data, turns)
            } else {
                String::new()
            };
            format!("<div class=\"line\">{step}{way}</div>")
        }
        _ => step,
    };
    if !turn.sources.is_empty() {
        let _ = write!(
            out,
            "<ol class=\"found\" aria-label=\"{}\">",
            data.say("Sources", &[])
        );
        for (at, source) in turn.sources.iter().enumerate() {
            let host = escape_html(host_of(&source.url));
            let title = escape_html(source.name());
            let link = if is_web(&source.url) {
                format!(" href=\"{}\"", escape_html(&source.url))
            } else {
                String::new()
            };
            let _ = write!(
                out,
                "<li><a class=\"source\" translate=\"no\" title=\"{title}\"{link}><span class=\"site\">{}<span>{host}</span><b>{}</b></span><span class=\"about\">{title}</span></a></li>",
                tile(&source.url, tiles),
                at + 1
            );
        }
        out += "</ol>";
    }
    if !answer.is_empty() {
        let _ = write!(
            out,
            "<div class=\"prose\" translate=\"no\">{}</div>",
            prose::html(answer, &turn.sources)
        );
    }
    match turn.step {
        Step::Failed(trouble) => out += &failed(data, page, turns, trouble, last),
        Step::Done | Step::Stopped => {
            out += "<div class=\"after\">";
            if !answer.is_empty() {
                out += &tool(data, "copy-answer", &at.to_string(), "Copy", Icon::Copy);
            }
            if last {
                out += &tool(data, "again", "", "Ask again", Icon::RotateCw);
            }
            out += &after(data, page, turns);
            out += "</div>";
            if last {
                out += &questions(data, &turn.next);
            }
        }
        _ => {}
    }
    out + "</article>"
}

/// Un bouton discret sous une réponse. Le panneau n'en montre que l'icône.
fn tool(data: &Snapshot, action: &str, value: &str, label: &'static str, icon: Icon) -> String {
    let label = data.say(label, &[]);
    format!(
        "<a role=\"button\" title=\"{label}\" aria-label=\"{label}\" href=\"{}\">{}<span>{label}</span></a>",
        href(&data.key, action, value),
        icon.svg(16)
    )
}

/// Ce qui se lit déjà. Le dernier mot reçu attend la suite, avec le signe ou le renvoi qui se colle à
/// lui : complété sous les yeux de la personne, il pourrait passer à la ligne.
fn answer(turn: &Turn) -> &str {
    let shown = turn.shown();
    match turn.step {
        Step::Done | Step::Stopped | Step::Failed(_) => shown,
        Step::Writing if turn.hear() == Heard::Answer => {
            let mut end = shown.len();
            while let Some(at) = shown[..end].trim_end().rfind(char::is_whitespace) {
                end = at;
                let (before, after) = (shown[..at].trim_end(), shown[at..].trim_start());
                if !after.starts_with(['[', '?', '!', ':', ';', '»']) && !before.ends_with('«') {
                    // Un tiret ou un dièse seul sur sa ligne n'est encore ni une liste ni un titre.
                    let start = before.rfind('\n').map_or(0, |at| at + 1);
                    let sign = |c: char| c.is_ascii_digit() || "-*+•#>.)".contains(c);
                    return match before[start..].trim().chars().all(sign) {
                        true => before[..start].trim_end(),
                        false => before,
                    };
                }
            }
            ""
        }
        _ => "",
    }
}

/// Une ligne : ce que fait AERO, puis d'où vient la réponse. Elle garde sa place du début à la fin.
fn step(data: &Snapshot, turn: &Turn, unasked: bool) -> String {
    let say = |en, values: &[&str]| data.say(en, values);
    let found = turn.sources.len();
    let many = found.to_string();
    // « Cette page » est celle qui est ouverte ; une autre est nommée par son site.
    let read = turn.page.as_ref().map(|(_, url)| {
        // L'adresse lue n'a pas d'ancre ; celle de l'onglet peut en avoir une.
        let bare = |url: &str| url.split('#').next().map(str::to_string);
        let open = data.desk.page.as_ref();
        let open = open.is_some_and(|(_, open)| bare(open) == bare(url));
        (!open).then(|| escape_html(host_of(url)))
    });
    let waiting = !turn.step.over() && answer(turn).is_empty();
    match (turn.step, &read) {
        (Step::Reading, _) => say("Reading this page", &[]),
        (Step::Searching, _) => say("Searching the web", &[]),
        // Retrouvée au démarrage : AERO ne repose jamais une question de lui-même.
        (Step::Stopped, _) if unasked => say("AERO never asks again by itself", &[]),
        (Step::Stopped, _) => say("Stopped before the end", &[]),
        (Step::Failed(_), _) => match found {
            0 => String::new(),
            1 => say("One page found on the web", &[]),
            _ => say("{} pages found on the web", &[&many]),
        },
        _ if waiting => match found {
            0 => say("Preparing the answer", &[]),
            1 => say("Reading one page", &[]),
            _ => say("Reading {} pages", &[&many]),
        },
        (_, None) => match found {
            0 => say("Nothing found on the web", &[]),
            1 => say("From one web page", &[]),
            _ => say("From {} web pages", &[&many]),
        },
        (_, Some(None)) => match found {
            0 => say("From this page", &[]),
            1 => say("From this page and one web page", &[]),
            _ => say("From this page and {} web pages", &[&many]),
        },
        (_, Some(Some(host))) => match found {
            0 => say("From {}", &[host]),
            1 => say("From {} and one web page", &[host]),
            _ => say("From {} and {} web pages", &[host, &many]),
        },
    }
}

/// Les IA qui répondent sur leur propre site, gratuitement et sans rien relier à AERO.
const OTHERS: [(Finder, &str); 2] = [
    (Finder::GoogleAi, "Ask Google AI"),
    (Finder::ChatGpt, "Ask ChatGPT"),
];

/// La question qui termine `turns`, posée sur le site de `finder`. Un lien ordinaire : seule la
/// personne l'ouvre, et ni la réponse ni la page lue ne partent avec.
fn elsewhere(data: &Snapshot, turns: &[Turn], finder: Finder, class: &str, label: &str) -> String {
    // Une question proposée par l'IA peut reprendre les mots d'une page : elle reste ici.
    let held = |turn: &Turn| data.desk.talk.offered(&turn.question);
    let Some((turn, before)) = turns.split_last().filter(|(turn, _)| !held(turn)) else {
        return String::new();
    };
    let terms = match (finder, before.last().filter(|turn| !held(turn))) {
        (Finder::Engine, _) => turn.searched.as_ref().unwrap_or(&turn.question).clone(),
        // Une suite comme « et le prix ? » ne veut rien dire seule.
        (_, Some(before)) => format!("{} {}", before.question, turn.question),
        (_, None) => turn.question.clone(),
    };
    let alone = match turn.page {
        Some(_) => {
            let alone = data.say("Your question goes there without the page.", &[]);
            format!(" title=\"{alone}\"")
        }
        None => String::new(),
    };
    let url = escape_html(&finder.url(&terms));
    format!("<a{class}{alone} href=\"{url}\">{label}</a>")
}

fn engine(data: &Snapshot, turns: &[Turn], class: &str) -> String {
    let label = data.say("See on {}", &[Finder::Engine.label()]);
    elsewhere(data, turns, Finder::Engine, class, &label)
}

/// Leurs noms seuls : ce que fait le lien, un lecteur d'écran le dit.
fn names(data: &Snapshot, turns: &[Turn]) -> String {
    let link = |(finder, does): (Finder, &'static str)| {
        let does = format!(" aria-label=\"{}\"", data.say(does, &[]));
        let name = data.say(finder.label(), &[]);
        elsewhere(data, turns, finder, &does, &name)
    };
    OTHERS.map(link).concat()
}

/// En face de l'état de la réponse : continuer ailleurs. Une panne le propose en plus grand.
fn onward(data: &Snapshot, turns: &[Turn]) -> String {
    let step = turns.last().map(|turn| turn.step);
    if matches!(step, Some(Step::Failed(why)) if why != Trouble::Unlinked) {
        return String::new();
    }
    let names = names(data, turns);
    if names.is_empty() {
        return names;
    }
    let title = data.say("Continue on", &[]);
    format!("<p class=\"onward\"><span>{title}</span>{names}</p>")
}

/// Sous une réponse : le moteur choisi, puis les IA dans le panneau, qui n'a pas de place en haut.
fn after(data: &Snapshot, page: Page, turns: &[Turn]) -> String {
    let others = match page {
        Page::Chat => names(data, turns),
        _ => String::new(),
    };
    engine(data, turns, "") + &others
}

/// Pourquoi la réponse n'est pas venue, et quoi faire.
fn failed(data: &Snapshot, page: Page, turns: &[Turn], trouble: Trouble, last: bool) -> String {
    let tied = |turn: &Turn| turn.page.is_some() || data.desk.talk.offered(&turn.question);
    let read = turns.last().is_some_and(tied);
    let again = |class| {
        format!(
            "<a class=\"{class}\" role=\"button\" href=\"{}\">{}{}</a>",
            href(&data.key, "again", ""),
            Icon::RotateCw.svg(16),
            data.say("Ask again", &[])
        )
    };
    let open = |url| {
        let label = data.say("Open the settings", &[]);
        format!("<a class=\"button primary\" href=\"{url}\">{label}</a>")
    };
    let ready = matches!(data.desk.mind, Mind::Ready(_));
    // Sans la page dont on parle, une autre IA répondrait à côté : ce n'est alors qu'un recours.
    let until = match read {
        true => String::new(),
        false => {
            " ".to_string()
                + &data.say(
                    "Until then, Google AI and ChatGPT answer for free on their own site.",
                    &[],
                )
        }
    };
    let (title, text, act) = match trouble {
        Trouble::Unlinked if last && !ready => {
            let links = after(data, page, turns);
            return format!(
                "<div role=\"alert\">{}</div><div class=\"after\">{links}</div>",
                connect(data)
            );
        }
        Trouble::Unlinked => (
            data.say("This question had no answer", &[]),
            data.say("No AI account was connected at the time.", &[]),
            again("button primary"),
        ),
        Trouble::Spent(at) => (
            match data.desk.mind {
                Mind::Ready(Some((_, day))) => {
                    let day = day.to_string();
                    data.say("Your {} free questions for today are used up", &[&day])
                }
                _ => data.say("Today’s free questions are used up", &[]),
            },
            match at {
                0 => data.say("New ones come every day.", &[]) + &until,
                at => {
                    let time = (at + data.offset).rem_euclid(DAY) / 60;
                    let time = format!("{:02}:{:02}", time / 60, time % 60);
                    data.say("New ones come at {}.", &[&time]) + &until
                }
            },
            again("button"),
        ),
        Trouble::Busy => (
            data.say("The free models are busy", &[]),
            data.say("Many people are using them right now.", &[])
                + " "
                + &match read {
                    true => data.say("Try again in a moment.", &[]),
                    false => data.say(
                        "Google AI and ChatGPT can answer for free, on their own site.",
                        &[],
                    ),
                },
            again(if read { "button primary" } else { "button" }),
        ),
        Trouble::Blocked => (
            data.say("Your account blocks the free models", &[]),
            data.say(
                "Allow free models in the privacy settings of {}, then ask again.",
                &[brain::NAME],
            ),
            open(brain::PRIVACY) + &again("button"),
        ),
        Trouble::Owing => (
            data.say("Your account has a negative balance", &[]),
            data.say(
                "{} refuses even free models until it is above zero.",
                &[brain::NAME],
            ),
            open(brain::CREDITS) + &again("button"),
        ),
        Trouble::Offline => (
            data.say("AERO couldn’t connect", &[]),
            data.say(
                "Check your Wi-Fi or Ethernet connection, then ask again.",
                &[],
            ),
            again("button primary"),
        ),
        Trouble::Unread => (
            data.say("AERO can’t read this page", &[]),
            data.say(
                "Its text is out of reach, as in some PDFs, or still loading. Ask again, or remove the page above to search the web instead.",
                &[],
            ),
            again("button primary"),
        ),
        Trouble::Refused => (
            data.say("The answer couldn’t be read", &[]),
            data.say("Ask again, or word the question differently.", &[]),
            again("button primary"),
        ),
    };
    let act = if last { act } else { String::new() };
    let first = matches!(trouble, Trouble::Busy | Trouble::Spent(_)) && !read;
    let others = OTHERS.map(|(finder, does)| {
        let class = match first && finder == Finder::GoogleAi {
            true => " class=\"button primary\"",
            false => " class=\"button\"",
        };
        elsewhere(data, turns, finder, class, &data.say(does, &[]))
    });
    let ways = match trouble {
        _ if first => others.concat() + &act,
        // Rien n'y répondrait non plus, ou c'est la page qui manque.
        Trouble::Offline | Trouble::Unread => act + &engine(data, turns, " class=\"button\""),
        _ => act + &others.concat(),
    };
    format!(
        "<div class=\"trouble\" role=\"alert\"><h3>{title}</h3><p>{text}</p><div class=\"act\">{ways}</div></div>"
    )
}

/// Le compte de l'IA : ce que c'est, ce que ça coûte, qui reçoit quoi. Deux façons d'entrer.
fn connect(data: &Snapshot) -> String {
    let say = |en| data.say(en, &[brain::NAME]);
    let link = |class: &str, way: &str, label: String| {
        let href = href(&data.key, "link", way);
        format!("<a class=\"{class}\" role=\"button\" href=\"{href}\">{label}</a>")
    };
    let (title, text, act) = if data.desk.mind == Mind::Linking {
        (
            say("Accept in the {} tab"),
            format!(
                "<p>{}</p>",
                say("AERO brings you back here, and the answer continues by itself.")
            ),
            link("button", "", say("Open that tab again")),
        )
    } else {
        (
            say("Connect a free AI"),
            format!(
                "<p>{}</p><p class=\"who\">{}</p>",
                say(
                    "It writes the answers from the pages AERO finds. Once only: pick your account, accept, and AERO brings you back here. Up to 50 questions a day with {}, no payment card, adults only."
                ),
                say(
                    "Your questions go to a web search, Parallel or Exa, then with the pages found to {} and to the company that runs the model, which may keep them and learn from them. The page you have open only goes to a company that keeps nothing."
                )
            ),
            link("button primary", "google", say("Continue with Google"))
                + &link("button", "", say("GitHub or email")),
        )
    };
    format!(
        "<section class=\"connect\"><i></i><h2>{title}</h2>{text}<div class=\"act\">{act}</div></section>"
    )
}

/// Questions prêtes à envoyer.
fn questions(data: &Snapshot, all: &[String]) -> String {
    if all.is_empty() {
        return String::new();
    }
    let mut out = format!(
        "<ul class=\"next\" aria-label=\"{}\">",
        data.say("Suggested questions", &[])
    );
    for question in all {
        let _ = write!(
            out,
            "<li><a role=\"button\" href=\"{}\">{}</a></li>",
            href(&data.key, "say", question),
            escape_html(question)
        );
    }
    out + "</ul>"
}

#[cfg(test)]
pub(in crate::pages) mod tests {
    use super::*;
    use crate::ai::Desk;
    use crate::ai::talk::Talk;
    use crate::ai::web::Source;
    use crate::json::Json;
    use crate::pages::{render, respond};

    /// Tous les états d'une conversation. `own` est partout où va une donnée de la personne.
    pub fn desks(own: &str) -> Vec<Desk> {
        let here = Some((own.to_string(), "https://exemple.fr/".to_string()));
        let there = Some((own.to_string(), "https://exemple.org/".to_string()));
        let mut all = Vec::new();
        for mind in [
            Mind::Missing,
            Mind::Linking,
            Mind::Ready(None),
            Mind::Ready(Some((0, 50))),
        ] {
            for (page, blind) in [(&here, false), (&here, true), (&None, false)] {
                let mut talk = Talk {
                    blind,
                    ..Talk::default()
                };
                all.push(Desk {
                    talk: talk.clone(),
                    mind,
                    page: page.clone(),
                });
                for trouble in [
                    Trouble::Offline,
                    Trouble::Spent(0),
                    Trouble::Spent(1_798_329_600),
                    Trouble::Busy,
                    Trouble::Unlinked,
                    Trouble::Blocked,
                    Trouble::Refused,
                    Trouble::Owing,
                    Trouble::Unread,
                ] {
                    talk.turns.push(Turn {
                        question: own.into(),
                        step: Step::Failed(trouble),
                        ..Turn::default()
                    });
                    all.push(Desk {
                        talk: talk.clone(),
                        mind,
                        page: page.clone(),
                    });
                }
            }
        }
        for page in [&None, &here, &there] {
            for found in 0..3 {
                for step in [
                    Step::Reading,
                    Step::Searching,
                    Step::Thinking,
                    Step::Writing,
                    Step::Done,
                    Step::Stopped,
                ] {
                    // Le dernier mot d'une réponse qui s'écrit n'est pas montré.
                    let late = if step == Step::Writing { " …" } else { "" };
                    let turn = Turn {
                        question: own.into(),
                        answer: format!("{own}\n\n{own} [1]\n\n{own}{late}"),
                        sources: vec![source(own, "https://exemple.fr/"); found],
                        searched: (found != 1).then(|| own.into()),
                        page: page.clone(),
                        next: vec![own.into()],
                        step,
                    };
                    let turns = vec![turn.clone(), turn];
                    let talk = Talk {
                        turns,
                        ..Talk::default()
                    };
                    all.push(Desk {
                        talk,
                        page: here.clone(),
                        mind: Mind::Ready(None),
                    });
                }
            }
        }
        all
    }

    /// Ce que le script de la page recevrait.
    fn received(script: &str) -> Json {
        let state = script
            .strip_prefix("(()=>{if(location.protocol!=='aero:')return;window.talk?.(")
            .and_then(|rest| rest.strip_suffix(")})()"))
            .expect("la page est vérifiée d'abord, et rien ne suit");
        assert!(
            !state.contains(['<', '\n', '\u{2028}', '\u{2029}']),
            "{state}"
        );
        let state = Json::parse(state).expect("une seule chaîne");
        Json::parse(state.text().expect("une chaîne")).expect("un état")
    }

    #[test]
    fn a_push_says_what_the_page_shows_and_nothing_can_leave_it() {
        let hostile = "\"'\\\u{2028}\n</script><img src=x onerror=alert(1)>\");window.close();(\"";
        for desk in desks(hostile) {
            for page in [Page::Ask, Page::Chat] {
                let data = Snapshot {
                    french: true,
                    desk: desk.clone(),
                    ..Snapshot::default()
                };
                let state = received(&push(page, &data));
                let parts = state.get("parts").unwrap().list().iter();
                let main: String = parts.map(|part| part.text().unwrap()).collect();
                assert_eq!(main, render(&page.url(), &data).unwrap().main);
                let whole = respond(&page.url(), &data).body;
                assert!(whole.contains(state.str("dock").unwrap()));
                assert_eq!(whole.matches("<h1").count(), 1);
                assert_eq!(whole.matches("<script").count(), 1);
                for bad in ["style=", "<img", "onerror=alert(1)>", "\"\"'"] {
                    assert!(!whole.contains(bad), "{bad}");
                }
            }
        }
    }

    #[test]
    fn openers_follow_the_address_and_the_title() {
        let kind = |url: &str, title: &str| match openers(url, title)[0] {
            "What is this page for?" => "documentation",
            "What are the main features?" => "produit",
            "Summarise this article" => "article",
            _ => "page",
        };
        for (url, title, expected) in [
            ("https://doc.rust-lang.org/std/", "std - Rust", "page"),
            (
                "https://docs.python.org/3/library/os.html",
                "os",
                "documentation",
            ),
            (
                "https://exemple.fr/x",
                "Documentation de x",
                "documentation",
            ),
            (
                "https://www.amazon.fr/dp/B0CP7XYZ12?th=1",
                "Dell",
                "produit",
            ),
            (
                "https://www.dell.com/fr-fr/shop/u2724d/apd/210",
                "Dell",
                "produit",
            ),
            ("https://boutique.exemple.fr/", "Accueil", "produit"),
            (
                "https://www.lemonde.fr/idees/2026/12/26/x.html",
                "x",
                "article",
            ),
            ("https://fr.wikipedia.org/wiki/Aile", "Aile", "article"),
            ("https://exemple.fr/ecran-p75/test.html", "Test", "article"),
            // Un morceau de mot, ou un mot de la recherche, ne compte pas.
            ("https://exemple.fr/press/newsletter", "x", "page"),
            ("https://exemple.fr/?q=/product/", "x", "page"),
            ("https://exemple.fr", "", "page"),
        ] {
            assert_eq!(kind(url, title), expected, "{url}");
        }
    }

    #[test]
    fn a_word_is_shown_once_it_is_whole() {
        let shown = |text: &str| {
            let turn = Turn {
                answer: text.into(),
                step: Step::Writing,
                ..Turn::default()
            };
            answer(&turn).to_string()
        };
        for (received, expected) in [
            ("Un", ""),
            ("Un écr", "Un"),
            ("Un écran ", "Un"),
            ("Un écran clair [1", "Un écran"),
            ("Un écran clair [1] et", "Un écran clair [1]"),
            ("Un écran clair ?", "Un écran"),
            ("Deux :\n\n- un", "Deux :"),
            ("Deux :\n\n- un choix", "Deux :\n\n- un"),
            ("Deux :\n\n### Le", "Deux :"),
        ] {
            assert_eq!(shown(received), expected, "{received}");
        }
        assert_eq!(prose::html("Oui ?", &[]), "<p>Oui\u{A0}?</p>");
    }

    #[test]
    fn the_same_question_can_go_elsewhere_without_waiting() {
        let ask = |question: &str, step| Turn {
            question: question.into(),
            searched: Some(question.into()),
            step,
            ..Turn::default()
        };
        let links = |turns: Vec<Turn>, page: Page| {
            let main = render(&page.url(), &data(turns)).unwrap().main;
            let links = main.split("<a ").skip(1);
            let links = links.map(|a| {
                a.split("href=\"")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
            });
            let sites = links.filter(|url| url.starts_with("https:"));
            sites.map(str::to_string).collect::<Vec<_>>()
        };
        let to = |finder: Finder, terms: &str| escape_html(&finder.url(terms));
        // Dès la recherche, avant toute réponse.
        let both = |terms: &str| OTHERS.map(|(finder, _)| to(finder, terms));
        assert_eq!(
            links(vec![ask("a & b", Step::Searching)], Page::Ask),
            both("a & b")
        );
        // Une panne les propose une seule fois, et une suite part avec la question d'avant.
        let turns = vec![
            ask("Le LG ?", Step::Done),
            ask("Et le prix ?", Step::Failed(Trouble::Busy)),
        ];
        let expected = [
            vec![to(Finder::Engine, "Le LG ?")],
            both("Le LG ? Et le prix ?").into(),
        ];
        assert_eq!(links(turns, Page::Ask), expected.concat());
        // La page lue ne part jamais : ni son titre, ni son adresse.
        let read = Turn {
            page: Some(("Devis".into(), "https://exemple.fr/devis".into())),
            ..ask("Résume", Step::Failed(Trouble::Busy))
        };
        assert_eq!(links(vec![read], Page::Chat), both("Résume"));
    }

    #[test]
    fn a_question_the_ai_drew_from_a_page_stays_here() {
        let drawn = "Pourquoi Martin Dupont paie-t-il 48 200 euros ?";
        let read = Turn {
            question: "Résume".into(),
            page: Some(("Devis".into(), "https://exemple.fr/devis".into())),
            next: vec![drawn.into()],
            step: Step::Done,
            ..Turn::default()
        };
        let ask = |question: &str, step| Turn {
            question: question.into(),
            step,
            ..Turn::default()
        };
        let main = |turns| {
            let mut data = data(turns);
            data.desk.talk.seen = std::sync::Arc::new(["dupont".to_string()].into());
            render("aero://chat/", &data).unwrap().main
        };
        // Refusée, elle n'a pas d'autre issue que d'être reposée ici.
        let busy = Step::Failed(Trouble::Busy);
        let html = main(vec![read.clone(), ask(drawn, busy)]);
        assert!(!html.contains("+Dupont") && !html.contains("Google IA et ChatGPT"));
        // Et la suite part sans elle.
        let html = main(vec![
            read,
            ask(drawn, Step::Done),
            ask("Et en Europe ?", busy),
        ]);
        assert!(!html.contains("+Dupont"));
        assert!(html.contains(&escape_html(&Finder::ChatGpt.url("Et en Europe ?"))));
    }

    #[test]
    fn a_conversation_keeps_its_name() {
        let mut talk = Talk::default();
        for id in [5, 6] {
            talk.say(id, "Et le prix ?", false);
            assert_eq!(talk.first, 5);
        }
    }

    fn source(title: &str, url: &str) -> Source {
        Source {
            title: title.into(),
            url: url.into(),
            text: "x".into(),
        }
    }

    fn data(turns: Vec<Turn>) -> Snapshot {
        Snapshot {
            french: true,
            key: "0123".into(),
            desk: Desk {
                talk: Talk {
                    first: 7,
                    turns,
                    ..Talk::default()
                },
                mind: Mind::Ready(Some((38, 50))),
                ..Desk::default()
            },
            ..Snapshot::default()
        }
    }

    /// Écrit la page de réponse et le panneau dans tous leurs états dans `AERO_PAGES`, et une
    /// conversation qui s'écrit (`*-live`), à voir dans n'importe quel navigateur.
    #[test]
    #[ignore = "écrit des fichiers"]
    fn write_talks_to_look_at() {
        let folder = std::path::PathBuf::from(std::env::var_os("AERO_PAGES").expect("AERO_PAGES"));
        let page = Some((
            "Test du Dell U2724D : l’écran de bureau presque parfait".to_string(),
            "https://www.lesnumeriques.com/moniteur-ecran/dell-u2724d-p75000/test.html".to_string(),
        ));
        let found = vec![
            source(
                "Test du Dell U2724D : une dalle IPS Black à 120 Hz pour la bureautique",
                "https://www.lesnumeriques.com/moniteur-ecran/dell-u2724d-p75000/test.html",
            ),
            source(
                "Dell UltraSharp 27 Monitor U2724D",
                "https://www.dell.com/fr-fr/shop/u2724d",
            ),
            source(
                "LG 27GR93U review",
                "https://www.rtings.com/monitor/reviews/lg/27gr93u-b",
            ),
            source(
                "Quel écran 27 pouces choisir en 2026 ? Notre sélection pour le bureau, la photo et le jeu",
                "https://www.frandroid.com/guide-dachat/ecran-27-pouces",
            ),
            source("IPS Black", "https://fr.wikipedia.org/wiki/Dalle_IPS"),
            source("", "https://www.amazon.fr/dp/B0CP7XYZ12"),
            source(
                "Écran PC 27 pouces : comparatif et prix",
                "https://www.quechoisir.org/comparatif-ecrans-n27/",
            ),
        ];
        let text = "Pour du travail de bureau et un peu de photo, le **Dell U2724D** est le meilleur choix : sa dalle IPS Black double le contraste d’un écran IPS ordinaire, et ses 120 Hz rendent le défilement plus doux [1][2].\n\n### Ce qui le distingue\n\n- **Contraste** : environ 2000:1 mesuré, contre 1000:1 pour la plupart des dalles IPS [1].\n- **Réglage d’usine** : un écart de couleur moyen inférieur à 2, invisible à l’œil [1][4].\n- **Connectique** : quatre ports USB-A, un USB-C pour les données et un `DisplayPort` de sortie pour chaîner un second écran [2].\n\n| Modèle | Définition | Fréquence | Prix constaté |\n|---|---|---|---|\n| Dell U2724D | 2560 × 1440 | 120 Hz | 379 € [2] |\n| LG 27GR93U | 3840 × 2160 | 144 Hz | 449 € [3] |\n| Dell U2724DE | 2560 × 1440 | 120 Hz | 499 € [2] |\n\nSi vous jouez, le **LG 27GR93U** est plus rapide et plus fin, mais ses noirs sont plus gris dans une pièce sombre [3]. Les sources ne s’accordent pas sur sa luminosité maximale : 400 cd/m² annoncés, 437 mesurés [3][4].\n\n>> Quelle différence entre U2724D et U2724DE ?\n>> Le LG 27GR93U convient-il à la retouche photo ?\n>> Où l’acheter au meilleur prix ?\n";
        let question = "Quel écran 27 pouces choisir pour travailler, avec un peu de photo ?";
        let turn = |step: Step| Turn {
            question: question.into(),
            sources: found.clone(),
            searched: Some(question.into()),
            step,
            ..Turn::default()
        };
        let done = |question: &str, answer: &str| {
            let mut turn = Turn {
                question: question.into(),
                answer: answer.into(),
                ..turn(Step::Writing)
            };
            turn.finish();
            turn
        };
        let first = done(question, text);
        let long = "Je cherche un écran pour mon bureau qui est petit et mal éclairé, je travaille surtout sur des tableaux et des textes, mais je retouche des photos le week-end et mon fils voudrait y jouer. Mon ordinateur portable n’a que deux ports USB-C, j’aimerais donc qu’un seul câble suffise pour l’image, la charge et le réseau. Quel modèle de 27 pouces me conseillez-vous sous 500 €, et qu’est-ce que je perds par rapport à un écran deux fois plus cher ?";
        let code = "Lisez-le ligne par ligne, sans charger tout le fichier :\n\n```rust\nuse std::io::{BufRead, BufReader};\n\nfor line in BufReader::new(file).lines() {\n    println!(\"{}\", line?); // chaque ligne, sans son retour à la ligne\n}\n```\n\n1. `BufReader` lit par blocs de 8 Kio.\n2. `lines()` rend un `Result` par ligne :\n   - une erreur de lecture arrête la boucle ;\n   - la fin du fichier aussi.\n";
        let reading = Turn {
            page: page.clone(),
            sources: Vec::new(),
            searched: None,
            ..done(
                "Quels sont ses points faibles ?",
                "Le test en relève trois :\n\n- pas de haut-parleurs ni de prise casque en façade ;\n- un pied stable, mais large de 24 cm ;\n- un rétroéclairage qui remonte un peu dans les angles.\n\n>> Existe-t-il un modèle avec haut-parleurs ?\n>> Le défaut des angles se voit-il au quotidien ?\n",
            )
        };
        let mut states: Vec<(&str, Snapshot)> = vec![
            ("empty", data(vec![])),
            (
                "search",
                data(vec![Turn {
                    sources: vec![],
                    ..turn(Step::Searching)
                }]),
            ),
            ("think", data(vec![turn(Step::Thinking)])),
            (
                "done",
                Snapshot {
                    chatgpt: true,
                    ..data(vec![first.clone()])
                },
            ),
            (
                "bare",
                data(vec![Turn {
                    sources: vec![],
                    searched: None,
                    ..first.clone()
                }]),
            ),
            (
                "long",
                data(vec![Turn {
                    question: long.into(),
                    ..first.clone()
                }]),
            ),
            (
                "thread",
                data(vec![
                    first.clone(),
                    reading.clone(),
                    done(
                        "Comment lire un gros fichier ligne par ligne en Rust ?",
                        code,
                    ),
                ]),
            ),
        ];
        for (name, trouble) in [
            ("offline", Trouble::Offline),
            ("spent", Trouble::Spent(1_798_329_600)),
            ("busy", Trouble::Busy),
            ("unlinked", Trouble::Unlinked),
            ("blocked", Trouble::Blocked),
            ("refused", Trouble::Refused),
        ] {
            let mut data = data(vec![turn(Step::Failed(trouble))]);
            data.offset = 3600;
            if trouble == Trouble::Unlinked {
                data.desk.mind = Mind::Missing;
            }
            states.push((name, data));
        }
        let mut linking = states
            .iter()
            .find(|(name, _)| *name == "unlinked")
            .unwrap()
            .1
            .clone();
        linking.desk.mind = Mind::Linking;
        states.push(("linking", linking));
        for (name, step) in [("glide", Step::Done), ("glide-think", Step::Thinking)] {
            let turn = if step.over() {
                first.clone()
            } else {
                turn(step)
            };
            let mut data = data(vec![turn]);
            data.options.flight = Flight::Glide;
            states.push((name, data));
        }
        let write = |name: &str, url: &str, data: &Snapshot, extra: &str| {
            let response = respond(url, data);
            let nonce = response
                .csp
                .split("'nonce-")
                .nth(1)
                .unwrap()
                .split('\'')
                .next()
                .unwrap();
            let body = response.body.replace(
                "<meta charset=\"utf-8\">",
                &format!("<meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"{}\">", response.csp.replace("frame-ancestors 'none'", "").replace("script-src", "script-src 'unsafe-eval'")),
            );
            // `?t=` fige les animations à cet instant ; `?n=` joue tant d'étapes.
            let extra = format!(
                "<script nonce=\"{nonce}\">{extra}const at=new URLSearchParams(location.search);\
                 if(at.has('t'))setTimeout(()=>document.getAnimations().filter(a=>a.timeline===document.timeline).forEach(a=>{{a.pause();a.currentTime=+at.get('t')}}),200);\
                 if(at.has('f'))setTimeout(()=>document.querySelectorAll('.cite')[at.get('f')].focus(),250);\
                 if(at.has('s'))setTimeout(()=>scrollTo(0,+at.get('s')),100);\
                 if(at.has('n')){{let i=0;const go=()=>{{if(i>=at.get('n')||!pushes[i])return;eval(pushes[i++]);setTimeout(go,70)}};go()}}</script></body>"
            );
            std::fs::write(
                folder.join(format!("{name}.html")),
                body.replace("</body>", &extra),
            )
            .unwrap();
        };
        // Les étapes d'une réponse, comme `app::assistant` les montre, puis ce qui peut lui arriver.
        let steps = |page: Page, data: &Snapshot| {
            let local = |script: String| quote(&script.replace("'aero:'", "'file:'"));
            let mut all = Vec::new();
            let mut now = data.clone();
            let whole = now.desk.talk.turns.pop().unwrap();
            let mut turn = Turn {
                step: Step::Searching,
                sources: vec![],
                ..whole.clone()
            };
            (turn.answer, turn.next) = Default::default();
            let mut show = |turn: &Turn| {
                let mut now = now.clone();
                now.desk.talk.turns.push(turn.clone());
                all.push(local(push(page, &now)));
            };
            show(&turn);
            (turn.sources, turn.step) = (whole.sources.clone(), Step::Thinking);
            show(&turn);
            let letters: Vec<char> = text.chars().collect();
            for pack in letters.chunks(17) {
                turn.answer.extend(pack);
                turn.step = Step::Writing;
                show(&turn);
            }
            turn.finish();
            show(&turn);
            let mut then = data.clone();
            let patch = local(crate::pages::patch(&page.url(), &then).unwrap());
            then.desk.talk.turns.push(Turn {
                step: Step::Searching,
                ..Turn::default()
            });
            then.desk.talk.turns[1].question = "Et pour jouer ?".into();
            let second = local(push(page, &then));
            then.desk.talk = Talk {
                first: 9,
                turns: vec![reading.clone()],
                ..Talk::default()
            };
            let other = local(push(page, &then));
            then.desk.talk = Talk::default();
            let empty = local(push(page, &then));
            format!(
                "const pushes=[{}],patch={patch},second={second},other={other},empty={empty};",
                all.join(",")
            )
        };
        for dark in [false, true] {
            let theme = if dark { "dark" } else { "light" };
            for (name, data) in &states {
                let mut data = Snapshot {
                    dark,
                    ..data.clone()
                };
                let mut live = Snapshot {
                    chatgpt: true,
                    dark,
                    ..self::data(vec![first.clone()])
                };
                let mut then = |page: Page, open: &Option<(String, String)>| {
                    live.desk.page = open.clone();
                    if *name == "empty" {
                        steps(page, &live)
                    } else {
                        String::new()
                    }
                };
                if *name == "empty" {
                    data.desk.talk.first = 0;
                }
                write(
                    &format!("ask-{name}-{theme}"),
                    "aero://ask/",
                    &data,
                    &then(Page::Ask, &None),
                );
                for (kind, page) in [("", page.clone()), ("-alone", None)] {
                    let then = then(Page::Chat, &page);
                    data.desk.page = page;
                    write(
                        &format!("chat-{name}{kind}-{theme}"),
                        "aero://chat/",
                        &data,
                        &then,
                    );
                }
                data.desk.talk.blind = true;
                data.desk.page = page.clone();
                write(
                    &format!("chat-{name}-blind-{theme}"),
                    "aero://chat/",
                    &data,
                    "",
                );
            }
            // Ouverte par la barre : la question est dans l'adresse, la conversation pas encore.
            let live = Snapshot {
                chatgpt: true,
                dark,
                ..data(vec![first.clone()])
            };
            let url = format!(
                "aero://ask/?q={}",
                crate::navigation::percent_encode(question)
            );
            write(
                &format!("ask-live-{theme}"),
                &url,
                &data(vec![]),
                &steps(Page::Ask, &live),
            );
        }
    }
}

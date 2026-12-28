//! Réglages : la page Paramètres, et les blocs que l'accueil reprend.

use std::fmt::Write as _;

use super::actions::{SIDEBARS, href, live};
use super::manage::button;
use super::{Snapshot, sheet};
use crate::ai::{Finder, Mind, brain, guess};
use crate::app::state::{Flight, Progress, Source, Updates};
use crate::lang::Language;
use crate::navigation::{Engine, Page, escape_html};
use crate::ui::icons::Icon;
use crate::ui::theme::{ThemeMode, WorkspaceColor};
use crate::update::Status;

/// Nom et explication d'un réglage, à gauche de sa commande.
fn row(name: &str, id: &str, help: &str, control: &str) -> String {
    let help = if help.is_empty() {
        String::new()
    } else {
        format!("<p>{help}</p>")
    };
    format!("<div class=\"setting\"><div><h3 id=\"{id}\">{name}</h3>{help}</div>{control}</div>")
}

/// Réglage à choix unique : `(valeur, nom, choisi)`.
pub fn setting<'a>(
    data: &Snapshot,
    (name, help): (&str, &str),
    action: &str,
    choices: impl IntoIterator<Item = (&'a str, &'a str, bool)>,
) -> String {
    let mut out =
        format!("<div class=\"choices\" role=\"group\" aria-labelledby=\"set-{action}\">");
    for (value, label, on) in choices {
        let current = if on { " aria-current=\"true\"" } else { "" };
        let href = href(&data.key, action, value);
        let _ = write!(
            out,
            "<a role=\"button\" href=\"{href}\"{current}>{label}</a>"
        );
    }
    row(name, &format!("set-{action}"), help, &(out + "</div>"))
}

pub fn switch(on: bool) -> [(&'static str, &'static str, bool); 2] {
    [("1", "Yes", on), ("0", "No", !on)]
}

/// Glissière de 0 à 100. `live.js` envoie sa valeur pendant qu'elle bouge.
fn slider(data: &Snapshot, (name, help): (&str, &str), action: &str, value: u8) -> String {
    let unit = data.say("%", &[]);
    let control = format!(
        "<div class=\"slide\"><input type=\"range\" min=\"0\" max=\"100\" step=\"5\" value=\"{value}\" \
         aria-labelledby=\"set-{action}\" data-do=\"{}\"><output translate=\"no\" data-unit=\"{unit}\">{value}{unit}</output></div>",
        live(&data.key, action)
    );
    row(name, &format!("set-{action}"), help, &control)
}

/// Couleur de l'interface : celle de l'espace, une des six d'AERO, ou une autre.
fn colours(data: &Snapshot) -> String {
    let accent = data.options.look.accent;
    let mut out =
        String::from("<div class=\"swatches\" role=\"group\" aria-labelledby=\"set-accent\">");
    let link = |value: &str, label: &str, on: bool, inside: &str| {
        let current = if on { " aria-current=\"true\"" } else { "" };
        let href = href(&data.key, "accent", value);
        format!(
            "<a role=\"button\" title=\"{label}\" aria-label=\"{label}\" href=\"{href}\"{current}>{inside}</a>"
        )
    };
    let dot = |fill: &str| {
        format!(
            "<svg width=\"22\" height=\"22\" viewBox=\"0 0 22 22\" aria-hidden=\"true\"><circle cx=\"11\" cy=\"11\" r=\"11\" fill=\"{fill}\"/></svg>"
        )
    };
    out += &link(
        "space",
        "Colour of the space",
        accent.is_none(),
        &Icon::Layers.svg(20),
    );
    for color in WorkspaceColor::ALL {
        let hex = color.color(false).hex();
        let on = accent == Some(hex);
        out += &link(
            &format!("{hex:06X}"),
            color.label(),
            on,
            &dot(&format!("#{hex:06X}")),
        );
    }
    let own = accent.filter(|hex| {
        WorkspaceColor::ALL
            .iter()
            .all(|c| c.color(false).hex() != *hex)
    });
    let _ = write!(
        out,
        "<label title=\"Any colour\"{}><input type=\"color\" aria-label=\"Any colour\" value=\"#{:06x}\" data-do=\"{}\"></label></div>",
        if own.is_some() {
            " aria-current=\"true\""
        } else {
            ""
        },
        own.unwrap_or(0x2E63E7),
        live(&data.key, "accent")
    );
    row(
        "Colour",
        "set-accent",
        "By default, AERO takes the colour of the space you are in.",
        &out,
    )
}

/// Thème, transparence, grain, densité : repris par l'accueil.
pub fn finish(data: &Snapshot) -> String {
    let look = data.options.look;
    let density = [
        ("0", "Comfortable", !look.compact),
        ("1", "Compact", look.compact),
    ];
    [
        setting(
            data,
            ("Theme", "“System” follows the Windows setting."),
            "theme",
            ThemeMode::ALL.map(|m| (m.key(), m.label(), m == data.theme)),
        ),
        slider(
            data,
            ("Transparency", "How much desktop shows through."),
            "clarity",
            look.clarity,
        ),
        slider(
            data,
            ("Grain", "A fine texture on the window."),
            "grain",
            look.grain,
        ),
        setting(
            data,
            ("Density", "Height of the rows in the sidebar."),
            "compact",
            density,
        ),
    ]
    .concat()
}

fn count(n: usize, one: &str, many: &str) -> String {
    let digits = n.to_string();
    let apart = |at: usize| at > 0 && (digits.len() - at) % 3 == 0;
    let text: String = (digits.char_indices())
        .flat_map(|(at, digit)| apart(at).then_some(',').into_iter().chain([digit]))
        .collect();
    format!("{text} {}", if n == 1 { one } else { many })
}

/// Icône d'un programme de cet ordinateur, telle que Windows la montre.
fn program(icon: &str) -> String {
    if icon.is_empty() {
        return Icon::Globe.svg(20);
    }
    format!(
        "<img src=\"{}\" width=\"32\" height=\"32\" alt=\"\">",
        escape_html(icon)
    )
}

/// Navigateurs trouvés, chacun avec son bouton.
pub fn sources(data: &Snapshot) -> String {
    let mut out = String::from("<ul class=\"sources\">");
    let several = |s: &Source| {
        let same = |other: &&Source| other.profile.browser == s.profile.browser;
        data.sources.iter().filter(same).count() > 1
    };
    for (index, source) in data.sources.iter().enumerate() {
        let browser = source.profile.browser;
        let mut name = browser.name().to_string();
        if several(source) {
            let _ = write!(
                name,
                " <span class=\"host\" translate=\"no\">{}</span>",
                escape_html(&source.profile.name)
            );
        }
        // Plusieurs boutons « Import » se suivent : le lecteur d'écran dit de quel navigateur.
        let act = |label: &'static str, told: &'static str| {
            let who = format!(
                "{} {}",
                browser.name(),
                if several(source) {
                    &source.profile.name
                } else {
                    ""
                }
            );
            format!(
                "<a class=\"button\" role=\"button\" translate=\"no\" aria-label=\"{}\" href=\"{}\">{}</a>",
                data.say(told, &[&escape_html(who.trim_end())]),
                href(&data.key, "import", &index.to_string()),
                data.say(label, &[])
            )
        };
        let (state, control) = match source.progress {
            Progress::Idle => ("Bookmarks and history".into(), act("Import", "Import: {}")),
            Progress::Running => ("Importing…".into(), "<progress></progress>".into()),
            Progress::Done(found) if found.bookmarks + found.visits == 0 => {
                ("Nothing new to bring over".into(), Icon::Check.svg(20))
            }
            Progress::Done(found) => (
                format!(
                    "{} and {} added",
                    count(found.bookmarks, "bookmark", "bookmarks"),
                    count(found.visits, "page of history", "pages of history")
                ),
                Icon::Check.svg(20),
            ),
            Progress::Failed => (
                format!("Couldn’t be read. Close {} and try again.", browser.name()),
                act("Try again", "Try again: {}"),
            ),
        };
        let _ = write!(
            out,
            "<li>{}<div><strong>{name}</strong><p>{state}</p></div>{control}</li>",
            program(&source.profile.icon)
        );
    }
    if data.sources.is_empty() {
        out += "<li class=\"none\">No other browser was found on this computer.</li>";
    }
    let _ = write!(
        out,
        "<li>{}<div><strong>Another browser</strong><p>Export your bookmarks there, then choose the HTML file.</p></div>{}</li></ul>",
        Icon::FileText.svg(20),
        button(data, "", ("bookmarks", ""), "Choose a file")
    );
    out
}

/// AERO est-il le navigateur de Windows ?
pub fn default_browser(data: &Snapshot) -> String {
    let (help, control) = if data.default {
        ("Links open in AERO.", Icon::Check.svg(20))
    } else {
        (
            "Windows asks you to confirm in its own settings.",
            button(data, "", ("default", ""), "Make default"),
        )
    };
    row("Default browser", "set-default", help, &control)
}

pub fn updates(data: &Snapshot) -> String {
    let act = |value: &str, label: &str| button(data, "", ("update", value), label);
    let current = env!("CARGO_PKG_VERSION");
    let (help, control) = match &data.update {
        Status::Idle => (
            format!("This is version {current}."),
            act("check", "Check now"),
        ),
        Status::Unmanaged => (
            format!("This is version {current}, built from source: it can’t update itself."),
            String::new(),
        ),
        Status::Checking => ("Asking GitHub…".into(), "<progress></progress>".into()),
        Status::Latest => (
            format!("Version {current} is the latest."),
            act("check", "Check again"),
        ),
        Status::Found(version) => (
            format!("Version {} is available.", escape_html(version)),
            act("get", "Update"),
        ),
        Status::Fetching(version, percent) => (
            format!("Downloading version {}…", escape_html(version)),
            format!(
                "<progress max=\"100\" value=\"{percent}\" aria-label=\"Download\"></progress>"
            ),
        ),
        Status::Ready(version) => (
            format!(
                "Version {} is ready. It installs when you close AERO.",
                escape_html(version)
            ),
            act("restart", "Restart now"),
        ),
        Status::Failed => (
            "GitHub couldn’t be reached. Check your connection, then try again.".into(),
            act("check", "Try again"),
        ),
    };
    row("Version", "set-version", &help, &control)
}

pub fn update_policy(data: &Snapshot) -> String {
    setting(
        data,
        (
            "Updates",
            "Automatic downloads a new version when AERO starts, checks it, and installs it when you close the browser. Off never contacts GitHub.",
        ),
        "updates",
        Updates::ALL.map(|u| (u.key(), u.label(), u == data.options.updates)),
    )
}

/// Où va une recherche, et ce que chacun en reçoit.
fn search(data: &Snapshot) -> [String; 5] {
    let options = data.options;
    let engine = options.engine.label();
    let predictions = if guess::url(options.engine, "", data.french).is_some() {
        format!(
            "{engine} receives a search as you type it. AERO holds back what looks like a web address, an email, a password or a phone number."
        )
    } else {
        format!("{engine} has none to offer, so nothing is sent while you type.")
    };
    [
        setting(
            data,
            (
                "Enter goes to",
                "In the bar, Tab picks another one for a single search. Google AI and ChatGPT open on their own site, for free. An address always opens.",
            ),
            "finder",
            Finder::ALL.map(|f| (f.key(), data.finder(f), f == options.finder)),
        ),
        setting(
            data,
            (
                "Search engine",
                "Used by the address bar and the New tab page.",
            ),
            "engine",
            Engine::ALL.map(|e| (e.label(), e.label(), e == options.engine)),
        ),
        setting(
            data,
            ("Search predictions", &predictions),
            "predict",
            switch(options.predict),
        ),
        account(data),
        chatgpt(data),
    ]
}

/// Le compte qui écrit les réponses d'AERO.
fn account(data: &Snapshot) -> String {
    let name = brain::NAME;
    let act = |action: &str, label: &str| button(data, "", (action, ""), label);
    let google = button(data, "", ("link", "google"), "Continue with Google");
    let (state, control) = match data.desk.mind {
        Mind::Missing => (
            format!(
                "Free with your own {name} account: up to 50 questions a day, no card, 18 and over."
            ),
            google + &act("link", "GitHub or email"),
        ),
        Mind::Linking => (
            format!("{name} is waiting for your agreement in its own tab."),
            act("link", "Show the tab"),
        ),
        Mind::Ready(None) => (format!("Connected to {name}."), act("unlink", "Disconnect")),
        Mind::Ready(Some((left, day))) => (
            format!("Connected to {name}. Questions left today: {left} of {day}."),
            act("unlink", "Disconnect"),
        ),
    };
    let sent = format!(
        "Your question goes to a web search, Parallel or Exa, then to {name} with the results and the page open beside the assistant. Without a page, the company that runs the model may keep your question and learn from it."
    );
    row(
        "AERO’s answers",
        "set-link",
        &format!("{state}</p><p>{sent}"),
        &control,
    )
}

fn chatgpt(data: &Snapshot) -> String {
    let (help, control) = if data.chatgpt {
        (
            "You are signed in. Your question opens there, and ChatGPT waits for one more Enter.",
            Icon::Check.svg(20),
        )
    } else {
        (
            "Your question opens on its site, with your free account or without one. Once you are signed in, ChatGPT waits for one more Enter.",
            button(data, "", ("chatgpt", ""), "Sign in"),
        )
    };
    row("ChatGPT", "set-chatgpt", help, &control)
}

/// Ce qu'AERO retire des pages et refuse d'ouvrir, puis les sites laissés tels quels.
fn protection(data: &Snapshot) -> [String; 4] {
    let options = data.options;
    let mut sites = String::from("<div class=\"sites\">");
    for site in &data.spared {
        let label = data.say("Protect {} again", &[&escape_html(site)]);
        let _ = write!(
            sites,
            "<a class=\"button\" translate=\"no\" role=\"button\" aria-label=\"{label}\" title=\"{label}\" href=\"{}\">{}{}</a>",
            href(&data.key, "protect", site),
            escape_html(site),
            Icon::X.svg(14)
        );
    }
    sites += if data.spared.is_empty() {
        "<p>None</p></div>"
    } else {
        "</div>"
    };
    [
        setting(
            data,
            (
                "Block ads and trackers",
                "Pages carry less, and fewer companies follow you from one site to the next.",
            ),
            "ads",
            switch(options.ads),
        ),
        setting(
            data,
            (
                "Block cookies from other sites",
                "The site you visit keeps its own. The ads and buttons placed on it don’t get theirs.",
            ),
            "cookies",
            switch(options.cookies),
        ),
        setting(
            data,
            (
                "Warn about dangerous sites",
                "AERO compares each address, on this PC, with public lists of sites known to steal passwords or trick people. No list knows them all.",
            ),
            "danger",
            switch(options.danger),
        ),
        row(
            "Sites left alone",
            "",
            "Ads and other sites’ cookies are allowed there. To add one, open it and click the icon before its address.",
            &sites,
        ),
    ]
}

pub fn settings(data: &Snapshot) -> String {
    let options = data.options;
    let section = |name: &str, settings: &[String]| {
        format!(
            "<section><div class=\"head\"><h2>{name}</h2></div><div class=\"options\">{}</div></section>",
            settings.concat()
        )
    };
    let link = |name: &str, help: &str, url: String, label: &str| {
        row(
            name,
            "",
            help,
            &format!("<a class=\"button\" href=\"{url}\">{label}</a>"),
        )
    };
    let folder = data.say(
        "Otherwise, AERO saves to {}.",
        &[&escape_html(&data.folder)],
    );
    let folder = format!("<span translate=\"no\">{folder}</span>");
    let content = [
        section(
            "Performance",
            &[setting(
                data,
                (
                    "Mode",
                    "Cruise is animated, and recent tabs come back at once. Glide is for playing: no animation or transparency, and a tab left for a minute is unloaded, unless it plays sound, shows a game or a drawing, or holds something you typed. It saves the most once AERO has restarted.",
                ),
                "flight",
                Flight::ALL.map(|f| (f.key(), f.label(), f == options.flight)),
            )],
        ),
        section(
            "Appearance",
            &[
                setting(
                    data,
                    ("Language", "“Automatic” follows Windows."),
                    "language",
                    Language::ALL.map(|l| (l.key(), l.label(), l == options.language)),
                ),
                colours(data),
                finish(data),
                setting(
                    data,
                    (
                        "Sidebar",
                        "In immersive mode, it floats over the page when the pointer touches the left edge.",
                    ),
                    "sidebar",
                    SIDEBARS.map(|(m, label)| (m.key(), label, m == data.sidebar)),
                ),
            ],
        ),
        section(
            "Passwords",
            &[link(
                "Your passwords",
                "Import them from Apple Passwords or another browser, look one up, or choose when AERO asks for Windows Hello.",
                Page::Passwords.url(),
                "Open",
            )],
        ),
        section("Protection", &protection(data)),
        section(
            "Start-up and privacy",
            &[
                default_browser(data),
                setting(
                    data,
                    (
                        "Reopen my tabs",
                        "AERO starts where you left off. Pinned tabs always come back.",
                    ),
                    "restore",
                    switch(options.restore),
                ),
                setting(
                    data,
                    (
                        "Keep history",
                        "Otherwise, it is forgotten when AERO closes.",
                    ),
                    "history",
                    switch(options.history),
                ),
                link(
                    "Site data",
                    "Cookies, sign-ins and files that sites keep on this PC.",
                    href(&data.key, "erase-sites", ""),
                    "Erase",
                ),
            ],
        ),
        section("Search", &search(data)),
        section(
            "Downloads",
            &[setting(
                data,
                ("Ask where to save", &folder),
                "ask",
                switch(options.ask),
            )],
        ),
        section("Bring your things", &[sources(data)]),
        section("Updates", &[updates(data), update_policy(data)]),
        section(
            "Welcome",
            &[link(
                "Set up AERO again",
                "Import, colours and modes, one step at a time.",
                Page::Welcome.url(),
                "Start",
            )],
        ),
    ];
    sheet(
        Icon::Settings,
        Page::Settings.title(),
        "Every choice applies straight away.",
        &content.concat(),
    )
}

#[cfg(test)]
mod tests {
    use super::count;

    #[test]
    fn thousands_are_set_apart() {
        let said = [0, 1, 214, 1830, 1_234_567].map(|n| count(n, "page", "pages"));
        assert_eq!(
            said,
            [
                "0 pages",
                "1 page",
                "214 pages",
                "1,830 pages",
                "1,234,567 pages"
            ]
        );
    }
}

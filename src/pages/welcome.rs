//! Accueil du premier lancement : sept étapes devant une même image, la marée (`ui::tide`), que
//! dessine `tide.js`. Toutes les étapes sont dans la page ; le script montre celle de l'adresse.
//! Tout peut être passé, et tout se retrouve ensuite dans les Paramètres.

use std::fmt::Write as _;

use super::actions::{href, live};
use super::manage::button;
use super::{Snapshot, passwords, setup};
use crate::ai::{Mind, brain};
use crate::app::state::{Flight, Progress};
use crate::json::quote;
use crate::navigation::{Page, query_param};
use crate::ui::icons::Icon;
use crate::ui::theme::{self, Ink, Rgba, WorkspaceColor};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Hello,
    Google,
    Import,
    Passwords,
    Look,
    Flight,
    Ready,
}

impl Step {
    pub const ALL: [Step; 7] = [
        Step::Hello,
        Step::Google,
        Step::Import,
        Step::Passwords,
        Step::Look,
        Step::Flight,
        Step::Ready,
    ];

    /// Noms repris par `tide.js` et `welcome.css`.
    fn key(self) -> &'static str {
        match self {
            Step::Hello => "hello",
            Step::Google => "google",
            Step::Import => "import",
            Step::Passwords => "passwords",
            Step::Look => "look",
            Step::Flight => "flight",
            Step::Ready => "ready",
        }
    }

    pub fn from_query(query: &str) -> Self {
        let wanted = query_param(query, "step").unwrap_or_default();
        let known = Step::ALL.into_iter().find(|step| step.key() == wanted);
        known.unwrap_or(Step::Hello)
    }

    fn text(self) -> (&'static str, &'static str) {
        match self {
            Step::Hello => (
                "This is AERO",
                "A fast, calm browser for Windows. Six short steps follow, and all of them can wait.",
            ),
            Step::Google => (
                "Sign in with Google",
                "Once, for your Google sites and for AERO’s answers. You type your password on Google’s own page.",
            ),
            Step::Import => (
                "Import from another browser",
                "Bookmarks and history are copied from this computer. The other browser keeps its own.",
            ),
            Step::Passwords => (
                "Add your passwords",
                "AERO encrypts them for your Windows account. Windows Hello checks that it is you, and each one is filled in only on its own site.",
            ),
            Step::Look => ("Choose a colour", "The window changes as you pick."),
            Step::Flight => (
                "Cruise or Glide",
                "Switch at any time with the glider in the sidebar, or with Ctrl+Shift+G.",
            ),
            Step::Ready => ("AERO is ready", "You can change all of this in Settings."),
        }
    }

    fn link(self, class: &str, label: &str) -> String {
        format!(
            "<a class=\"{class}\" data-step=\"{key}\" href=\"{}?step={key}\">{label}</a>",
            Page::Welcome.url(),
            key = self.key()
        )
    }
}

/// Premier écran : centre du logo en parts de la page, puis sa demi-taille, un plafond en pixels,
/// une part de la hauteur et une part de la largeur. Le script lit les mêmes nombres.
const SEAT: [f32; 5] = [0.68, 0.45, 200.0, 0.255, 0.21];
/// Marge gauche, marge haute, corps du titre et corps du texte : au moins, part de la page (de sa
/// hauteur pour la deuxième, de sa largeur sinon), au plus.
const LEFT: [f32; 3] = [28.0, 0.052, 104.0];
const TOP: [f32; 3] = [24.0, 0.06, 84.0];
const TITLE: [f32; 3] = [36.0, 0.055, 76.0];
const TEXT: [f32; 3] = [15.0, 0.0156, 19.0];
/// Interligne du titre, écart en pixels, interligne du texte.
const LINES: [f32; 3] = [1.12, 10.0, 1.5];
/// Largeur du texte de l'accueil, en corps, et son nombre de lignes ; d'abord sous `NARROW`.
const MEASURE: [(f32, f32); 2] = [(16.0, 3.0), (23.0, 2.0)];
const NARROW: f32 = 640.0;

#[cfg(test)]
fn fit([least, share, most]: [f32; 3], of: f32) -> f32 {
    (share * of).clamp(least, most)
}

/// Le logo du premier écran, dans une page de `w` sur `h` : centre et demi-taille.
#[allow(dead_code)] // lu par l'installateur
pub fn seat(w: f32, h: f32) -> [f32; 3] {
    let [x, y, most, tall, wide] = SEAT;
    [x * w, y * h, most.min(tall * h).min(wide * w)]
}

/// Le titre et la phrase du premier écran : `x`, `y`, largeur, hauteur.
#[cfg(test)]
pub fn heading(w: f32, h: f32) -> [f32; 4] {
    let (title, text) = (fit(TITLE, w), fit(TEXT, w));
    let (wide, lines) = MEASURE[usize::from(w >= NARROW)];
    let tall = LINES[0] * title + LINES[1] + LINES[2] * lines * text;
    [fit(LEFT, w), fit(TOP, h), wide * text, tall]
}

/// Le script de la marée, avec ses passes et le logo.
pub fn script() -> String {
    // Une icône d'AERO est un seul tracé : `<path d="…"/>`.
    let path = |icon: Icon| icon.markup().split('"').nth(1).unwrap_or_default();
    // Seuls les titres de section et les inclusions sont lus par le script.
    let passes = include_str!("../ui/tide/tide.glsl").lines().map(|line| {
        let told = line.starts_with("//#") || line.starts_with("//+");
        let code = if told {
            line
        } else {
            line.split("//").next().unwrap_or_default()
        };
        code.trim()
    });
    let passes: Vec<&str> = passes.filter(|line| !line.is_empty()).collect();
    format!(
        "const TIDE={},MARK=[\"{}\",\"{}\"],SEAT={SEAT:?};{}",
        quote(&passes.join("\n")),
        path(Icon::AeroWing),
        path(Icon::AeroFlap),
        include_str!("../ui/tide/tide.js")
    )
}

/// La couleur telle qu'on l'a choisie : l'encre n'a pas à être lisible comme la teinte de l'interface.
fn chosen(data: &Snapshot) -> Rgba {
    data.options
        .look
        .accent
        .map_or_else(theme::current_tint, theme::rgb)
}

/// Feuille de l'accueil, et ce que le script y lit : l'encre, le grain, le vent, ce qui est repris.
pub fn css(data: &Snapshot) -> String {
    let options = data.options;
    let Ink {
        main,
        spark,
        force,
        flap,
    } = theme::ink(chosen(data));
    let imported = data
        .sources
        .iter()
        .filter(|s| matches!(s.progress, Progress::Done(_)));
    let within = |[least, share, most]: [f32; 3], unit: &str| {
        format!("clamp({least}px,{}{unit},{most}px)", share * 100.0)
    };
    let [line, gap, leading] = LINES;
    let zone = |(wide, lines): (f32, f32)| {
        format!(
            ".hello .say{{width:calc({wide}*var(--text-size));\
             height:calc({line}*var(--headline) + {gap}px + {leading}*{lines}*var(--text-size))}}"
        )
    };
    format!(
        ":root{{--ink:{};--spark:{};--flap:{};--force:{force};--grain:{:.2};--wind:{};--done:{};\
         --left:{};--top:{};--headline:{};--text-size:{};--line:{line};--gap:{gap}px;--leading:{leading}}}\
         {}@media(width<{NARROW}px){{{}}}{}",
        main.css(),
        spark.css(),
        flap.css(),
        f32::from(options.look.grain) / 100.0,
        u8::from(options.flight == Flight::Cruise),
        imported.count() + data.passwords.logins.len(),
        within(LEFT, "vw"),
        within(TOP, "vh"),
        within(TITLE, "vw"),
        within(TEXT, "vw"),
        zone(MEASURE[1]),
        zone(MEASURE[0]),
        include_str!("welcome.css")
    )
}

pub fn page(data: &Snapshot) -> String {
    let accept = format!("Accept in the {} tab", brain::NAME);
    let connected = format!("Your {} account is connected.", brain::NAME);
    let steps = Step::ALL.iter().enumerate().map(|(at, &step)| {
        let (title, text) = match (step, data.desk.mind) {
            (Step::Google, Mind::Linking) => (&*accept, "AERO brings you back here once it is done."),
            (Step::Google, Mind::Ready(_)) => ("AERO can answer you", &*connected),
            (Step::Passwords, _) if data.passwords.open => (
                step.text().0,
                "AERO encrypts them for your Windows account, and fills in each one only on its own site. Set up Windows Hello, and it will also check that it is you.",
            ),
            _ => step.text(),
        };
        let content = match step {
            Step::Hello => String::new(),
            Step::Google => google(data),
            Step::Import => setup::sources(data),
            Step::Passwords => passwords::import(data),
            Step::Look => look(data),
            Step::Flight => flights(data),
            Step::Ready => ready(data),
        };
        let skips = match step {
            Step::Google => !matches!(data.desk.mind, Mind::Ready(_)),
            Step::Import => !(data.sources.iter()).any(|s| matches!(s.progress, Progress::Done(_))),
            Step::Passwords => data.passwords.logins.is_empty(),
            _ => false,
        };
        let next = match Step::ALL.get(at + 1) {
            Some(next) if at == 0 => next.link("button go", "Get started"),
            Some(next) => next.link("button go", if skips { "Skip" } else { "Continue" }),
            None => format!(
                "<a class=\"button go\" data-leave href=\"{}\">Start browsing</a>",
                Page::NewTab.url()
            ),
        };
        let back = match at.checked_sub(1) {
            Some(before) => Step::ALL[before].link("quiet", "Back"),
            None => format!("<a class=\"quiet\" data-leave href=\"{}\">Skip it all</a>", Page::NewTab.url()),
        };
        format!(
            "<section class=\"step {}\"><div class=\"say\"><h1 tabindex=\"-1\">{title}</h1><p>{text}</p></div>\
             <div class=\"body\">{content}</div>\
             <nav aria-label=\"Steps\">{next}{back}<span>{} of {}</span></nav></section>",
            step.key(),
            at + 1,
            Step::ALL.len()
        )
    });
    steps.collect()
}

/// Une connexion, deux usages. Le compte de l'IA naît de celui de Google : autant le dire ici.
fn google(data: &Snapshot) -> String {
    let link = |class: &str, way: &str, label: &str| button(data, class, ("link", way), label);
    let act = |links: String| format!("<div class=\"account\">{links}</div>");
    let name = brain::NAME;
    let account = format!(
        "They come from {name}. Its free account is created with your Google one: up to 50 questions a day, no card, 18 and over."
    );
    let shared = format!(
        "Google gives {name} your name, email address and picture, once you agree. The company that runs the model may keep your questions and learn from them."
    );
    match data.desk.mind {
        Mind::Missing => {
            act(link("primary", "google", "Continue with Google")
                + &link("", "", "GitHub or email"))
                + &keys([
                    ("Google sites", "Gmail, YouTube and Drive open signed in."),
                    ("AERO’s answers", &account),
                    ("What is shared", &shared),
                ])
        }
        Mind::Linking => act(link("", "", "Show the tab")),
        // À quoi ça sert désormais.
        Mind::Ready(_) => keys([
            ("Ctrl+L", "Then Tab, to have AERO answer a search"),
            ("Ctrl+Shift+A", "Asks about the page you are reading"),
        ]),
    }
}

/// Un mot ou une touche, et ce qu'il y a à en savoir.
fn keys<const N: usize>(keys: [(&str, &str); N]) -> String {
    let keys = keys.map(|(key, help)| format!("<dt>{key}</dt><dd>{help}</dd>"));
    format!("<dl class=\"keys\">{}</dl>", keys.concat())
}

/// Les six couleurs d'AERO, chacune en goutte d'encre, puis le reste de l'apparence.
fn look(data: &Snapshot) -> String {
    let accent = data.options.look.accent;
    let current = chosen(data);
    let drop = |Ink {
                    main, spark, force, ..
                }: Ink| {
        let (main, spark) = (main.css(), spark.css());
        format!("<canvas class=\"drop\" data-ink=\"{main} {spark} {force}\"></canvas>")
    };
    let mut out = String::from("<div class=\"inks\" role=\"group\" aria-label=\"Colour\">");
    for color in WorkspaceColor::ALL {
        let base = color.color(false);
        let _ = write!(
            out,
            "<a role=\"button\" href=\"{}\"{}>{}{}</a>",
            href(&data.key, "accent", &format!("{:06X}", base.hex())),
            if current == base {
                " aria-current=\"true\""
            } else {
                ""
            },
            drop(theme::ink(base)),
            color.label()
        );
    }
    let own = WorkspaceColor::ALL
        .iter()
        .all(|c| c.color(false) != current);
    let _ = write!(
        out,
        "<label{}><input type=\"color\" value=\"#{:06x}\" data-do=\"{}\">{}Any</label></div>",
        if own { " aria-current=\"true\"" } else { "" },
        current.hex(),
        live(&data.key, "accent"),
        if own {
            drop(theme::ink(current))
        } else {
            "<canvas class=\"drop\" data-ink=\"\"></canvas>".into()
        }
    );
    let follow = setup::setting(
        data,
        (
            "Follow the space",
            "Each space of the sidebar can have its own colour.",
        ),
        "accent",
        [
            ("space", "Yes", accent.is_none()),
            (&*format!("{:06X}", current.hex()), "No", accent.is_some()),
        ],
    );
    out + &follow + &setup::finish(data)
}

/// Les deux allures. Les chiffres viennent des mesures du README.
fn flights(data: &Snapshot) -> String {
    let choice = |flight: Flight, text: &str, memory: &str| {
        let on = flight == data.options.flight;
        format!(
            "<a class=\"flight\" role=\"radio\" aria-checked=\"{on}\" href=\"{}\"><i></i><strong>{}</strong><p>{text}</p>\
             <span class=\"figure\"><b>{memory}</b> GB<small>with fifteen sites open</small></span></a>",
            href(&data.key, "flight", flight.key()),
            flight.label(),
        )
    };
    format!(
        "<div role=\"radiogroup\" aria-label=\"Mode\">{}{}</div>",
        choice(
            Flight::Cruise,
            "For every day. Everything is animated, and recent tabs come back at once.",
            "1.3",
        ),
        choice(
            Flight::Glide,
            "For playing, or on battery. Nothing moves, and a tab left for a minute gives its memory back.",
            "0.6",
        )
    )
}

/// Dernière étape : le navigateur par défaut, les mises à jour, et l'essentiel en quatre gestes.
fn ready(data: &Snapshot) -> String {
    let keys = keys([
        ("Ctrl+L", "Search, an address, or an open tab"),
        ("Ctrl+D", "Add this page to your favourites"),
        (
            "Ctrl+Shift+S",
            "Show the sidebar in full, compact, or not at all",
        ),
        ("Ctrl+Shift+G", "Glide, before a game for instance"),
    ]);
    format!(
        "{}{}{keys}",
        setup::default_browser(data),
        setup::update_policy(data)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_screen_keeps_its_places() {
        // Page de la fenêtre par défaut.
        let near =
            |got: &[f32], want: &[f32]| got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.1);
        assert!(near(&seat(1088.0, 800.0), &[739.84, 360.0, 200.0]));
        assert!(near(&heading(1088.0, 800.0)[..2], &[56.6, 48.0]));
        for (w, h) in [
            (560.0, 480.0),
            (700.0, 560.0),
            (1088.0, 800.0),
            (1660.0, 1000.0),
            (2288.0, 1380.0),
        ] {
            let ([x, y, half], [left, top, wide, tall]) = (seat(w, h), heading(w, h));
            assert!(x + half < w && y + half < h && y - half > 0.0, "{w}×{h}");
            // L'aile penche : en face du texte, elle commence bien après son bord gauche.
            assert!(left + wide < x - 0.15 * half && top + tall < y, "{w}×{h}");
        }
    }

    #[test]
    fn the_script_carries_every_pass_without_its_comments() {
        let script = script();
        for name in [
            "common", "carry 2", "settle", "wash 2", "mark", "page", "drop",
        ] {
            assert!(script.contains(&format!("//# {name}\\u000a")), "{name}");
        }
        assert!(
            !script.contains("D'où vient la matière")
                && script.contains("SEAT=[0.68, 0.45, 200.0, 0.255, 0.21]")
        );
    }
}

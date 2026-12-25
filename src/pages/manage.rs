//! Pages qui agissent : favoris, historique, téléchargements, paramètres.

use std::fmt::Write as _;

use super::actions::{SIDEBARS, href};
use super::{Snapshot, links, sheet};
use crate::app::dates::{DAY, day_label, unix_now};
use crate::app::state::{Download, Fetch, Flight, VISIBLE_FAVORITES};
use crate::navigation::{Engine, Page, escape_html, host_of, is_web};
use crate::ui::icons::Icon;
use crate::ui::theme::ThemeMode;

/// Lignes d'historique affichées : au-delà, la page deviendrait lente.
const VISIBLE_VISITS: usize = 500;

pub fn favorites(data: &Snapshot, tiles: &mut Vec<String>) -> String {
    sheet(
        Icon::Star,
        Page::Favorites.title(),
        "To add a favourite, open the page and click the star (Ctrl+D), or drop its tab on the \
         favourites in the sidebar.",
        &match &data.favorites[..] {
            [] => super::NO_FAVORITES.to_string(),
            all => {
                let tools = |index, url: &str, title: &str| favorite_tools(data, index, url, title);
                let mut out = links("rows edit", all, tiles, tools);
                if all.len() > VISIBLE_FAVORITES {
                    let _ = write!(
                        out,
                        "<p class=\"note\">The first {VISIBLE_FAVORITES} are shown in the sidebar.</p>"
                    );
                }
                out
            }
        },
    )
}

/// Boutons d'un favori : le ranger, le renommer, changer son adresse, le retirer.
fn favorite_tools(data: &Snapshot, index: usize, url: &str, title: &str) -> String {
    let at = index.to_string();
    let last = index + 1 == data.favorites.len();
    let place = |to: usize| format!("{to} {url}");
    let tools = [
        (
            Icon::ChevronUp,
            "Move up",
            "place",
            index.checked_sub(1).map(place),
        ),
        (
            Icon::ChevronDown,
            "Move down",
            "place",
            (!last).then(|| place(index + 1)),
        ),
        (Icon::Pencil, "Rename", "rename", Some(at.clone())),
        (Icon::Globe, "Change the address of", "address", Some(at)),
        (Icon::X, "Remove", "unstar", Some(url.to_string())),
    ];
    let mut out = String::from("<span class=\"tools\">");
    for (icon, verb, action, value) in tools {
        let icon = icon.svg(16);
        let _ = match value {
            Some(value) => write!(
                out,
                "<a role=\"button\" title=\"{}\" aria-label=\"{verb} {title}\" href=\"{}\">{icon}</a>",
                verb.trim_end_matches(" of"),
                href(&data.key, action, &value)
            ),
            None => write!(out, "<span aria-hidden=\"true\">{icon}</span>"),
        };
    }
    out + "</span>"
}

/// Bouton qui exécute une action.
fn button(data: &Snapshot, class: &str, (action, value): (&str, &str), content: &str) -> String {
    let href = href(&data.key, action, value);
    format!("<a class=\"button {class}\" role=\"button\" href=\"{href}\">{content}</a>")
}

pub fn history(data: &Snapshot, tiles: &mut Vec<String>) -> String {
    let intro = if data.options.history {
        "Pages you visited, kept on this computer only."
    } else {
        "Pages you visited since AERO opened. They are not saved: you can change this in Settings."
    };
    let content = if data.history.is_empty() {
        "<p class=\"empty\">No pages visited yet</p>".to_string()
    } else {
        // Un clic ne suffit pas à tout effacer : la confirmation se déplie.
        let mut out = format!(
            "<details><summary class=\"button\">Clear history</summary>\
             <p>Every page you visited will be forgotten. This can’t be undone.</p>{}</details>",
            button(data, "danger", ("clear", ""), "Clear everything")
        );
        let day = |at: i64| (at + data.offset).div_euclid(DAY);
        let today = day(unix_now());
        let shown = &data.history[..data.history.len().min(VISIBLE_VISITS)];
        let forget = |_, url: &str, title: &str| {
            format!(
                "<a class=\"remove\" role=\"button\" aria-label=\"Remove {title} from history\" href=\"{}\">{}</a>",
                href(&data.key, "forget", url),
                Icon::X.svg(16)
            )
        };
        for visits in shown.chunk_by(|a, b| day(a.at) == day(b.at)) {
            let _ = write!(
                out,
                "<section><div class=\"head\"><h2>{}</h2></div>{}</section>",
                day_label(day(visits[0].at), today),
                links("rows", visits, tiles, forget)
            );
        }
        if data.history.len() > VISIBLE_VISITS {
            let _ = write!(
                out,
                "<p class=\"note\">Only the last {VISIBLE_VISITS} pages are shown. The address bar finds the others too.</p>"
            );
        }
        out
    };
    sheet(Icon::History, Page::History.title(), intro, &content)
}

/// « 12.4 MB ».
fn size(bytes: u64) -> String {
    let (mut value, mut unit) = (bytes as f64, "B");
    for next in ["kB", "MB", "GB", "TB"] {
        if value < 1000.0 {
            break;
        }
        (value, unit) = (value / 1000.0, next);
    }
    if unit == "B" || value >= 100.0 {
        format!("{value:.0} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}

/// « 40 s », « 3 min », « 2 h 5 min ».
fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{} s", seconds.max(1)),
        60..3600 => format!("{} min", seconds.div_ceil(60)),
        _ => format!("{} h {} min", seconds / 3600, seconds / 60 % 60),
    }
}

/// État d'un téléchargement, en une ligne.
fn progress(item: &Download) -> String {
    let amount = match item.total {
        0 => size(item.received),
        total => format!("{} of {}", size(item.received), size(total)),
    };
    match item.state {
        Fetch::Running => {
            let mut text = amount;
            if item.speed > 0 {
                let _ = write!(text, " · {}/s", size(item.speed));
                if item.total > item.received {
                    let left = (item.total - item.received) / item.speed;
                    let _ = write!(text, " · {} left", duration(left));
                }
            }
            text
        }
        Fetch::Paused => format!("Paused · {amount}"),
        Fetch::Done => format!("Finished · {}", size(item.received)),
        Fetch::Stopped => "Cancelled".to_string(),
        Fetch::Failed => "Interrupted".to_string(),
    }
}

pub fn downloads(data: &Snapshot) -> String {
    let mut list = String::new();
    for item in &data.downloads {
        let id = item.id.to_string();
        let act = |action: &str, label: &str| button(data, "", (action, &id), label);
        let buttons = match item.state {
            Fetch::Running => act("pause", "Pause") + &act("cancel", "Cancel"),
            Fetch::Paused => act("resume", "Resume") + &act("cancel", "Cancel"),
            Fetch::Done => act("open", "Open") + &act("show", "Show in folder"),
            Fetch::Stopped | Fetch::Failed => String::new(),
        };
        let name = escape_html(item.name());
        let bar = if !item.active() {
            String::new()
        } else if item.total == 0 {
            format!("<progress aria-label=\"{name}\"></progress>")
        } else {
            format!(
                "<progress aria-label=\"{name}\" max=\"{}\" value=\"{}\"></progress>",
                item.total,
                item.received.min(item.total)
            )
        };
        let drop = if item.active() {
            String::new()
        } else {
            format!(
                "<a class=\"remove\" role=\"button\" aria-label=\"Remove {name} from the list\" href=\"{}\">{}</a>",
                href(&data.key, "drop", &id),
                Icon::X.svg(16)
            )
        };
        let host = if is_web(&item.url) {
            escape_html(host_of(&item.url))
        } else {
            String::new()
        };
        let _ = write!(
            list,
            "<li><div class=\"file\">{}<span class=\"title\">{name}</span><span class=\"host\">{host}</span>\
             <span class=\"state\">{}</span>{bar}<div class=\"actions\">{buttons}</div></div>{drop}</li>",
            Icon::FileText.svg(20),
            progress(item)
        );
    }
    let content = if list.is_empty() {
        "<p class=\"empty\">No downloads</p>".to_string()
    } else {
        let tidy = if data.downloads.iter().any(|d| !d.active()) {
            button(data, "", ("tidy", ""), "Clear list")
        } else {
            String::new()
        };
        format!("{tidy}<ul class=\"files\">{list}</ul>")
    };
    let intro = format!(
        "Files are saved in {}. Removing them from this list doesn’t delete them.",
        escape_html(&data.folder)
    );
    sheet(Icon::Download, Page::Downloads.title(), &intro, &content)
}

/// Réglage à choix unique : `(valeur, nom, choisi)`.
fn setting<'a>(
    data: &Snapshot,
    (name, help): (&str, &str),
    action: &str,
    choices: impl IntoIterator<Item = (&'a str, &'a str, bool)>,
) -> String {
    let mut out = format!(
        "<div class=\"setting\"><div><h3 id=\"{action}\">{name}</h3><p>{help}</p></div>\
         <div class=\"choices\" role=\"group\" aria-labelledby=\"{action}\">"
    );
    for (value, label, on) in choices {
        let current = if on { " aria-current=\"true\"" } else { "" };
        let href = href(&data.key, action, value);
        let _ = write!(out, "<a href=\"{href}\"{current}>{label}</a>");
    }
    out + "</div></div>"
}

pub fn settings(data: &Snapshot) -> String {
    let options = data.options;
    let switch = |on: bool| [("1", "Yes", on), ("0", "No", !on)];
    let section = |name: &str, settings: &[String]| {
        format!(
            "<section><div class=\"head\"><h2>{name}</h2></div><div class=\"options\">{}</div></section>",
            settings.concat()
        )
    };
    let folder = format!("Otherwise, AERO saves to {}.", escape_html(&data.folder));
    let content = [
        section(
            "Performance",
            &[setting(
                data,
                (
                    "Mode",
                    "Cruise is animated, and recent tabs come back at once. Glide is for playing: no animation or transparency, and a tab left for a minute is unloaded, unless it plays sound or holds something you typed. It saves the most once AERO has restarted.",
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
                    ("Theme", "“System” follows the Windows setting."),
                    "theme",
                    ThemeMode::ALL.map(|m| (m.key(), m.label(), m == data.theme)),
                ),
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
            "Start-up and privacy",
            &[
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
            ],
        ),
        section(
            "Search",
            &[setting(
                data,
                (
                    "Search engine",
                    "Used by the address bar and the New tab page.",
                ),
                "engine",
                Engine::ALL.map(|e| (e.label(), e.label(), e == options.engine)),
            )],
        ),
        section(
            "Downloads",
            &[setting(
                data,
                ("Ask where to save", &folder),
                "ask",
                switch(options.ask),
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
    use super::*;

    #[test]
    fn amounts_read_naturally() {
        let texts = [0, 999, 1000, 12_400_000, 345_000_000, 2_100_000_000].map(size);
        assert_eq!(
            texts,
            ["0 B", "999 B", "1.0 kB", "12.4 MB", "345 MB", "2.1 GB"]
        );
        assert_eq!(
            [0, 59, 61, 3600].map(duration),
            ["1 s", "59 s", "2 min", "1 h 0 min"]
        );
        let item = Download {
            id: 1,
            url: String::new(),
            path: "C:\\x\\a.zip".into(),
            received: 20_000_000,
            total: 80_000_000,
            speed: 3_000_000,
            state: Fetch::Running,
        };
        assert_eq!(item.name(), "a.zip");
        assert_eq!(progress(&item), "20.0 MB of 80.0 MB · 3.0 MB/s · 20 s left");
    }

    #[test]
    fn a_hostile_file_name_stays_text() {
        let page = downloads(&Snapshot {
            downloads: vec![Download {
                id: 7,
                url: "javascript:alert(1)".into(),
                path: "C:\\x\\\"><script>a.exe".into(),
                received: 1,
                total: 1,
                speed: 0,
                state: Fetch::Done,
            }],
            key: "k".into(),
            ..Snapshot::default()
        });
        assert!(!page.contains("<script") && !page.contains("javascript:"));
        assert!(page.contains("href=\"?do=open&amp;v=7&amp;key=k\""));
    }
}

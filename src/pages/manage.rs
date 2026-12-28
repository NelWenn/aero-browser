//! Pages qui agissent : favoris, historique, téléchargements, paramètres.

use std::fmt::Write as _;

use super::actions::href;
use super::{Link, Snapshot, links, sheet};
use crate::app::dates::{DAY, day_label, unix_now};
use crate::app::state::{Download, Fetch, GIVEN, VISIBLE_FAVORITES};
use crate::lang::{fill_in, word};
use crate::navigation::{Page, escape_html, host_of, is_web};
use crate::ui::icons::Icon;

/// Lignes d'historique affichées : au-delà, la page deviendrait lente.
const VISIBLE_VISITS: usize = 500;

pub fn favorites(data: &Snapshot, tiles: &mut Vec<String>) -> String {
    sheet(
        Icon::Star,
        Page::Favorites.title(),
        "To add a favourite, open the page and click the star (Ctrl+D), or drop its tab on the \
         favourites in the sidebar.",
        &(match &data.favorites[..] {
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
        } + &folders(data, tiles)),
    )
}

/// Favoris repris d'un autre navigateur, dans leurs dossiers repliés.
fn folders(data: &Snapshot, tiles: &mut Vec<String>) -> String {
    let mut names: Vec<&str> = Vec::new();
    for bookmark in &data.bookmarks {
        if !names.contains(&bookmark.folder.as_str()) {
            names.push(&bookmark.folder);
        }
    }
    let mut out = String::new();
    for name in names {
        let inside = data.bookmarks.iter().filter(|b| b.folder == name);
        let all: Vec<Link> = inside.map(|b| b.link.clone()).collect();
        let remove = |_, url: &str, title: &str| {
            format!(
                "<a class=\"remove\" role=\"button\" translate=\"no\" aria-label=\"{}\" href=\"{}\">{}</a>",
                data.say("Remove {}", &[title]),
                href(&data.key, "unfile", url),
                Icon::X.svg(16)
            )
        };
        let root = name.split(" / ").next().unwrap_or_default();
        let given = GIVEN.into_iter().find(|&given| given == root);
        let shown = given.map_or(root, |given| word(data.french, given));
        let shown = escape_html(&format!("{shown}{}", &name[root.len()..]));
        let name = escape_html(name);
        let _ = write!(
            out,
            "<details class=\"folder\" data-k=\"{name}\"><summary>{}<bdi translate=\"no\">{shown}</bdi><span>{}</span></summary>{}</details>",
            Icon::ChevronRight.svg(16),
            all.len(),
            links("rows", &all, tiles, remove)
        );
    }
    if out.is_empty() {
        return out;
    }
    format!("<section><div class=\"head\"><h2>Folders</h2></div>{out}</section>")
}

/// Boutons d'un favori : le ranger, le renommer, changer son adresse, le retirer.
fn favorite_tools(data: &Snapshot, index: usize, url: &str, title: &str) -> String {
    let at = index.to_string();
    let last = index + 1 == data.favorites.len();
    let place = |to: usize| format!("{to} {url}");
    let tools = [
        (
            Icon::ChevronUp,
            ("Move up", "Move up {}"),
            "place",
            index.checked_sub(1).map(place),
        ),
        (
            Icon::ChevronDown,
            ("Move down", "Move down {}"),
            "place",
            (!last).then(|| place(index + 1)),
        ),
        (
            Icon::Pencil,
            ("Rename", "Rename {}"),
            "rename",
            Some(at.clone()),
        ),
        (
            Icon::Globe,
            ("Change the address", "Change the address of {}"),
            "address",
            Some(at),
        ),
        (
            Icon::X,
            ("Remove", "Remove {}"),
            "unstar",
            Some(url.to_string()),
        ),
    ];
    let mut out = String::from("<span class=\"tools\">");
    for (icon, (tip, told), action, value) in tools {
        let icon = icon.svg(16);
        let _ = match value {
            Some(value) => write!(
                out,
                "<a role=\"button\" translate=\"no\" title=\"{}\" aria-label=\"{}\" href=\"{}\">{icon}</a>",
                data.say(tip, &[]),
                data.say(told, &[title]),
                href(&data.key, action, &value)
            ),
            None => write!(out, "<span aria-hidden=\"true\">{icon}</span>"),
        };
    }
    out + "</span>"
}

/// Bouton qui exécute une action.
pub fn button(
    data: &Snapshot,
    class: &str,
    (action, value): (&str, &str),
    content: &str,
) -> String {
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
            "<details data-k=\"clear\"><summary class=\"button\">Clear history</summary>\
             <p>Every page you visited will be forgotten. This can’t be undone.</p>{}</details>",
            button(data, "danger", ("clear", ""), "Clear everything")
        );
        let day = |at: i64| (at + data.offset).div_euclid(DAY);
        let today = day(unix_now());
        let shown = &data.history[..data.history.len().min(VISIBLE_VISITS)];
        let forget = |_, url: &str, title: &str| {
            format!(
                "<a class=\"remove\" role=\"button\" translate=\"no\" aria-label=\"{}\" href=\"{}\">{}</a>",
                data.say("Remove {} from history", &[title]),
                href(&data.key, "forget", url),
                Icon::X.svg(16)
            )
        };
        for visits in shown.chunk_by(|a, b| day(a.at) == day(b.at)) {
            let _ = write!(
                out,
                "<section><div class=\"head\"><h2 translate=\"no\">{}</h2></div>{}</section>",
                day_label(day(visits[0].at), today, data.french),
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

/// « 12.4 MB », « 12,4 Mo ».
fn size(bytes: u64, french: bool) -> String {
    let (mut value, mut unit) = (bytes as f64, "B");
    for next in ["kB", "MB", "GB", "TB"] {
        if value < 1000.0 {
            break;
        }
        (value, unit) = (value / 1000.0, next);
    }
    let text = if unit == "B" || value >= 100.0 {
        format!("{value:.0} {unit}")
    } else {
        format!("{value:.1} {unit}")
    };
    if french {
        text.replace('.', ",")
            .replace(' ', "\u{A0}")
            .replace('B', "o")
    } else {
        text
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
fn progress(item: &Download, french: bool) -> String {
    let size = |bytes| size(bytes, french);
    let amount = match item.total {
        0 => size(item.received),
        total => fill_in(french, "{} of {}", &[&size(item.received), &size(total)]),
    };
    match item.state {
        Fetch::Running => {
            let mut text = amount;
            if item.speed > 0 {
                let _ = write!(text, " · {}/s", size(item.speed));
                if item.total > item.received {
                    let left = (item.total - item.received) / item.speed;
                    text += " · ";
                    text += &fill_in(french, "{} left", &[&duration(left)]);
                }
            }
            text
        }
        Fetch::Paused => fill_in(french, "Paused · {}", &[&amount]),
        Fetch::Done => fill_in(french, "Finished · {}", &[&size(item.received)]),
        Fetch::Stopped => word(french, "Cancelled").to_string(),
        Fetch::Failed => word(french, "Interrupted").to_string(),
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
            format!("<progress translate=\"no\" aria-label=\"{name}\"></progress>")
        } else {
            format!(
                "<progress translate=\"no\" aria-label=\"{name}\" max=\"{}\" value=\"{}\"></progress>",
                item.total,
                item.received.min(item.total)
            )
        };
        let drop = if item.active() {
            String::new()
        } else {
            format!(
                "<a class=\"remove\" role=\"button\" translate=\"no\" aria-label=\"{}\" href=\"{}\">{}</a>",
                data.say("Remove {} from the list", &[&name]),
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
            "<li><div class=\"file\">{}<span class=\"title\" translate=\"no\">{name}</span><span class=\"host\" translate=\"no\">{host}</span>\
             <span class=\"state\" translate=\"no\">{}</span>{bar}<div class=\"actions\">{buttons}</div></div>{drop}</li>",
            Icon::FileText.svg(20),
            progress(item, data.french)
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
        "<span translate=\"no\">{}</span>",
        data.say(
            "Files are saved in {}. Removing them from this list doesn’t delete them.",
            &[&escape_html(&data.folder)]
        )
    );
    sheet(Icon::Download, Page::Downloads.title(), &intro, &content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_read_naturally() {
        let texts =
            [0, 999, 1000, 12_400_000, 345_000_000, 2_100_000_000].map(|bytes| size(bytes, false));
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
        assert_eq!(
            progress(&item, false),
            "20.0 MB of 80.0 MB · 3.0 MB/s · 20 s left"
        );
        assert_eq!(
            [999, 12_400_000].map(|bytes| size(bytes, true)),
            ["999\u{A0}o", "12,4\u{A0}Mo"]
        );
        assert_eq!(
            progress(&item, true).replace('\u{A0}', " "),
            "20,0 Mo sur 80,0 Mo · 3,0 Mo/s · encore 20 s"
        );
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

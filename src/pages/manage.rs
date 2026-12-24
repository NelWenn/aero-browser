//! Pages qui agissent : favoris, historique, téléchargements, paramètres.

use std::fmt::Write as _;

use super::actions::{SIDEBARS, href};
use super::{Snapshot, links, sheet};
use crate::app::dates::{DAY, day_label, unix_now};
use crate::app::state::{Download, Fetch};
use crate::navigation::{Engine, Page, escape_html, host_of, is_web};
use crate::ui::icons::Icon;
use crate::ui::theme::ThemeMode;

/// Lignes d'historique affichées : au-delà, la page deviendrait lente.
const VISIBLE_VISITS: usize = 500;

pub fn favorites(data: &Snapshot, tiles: &mut Vec<String>) -> String {
    sheet(
        Icon::Star,
        Page::Favorites.title(),
        "Pour ajouter un favori, ouvrez la page puis cliquez sur l’étoile de la barre d’adresse (Ctrl+D).",
        &match &data.favorites[..] {
            [] => super::NO_FAVORITES.to_string(),
            all => links(
                "cards",
                all,
                tiles,
                Some((&data.key, "unstar", "des favoris")),
            ),
        },
    )
}

/// Bouton qui exécute une action.
fn button(data: &Snapshot, class: &str, (action, value): (&str, &str), content: &str) -> String {
    let href = href(&data.key, action, value);
    format!("<a class=\"button {class}\" role=\"button\" href=\"{href}\">{content}</a>")
}

pub fn history(data: &Snapshot, tiles: &mut Vec<String>) -> String {
    let intro = if data.options.history {
        "Pages visitées, gardées sur cet ordinateur seulement."
    } else {
        "Pages visitées depuis l’ouverture d’AERO. Elles ne sont pas enregistrées : ce choix se change dans les paramètres."
    };
    let content = if data.history.is_empty() {
        "<p class=\"empty\">Aucune page visitée pour l’instant</p>".to_string()
    } else {
        // Un clic ne suffit pas à tout effacer : la confirmation se déplie.
        let mut out = format!(
            "<details><summary class=\"button\">Effacer l’historique</summary>\
             <p>Toutes les pages visitées seront oubliées, sans retour possible.</p>{}</details>",
            button(data, "danger", ("clear", ""), "Tout effacer")
        );
        let day = |at: i64| (at + data.offset).div_euclid(DAY);
        let today = day(unix_now());
        let shown = &data.history[..data.history.len().min(VISIBLE_VISITS)];
        let forget = Some((data.key.as_str(), "forget", "de l’historique"));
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
                "<p class=\"note\">Seules les {VISIBLE_VISITS} dernières pages sont affichées. La barre d’adresse retrouve aussi les autres.</p>"
            );
        }
        out
    };
    sheet(Icon::History, Page::History.title(), intro, &content)
}

/// « 12,4 Mo ».
fn size(bytes: u64) -> String {
    let (mut value, mut unit) = (bytes as f64, "o");
    for next in ["Ko", "Mo", "Go", "To"] {
        if value < 1000.0 {
            break;
        }
        (value, unit) = (value / 1000.0, next);
    }
    if unit == "o" || value >= 100.0 {
        format!("{value:.0} {unit}")
    } else {
        format!("{value:.1} {unit}").replace('.', ",")
    }
}

/// « 40 s », « 3 min », « 2 h 05 ».
fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{} s", seconds.max(1)),
        60..3600 => format!("{} min", seconds.div_ceil(60)),
        _ => format!("{} h {:02}", seconds / 3600, seconds / 60 % 60),
    }
}

/// État d'un téléchargement, en une ligne.
fn progress(item: &Download) -> String {
    let amount = match item.total {
        0 => size(item.received),
        total => format!("{} sur {}", size(item.received), size(total)),
    };
    match item.state {
        Fetch::Running => {
            let mut text = amount;
            if item.speed > 0 {
                let _ = write!(text, " · {}/s", size(item.speed));
                if item.total > item.received {
                    let left = (item.total - item.received) / item.speed;
                    let _ = write!(text, " · encore {}", duration(left));
                }
            }
            text
        }
        Fetch::Paused => format!("En pause · {amount}"),
        Fetch::Done => format!("Terminé · {}", size(item.received)),
        Fetch::Stopped => "Annulé".to_string(),
        Fetch::Failed => "Interrompu".to_string(),
    }
}

pub fn downloads(data: &Snapshot) -> String {
    let mut list = String::new();
    for item in &data.downloads {
        let id = item.id.to_string();
        let act = |action: &str, label: &str| button(data, "", (action, &id), label);
        let buttons = match item.state {
            Fetch::Running => act("pause", "Pause") + &act("cancel", "Annuler"),
            Fetch::Paused => act("resume", "Reprendre") + &act("cancel", "Annuler"),
            Fetch::Done => act("open", "Ouvrir") + &act("show", "Afficher dans le dossier"),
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
                "<a class=\"remove\" role=\"button\" aria-label=\"Retirer {name} de la liste\" href=\"{}\">{}</a>",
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
        "<p class=\"empty\">Aucun téléchargement</p>".to_string()
    } else {
        let tidy = if data.downloads.iter().any(|d| !d.active()) {
            button(data, "", ("tidy", ""), "Vider la liste")
        } else {
            String::new()
        };
        format!("{tidy}<ul class=\"files\">{list}</ul>")
    };
    let intro = format!(
        "Les fichiers sont enregistrés dans {}. Les retirer de cette liste ne les supprime pas.",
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
    let switch = |on: bool| [("1", "Oui", on), ("0", "Non", !on)];
    let section = |name: &str, settings: &[String]| {
        format!(
            "<section><div class=\"head\"><h2>{name}</h2></div><div class=\"options\">{}</div></section>",
            settings.concat()
        )
    };
    let folder = format!("Sinon, AERO enregistre dans {}.", escape_html(&data.folder));
    let content = [
        section(
            "Apparence",
            &[
                setting(
                    data,
                    ("Thème", "« Système » suit le réglage de Windows."),
                    "theme",
                    ThemeMode::ALL.map(|m| (m.key(), m.label(), m == data.theme)),
                ),
                setting(
                    data,
                    (
                        "Barre latérale",
                        "Masquée, elle revient quand la souris touche le bord gauche.",
                    ),
                    "sidebar",
                    SIDEBARS.map(|(m, label)| (m.key(), label, m == data.sidebar)),
                ),
            ],
        ),
        section(
            "Démarrage et vie privée",
            &[
                setting(
                    data,
                    (
                        "Rouvrir mes onglets",
                        "Au démarrage, AERO reprend là où vous l’avez laissé. Les onglets épinglés reviennent toujours.",
                    ),
                    "restore",
                    switch(options.restore),
                ),
                setting(
                    data,
                    (
                        "Garder l’historique",
                        "Sinon, il disparaît à la fermeture d’AERO.",
                    ),
                    "history",
                    switch(options.history),
                ),
            ],
        ),
        section(
            "Recherche",
            &[setting(
                data,
                (
                    "Moteur de recherche",
                    "Utilisé par la barre d’adresse et la page Nouvel onglet.",
                ),
                "engine",
                Engine::ALL.map(|e| (e.label(), e.label(), e == options.engine)),
            )],
        ),
        section(
            "Téléchargements",
            &[setting(
                data,
                ("Demander où enregistrer", &folder),
                "ask",
                switch(options.ask),
            )],
        ),
    ];
    sheet(
        Icon::Settings,
        Page::Settings.title(),
        "Chaque choix s’applique tout de suite.",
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
            ["0 o", "999 o", "1,0 Ko", "12,4 Mo", "345 Mo", "2,1 Go"]
        );
        assert_eq!(
            [0, 59, 61, 3600].map(duration),
            ["1 s", "59 s", "2 min", "1 h 00"]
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
            progress(&item),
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

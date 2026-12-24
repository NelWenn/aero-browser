//! Contenu et géométrie des surfaces flottantes (menus, suggestions, question d'une page). Pur :
//! le dessin est dans `ui::popup`, la fenêtre hôte dans `window::popup`.

use super::icons::Icon;
use super::layout::Rect;
use super::theme::{ThemeMode, WorkspaceColor};
use crate::app::state::{Command, Named, PageAct, State, Tab, TabId, Target as PageTarget, Trust};
use crate::app::suggest::Suggestion;
use crate::navigation::{Page, display_parts, engine, is_web, keep_end, search_url};

pub const PAD: f32 = 6.0;
pub const RADIUS: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    None,
    Arrow,
    Check,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub icon: Option<Icon>,
    pub dot: Option<WorkspaceColor>,
    pub label: String,
    pub hint: &'static str,
    pub mark: Mark,
    pub enabled: bool,
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// Place du champ Windows de la barre de commande.
    Field(Icon),
    Brand,
    Section(&'static str),
    Entry(Entry),
    Separator,
    Appearance,
    /// Couleurs d'un groupe ou d'un espace, et celle du moment.
    Colors(Named, WorkspaceColor),
    /// Texte sans action : un titre, puis des lignes.
    Note {
        icon: Icon,
        warn: bool,
        title: String,
        lines: Vec<String>,
    },
    Suggestion(Suggestion),
    Keys,
    Question {
        title: String,
        leave: &'static str,
    },
}

/// Texte d'une question, sur deux lignes.
pub const UNSAVED: [&str; 2] = [
    "Les modifications que vous avez apportées",
    "ne seront peut-être pas enregistrées.",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub width: f32,
    /// Menus contextuels : lignes de 32 px, icônes de 16 px.
    pub compact: bool,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// Nom et complément lus par un lecteur d'écran.
    pub name: String,
    pub help: &'static str,
    pub rect: Rect,
    pub command: Command,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuLayout {
    pub height: f32,
    /// Rectangle de chaque ligne de `Menu::rows`.
    pub rows: Vec<Rect>,
    /// Cibles activables, dans l'ordre du clavier.
    pub targets: Vec<Target>,
}

impl Menu {
    pub fn layout(&self) -> MenuLayout {
        let mut out = MenuLayout::default();
        let mut y = PAD;
        for row in &self.rows {
            let height = match row {
                Row::Field(_) => 48.0,
                Row::Colors(..) => 40.0,
                Row::Note { lines, .. } => 40.0 + 17.0 * lines.len() as f32,
                Row::Brand => 29.0,
                Row::Section(_) => 28.0,
                Row::Entry(_) if self.compact => 32.0,
                Row::Entry(_) => 34.0,
                Row::Separator => 13.0,
                Row::Appearance => 79.0,
                Row::Suggestion(_) => 40.0,
                Row::Keys => 43.0,
                Row::Question { .. } => 154.0,
            };
            let rect = Rect::new(PAD, y, self.width - 2.0 * PAD, height);
            match row {
                Row::Entry(entry) => out.targets.push(Target {
                    name: if entry.mark == Mark::Check {
                        format!("{}, sélectionné", entry.label)
                    } else {
                        entry.label.clone()
                    },
                    help: entry.hint,
                    rect,
                    command: entry.command.clone(),
                    enabled: entry.enabled,
                }),
                Row::Suggestion(s) => {
                    out.targets.push(Target {
                        // Le titre vient de la page : seul le domaine dit où mène la ligne.
                        name: format!("{}, {}", s.title, s.sub),
                        help: s.tag,
                        rect,
                        command: s.command.clone(),
                        enabled: true,
                    });
                }
                Row::Appearance => {
                    out.targets
                        .extend(ThemeMode::ALL.into_iter().zip(segments(rect)).map(
                            |(mode, rect)| Target {
                                name: format!("Apparence : {}", mode.label()),
                                help: "",
                                rect,
                                command: Command::SetTheme(mode),
                                enabled: true,
                            },
                        ))
                }
                Row::Colors(named, current) => {
                    let step = (rect.w - 8.0) / WorkspaceColor::ALL.len() as f32;
                    for (index, color) in WorkspaceColor::ALL.into_iter().enumerate() {
                        let cell = Rect::new(rect.x + 4.0 + index as f32 * step, y, step, height);
                        let chosen = if color == *current {
                            ", sélectionné"
                        } else {
                            ""
                        };
                        out.targets.push(Target {
                            name: format!("Couleur {}{chosen}", color.label()),
                            help: "",
                            rect: cell.centered(30.0),
                            command: Command::Recolor(*named, color),
                            enabled: true,
                        });
                    }
                }
                Row::Question { leave, .. } => {
                    let choices = [("Annuler", false), (*leave, true)];
                    out.targets
                        .extend(choices.into_iter().zip(buttons(rect)).map(
                            |((name, leave), rect)| Target {
                                name: name.to_string(),
                                help: "",
                                rect,
                                command: Command::Answer(leave),
                                enabled: true,
                            },
                        ))
                }
                _ => {}
            }
            out.rows.push(rect);
            y += height;
        }
        out.height = y + PAD;
        out
    }
}

/// Fond du sélecteur segmenté d'une ligne « Apparence ».
pub fn segmented(row: Rect) -> Rect {
    Rect::new(row.x + 10.0, row.y + 37.0, row.w - 20.0, 34.0)
}

fn segments(row: Rect) -> [Rect; 3] {
    let track = segmented(row).inset(3.0, 3.0);
    let width = (track.w - 4.0) / 3.0;
    [0.0, 1.0, 2.0].map(|i| Rect::new(track.x + i * (width + 2.0), track.y, width, track.h))
}

/// Boutons d'une question, alignés à droite : « Annuler » puis l'action.
fn buttons(row: Rect) -> [Rect; 2] {
    [2.0, 1.0].map(|n| {
        let x = row.right() - 16.0 - n * 96.0 - (n - 1.0) * 8.0;
        Rect::new(x, row.bottom() - 16.0 - 34.0, 96.0, 34.0)
    })
}

impl MenuLayout {
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.targets
            .iter()
            .position(|t| t.enabled && t.rect.contains(x, y))
    }

    /// Cible suivante au clavier, en boucle, en sautant les entrées désactivées.
    pub fn step(&self, from: Option<usize>, back: bool) -> Option<usize> {
        let usable: Vec<usize> = self
            .targets
            .iter()
            .enumerate()
            .filter(|(_, t)| t.enabled)
            .map(|(i, _)| i)
            .collect();
        let last = usable.len().checked_sub(1)?;
        let at = from.and_then(|i| usable.iter().position(|&u| u == i));
        Some(match (at, back) {
            (None, false) => usable[0],
            (None, true) => usable[last],
            (Some(i), false) => usable[if i == last { 0 } else { i + 1 }],
            (Some(i), true) => usable[if i == 0 { last } else { i - 1 }],
        })
    }
}

fn entry(icon: Icon, label: &str, hint: &'static str, command: Command) -> Row {
    let row = plain(label, hint, true, command);
    match row {
        Row::Entry(entry) => Row::Entry(Entry {
            icon: Some(icon),
            ..entry
        }),
        row => row,
    }
}

/// Entrée sans icône.
fn plain(label: &str, hint: &'static str, enabled: bool, command: Command) -> Row {
    Row::Entry(Entry {
        icon: None,
        dot: None,
        label: label.to_string(),
        hint,
        mark: Mark::None,
        enabled,
        command,
    })
}

/// Entrée qui ouvre un sous-menu.
fn submenu(icon: Icon, label: &str, enabled: bool, command: Command) -> Row {
    match entry(icon, label, "", command) {
        Row::Entry(entry) => Row::Entry(Entry {
            mark: Mark::Arrow,
            enabled,
            ..entry
        }),
        row => row,
    }
}

pub fn main_menu() -> Menu {
    Menu {
        width: 260.0,
        compact: false,
        rows: vec![
            Row::Brand,
            entry(Icon::Plus, "Nouvel onglet", "Ctrl+T", Command::NewTab),
            entry(
                Icon::Layers,
                "Nouvel espace de travail",
                "",
                Command::NewSpace,
            ),
            Row::Separator,
            entry(
                Icon::Star,
                "Favoris",
                "Ctrl+Shift+O",
                Command::OpenPage(Page::Favorites),
            ),
            entry(
                Icon::History,
                "Historique",
                "Ctrl+H",
                Command::OpenPage(Page::History),
            ),
            entry(
                Icon::Download,
                "Téléchargements",
                "Ctrl+J",
                Command::OpenPage(Page::Downloads),
            ),
            entry(
                Icon::Settings,
                "Paramètres",
                "Ctrl+,",
                Command::OpenPage(Page::Settings),
            ),
            Row::Separator,
            Row::Appearance,
            Row::Separator,
            entry(
                Icon::Info,
                "À propos d’AERO",
                "",
                Command::OpenPage(Page::About),
            ),
            entry(Icon::Power, "Quitter", "Alt+F4", Command::Quit),
        ],
    }
}

pub fn tab_menu(state: &State, id: TabId) -> Menu {
    let tab = state.tab(id);
    let pinned = tab.is_some_and(|t| t.pinned);
    let favorite = tab.is_some_and(|t| state.is_favorite(&t.url));
    let (pin_icon, pin_label) = if pinned {
        (Icon::PinOff, "Désépingler l’onglet")
    } else {
        (Icon::Pin, "Épingler l’onglet")
    };
    let star_label = if favorite {
        "Retirer des favoris"
    } else {
        "Ajouter aux favoris"
    };
    let grouping = submenu(
        Icon::Palette,
        "Ranger dans un groupe",
        true,
        Command::OpenGroupingMenu(id),
    );
    let move_to = submenu(
        Icon::Layers,
        "Déplacer vers l’espace",
        state.spaces.len() > 1,
        Command::OpenMoveMenu(id),
    );
    Menu {
        width: 254.0,
        compact: true,
        rows: vec![
            entry(pin_icon, pin_label, "", Command::TogglePin(id)),
            entry(Icon::Copy, "Dupliquer l’onglet", "", Command::Duplicate(id)),
            entry(Icon::Star, star_label, "", Command::FavoriteTab(id)),
            grouping,
            move_to,
            Row::Separator,
            entry(Icon::X, "Fermer l’onglet", "Ctrl+W", Command::CloseTab(id)),
            entry(
                Icon::CircleX,
                "Fermer les autres onglets",
                "",
                Command::CloseOthers(id),
            ),
            entry(
                Icon::ChevronsRight,
                "Fermer les onglets à droite",
                "",
                Command::CloseRight(id),
            ),
        ],
    }
}

/// Menu de la partie vide de la sidebar.
pub fn list_menu() -> Menu {
    Menu {
        width: 254.0,
        compact: true,
        rows: vec![
            entry(Icon::Plus, "Nouvel onglet", "Ctrl+T", Command::NewTab),
            entry(
                Icon::Layers,
                "Nouvel espace de travail",
                "",
                Command::NewSpace,
            ),
            Row::Separator,
            entry(
                Icon::Star,
                "Gérer les favoris",
                "Ctrl+Shift+O",
                Command::OpenPage(Page::Favorites),
            ),
        ],
    }
}

fn space_rows(
    state: &State,
    command: impl Fn(usize) -> Command,
) -> impl Iterator<Item = (usize, Row)> {
    state.spaces.iter().enumerate().map(move |(index, space)| {
        let current = index == state.current;
        let row = Row::Entry(Entry {
            icon: None,
            dot: Some(space.color),
            label: space.name.clone(),
            hint: "",
            mark: if current { Mark::Check } else { Mark::None },
            enabled: true,
            command: command(index),
        });
        (index, row)
    })
}

pub fn space_menu(state: &State) -> Menu {
    let mut rows = vec![Row::Section("Espaces de travail")];
    rows.extend(space_rows(state, Command::SelectSpace).map(|(_, row)| row));
    rows.push(Row::Separator);
    let shown = Named::Space(state.current);
    rows.push(Row::Colors(shown, state.space().color));
    rows.push(entry(
        Icon::Pencil,
        "Renommer cet espace",
        "",
        Command::AskName(shown),
    ));
    if state.spaces.len() > 1 {
        rows.push(entry(
            Icon::X,
            "Supprimer cet espace",
            "",
            Command::RemoveSpace(state.current),
        ));
    }
    rows.push(Row::Separator);
    rows.push(entry(Icon::Plus, "Nouvel espace", "", Command::NewSpace));
    Menu {
        width: 260.0,
        compact: false,
        rows,
    }
}

pub fn move_menu(state: &State, id: TabId) -> Menu {
    let mut rows = vec![Row::Section("Déplacer vers")];
    let targets = space_rows(state, |index| Command::MoveToSpace(id, index));
    rows.extend(
        targets
            .filter(|(index, _)| *index != state.current)
            .map(|(_, row)| row),
    );
    Menu {
        width: 254.0,
        compact: true,
        rows,
    }
}

/// Menu d'un groupe d'onglets.
pub fn group_menu(state: &State, id: u32) -> Menu {
    let group = state.space().groups.iter().find(|g| g.id == id);
    let named = Named::Group(id);
    let mut rows: Vec<Row> = group
        .map(|g| Row::Colors(named, g.color))
        .into_iter()
        .collect();
    let folded = group.is_some_and(|g| g.collapsed);
    rows.extend([
        entry(
            Icon::Pencil,
            "Renommer le groupe",
            "",
            Command::AskName(named),
        ),
        entry(
            Icon::Plus,
            "Nouvel onglet dans le groupe",
            "",
            Command::OpenInGroup(id),
        ),
        entry(
            if folded {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            if folded { "Déplier" } else { "Replier" },
            "",
            Command::ToggleGroup(id),
        ),
        Row::Separator,
        entry(
            Icon::Layers,
            "Dissoudre le groupe",
            "",
            Command::Ungroup(id),
        ),
        entry(
            Icon::CircleX,
            "Fermer les onglets du groupe",
            "",
            Command::CloseGroup(id),
        ),
    ]);
    Menu {
        width: 254.0,
        compact: true,
        rows,
    }
}

/// Choix du groupe d'un onglet.
pub fn grouping_menu(state: &State, id: TabId) -> Menu {
    let own = state
        .tab(id)
        .filter(|t| !t.pinned)
        .and_then(|t| t.group)
        .filter(|own| state.space().groups.iter().any(|g| g.id == *own));
    let mut rows = vec![Row::Section("Ranger dans")];
    rows.extend(state.space().shown_groups().map(|group| {
        Row::Entry(Entry {
            icon: None,
            dot: Some(group.color),
            label: group.name.clone(),
            hint: "",
            mark: if own == Some(group.id) {
                Mark::Check
            } else {
                Mark::None
            },
            enabled: own != Some(group.id),
            command: Command::SetGroup(id, Some(group.id)),
        })
    }));
    rows.push(entry(
        Icon::Plus,
        "Nouveau groupe",
        "",
        Command::NewGroup(id),
    ));
    if own.is_some() {
        rows.push(entry(
            Icon::X,
            "Retirer du groupe",
            "",
            Command::SetGroup(id, None),
        ));
    }
    Menu {
        width: 254.0,
        compact: true,
        rows,
    }
}

/// Sécurité de la page affichée et actions sur son adresse. `certificate` : autorité qui l'a
/// signé et date de fin ; `paste` : le presse-papiers contient du texte.
pub fn site_menu(tab: &Tab, certificate: Option<(String, String)>, paste: bool) -> Menu {
    let (icon, warn, state, detail) = match tab.trust() {
        Trust::Internal => (
            Icon::Shield,
            false,
            "Page d’AERO",
            "Elle fait partie du navigateur.",
        ),
        Trust::Secure => (
            Icon::Lock,
            false,
            "Connexion sécurisée",
            "Vos échanges avec ce site sont chiffrés.",
        ),
        Trust::Plain => (
            Icon::LockOpen,
            true,
            "Connexion non sécurisée",
            "N’y saisissez ni mot de passe ni carte.",
        ),
        Trust::Refused => (
            Icon::ShieldAlert,
            true,
            "Certificat refusé",
            "L’identité du site n’est pas vérifiée.",
        ),
        Trust::File => (
            Icon::FileText,
            false,
            "Fichier de cet ordinateur",
            "Il ne vient pas du web.",
        ),
        Trust::Unknown => (
            Icon::Globe,
            false,
            "Sécurité inconnue",
            "Le site n’a pas encore répondu.",
        ),
    };
    let mut lines = vec![state.to_string(), detail.to_string()];
    if let Some((issuer, end)) = certificate.filter(|_| tab.trust() == Trust::Secure) {
        lines.push(format!("Certificat : {issuer}"));
        lines.push(format!("Valable jusqu’au {end}"));
    }
    Menu {
        width: 300.0,
        compact: true,
        rows: vec![
            Row::Note {
                icon,
                warn,
                title: keep_end(&display_parts(tab.shown_url()).0, 34),
                lines,
            },
            Row::Separator,
            entry(
                Icon::Copy,
                "Copier l’adresse",
                "Ctrl+Shift+C",
                Command::CopyAddress,
            ),
            plain("Coller et aller", "", paste, Command::PasteAndGo),
            entry(
                Icon::Pencil,
                "Modifier l’adresse",
                "Ctrl+L",
                Command::FocusAddress,
            ),
        ],
    }
}

/// Menu du clic droit dans une page.
pub fn page_menu(state: &State, target: &PageTarget) -> Menu {
    let act = |label: &str, hint: &'static str, on: bool, act: PageAct| {
        plain(label, hint, on, Command::Page(act))
    };
    let mut blocks: Vec<Vec<Row>> = Vec::new();
    if target.editable && !target.misspelled.is_empty() {
        let fix = |word: &String| act(word, "", true, PageAct::Correct(word.clone()));
        let mut rows: Vec<Row> = target.corrections.iter().take(4).map(fix).collect();
        let learn = PageAct::Learn(target.misspelled.clone());
        rows.push(act("Ajouter au dictionnaire", "", true, learn));
        blocks.push(rows);
    }
    if is_web(&target.link) {
        blocks.push(vec![
            entry(
                Icon::Plus,
                "Ouvrir dans un nouvel onglet",
                "",
                Command::OpenLink(target.link.clone()),
            ),
            entry(
                Icon::Copy,
                "Copier l’adresse du lien",
                "",
                Command::CopyText(target.link.clone()),
            ),
            entry(
                Icon::Download,
                "Enregistrer la cible du lien",
                "",
                Command::Page(PageAct::Save(target.link.clone())),
            ),
        ]);
    }
    if is_web(&target.image) {
        blocks.push(vec![
            entry(
                Icon::Plus,
                "Ouvrir l’image dans un onglet",
                "",
                Command::OpenLink(target.image.clone()),
            ),
            entry(
                Icon::Copy,
                "Copier l’adresse de l’image",
                "",
                Command::CopyText(target.image.clone()),
            ),
            entry(
                Icon::Download,
                "Enregistrer l’image",
                "",
                Command::Page(PageAct::Save(target.image.clone())),
            ),
        ]);
    }
    let selected = target
        .selection
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let search = (!selected.is_empty()).then(|| {
        let mut short: String = selected.chars().take(18).collect();
        if short.len() < selected.len() {
            short.push('…');
        }
        entry(
            Icon::Search,
            &format!("Chercher « {short} » sur {}", engine().label()),
            "",
            Command::OpenInNewTab(search_url(&selected)),
        )
    });
    if target.editable {
        let [undo, redo, cut, copy, paste, all] = target.can;
        blocks.push(vec![
            act("Annuler", "Ctrl+Z", undo, PageAct::Undo),
            act("Rétablir", "Ctrl+Y", redo, PageAct::Redo),
        ]);
        blocks.push(vec![
            act("Couper", "Ctrl+X", cut, PageAct::Cut),
            act("Copier", "Ctrl+C", copy, PageAct::Copy),
            act("Coller", "Ctrl+V", paste, PageAct::Paste),
            act(
                "Coller sans la mise en forme",
                "",
                paste,
                PageAct::PastePlain,
            ),
            act("Tout sélectionner", "Ctrl+A", all, PageAct::SelectAll),
        ]);
        blocks.extend(search.map(|row| vec![row]));
    } else if let Some(search) = search {
        let copy = entry(Icon::Copy, "Copier", "Ctrl+C", Command::Page(PageAct::Copy));
        blocks.push(vec![copy, search]);
    }
    if blocks.is_empty() {
        let tab = state.active();
        let nav = |icon, label, hint, on: bool, command| match entry(icon, label, hint, command) {
            Row::Entry(entry) => Row::Entry(Entry {
                enabled: on,
                ..entry
            }),
            row => row,
        };
        blocks.push(vec![
            nav(
                Icon::ArrowLeft,
                "Page précédente",
                "Alt+←",
                tab.is_some_and(|t| t.can_back),
                Command::Back,
            ),
            nav(
                Icon::ArrowRight,
                "Page suivante",
                "Alt+→",
                tab.is_some_and(|t| t.can_forward),
                Command::Forward,
            ),
            entry(
                Icon::RotateCw,
                "Actualiser",
                "F5",
                Command::Reload { hard: false },
            ),
        ]);
        blocks.push(vec![
            entry(
                Icon::Copy,
                "Copier l’adresse",
                "Ctrl+Shift+C",
                Command::CopyAddress,
            ),
            act("Tout sélectionner", "Ctrl+A", true, PageAct::SelectAll),
            act("Imprimer…", "Ctrl+P", true, PageAct::Print),
        ]);
    }
    let mut rows = Vec::new();
    for block in blocks {
        if !rows.is_empty() {
            rows.push(Row::Separator);
        }
        rows.extend(block);
    }
    Menu {
        width: 300.0,
        compact: true,
        rows,
    }
}

/// Question d'une page qui retient des modifications. `site` est vide s'il est inconnu.
pub fn question(site: &str, reload: bool) -> Menu {
    let leave = if reload { "Actualiser" } else { "Quitter" };
    let site = if site.is_empty() { "cette page" } else { site };
    Menu {
        width: 384.0,
        compact: false,
        rows: vec![Row::Question {
            title: format!("{leave} {site} ?"),
            leave,
        }],
    }
}

/// Champ de saisie dans sa ligne `row`. Le contrôle `EDIT` a exactement cette taille.
pub fn field(row: Rect) -> Rect {
    Rect::new(row.x + 44.0, row.y + 12.0, row.w - 44.0 - 14.0, 24.0)
}

/// Même champ dans une barre de commande dont `bar` donne le coin et la largeur.
pub fn field_in(bar: Rect) -> Rect {
    let row = Rect::new(PAD, PAD, bar.w - 2.0 * PAD, 0.0);
    let field = field(row);
    Rect {
        x: bar.x + field.x,
        y: bar.y + field.y,
        ..field
    }
}

/// Barre de commande qui demande un nom.
pub fn naming_bar(named: Named, width: f32) -> Menu {
    let label = match named {
        Named::Group(_) => "Nom du groupe",
        Named::Space(_) => "Nom de l’espace",
    };
    Menu {
        width,
        compact: false,
        rows: vec![Row::Field(Icon::Pencil), Row::Section(label)],
    }
}

/// Barre de commande : la saisie, puis les suggestions s'il y en a.
pub fn command_bar(list: Vec<Suggestion>, width: f32) -> Menu {
    let mut rows = vec![Row::Field(Icon::Search)];
    let keys = !list.is_empty();
    let mut section = "";
    for suggestion in list {
        if suggestion.section != section {
            section = suggestion.section;
            rows.push(Row::Section(section));
        }
        rows.push(Row::Suggestion(suggestion));
    }
    if keys {
        rows.push(Row::Keys);
    }
    Menu {
        width,
        compact: false,
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::WARM_TABS;

    #[test]
    fn main_menu_matches_the_mockup_and_loops_with_the_keyboard() {
        let layout = main_menu().layout();
        assert!(
            (layout.height - 431.0).abs() <= 2.0,
            "431 px sur la maquette, {}",
            layout.height
        );
        assert_eq!(layout.targets.len(), 6 + 3 + 2);
        assert_eq!(layout.step(None, false), Some(0));
        assert_eq!(layout.step(Some(0), true), Some(10));
        assert_eq!(layout.step(Some(10), false), Some(0));
        for (i, target) in layout.targets.iter().enumerate() {
            let (x, y) = target.rect.center();
            assert_eq!(layout.hit(x, y), Some(i));
        }
    }

    #[test]
    fn a_question_offers_to_stay_then_to_leave_inside_its_panel() {
        let menu = question("exemple.fr", false);
        let layout = menu.layout();
        let answers = layout.targets.iter().map(|t| t.command.clone());
        assert!(answers.eq([Command::Answer(false), Command::Answer(true)]));
        let [stay, leave] = [layout.targets[0].rect, layout.targets[1].rect];
        assert!(stay.x > 0.0 && stay.right() < leave.x);
        assert!(leave.right() < menu.width && leave.bottom() < layout.height);
    }

    #[test]
    fn moving_a_tab_needs_a_second_space() {
        let mut state = State::new(WARM_TABS);
        state.seed_demo();
        let id = state.space().tabs[2].id;
        let layout = tab_menu(&state, id).layout();
        assert!(!layout.targets[4].enabled);
        assert_eq!(layout.step(Some(3), false), Some(5));
    }
}

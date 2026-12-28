//! Contenu et géométrie des surfaces flottantes (menus, suggestions, question d'une page). Pur :
//! le dessin est dans `ui::popup`, la fenêtre hôte dans `window::popup`.

use super::icons::Icon;
use super::layout::Rect;
use super::theme::{ThemeMode, WorkspaceColor};
use crate::ai::{Finder, finders};
use crate::app::state::{Command, Named, PageAct, State, Tab, TabId, Target as PageTarget, Trust};
use crate::app::suggest::{Kind, Suggestion, says};
use crate::lang::{fill, tr};
use crate::navigation::{Page, display_parts, engine, host_of, is_web, keep_end, search_url};
use crate::vault::{Act, DRAFT};

pub const PAD: f32 = 6.0;
pub const RADIUS: f32 = 14.0;
/// La barre de commande a la forme du champ de la page Nouvel onglet, dont elle sort : hauteur de sa
/// ligne de saisie (`Row::Field`), rayon, et marge de ce qui suit.
pub const FIELD_ROW: f32 = 56.0;
pub const BAR_RADIUS: f32 = FIELD_ROW / 2.0;
const BAR_PAD: f32 = 8.0;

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
    /// À qui peut aller la recherche, et à qui elle ira.
    Finders(Finder),
    Suggestion(Suggestion),
    Question {
        title: String,
        leave: &'static str,
    },
}

/// Texte d'une question, sur deux lignes.
pub const UNSAVED: [&str; 2] = ["The changes you made on this page", "may not be saved."];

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
    /// Son texte sans action, puis le nom de ses lignes.
    pub fn summary(&self) -> String {
        let mut words = Vec::new();
        for row in &self.rows {
            match row {
                Row::Note { title, lines, .. } => {
                    words.push(title.clone());
                    words.extend(lines.iter().cloned());
                }
                Row::Entry(entry) => words.push(entry.label.clone()),
                _ => {}
            }
        }
        words.join(", ")
    }

    pub fn is_bar(&self) -> bool {
        matches!(self.rows.first(), Some(Row::Field(_)))
    }

    pub fn layout(&self) -> MenuLayout {
        let mut out = MenuLayout::default();
        let bar = self.is_bar();
        let pad = if bar { BAR_PAD } else { PAD };
        let mut y = if bar { 0.0 } else { PAD };
        for row in &self.rows {
            let height = match row {
                Row::Field(_) => FIELD_ROW,
                Row::Colors(..) => 40.0,
                Row::Note { lines, .. } => 40.0 + 17.0 * lines.len() as f32,
                Row::Brand => 29.0,
                Row::Section(_) => 28.0,
                Row::Entry(_) if self.compact => 32.0,
                Row::Entry(_) => 34.0,
                Row::Separator => 8.0,
                Row::Appearance => 79.0,
                Row::Finders(..) => 44.0,
                Row::Suggestion(_) => 40.0,
                Row::Question { .. } => 154.0,
            };
            let rect = match row {
                Row::Field(_) => Rect::new(0.0, y, self.width, height),
                _ => Rect::new(pad, y, self.width - 2.0 * pad, height),
            };
            match row {
                Row::Entry(entry) => out.targets.push(Target {
                    name: if entry.mark == Mark::Check {
                        format!("{}{}", entry.label, tr(", selected"))
                    } else {
                        entry.label.clone()
                    },
                    help: entry.hint,
                    rect,
                    command: entry.command.clone(),
                    enabled: entry.enabled,
                }),
                Row::Finders(chosen) => {
                    for (index, &finder) in finders().iter().enumerate() {
                        let mark = if finder == *chosen {
                            tr(", selected")
                        } else {
                            ""
                        };
                        out.targets.push(Target {
                            name: says(finder) + mark,
                            help: "",
                            rect: finder_segment(rect, index),
                            command: Command::SearchWith(finder),
                            enabled: true,
                        });
                    }
                }
                Row::Suggestion(s) => {
                    // Le titre vient de la page : seul le domaine dit où mène la ligne.
                    let words = [&s.title, &s.sub, &s.tag].map(String::as_str);
                    let words: Vec<_> = words.into_iter().filter(|w| !w.is_empty()).collect();
                    out.targets.push(Target {
                        name: words.join(", "),
                        help: "",
                        rect,
                        command: s.command.clone(),
                        enabled: true,
                    });
                }
                Row::Appearance => {
                    out.targets
                        .extend(ThemeMode::ALL.into_iter().zip(segments(rect)).map(
                            |(mode, rect)| Target {
                                name: fill("Appearance: {}", &[tr(mode.label())]),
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
                            tr(", selected")
                        } else {
                            ""
                        };
                        out.targets.push(Target {
                            name: fill("Colour: {}", &[tr(color.label())]) + chosen,
                            help: "",
                            rect: cell.centered(30.0),
                            command: Command::Recolor(*named, color),
                            enabled: true,
                        });
                    }
                }
                Row::Question { leave, .. } => {
                    let choices = [(tr("Cancel"), false), (*leave, true)];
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
        out.height = y + pad;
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

/// Fond du sélecteur de destination.
pub fn finder_track(row: Rect) -> Rect {
    let wide = (finders().len() as f32 * 106.0 + 4.0).min(row.w - 16.0);
    Rect::new(row.x + 6.0, row.y + 2.0, wide, 32.0)
}

fn finder_segment(row: Rect, index: usize) -> Rect {
    let track = finder_track(row).inset(3.0, 3.0);
    let step = (track.w + 2.0) / finders().len() as f32;
    Rect::new(track.x + index as f32 * step, track.y, step - 2.0, track.h)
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

    /// `line`, si c'est encore une ligne ici, et non une destination.
    pub fn same_rank(&self, line: usize) -> Option<usize> {
        let lines = self.step(None, false)?..self.targets.len();
        lines.contains(&line).then_some(line)
    }

    /// Cible suivante au clavier, en boucle, en sautant les entrées désactivées. Les flèches vont d'une
    /// suggestion à l'autre : la destination se change avec Tab.
    pub fn step(&self, from: Option<usize>, back: bool) -> Option<usize> {
        let usable: Vec<usize> = self
            .targets
            .iter()
            .enumerate()
            .filter(|(_, t)| t.enabled && !matches!(t.command, Command::SearchWith(_)))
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

fn entry(icon: Icon, label: &'static str, hint: &'static str, command: Command) -> Row {
    with_icon(icon, plain(label, hint, true, command))
}

fn with_icon(icon: Icon, row: Row) -> Row {
    match row {
        Row::Entry(entry) => Row::Entry(Entry {
            icon: Some(icon),
            ..entry
        }),
        row => row,
    }
}

/// Entrée sans icône.
fn plain(label: &'static str, hint: &'static str, enabled: bool, command: Command) -> Row {
    said(tr(label).into(), tr(hint), enabled, command)
}

/// Entrée sans icône dont le texte est donné tel quel : le nom d'un compte, un mot corrigé.
fn said(label: String, hint: &'static str, enabled: bool, command: Command) -> Row {
    Row::Entry(Entry {
        icon: None,
        dot: None,
        label,
        hint,
        mark: Mark::None,
        enabled,
        command,
    })
}

/// Entrée qui ouvre un sous-menu.
fn submenu(icon: Icon, label: &'static str, enabled: bool, command: Command) -> Row {
    match entry(icon, label, "", command) {
        Row::Entry(entry) => Row::Entry(Entry {
            mark: Mark::Arrow,
            enabled,
            ..entry
        }),
        row => row,
    }
}

pub fn main_menu(private: bool) -> Menu {
    if private {
        return Menu {
            width: 260.0,
            compact: false,
            rows: vec![
                Row::Brand,
                entry(Icon::Plus, "New tab", "Ctrl+T", Command::NewTab),
                entry(
                    Icon::Download,
                    "Downloads",
                    "Ctrl+J",
                    Command::OpenPage(Page::Downloads),
                ),
                Row::Separator,
                entry(Icon::Info, "About AERO", "", Command::OpenPage(Page::About)),
                entry(Icon::Power, "Close this window", "Alt+F4", Command::Quit),
            ],
        };
    }
    Menu {
        width: 260.0,
        compact: false,
        rows: vec![
            Row::Brand,
            entry(Icon::Plus, "New tab", "Ctrl+T", Command::NewTab),
            entry(Icon::Layers, "New space", "", Command::NewSpace),
            entry(
                Icon::HatGlasses,
                "Private window",
                "Ctrl+Shift+N",
                Command::OpenPrivate,
            ),
            Row::Separator,
            entry(
                Icon::Star,
                "Favourites",
                "Ctrl+Shift+O",
                Command::OpenPage(Page::Favorites),
            ),
            entry(
                Icon::History,
                "History",
                "Ctrl+H",
                Command::OpenPage(Page::History),
            ),
            entry(
                Icon::Download,
                "Downloads",
                "Ctrl+J",
                Command::OpenPage(Page::Downloads),
            ),
            entry(
                Icon::Settings,
                "Settings",
                "Ctrl+,",
                Command::OpenPage(Page::Settings),
            ),
            Row::Separator,
            Row::Appearance,
            Row::Separator,
            entry(Icon::Info, "About AERO", "", Command::OpenPage(Page::About)),
            entry(Icon::Power, "Quit", "Alt+F4", Command::Quit),
        ],
    }
}

pub fn tab_menu(state: &State, id: TabId) -> Menu {
    let tab = state.tab(id);
    let pinned = tab.is_some_and(|t| t.pinned);
    let favorite = state.space().kept(id).is_some();
    let (pin_icon, pin_label) = if pinned {
        (Icon::PinOff, "Unpin tab")
    } else {
        (Icon::Pin, "Pin tab")
    };
    let star_label = if favorite {
        "Remove from favourites"
    } else {
        "Add to favourites"
    };
    let grouping = submenu(
        Icon::Palette,
        "Add to group",
        true,
        Command::OpenGroupingMenu(id),
    );
    let move_to = submenu(
        Icon::Layers,
        "Move to space",
        state.spaces.len() > 1,
        Command::OpenMoveMenu(id),
    );
    Menu {
        width: 254.0,
        compact: true,
        rows: vec![
            entry(pin_icon, pin_label, "", Command::TogglePin(id)),
            entry(Icon::Copy, "Duplicate tab", "", Command::Duplicate(id)),
            entry(Icon::Star, star_label, "", Command::FavoriteTab(id)),
            grouping,
            move_to,
            Row::Separator,
            entry(Icon::X, "Close tab", "Ctrl+W", Command::CloseTab(id)),
            entry(
                Icon::CircleX,
                "Close other tabs",
                "",
                Command::CloseOthers(id),
            ),
            entry(
                Icon::ChevronsRight,
                "Close tabs to the right",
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
            entry(Icon::Plus, "New tab", "Ctrl+T", Command::NewTab),
            entry(Icon::Layers, "New space", "", Command::NewSpace),
            Row::Separator,
            entry(
                Icon::Star,
                "Manage favourites",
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
    let mut rows = vec![Row::Section(tr("Spaces"))];
    rows.extend(space_rows(state, Command::SelectSpace).map(|(_, row)| row));
    rows.push(Row::Separator);
    let shown = Named::Space(state.current);
    rows.push(Row::Colors(shown, state.space().color));
    rows.push(entry(
        Icon::Pencil,
        "Rename this space",
        "",
        Command::AskName(shown),
    ));
    if state.spaces.len() > 1 {
        rows.push(entry(
            Icon::X,
            "Delete this space",
            "",
            Command::RemoveSpace(state.current),
        ));
    }
    rows.push(Row::Separator);
    rows.push(entry(Icon::Plus, "New space", "", Command::NewSpace));
    Menu {
        width: 260.0,
        compact: false,
        rows,
    }
}

pub fn move_menu(state: &State, id: TabId) -> Menu {
    spaces_menu(state, |index| Command::MoveToSpace(id, index))
}

pub fn send_menu(state: &State, index: usize) -> Option<Menu> {
    let url = &state.space().favorites.get(index)?.url;
    Some(spaces_menu(state, |space| {
        Command::SendFavorite(url.clone(), space)
    }))
}

/// Les autres espaces, au choix.
fn spaces_menu(state: &State, command: impl Fn(usize) -> Command) -> Menu {
    let mut rows = vec![Row::Section(tr("Move to"))];
    let targets = space_rows(state, command);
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

/// Menu d'un favori. Rien s'il vient d'être retiré.
pub fn favorite_menu(state: &State, index: usize) -> Option<Menu> {
    let favorites = &state.space().favorites;
    let favorite = favorites.get(index)?;
    let url = &favorite.url;
    let only_if = |enabled: bool, row| match row {
        Row::Entry(entry) => Row::Entry(Entry { enabled, ..entry }),
        row => row,
    };
    let shift = |icon, label, to: Option<usize>| {
        let command = Command::MoveFavorite(url.clone(), to.unwrap_or(index));
        only_if(to.is_some(), entry(icon, label, "", command))
    };
    let mut rows = Vec::new();
    if let Some(tab) = favorite.tab.and_then(|id| state.tab(id)) {
        let home = entry(
            Icon::House,
            "Back to its first page",
            "",
            Command::ResetFavorite(index),
        );
        rows.extend([
            only_if(tab.url != *url, home),
            entry(
                Icon::X,
                "Close its page",
                "Ctrl+W",
                Command::CloseTab(tab.id),
            ),
            Row::Separator,
        ]);
    }
    let next = Some(index + 1).filter(|&to| to < favorites.len());
    let ask = |named| Command::AskName(named);
    rows.extend([
        entry(
            Icon::Plus,
            "Open in new tab",
            "Ctrl+Click",
            Command::OpenInNewTab(url.clone()),
        ),
        entry(
            Icon::Copy,
            "Copy address",
            "",
            Command::CopyText(url.clone()),
        ),
        Row::Separator,
        entry(Icon::Pencil, "Rename", "", ask(Named::Favorite(index))),
        entry(
            Icon::Globe,
            "Change address",
            "",
            ask(Named::Address(index)),
        ),
        shift(Icon::ArrowLeft, "Move back", index.checked_sub(1)),
        shift(Icon::ArrowRight, "Move forward", next),
        submenu(
            Icon::Layers,
            "Move to space",
            state.spaces.len() > 1,
            Command::OpenSendMenu(index),
        ),
        Row::Separator,
        entry(
            Icon::Star,
            "Manage favourites",
            "Ctrl+Shift+O",
            Command::OpenPage(Page::Favorites),
        ),
        entry(
            Icon::X,
            "Remove from favourites",
            "Del",
            Command::RemoveFavorite(url.clone()),
        ),
    ]);
    Some(Menu {
        width: 254.0,
        compact: true,
        rows,
    })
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
        entry(Icon::Pencil, "Rename group", "", Command::AskName(named)),
        entry(Icon::Plus, "New tab in group", "", Command::OpenInGroup(id)),
        entry(
            if folded {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            if folded { "Expand" } else { "Collapse" },
            "",
            Command::ToggleGroup(id),
        ),
        Row::Separator,
        entry(Icon::Layers, "Ungroup tabs", "", Command::Ungroup(id)),
        entry(
            Icon::CircleX,
            "Close tabs in group",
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
    let mut rows = vec![Row::Section(tr("Add to"))];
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
    rows.push(entry(Icon::Plus, "New group", "", Command::NewGroup(id)));
    if own.is_some() {
        rows.push(entry(
            Icon::X,
            "Remove from group",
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
/// signé et date de fin ; `paste` : le presse-papiers contient du texte. `guard` : le site est
/// protégé, et ce que le bloqueur, s'il est allumé, a retiré de la page.
pub fn site_menu(
    tab: &Tab,
    certificate: Option<(String, String)>,
    paste: bool,
    guard: Option<(bool, Option<u32>)>,
) -> Menu {
    let (icon, warn, state, detail) = match tab.trust() {
        Trust::Internal => (
            Icon::Shield,
            false,
            "AERO page",
            "It is part of the browser.",
        ),
        Trust::Secure => (
            Icon::Lock,
            false,
            "Secure connection",
            "What you send and receive is encrypted.",
        ),
        Trust::Plain => (
            Icon::LockOpen,
            true,
            "Connection not secure",
            "Don’t enter passwords or card numbers.",
        ),
        Trust::Refused => (
            Icon::ShieldAlert,
            true,
            "Certificate refused",
            "The site’s identity is not verified.",
        ),
        Trust::File => (
            Icon::FileText,
            false,
            "File on this computer",
            "It doesn’t come from the web.",
        ),
        Trust::Unknown => (
            Icon::Globe,
            false,
            "Security unknown",
            "The site hasn’t answered yet.",
        ),
    };
    let mut lines = vec![tr(state).to_string(), tr(detail).to_string()];
    if let Some((issuer, end)) = certificate.filter(|_| tab.trust() == Trust::Secure) {
        lines.push(fill("Certificate: {}", &[&issuer]));
        lines.push(fill("Valid until {}", &[&end]));
    }
    let mut rows = vec![
        Row::Note {
            icon,
            warn,
            title: keep_end(&display_parts(tab.shown_url()).0, 34),
            lines,
        },
        Row::Separator,
    ];
    if let Some((on, stopped)) = guard.filter(|_| is_web(tab.shown_url())) {
        let label = match (on, stopped) {
            (false, None) => tr("Other sites’ cookies allowed here").into(),
            (_, None) => tr("Other sites’ cookies blocked").into(),
            (false, _) => tr("Ads and trackers allowed here").into(),
            (_, Some(0)) => tr("Ads and trackers blocked").into(),
            (_, Some(1)) => tr("1 ad or tracker blocked").into(),
            (_, Some(n)) => fill("{} ads and trackers blocked", &[&n.to_string()]),
        };
        let site = host_of(tab.shown_url()).to_string();
        let row = with_icon(
            Icon::Shield,
            said(label, "", true, Command::Protect(site, !on)),
        );
        rows.push(match row {
            Row::Entry(entry) if on => Row::Entry(Entry {
                mark: Mark::Check,
                ..entry
            }),
            row => row,
        });
        rows.push(Row::Separator);
    }
    rows.extend([
        entry(
            Icon::Copy,
            "Copy address",
            "Ctrl+Shift+C",
            Command::CopyAddress,
        ),
        plain("Paste and go", "", paste, Command::PasteAndGo),
        entry(
            Icon::Pencil,
            "Edit address",
            "Ctrl+L",
            Command::FocusAddress,
        ),
    ]);
    Menu {
        width: 300.0,
        compact: true,
        rows,
    }
}

/// Confirme l'oubli de tout ce que les sites gardent.
pub fn erase_menu() -> Menu {
    let lines = [
        "Every site signs you out and forgets your choices.",
        "Your history, favourites and passwords stay in AERO.",
        "This can’t be undone.",
    ];
    Menu {
        width: 300.0,
        compact: true,
        rows: vec![
            Row::Note {
                icon: Icon::ShieldAlert,
                warn: true,
                title: tr("Erase site data?").into(),
                lines: lines.map(|line| tr(line).to_string()).into(),
            },
            Row::Separator,
            entry(Icon::X, "Erase", "", Command::EraseSites),
        ],
    }
}

/// Nom affiché d'un compte : certains sites n'en demandent pas.
fn user_label(user: &str) -> String {
    match user {
        "" => tr("No user name").into(),
        DRAFT => tr(DRAFT).into(),
        user => keep_end(user, 34),
    }
}

/// Texte d'un compte en tête d'un menu. `site` vient de l'adresse connue du moteur.
fn login_note(title: String, lines: Vec<String>) -> Row {
    Row::Note {
        icon: Icon::Lock,
        warn: false,
        title,
        lines,
    }
}

/// Comptes proposés sous un champ de connexion. `fresh` : le champ attend un nouveau mot de passe.
pub fn login_menu(site: &str, logins: &[(u32, String)], fresh: bool) -> Menu {
    let mut rows = vec![login_note(keep_end(site, 34), Vec::new())];
    if fresh {
        rows.push(plain(
            "Use a strong password",
            "",
            true,
            Command::Vault(Act::Strong),
        ));
    }
    for (id, user) in logins.iter().take(6) {
        rows.push(said(
            user_label(user),
            "",
            true,
            Command::Vault(Act::Fill(*id)),
        ));
    }
    rows.push(Row::Separator);
    let page = Command::OpenPage(Page::Passwords);
    rows.push(plain("Manage passwords", "", true, page));
    Menu {
        width: 300.0,
        compact: true,
        rows,
    }
}

/// Proposition d'enregistrer un compte. `change` : il a déjà un mot de passe.
pub fn save_menu(site: &str, user: &str, change: bool) -> Menu {
    let (title, verb) = if change {
        ("Update this password?", "Update")
    } else {
        ("Save this password?", "Save")
    };
    let act = |label, act| plain(label, "", true, Command::Vault(act));
    let lines = vec![keep_end(site, 38), user_label(user)];
    let mut rows = vec![
        login_note(tr(title).into(), lines),
        Row::Separator,
        act(verb, Act::Save),
        act("Not now", Act::NotNow),
    ];
    if !change {
        rows.push(act("Never for this site", Act::Never));
    }
    Menu {
        width: 300.0,
        compact: true,
        rows,
    }
}

/// Un mot de passe en clair, le temps que ce menu reste ouvert.
pub fn password_menu(id: u32, site: &str, user: &str, password: &str) -> Menu {
    let mut lines = vec![user_label(user)];
    let chars: Vec<char> = password.chars().collect();
    lines.extend(chars.chunks(32).map(String::from_iter));
    Menu {
        width: 320.0,
        compact: true,
        rows: vec![
            login_note(keep_end(site, 34), lines),
            Row::Separator,
            entry(
                Icon::Copy,
                "Copy password",
                "",
                Command::Vault(Act::Copy(id)),
            ),
        ],
    }
}

/// Une suppression est définitive : elle se confirme.
pub fn remove_menu(id: u32, site: &str, user: &str) -> Menu {
    let lines = vec![
        keep_end(site, 38),
        user_label(user),
        tr("This can’t be undone.").into(),
    ];
    Menu {
        width: 300.0,
        compact: true,
        rows: vec![
            login_note(tr("Remove this password?").into(), lines),
            Row::Separator,
            entry(Icon::X, "Remove", "", Command::Vault(Act::Remove(id))),
        ],
    }
}

/// Menu du clic droit dans une page.
pub fn page_menu(state: &State, target: &PageTarget) -> Menu {
    let act = |label: &'static str, hint: &'static str, on: bool, act: PageAct| {
        plain(label, hint, on, Command::Page(act))
    };
    let mut blocks: Vec<Vec<Row>> = Vec::new();
    if target.editable && !target.misspelled.is_empty() {
        let fix = |word: &String| {
            let act = Command::Page(PageAct::Correct(word.clone()));
            said(word.clone(), "", true, act)
        };
        let mut rows: Vec<Row> = target.corrections.iter().take(4).map(fix).collect();
        let learn = PageAct::Learn(target.misspelled.clone());
        rows.push(act("Add to dictionary", "", true, learn));
        blocks.push(rows);
    }
    if is_web(&target.link) {
        blocks.push(vec![
            entry(
                Icon::Plus,
                "Open in new tab",
                "",
                Command::OpenLink(target.link.clone()),
            ),
            entry(
                Icon::Copy,
                "Copy link address",
                "",
                Command::CopyText(target.link.clone()),
            ),
            entry(
                Icon::Download,
                "Save link target",
                "",
                Command::Page(PageAct::Save(target.link.clone())),
            ),
        ]);
    }
    if is_web(&target.image) {
        blocks.push(vec![
            entry(
                Icon::Plus,
                "Open image in new tab",
                "",
                Command::OpenLink(target.image.clone()),
            ),
            entry(
                Icon::Copy,
                "Copy image address",
                "",
                Command::CopyText(target.image.clone()),
            ),
            entry(
                Icon::Download,
                "Save image",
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
        let label = fill("Search {} for “{}”", &[engine().label(), &short]);
        let open = Command::OpenInNewTab(search_url(&selected));
        with_icon(Icon::Search, said(label, "", true, open))
    });
    if target.editable {
        let [undo, redo, cut, copy, paste, all] = target.can;
        blocks.push(vec![
            act("Undo", "Ctrl+Z", undo, PageAct::Undo),
            act("Redo", "Ctrl+Y", redo, PageAct::Redo),
        ]);
        blocks.push(vec![
            act("Cut", "Ctrl+X", cut, PageAct::Cut),
            act("Copy", "Ctrl+C", copy, PageAct::Copy),
            act("Paste", "Ctrl+V", paste, PageAct::Paste),
            act("Paste as plain text", "", paste, PageAct::PastePlain),
            act("Select all", "Ctrl+A", all, PageAct::SelectAll),
        ]);
        blocks.extend(search.map(|row| vec![row]));
    } else if let Some(search) = search {
        let copy = entry(Icon::Copy, "Copy", "Ctrl+C", Command::Page(PageAct::Copy));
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
                "Back",
                "Alt+←",
                tab.is_some_and(|t| t.can_back),
                Command::Back,
            ),
            nav(
                Icon::ArrowRight,
                "Forward",
                "Alt+→",
                tab.is_some_and(|t| t.can_forward),
                Command::Forward,
            ),
            entry(
                Icon::RotateCw,
                "Reload",
                "F5",
                Command::Reload { hard: false },
            ),
        ]);
        blocks.push(vec![
            entry(
                Icon::Copy,
                "Copy address",
                "Ctrl+Shift+C",
                Command::CopyAddress,
            ),
            act("Select all", "Ctrl+A", true, PageAct::SelectAll),
            act("Print…", "Ctrl+P", true, PageAct::Print),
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
    let (leave, title) = if reload {
        ("Reload", "Reload {}?")
    } else {
        ("Leave", "Leave {}?")
    };
    let site = if site.is_empty() {
        tr("this page")
    } else {
        site
    };
    Menu {
        width: 384.0,
        compact: false,
        rows: vec![Row::Question {
            title: fill(title, &[site]),
            leave: tr(leave),
        }],
    }
}

/// Champ de saisie dans sa ligne `row`. Le contrôle `EDIT` a exactement cette taille.
pub fn field(row: Rect) -> Rect {
    // Deux DIP de marge dans le contrôle : le texte est à 50 du bord, comme dans la page.
    Rect::new(
        row.x + 48.0,
        row.y + (row.h - 24.0) / 2.0,
        row.w - 48.0 - 24.0,
        24.0,
    )
}

/// Même champ dans une barre de commande dont `bar` donne le coin et la largeur.
pub fn field_in(bar: Rect) -> Rect {
    let field = field(Rect::new(0.0, 0.0, bar.w, FIELD_ROW));
    Rect {
        x: bar.x + field.x,
        y: bar.y + field.y,
        ..field
    }
}

/// Barre de commande qui demande un nom.
pub fn naming_bar(named: Named, width: f32) -> Menu {
    let label = match named {
        Named::Group(_) => "Group name",
        Named::Space(_) => "Space name",
        Named::Favorite(_) => "Favourite name",
        Named::Address(_) => "Favourite address",
    };
    Menu {
        width,
        compact: false,
        rows: vec![Row::Field(Icon::Pencil), Row::Section(tr(label))],
    }
}

/// Barre de commande : la saisie, sa destination, puis les suggestions s'il y en a.
pub fn command_bar(list: Vec<Suggestion>, chosen: Finder, width: f32) -> Menu {
    let mut rows = vec![Row::Field(Icon::Search), Row::Finders(chosen)];
    let known = list.iter().position(|s| s.kind == Kind::Known);
    for (index, suggestion) in list.into_iter().enumerate() {
        if known == Some(index) {
            rows.push(Row::Separator);
        }
        rows.push(Row::Suggestion(suggestion));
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
    use crate::app::state::{SIDEBAR_RANGE, WARM_TABS};
    use crate::app::suggest::{MOST, suggest};
    use crate::pages::home;
    use crate::ui::layout::{self, Layout, MIN_WINDOW, RAIL, chat_room};

    /// Barre d'un nouvel onglet, pleine, au-dessus de cette page.
    fn full_bar(content: Rect) -> (Rect, MenuLayout) {
        let mut state = State::new(WARM_TABS);
        state.seed_demo();
        let guesses: Vec<_> = (0..8).map(|i| format!("a mot {i}")).collect();
        let list = suggest(&state, "a", Finder::Engine, &guesses);
        assert_eq!(list.len(), MOST);
        let layout = Layout {
            content,
            ..Layout::default()
        };
        let bar = layout.command(true);
        let menu = command_bar(list, Finder::Engine, bar.w);
        (bar, menu.layout())
    }

    #[test]
    fn the_command_bar_opens_over_the_field_of_a_new_tab_and_fits_its_page() {
        let windows = [
            MIN_WINDOW,
            (1180.0, 640.0),
            (1360.0, 860.0),
            (1920.0, 1032.0),
            (980.0, 1400.0),
            (3440.0, 1440.0),
        ];
        // Sans sidebar, compacte ou la plus large, puis avec le panneau de l'assistant.
        let sides = [0.0, RAIL, SIDEBAR_RANGE.1];
        let pages = windows.map(|size| sides.map(|side| layout::page(size, side)));
        let pages = pages.into_iter().flatten().flat_map(|page| {
            let w = page.w - chat_room(page.w);
            [page, Rect { w, ..page }]
        });
        for page in pages {
            let (bar, layout) = full_bar(page);
            // La ligne de saisie est sur le champ de la page : mêmes bords, même milieu.
            let (row, field) = (layout.rows[0], home::field(page.w, page.h));
            let edges = (page.x + field.x, field.w);
            assert_eq!((bar.x + row.x, row.w), edges, "{page:?}");
            let middle = page.y + field.center().1;
            assert_eq!(bar.y + row.center().1, middle, "{page:?}");
            assert_eq!((bar.y, row.h), (page.y + field.y, field.h), "{page:?}");
            let edit = field_in(bar);
            assert_eq!((edit.x, edit.w), (bar.x + row.x + 48.0, row.w - 72.0));
            // Pleine, elle tient dans la page.
            let full = Rect {
                h: layout.height,
                ..bar
            };
            assert_eq!(page.union(&full), page, "{full:?}");
            // Les destinations gardent la place de leur nom, l'une à côté de l'autre.
            let spots = layout.targets.iter();
            let spots = spots.filter(|t| matches!(t.command, Command::SearchWith(_)));
            let spots: Vec<Rect> = spots.map(|t| t.rect).collect();
            assert_eq!(spots.len(), Finder::ALL.len());
            assert!(spots.iter().all(|r| r.w >= 64.0), "{spots:?}");
            assert!(spots.windows(2).all(|pair| pair[0].right() < pair[1].x));
            assert!(spots[0].x > row.x && spots[3].right() < row.right());
        }
    }

    #[test]
    fn arrows_walk_the_suggestions_and_never_the_destinations() {
        let (_, layout) = full_bar(layout::page(MIN_WINDOW, 0.0));
        let chosen = |i: usize| layout.targets[i].command.clone();
        assert_eq!(chosen(1), Command::SearchWith(Finder::Engine));
        let first = Finder::ALL.len();
        let last = first + MOST - 1;
        assert_eq!(layout.step(None, false), Some(first));
        assert_eq!(layout.step(Some(first), true), Some(last));
        assert_eq!(layout.step(Some(last), false), Some(first));
        assert_eq!(chosen(first), Command::Navigate(Finder::Engine.url("a")));
        for (i, target) in layout.targets.iter().enumerate() {
            let (x, y) = target.rect.center();
            assert_eq!(layout.hit(x, y), Some(i));
        }
        // Rien n'est tapé : les destinations seules, que rien ne désigne.
        let menu = command_bar(Vec::new(), Finder::Aero, 480.0);
        assert_eq!(menu.layout().step(None, false), None);
        // Un nom ne se cherche nulle part.
        let naming = naming_bar(Named::Space(0), 480.0);
        assert!(naming.layout().targets.is_empty());
    }

    #[test]
    fn the_chosen_line_survives_a_change_of_destination() {
        let state = State::new(WARM_TABS);
        let first = Finder::ALL.len();
        for finder in Finder::ALL {
            let list = suggest(&state, "zz", finder, &["zz b".into(), "zz c".into()]);
            let layout = command_bar(list, finder, 480.0).layout();
            for (line, text) in (first..).zip(["zz", "zz b", "zz c"]) {
                assert_eq!(layout.same_rank(line), Some(line));
                let go = Command::Navigate(finder.url(text));
                assert_eq!(layout.targets[line].command, go);
            }
            // Une destination n'est pas une ligne, et une ligne partie ne laisse pas sa place.
            assert_eq!(layout.same_rank(first - 1), None);
            assert_eq!(layout.same_rank(first + 3), None);
        }
    }

    #[test]
    fn main_menu_matches_the_mockup_and_loops_with_the_keyboard() {
        let layout = main_menu(false).layout();
        assert!(
            (layout.height - (431.0 - 3.0 * 5.0 + 34.0)).abs() <= 2.0,
            "431 px sur la maquette, dont trois filets devenus des espaces, et la fenêtre privée, {}",
            layout.height
        );
        assert_eq!(layout.targets.len(), 7 + 3 + 2);
        assert_eq!(layout.step(None, false), Some(0));
        assert_eq!(layout.step(Some(0), true), Some(11));
        assert_eq!(layout.step(Some(11), false), Some(0));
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

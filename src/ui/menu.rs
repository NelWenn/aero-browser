//! Contenu et géométrie des surfaces flottantes (menus, suggestions, question d'une page). Pur :
//! le dessin est dans `ui::popup`, la fenêtre hôte dans `window::popup`.

use super::icons::Icon;
use super::layout::Rect;
use super::theme::{ThemeMode, WorkspaceColor};
use crate::app::state::{Command, Named, PageAct, State, Tab, TabId, Target as PageTarget, Trust};
use crate::app::suggest::Suggestion;
use crate::lang::{fill, tr};
use crate::navigation::{Page, display_parts, engine, is_web, keep_end, search_url};
use crate::vault::{Act, DRAFT};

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
                Row::Separator => 8.0,
                Row::Appearance => 79.0,
                Row::Suggestion(_) => 40.0,
                Row::Keys => 43.0,
                Row::Question { .. } => 154.0,
            };
            let rect = Rect::new(PAD, y, self.width - 2.0 * PAD, height);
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
                        let chosen = if color == *current { tr(", selected") } else { "" };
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

pub fn main_menu() -> Menu {
    Menu {
        width: 260.0,
        compact: false,
        rows: vec![
            Row::Brand,
            entry(Icon::Plus, "New tab", "Ctrl+T", Command::NewTab),
            entry(Icon::Layers, "New space", "", Command::NewSpace),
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
/// signé et date de fin ; `paste` : le presse-papiers contient du texte.
pub fn site_menu(tab: &Tab, certificate: Option<(String, String)>, paste: bool) -> Menu {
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
    let site = if site.is_empty() { tr("this page") } else { site };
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
            (layout.height - (431.0 - 3.0 * 5.0)).abs() <= 2.0,
            "431 px sur la maquette, dont trois filets devenus des espaces, {}",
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

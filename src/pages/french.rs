//! L'accueil en français, quand Windows est en français. L'installateur se sert de la même réponse
//! (`window::util::french`) : tout le parcours parle une seule langue.
//!
//! La page est écrite en anglais, puis ses phrases sont remplacées ici, après coup : les blocs
//! qu'elle partage avec les Paramètres n'ont pas à connaître deux langues. Un test échoue si une
//! phrase de l'accueil manque à cette liste.

/// Langue d'un Windows : les dix premiers bits. Le reste est le pays : France, Belgique, Canada…
pub fn speaks(language: u16) -> bool {
    language & 0x3FF == 0x0C
}

/// Les phrases, telles qu'elles sont dans la page. `{}` : ce qui change, gardé dans le même ordre.
const WORDS: &[(&str, &str)] = &[
    // Titres et phrases des six étapes.
    ("This is AERO", "Voici AERO"),
    (
        "A fast, calm browser for Windows. Five short steps follow, and all of them can wait.",
        "Un navigateur rapide et calme pour Windows. Cinq étapes, et toutes peuvent attendre.",
    ),
    ("Import from another browser", "Reprendre vos favoris"),
    (
        "Bookmarks and history are copied from this computer. The other browser keeps its own.",
        "Les favoris et l’historique sont copiés depuis cet ordinateur. L’autre navigateur garde les siens.",
    ),
    ("Add your passwords", "Vos mots de passe"),
    (
        "AERO encrypts them for your Windows account. Windows Hello checks that it is you, and each one is filled in only on its own site.",
        "AERO les chiffre pour votre compte Windows. Windows Hello vérifie que c’est bien vous, et chacun n’est rempli que sur son propre site.",
    ),
    (
        "AERO encrypts them for your Windows account, and fills in each one only on its own site. Set up Windows Hello, and it will also check that it is you.",
        "AERO les chiffre pour votre compte Windows, et ne remplit chacun que sur son propre site. Configurez Windows Hello pour qu’il vérifie aussi que c’est bien vous.",
    ),
    ("Choose a colour", "Choisir une couleur"),
    (
        "The window changes as you pick.",
        "La fenêtre change en même temps.",
    ),
    ("Cruise or Glide", "Cruise ou Glide"),
    (
        "Switch at any time with the glider in the sidebar, or with Ctrl+Shift+G.",
        "À tout moment avec le planeur de la barre latérale, ou Ctrl+Maj+G.",
    ),
    ("AERO is ready", "AERO est prêt"),
    (
        "You can change all of this in Settings.",
        "Tout se change ensuite dans les Paramètres (Settings).",
    ),
    // Pied de page.
    ("Steps", "Étapes"),
    ("Get started", "Commencer"),
    ("Skip it all", "Tout passer"),
    ("Skip", "Passer"),
    ("Continue", "Continuer"),
    ("Back", "Retour"),
    ("Start browsing", "Commencer à naviguer"),
    ("{} of 6", "{} sur 6"),
    // Favoris et historique.
    ("Bookmarks and history", "Favoris et historique"),
    ("Import: {}", "Importer\u{A0}: {}"),
    ("Import", "Importer"),
    ("Importing…", "Importation…"),
    ("Nothing new to bring over", "Rien de nouveau à reprendre"),
    (
        "{} bookmarks and {} pages of history added",
        "{} favoris et {} pages d’historique ajoutés",
    ),
    (
        "{} bookmarks and {} page of history added",
        "{} favoris et {} page d’historique ajoutés",
    ),
    (
        "{} bookmark and {} pages of history added",
        "{} favori et {} pages d’historique ajoutés",
    ),
    (
        "{} bookmark and {} page of history added",
        "{} favori et {} page d’historique ajoutés",
    ),
    (
        "Couldn’t be read. Close {} and try again.",
        "Lecture impossible. Fermez {}, puis réessayez.",
    ),
    ("Try again: {}", "Réessayer\u{A0}: {}"),
    ("Try again", "Réessayer"),
    (
        "No other browser was found on this computer.",
        "Aucun autre navigateur trouvé sur cet ordinateur.",
    ),
    ("Another browser", "Un autre navigateur"),
    (
        "Export your bookmarks there, then choose the HTML file.",
        "Exportez-y vos favoris, puis choisissez le fichier HTML.",
    ),
    ("Choose a file", "Choisir un fichier"),
    // Mots de passe.
    (
        "{} is in your downloads.",
        "{} est dans vos téléchargements.",
    ),
    (
        "It looks like exported passwords.",
        "On dirait des mots de passe exportés.",
    ),
    ("Import it", "L’importer"),
    ("Choose the file", "Choisir le fichier"),
    ("In {}, open", "Dans {}, ouvrez"),
    (
        ", then the menu at the top right, and choose Export Passwords.",
        ", puis le menu en haut à droite, et choisissez Exporter les mots de passe.",
    ),
    (
        "and choose Export passwords. {} locks them for itself, so only {} can export them.",
        "et choisissez Exporter les mots de passe. {} les verrouille pour lui-même\u{A0}: seul {} peut les exporter.",
    ),
    ("Apple Passwords", "Mots de passe d’Apple"),
    (
        "On your Mac, open Passwords and choose File, then Export All Passwords to File. Bring the file to this computer. \
         Apple gives no other app on Windows a way to stay in sync: do it again when you want to catch up, in either direction.",
        "Sur votre Mac, ouvrez Mots de passe et choisissez Fichier, puis Exporter tous les mots de passe. Apportez le fichier sur cet ordinateur. \
         Apple ne laisse aucune autre application se synchroniser sous Windows\u{A0}: recommencez pour vous remettre à jour, dans un sens ou dans l’autre.",
    ),
    (
        "Another browser or password manager",
        "Un autre navigateur ou gestionnaire",
    ),
    (
        "Look for Export in the app or its settings, and choose the CSV format. 1Password, Bitwarden, Proton Pass, Dashlane and KeePassXC all have it.",
        "Cherchez Exporter dans l’application ou ses réglages, et choisissez le format CSV. 1Password, Bitwarden, Proton Pass, Dashlane et KeePassXC le proposent tous.",
    ),
    ("{} passwords added.", "{} mots de passe ajoutés."),
    ("{} password added.", "{} mot de passe ajouté."),
    ("{} passwords already here.", "{} mots de passe déjà là."),
    ("{} password already here.", "{} mot de passe déjà là."),
    (
        "{} without a website left out.",
        "{} sans site, non repris.",
    ),
    (
        "{} passwords in the file differ from yours. AERO kept yours.",
        "{} mots de passe du fichier diffèrent des vôtres. AERO a gardé les vôtres.",
    ),
    (
        "{} password in the file differ from yours. AERO kept yours.",
        "{} mot de passe du fichier diffère du vôtre. AERO a gardé le vôtre.",
    ),
    ("Use the ones in the file", "Prendre ceux du fichier"),
    (
        "Anyone who opens {} can read your passwords. Delete it for good if you no longer need it.",
        "Quiconque ouvre {} peut lire vos mots de passe. Supprimez-le définitivement s’il ne vous sert plus.",
    ),
    ("Delete the file", "Supprimer le fichier"),
    ("Keep it", "Le garder"),
    ("Close", "Fermer"),
    // Apparence.
    ("Colour", "Couleur"),
    ("Blue", "Bleu"),
    ("Sage", "Sauge"),
    ("Amber", "Ambre"),
    ("Coral", "Corail"),
    ("Plum", "Prune"),
    ("Slate", "Ardoise"),
    ("Any", "Autre"),
    ("Follow the space", "Suivre l’espace"),
    (
        "Each space of the sidebar can have its own colour.",
        "Chaque espace de la barre latérale peut avoir sa couleur.",
    ),
    ("Yes", "Oui"),
    ("No", "Non"),
    ("Theme", "Thème"),
    (
        "“System” follows the Windows setting.",
        "«\u{A0}Système\u{A0}» suit le réglage de Windows.",
    ),
    ("System", "Système"),
    ("Light", "Clair"),
    ("Dark", "Sombre"),
    ("Transparency", "Transparence"),
    (
        "How much desktop shows through.",
        "Ce que l’on voit du Bureau au travers.",
    ),
    (
        "A fine texture on the window.",
        "Une fine texture sur la fenêtre.",
    ),
    ("Density", "Densité"),
    (
        "Height of the rows in the sidebar.",
        "Hauteur des lignes de la barre latérale.",
    ),
    ("Comfortable", "Aérée"),
    ("Compact", "Compacte"),
    // Les deux allures.
    (
        "For every day. Everything is animated, and recent tabs come back at once.",
        "Pour tous les jours. Tout est animé, et les onglets récents reviennent aussitôt.",
    ),
    (
        "For playing, or on battery. Nothing moves, and a tab left for a minute gives its memory back.",
        "Pour jouer ou sur batterie. Rien ne bouge, un onglet laissé une minute rend sa mémoire.",
    ),
    ("1.3", "1,3"),
    ("0.6", "0,6"),
    ("GB", "Go"),
    ("with fifteen sites open", "avec quinze sites ouverts"),
    // Dernière étape.
    ("Default browser", "Navigateur par défaut"),
    ("Links open in AERO.", "Les liens s’ouvrent dans AERO."),
    (
        "Windows asks you to confirm in its own settings.",
        "À confirmer dans les paramètres de Windows.",
    ),
    ("Make default", "Choisir AERO"),
    ("Updates", "Mises à jour"),
    (
        "Automatic downloads a new version when AERO starts, checks it, and installs it when you close the browser. Off never contacts GitHub.",
        "Téléchargées au démarrage, vérifiées, puis installées quand vous fermez AERO. «\u{A0}Jamais\u{A0}» ne contacte pas GitHub.",
    ),
    ("Automatic", "Automatique"),
    ("Tell me", "Me prévenir"),
    ("Off", "Jamais"),
    (
        "Search, an address, or an open tab",
        "Une recherche, une adresse ou un onglet ouvert",
    ),
    (
        "Add this page to your favourites",
        "Ajouter cette page à vos favoris",
    ),
    (
        "Show the sidebar in full, compact, or not at all",
        "Barre latérale entière, compacte ou masquée",
    ),
    (
        "Glide, before a game for instance",
        "Glide, avant un jeu par exemple",
    ),
    ("Ctrl+Shift+{}", "Ctrl+Maj+{}"),
    // Messages et fenêtres qui passent devant l'accueil.
    ("Bookmarks added", "Favoris ajoutés"),
    (
        "No new bookmarks in this file",
        "Aucun nouveau favori dans ce fichier",
    ),
    (
        "This file couldn’t be read",
        "Ce fichier n’a pas pu être lu",
    ),
    (
        "No passwords were found in this file",
        "Aucun mot de passe trouvé dans ce fichier",
    ),
    (
        "Your passwords couldn’t be saved",
        "Vos mots de passe n’ont pas pu être enregistrés",
    ),
    ("Passwords replaced", "Mots de passe remplacés"),
    ("File deleted", "Fichier supprimé"),
    (
        "The file couldn’t be deleted",
        "Le fichier n’a pas pu être supprimé",
    ),
    (
        "Choose an exported bookmarks file",
        "Choisir un fichier de favoris exporté",
    ),
    (
        "Choose an exported passwords file",
        "Choisir un fichier de mots de passe exporté",
    ),
];

/// Un message d'AERO montré devant l'accueil.
pub fn message(text: &'static str) -> &'static str {
    let known = WORDS.iter().find(|(en, _)| *en == text);
    known.map_or(text, |(_, fr)| fr)
}

/// La page, ses phrases en français. Une phrase inconnue reste en anglais.
pub fn page(html: &str) -> String {
    each(html, |text| say(text).unwrap_or_else(|| text.into()))
}

/// Remplace chaque texte de la page, et ce que lit un lecteur d'écran.
fn each(html: &str, mut word: impl FnMut(&str) -> String) -> String {
    let mut told = |text: &str| {
        let core = text.trim();
        if core.is_empty() {
            return text.to_string();
        }
        let (before, after) = (text.len() - text.trim_start().len(), text.trim_end().len());
        format!("{}{}{}", &text[..before], word(core), &text[after..])
    };
    let mut out = String::with_capacity(html.len() * 5 / 4);
    // Chaque morceau est un texte, puis sa balise. `escape_html` garde « > » hors des attributs.
    for part in html.split_inclusive('>') {
        let (text, tag) = part.split_at(part.find('<').unwrap_or(part.len()));
        out += &told(text);
        let mut tag = tag.to_string();
        for name in [" aria-label=\"", " title=\""] {
            let Some(at) = tag.find(name).map(|at| at + name.len()) else {
                continue;
            };
            let end = tag[at..].find('"').map_or(tag.len(), |len| at + len);
            tag.replace_range(at..end, &told(&tag[at..end]));
        }
        out += &tag;
    }
    out
}

/// Une phrase entière, sinon plusieurs phrases connues qui se suivent.
fn say(text: &str) -> Option<String> {
    let known = |text: &str| WORDS.iter().find_map(|(en, fr)| fill(text, en, fr));
    known(text).or_else(|| {
        let all = text
            .split_inclusive(". ")
            .map(|part| known(part.trim_end()));
        Some(all.collect::<Option<Vec<_>>>()?.join(" "))
    })
}

/// `fr` complété par ce que `text` a à la place des `{}` de `en`.
fn fill(text: &str, en: &str, fr: &str) -> Option<String> {
    let mut fr = fr.split("{}");
    let mut en = en.split("{}").peekable();
    let mut rest = text.strip_prefix(en.next()?)?;
    let mut out = fr.next()?.to_string();
    while let Some(next) = en.next() {
        let at = match en.peek() {
            Some(_) => rest.find(next)?,
            None => rest.strip_suffix(next)?.len(),
        };
        // Ce qui change est un nom ou un nombre, jamais la phrase d'à côté.
        if rest[..at].contains(". ") {
            return None;
        }
        // « 1,830 » s'écrit « 1 830 ».
        let number = rest[..at].bytes().all(|b| b.is_ascii_digit() || b == b',');
        out += &if number {
            rest[..at].replace(',', "\u{202F}")
        } else {
            rest[..at].into()
        };
        out += fr.next()?;
        rest = &rest[at + next.len()..];
    }
    rest.is_empty().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::{Progress, Source, Summary};
    use crate::import::{Browser, Profile};
    use crate::pages::{Snapshot, welcome};
    use crate::vault::Report;

    #[test]
    fn every_french_windows_is_answered_in_french() {
        // France, Belgique, Canada, Suisse ; puis anglais, allemand, et aucune langue.
        assert!([0x040C, 0x080C, 0x0C0C, 0x100C].into_iter().all(speaks));
        assert!(![0x0409, 0x0809, 0x0407, 0].into_iter().any(speaks));
    }

    #[test]
    fn a_phrase_keeps_what_changes() {
        let said = |text| say(text).unwrap_or_default();
        assert_eq!(
            said("214 bookmarks and 1 page of history added"),
            "214 favoris et 1 page d’historique ajoutés"
        );
        assert_eq!(
            said("1 bookmark and 1,830 pages of history added"),
            "1 favori et 1\u{202F}830 pages d’historique ajoutés"
        );
        assert_eq!(
            said("3 passwords added. 1 password already here. 2 without a website left out."),
            "3 mots de passe ajoutés. 1 mot de passe déjà là. 2 sans site, non repris."
        );
        assert_eq!(say("Bonjour"), None);
        assert_eq!(
            page("<a aria-label=\"Import: Edge\" href=\"aero://x/Yes\"> Import </a>"),
            "<a aria-label=\"Importer\u{A0}: Edge\" href=\"aero://x/Yes\"> Importer </a>"
        );
    }

    #[test]
    fn no_phrase_of_the_welcome_is_left_in_english() {
        let found = |bookmarks, visits| Progress::Done(Summary { bookmarks, visits });
        let states = [
            Progress::Idle,
            Progress::Running,
            Progress::Failed,
            found(0, 0),
            found(1, 1),
            found(214, 1830),
        ];
        let sources = Browser::ALL.into_iter().zip(states.into_iter().cycle());
        let sources = sources.map(|(browser, progress)| Source {
            profile: Profile {
                browser,
                name: "Travail".into(),
                path: "".into(),
                icon: String::new(),
            },
            progress,
        });
        let mut full = Snapshot {
            sources: sources.collect(),
            ..Default::default()
        };
        full.passwords.found = Some("export.csv".into());
        full.passwords.report = Some(Report {
            added: 3,
            same: 2,
            skipped: 1,
            kept: 4,
            file: Some("export.csv".into()),
        });
        let mut other = Snapshot {
            default: true,
            ..Default::default()
        };
        other.passwords.open = true;
        other.passwords.report = Some(Report {
            added: 1,
            same: 1,
            kept: 1,
            ..Default::default()
        });

        // Noms propres, touches et nombres : pareils dans les deux langues.
        let kept = |text: &str| {
            Browser::ALL
                .iter()
                .any(|b| b.name() == text || b.export_page() == text)
                || ["Cruise", "Glide", "Grain", "Mode", "Travail"].contains(&text)
                || text.starts_with("Ctrl+")
                || text.trim_end_matches('%').parse::<u8>().is_ok()
        };
        for data in [full, other, Snapshot::default()] {
            let mut missing = Vec::new();
            each(&welcome::page(&data), |text| {
                if say(text).is_none() && !kept(text) {
                    missing.push(text.to_string());
                }
                String::new()
            });
            assert!(missing.is_empty(), "sans traduction : {missing:#?}");
        }
    }
}

//! AERO en français : toutes ses phrases, et la traduction des pages internes.
//!
//! Une page est écrite en anglais, puis ses phrases sont remplacées ici, après coup : elle n'a pas à
//! connaître deux langues. Ce qui porte une donnée de la personne est traduit dès l'écriture
//! (`Snapshot::say`), et sa balise dit `translate="no"` : rien n'y est touché. La coque passe par
//! `lang`. Des tests échouent si une phrase manque à la liste.

use crate::lang::{known, missed};

/// Langue d'un Windows : les dix premiers bits. Le reste est le pays : France, Belgique, Canada…
pub fn speaks(language: u16) -> bool {
    language & 0x3FF == 0x0C
}

/// Les phrases, telles qu'elles sont dans le code. `{}` : ce qui change, gardé dans le même ordre.
pub static WORDS: &[(&str, &str)] = &[
    // Titres et phrases des sept étapes.
    ("This is AERO", "Voici AERO"),
    (
        "A fast, calm browser for Windows. Six short steps follow, and all of them can wait.",
        "Un navigateur rapide et calme pour Windows. Six étapes, et toutes peuvent attendre.",
    ),
    ("Sign in with Google", "Se connecter avec Google"),
    (
        "Once, for your Google sites and for AERO’s answers. You type your password on Google’s own page.",
        "Une seule fois, pour vos sites Google et pour les réponses d’AERO. Votre mot de passe se tape sur la page de Google.",
    ),
    ("Google sites", "Sites Google"),
    (
        "Gmail, YouTube and Drive open signed in.",
        "Gmail, YouTube et Drive s’ouvrent déjà connectés.",
    ),
    (
        "They come from {}. Its free account is created with your Google one: up to 50 questions a day, no card, 18 and over.",
        "Elles viennent de {}. Son compte gratuit se crée avec celui de Google\u{A0}: jusqu’à 50 questions par jour, sans carte, dès 18\u{A0}ans.",
    ),
    (
        "Then Tab, to have AERO answer a search",
        "Puis Tab, pour qu’AERO réponde à une recherche",
    ),
    (
        "Asks about the page you are reading",
        "Pose une question sur la page que vous lisez",
    ),
    (
        "AERO brings you back here once it is done.",
        "AERO vous ramène ici dès que c’est fait.",
    ),
    ("AERO can answer you", "AERO peut vous répondre"),
    (
        "Your {} account is connected.",
        "Votre compte {} est connecté.",
    ),
    ("What is shared", "Ce qui est transmis"),
    (
        "Google gives {} your name, email address and picture, once you agree. The company that runs the model may keep your questions and learn from them.",
        "Google donne à {} votre nom, votre adresse e\u{2011}mail et votre photo, une fois votre accord donné. L’hébergeur du modèle peut garder vos questions et s’en servir pour l’améliorer.",
    ),
    ("Import from another browser", "Reprendre vos favoris"),
    (
        "Bookmarks and history are copied from this computer. The other browser keeps its own.",
        "Les favoris et l’historique sont copiés depuis cet ordinateur. L’autre navigateur garde les siens.",
    ),
    ("Add your passwords", "Vos mots de passe"),
    (
        "AERO encrypts them for your Windows account. Windows Hello checks that it is you, and each one is filled in only on its own site.",
        "AERO les chiffre pour votre compte Windows. Windows Hello vérifie que c’est bien vous, et chacun ne sert que sur son propre site.",
    ),
    (
        "AERO encrypts them for your Windows account, and fills in each one only on its own site. Set up Windows Hello, and it will also check that it is you.",
        "AERO les chiffre pour votre compte Windows, et chacun ne sert que sur son propre site. Configurez Windows Hello pour qu’il vérifie aussi que c’est bien vous.",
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
        "Tout se change ensuite dans les Paramètres.",
    ),
    // Pied de page.
    ("Steps", "Étapes"),
    ("Get started", "Commencer"),
    ("Skip it all", "Tout passer"),
    ("Skip", "Passer"),
    ("Continue", "Continuer"),
    ("Back", "Retour"),
    ("Start browsing", "Commencer à naviguer"),
    ("{} of 7", "{} sur 7"),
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
    // Messages de l'import, sur l'accueil et les Paramètres.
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
    (
        "Your calendars couldn’t be saved",
        "Vos agendas n’ont pas pu être enregistrés",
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
    // Pareils dans les deux langues : la liste dit qu'ils ont été vus.
    ("AERO", "AERO"),
    ("Cruise", "Cruise"),
    ("Glide", "Glide"),
    ("Grain", "Grain"),
    ("Mode", "Mode"),
    ("Version", "Version"),
    ("Architecture", "Architecture"),
    ("Options", "Options"),
    ("Menu", "Menu"),
    ("Suggestions", "Suggestions"),
    // Langue.
    ("Language", "Langue"),
    (
        "“Automatic” follows Windows.",
        "«\u{A0}Automatique\u{A0}» suit la langue de Windows.",
    ),
    // Titres des pages.
    ("New tab", "Nouvel onglet"),
    ("Favourites", "Favoris"),
    ("History", "Historique"),
    ("Downloads", "Téléchargements"),
    ("Settings", "Paramètres"),
    ("Passwords", "Mots de passe"),
    ("Welcome", "Bienvenue"),
    ("About AERO", "À propos d’AERO"),
    ("Answer", "Réponse"),
    ("Assistant", "Assistant"),
    ("Page unavailable", "Page indisponible"),
    // Nouvel onglet, favoris.
    (
        "Search or enter an address",
        "Rechercher ou saisir une adresse",
    ),
    ("Often opened", "Souvent ouverts"),
    ("Customise", "Personnaliser"),
    ("Done", "Terminé"),
    ("New folder", "Nouveau dossier"),
    ("Bring back {}", "Rétablir {}"),
    ("More sites", "Autres sites"),
    ("Name of the folder", "Nom du dossier"),
    (
        "Drag to move, click to rename",
        "Glissez pour déplacer, cliquez pour renommer",
    ),
    ("Wind", "Vent"),
    ("New tabs open", "Les nouveaux onglets s’ouvrent"),
    ("Where you left off", "Là où vous étiez"),
    ("Always at the same place", "Toujours au même endroit"),
    ("Often-opened sites", "Sites souvent ouverts"),
    (
        "Show the hidden sites again",
        "Montrer à nouveau les sites masqués",
    ),
    ("Address of a site", "Adresse d’un site"),
    ("Add", "Ajouter"),
    ("Add a site to {}", "Ajouter un site à {}"),
    ("Stop suggesting {}", "Ne plus proposer {}"),
    ("Remove this folder", "Supprimer ce dossier"),
    ("Open new tabs here", "Ouvrir les nouveaux onglets ici"),
    (
        "This folder is empty. Add sites to it with Customise.",
        "Ce dossier est vide. Ajoutez des sites avec Personnaliser.",
    ),
    (
        "Your favourite sites will appear here. Add some with Customise.",
        "Vos sites favoris apparaîtront ici. Personnaliser permet d’en ajouter.",
    ),
    ("That address isn’t valid", "Cette adresse n’est pas valide"),
    // Nouvel onglet, météo et agenda.
    ("Landscape", "Paysage"),
    ("Coast", "Côte"),
    ("Rooftops", "Toits"),
    ("Forest", "Forêt"),
    ("Peaks", "Sommets"),
    ("Sky", "Ciel"),
    ("Follows the time", "Suit l’heure"),
    ("Follows the appearance", "Suit l’apparence"),
    ("Widgets", "Widgets"),
    ("Weather", "Météo"),
    ("Clear sky", "Ciel dégagé"),
    ("Mostly clear", "Plutôt dégagé"),
    ("Partly cloudy", "Éclaircies"),
    ("Overcast", "Couvert"),
    ("Fog", "Brouillard"),
    ("Drizzle", "Bruine"),
    ("Light rain", "Pluie faible"),
    ("Rain", "Pluie"),
    ("Heavy rain", "Forte pluie"),
    ("Freezing rain", "Pluie verglaçante"),
    ("Light snow", "Neige faible"),
    ("Snow", "Neige"),
    ("Heavy snow", "Forte neige"),
    ("Showers", "Averses"),
    ("Heavy showers", "Fortes averses"),
    ("Snow showers", "Averses de neige"),
    ("Thunderstorm", "Orage"),
    ("feels like {}", "ressenti {}"),
    ("wind {} km/h", "vent {} km/h"),
    (
        "Next 24 hours, from {} to {}",
        "Les 24 prochaines heures, de {} à {}",
    ),
    ("Search for a city", "Rechercher une ville"),
    ("Cities", "Villes"),
    ("Choose a city", "Choisir une ville"),
    ("Change the city", "Changer de ville"),
    ("No city by that name", "Aucune ville de ce nom"),
    (
        "Open-Meteo didn’t answer. Check your connection.",
        "Open-Meteo n’a pas répondu. Vérifiez votre connexion.",
    ),
    (
        "AERO asks Open-Meteo, a free weather service, for the city you type here, then for the weather around it.",
        "AERO demande à Open-Meteo, un service météo gratuit, la ville que vous écrivez ici, puis le temps qu’il fait autour.",
    ),
    ("Asking…", "Un instant…"),
    ("Asking for the weather…", "AERO demande la météo…"),
    ("Not available right now", "Indisponible pour l’instant"),
    (
        "The weather isn’t available right now. AERO will try again.",
        "La météo est indisponible pour l’instant. AERO réessaiera.",
    ),
    (
        "Weather data by Open-Meteo.com",
        "Données météo d’Open-Meteo.com",
    ),
    ("Calendar", "Agenda"),
    ("Calendars", "Agendas"),
    ("Add yours", "Ajoutez le vôtre"),
    ("Tomorrow", "Demain"),
    ("All day", "Toute la journée"),
    ("Until {}", "Jusqu’à {}"),
    ("in {} min", "dans {} min"),
    ("Next event", "Prochain événement"),
    ("Untitled", "Sans titre"),
    ("Nothing planned", "Rien de prévu"),
    ("Nothing planned that day", "Rien de prévu ce jour-là"),
    ("In the next two weeks", "D’ici deux semaines"),
    ("Previous month", "Mois précédent"),
    ("Next month", "Mois suivant"),
    ("Not answering", "Ne répond pas"),
    (
        "Paste the address of a calendar",
        "Collez l’adresse d’un agenda",
    ),
    (
        "That isn’t the address of a calendar",
        "Ce n’est pas l’adresse d’un agenda",
    ),
    (
        "This calendar is too large for AERO.",
        "Cet agenda est trop gros pour AERO.",
    ),
    (
        "This calendar didn’t answer. Check your connection.",
        "Cet agenda n’a pas répondu. Vérifiez votre connexion.",
    ),
    ("This calendar is already here.", "Cet agenda est déjà là."),
    (
        "You already have as many calendars as AERO can show.",
        "Vous avez déjà autant d’agendas qu’AERO peut en montrer.",
    ),
    (
        "In Google Calendar on a computer, open the settings of your calendar and copy its “Secret address in iCal format”.",
        "Dans Google Agenda, sur un ordinateur, ouvrez les paramètres de votre agenda et copiez son «\u{A0}adresse secrète au format iCal\u{A0}».",
    ),
    (
        "In the Calendar app, share your calendar, turn on “Public calendar” and copy the link. Anyone who has that link can read the calendar.",
        "Dans l’app Calendrier, partagez votre calendrier, activez «\u{A0}Calendrier public\u{A0}» et copiez le lien. Toute personne qui a ce lien peut lire le calendrier.",
    ),
    (
        "AERO keeps this address encrypted on this computer, and only reads the calendar.",
        "AERO garde cette adresse chiffrée sur cet ordinateur, et ne fait que lire l’agenda.",
    ),
    (
        "Hide the titles on the home page",
        "Masquer les titres sur l’accueil",
    ),
    (
        "Your favourite pages will appear here",
        "Vos pages favorites apparaîtront ici",
    ),
    (
        "To add a favourite, open the page and click the star (Ctrl+D), or drop its tab on the favourites in the sidebar.",
        "Pour ajouter un favori, ouvrez la page et cliquez sur l’étoile (Ctrl+D), ou déposez son onglet sur les favoris de la barre latérale.",
    ),
    (
        "The first {} are shown in the sidebar.",
        "La barre latérale montre les {} premiers.",
    ),
    ("Folders", "Dossiers"),
    ("Move up", "Monter"),
    ("Move up {}", "Monter {}"),
    ("Move down", "Descendre"),
    ("Move down {}", "Descendre {}"),
    ("Rename", "Renommer"),
    ("Rename {}", "Renommer {}"),
    ("Change the address", "Modifier l’adresse"),
    ("Change the address of {}", "Modifier l’adresse de {}"),
    ("Remove", "Supprimer"),
    ("Remove {}", "Supprimer {}"),
    // Historique et dates.
    (
        "Pages you visited, kept on this computer only.",
        "Les pages que vous avez visitées. Elles restent sur cet ordinateur.",
    ),
    (
        "Pages you visited since AERO opened. They are not saved: you can change this in Settings.",
        "Les pages visitées depuis l’ouverture d’AERO. Elles ne sont pas enregistrées\u{A0}: vous pouvez changer ce choix dans les Paramètres.",
    ),
    ("No pages visited yet", "Aucune page visitée pour l’instant"),
    ("Clear history", "Effacer l’historique"),
    (
        "Every page you visited will be forgotten. This can’t be undone.",
        "Toutes les pages visitées seront oubliées. C’est définitif.",
    ),
    ("Clear everything", "Tout effacer"),
    ("Remove {} from history", "Supprimer {} de l’historique"),
    (
        "Only the last {} pages are shown. The address bar finds the others too.",
        "Seules les {} dernières pages sont affichées. La barre d’adresse retrouve aussi les autres.",
    ),
    ("Today", "Aujourd’hui"),
    ("Yesterday", "Hier"),
    ("Monday", "Lundi"),
    ("Tuesday", "Mardi"),
    ("Wednesday", "Mercredi"),
    ("Thursday", "Jeudi"),
    ("Friday", "Vendredi"),
    ("Saturday", "Samedi"),
    ("Sunday", "Dimanche"),
    ("January", "janvier"),
    ("February", "février"),
    ("March", "mars"),
    ("April", "avril"),
    ("May", "mai"),
    ("June", "juin"),
    ("July", "juillet"),
    ("August", "août"),
    ("September", "septembre"),
    ("October", "octobre"),
    ("November", "novembre"),
    ("December", "décembre"),
    // Téléchargements.
    (
        "Files are saved in {}. Removing them from this list doesn’t delete them.",
        "Les fichiers sont enregistrés dans {}. Les retirer de cette liste ne les supprime pas.",
    ),
    ("No downloads", "Aucun téléchargement"),
    ("Clear list", "Vider la liste"),
    ("Pause", "Pause"),
    ("Resume", "Reprendre"),
    ("Cancel", "Annuler"),
    ("Open", "Ouvrir"),
    ("Show in folder", "Afficher dans le dossier"),
    ("Remove {} from the list", "Retirer {} de la liste"),
    ("{} of {}", "{} sur {}"),
    ("{} left", "encore {}"),
    ("Paused · {}", "En pause · {}"),
    ("Finished · {}", "Terminé · {}"),
    ("Cancelled", "Annulé"),
    ("Interrupted", "Interrompu"),
    ("download", "téléchargement"),
    // Paramètres.
    (
        "Every choice applies straight away.",
        "Chaque choix s’applique aussitôt.",
    ),
    ("Performance", "Performances"),
    (
        "Cruise is animated, and recent tabs come back at once. Glide is for playing: no animation or transparency, and a tab left for a minute is unloaded, unless it plays sound, shows a game or a drawing, or holds something you typed. It saves the most once AERO has restarted.",
        "Cruise est animé, et les onglets récents reviennent aussitôt. Glide est fait pour jouer\u{A0}: ni animation ni transparence, et un onglet quitté depuis une minute est déchargé, sauf s’il joue du son, montre un jeu ou un dessin, ou contient un texte que vous avez saisi. Le gain est complet après un redémarrage d’AERO.",
    ),
    ("Appearance", "Apparence"),
    ("Colour of the space", "Couleur de l’espace"),
    ("Any colour", "Une autre couleur"),
    (
        "By default, AERO takes the colour of the space you are in.",
        "Par défaut, AERO prend la couleur de l’espace où vous êtes.",
    ),
    ("%", "\u{202F}%"),
    ("Sidebar", "Barre latérale"),
    (
        "In immersive mode, it floats over the page when the pointer touches the left edge.",
        "En mode immersif, elle flotte au-dessus de la page quand le pointeur touche le bord gauche.",
    ),
    ("Full", "Entière"),
    ("Immersive", "Immersive"),
    ("Your passwords", "Vos mots de passe"),
    (
        "Import them from Apple Passwords or another browser, look one up, or choose when AERO asks for Windows Hello.",
        "Importez-les depuis Mots de passe d’Apple ou un autre navigateur, retrouvez-en un, ou choisissez quand AERO demande Windows Hello.",
    ),
    ("Start-up and privacy", "Démarrage et confidentialité"),
    ("Reopen my tabs", "Rouvrir mes onglets"),
    (
        "AERO starts where you left off. Pinned tabs always come back.",
        "AERO reprend là où vous en étiez. Les onglets épinglés reviennent toujours.",
    ),
    ("Keep history", "Garder l’historique"),
    (
        "Otherwise, it is forgotten when AERO closes.",
        "Sinon, il est oublié à la fermeture d’AERO.",
    ),
    ("Search", "Recherche"),
    ("Search engine", "Moteur de recherche"),
    (
        "Used by the address bar and the New tab page.",
        "Celui de la barre d’adresse et de la page Nouvel onglet.",
    ),
    ("Ask where to save", "Demander où enregistrer"),
    (
        "Otherwise, AERO saves to {}.",
        "Sinon, AERO enregistre dans {}.",
    ),
    ("Bring your things", "Importer depuis un autre navigateur"),
    ("Set up AERO again", "Reconfigurer AERO"),
    (
        "Import, colours and modes, one step at a time.",
        "Import, couleurs et modes, une étape à la fois.",
    ),
    ("Start", "Commencer"),
    ("This is version {}.", "Vous avez la version {}."),
    ("Check now", "Vérifier"),
    (
        "This is version {}, built from source: it can’t update itself.",
        "Version {}, compilée depuis les sources\u{A0}: elle ne peut pas se mettre à jour seule.",
    ),
    ("Asking GitHub…", "Vérification auprès de GitHub…"),
    (
        "Version {} is the latest.",
        "La version {} est la plus récente.",
    ),
    ("Check again", "Vérifier à nouveau"),
    ("Version {} is available.", "La version {} est disponible."),
    ("Update", "Mettre à jour"),
    (
        "Downloading version {}…",
        "Téléchargement de la version {}…",
    ),
    ("Download", "Téléchargement"),
    (
        "Version {} is ready. It installs when you close AERO.",
        "La version {} est prête. Elle s’installera à la fermeture d’AERO.",
    ),
    ("Restart now", "Redémarrer AERO"),
    (
        "GitHub couldn’t be reached. Check your connection, then try again.",
        "GitHub est injoignable. Vérifiez votre connexion, puis réessayez.",
    ),
    // Mots de passe.
    (
        "Encrypted on this computer for your Windows account, and nowhere else. AERO fills one in only on the site it belongs to, and only when you pick it.",
        "Chiffrés sur cet ordinateur pour votre compte Windows, et nulle part ailleurs. Chacun ne sert que sur son propre site, et seulement quand vous le choisissez.",
    ),
    (
        "Your passwords can’t be opened.",
        "Vos mots de passe ne peuvent pas être ouverts.",
    ),
    (
        "They were encrypted by another Windows account, or the file is damaged. AERO leaves it as it is and saves nothing over it.",
        "Ils ont été chiffrés par un autre compte Windows, ou le fichier est endommagé. AERO le laisse tel quel et n’enregistre rien par-dessus.",
    ),
    (
        "Windows Hello isn’t set up.",
        "Windows Hello n’est pas configuré.",
    ),
    (
        "Without it, anyone who uses your Windows session can see these passwords. Add a PIN, a fingerprint or your face in Windows Settings, under Accounts, Sign-in options.",
        "Sans lui, quiconque utilise votre session Windows peut voir ces mots de passe. Ajoutez un code PIN, une empreinte ou votre visage dans les paramètres de Windows, sous Comptes, Options de connexion.",
    ),
    ("Find in {} passwords", "Chercher dans {} mots de passe"),
    ("Find in {} password", "Chercher dans {} mot de passe"),
    ("Find a password", "Chercher un mot de passe"),
    ("No user name", "Sans nom d’utilisateur"),
    ("New password", "Nouveau mot de passe"),
    ("Copy name", "Copier le nom"),
    ("Copy name: {}, {}", "Copier le nom\u{A0}: {}, {}"),
    ("Copy password", "Copier le mot de passe"),
    (
        "Copy password: {}, {}",
        "Copier le mot de passe\u{A0}: {}, {}",
    ),
    ("Show", "Afficher"),
    ("Show: {}, {}", "Afficher\u{A0}: {}, {}"),
    ("Remove: {}, {}", "Supprimer\u{A0}: {}, {}"),
    (
        "No passwords yet. Import them below, or sign in to a site and AERO will offer to save the password.",
        "Aucun mot de passe pour l’instant. Importez-les ci-dessous, ou connectez-vous à un site\u{A0}: AERO proposera d’enregistrer le mot de passe.",
    ),
    (
        "Offer to save passwords",
        "Proposer d’enregistrer les mots de passe",
    ),
    (
        "After you sign in to a site.",
        "Quand vous vous connectez à un site.",
    ),
    (
        "Ask before filling in",
        "Demander avant d’utiliser un mot de passe",
    ),
    (
        "Windows Hello checks that it is you, at most once every two minutes. It is always asked to show, copy or export a password.",
        "Windows Hello vérifie que c’est bien vous, au plus une fois toutes les deux minutes. Il est toujours demandé pour afficher, copier ou exporter un mot de passe.",
    ),
    ("Never saved", "Jamais enregistrés"),
    ("Ask again", "Redemander"),
    ("Export", "Exporter"),
    (
        "A CSV file that Apple Passwords and other managers can read. It isn’t encrypted: delete it once you have used it.",
        "Un fichier CSV que Mots de passe d’Apple et d’autres gestionnaires savent lire. Il n’est pas chiffré\u{A0}: supprimez-le dès qu’il a servi.",
    ),
    ("Export every password", "Exporter tous les mots de passe"),
    // À propos, pages d'erreur.
    (
        "A native web browser for Windows.",
        "Un navigateur web natif pour Windows.",
    ),
    ("Engine", "Moteur"),
    ("Sandbox", "Bac à sable"),
    ("Enabled", "Activé"),
    ("Disabled", "Désactivé"),
    ("Address not found", "Adresse introuvable"),
    (
        "No site was found at this address. Check the spelling and your connection, then try again.",
        "Aucun site n’a été trouvé à cette adresse. Vérifiez l’orthographe et votre connexion, puis réessayez.",
    ),
    ("You’re offline", "Vous êtes hors ligne"),
    (
        "Check your Wi-Fi or Ethernet connection, then try again.",
        "Vérifiez votre connexion Wi-Fi ou Ethernet, puis réessayez.",
    ),
    ("The site took too long", "Le site ne répond pas"),
    (
        "It didn’t answer in time. Check your connection, or try again in a moment.",
        "Le site n’a pas répondu à temps. Vérifiez votre connexion, ou réessayez dans un instant.",
    ),
    ("Connection refused", "Connexion refusée"),
    (
        "The server refused the connection. Check the address, or try again later.",
        "Le serveur a refusé la connexion. Vérifiez l’adresse, ou réessayez plus tard.",
    ),
    ("Invalid certificate", "Certificat non valide"),
    (
        "This site’s identity couldn’t be verified. To protect your data, AERO didn’t load the page.",
        "L’identité de ce site n’a pas pu être vérifiée. Pour protéger vos données, AERO n’a pas chargé la page.",
    ),
    ("The page stopped", "La page s’est arrêtée"),
    (
        "It ran into a problem. Try again to reload it.",
        "Elle a rencontré un problème. Réessayez pour la recharger.",
    ),
    (
        "AERO couldn’t load this page. Check the address and your connection, then try again.",
        "AERO n’a pas pu charger cette page. Vérifiez l’adresse et votre connexion, puis réessayez.",
    ),
    ("This page is unavailable", "Cette page est indisponible"),
    ("Home", "Accueil"),
    // Fenêtre : barre latérale, adresse, infobulles et noms lus à voix haute.
    ("Personal", "Personnel"),
    ("Space {}", "Espace {}"),
    ("New group", "Nouveau groupe"),
    ("Bookmarks bar", "Barre de favoris"),
    ("Bookmarks menu", "Menu des favoris"),
    ("Other bookmarks", "Autres favoris"),
    ("Mobile bookmarks", "Favoris du mobile"),
    ("Loading…", "Chargement…"),
    ("Drop a tab here to keep it", "Déposez un onglet ici"),
    ("Address", "Adresse"),
    ("Name", "Nom"),
    ("Space", "Espace"),
    ("Current space: {}", "Espace actuel\u{A0}: {}"),
    ("Space: {}", "Espace\u{A0}: {}"),
    ("Group {}, {}", "Groupe {}, {}"),
    ("collapsed", "replié"),
    ("expanded", "déplié"),
    ("Close tab", "Fermer l’onglet"),
    ("Close tab {}", "Fermer l’onglet {}"),
    ("Compact sidebar", "Barre latérale compacte"),
    ("Immersive mode", "Mode immersif"),
    ("Show the sidebar", "Afficher la barre latérale"),
    (
        "Glide: use as little memory as possible",
        "Glide\u{A0}: le moins de mémoire possible",
    ),
    (
        "Cruise: animated and instant",
        "Cruise\u{A0}: animé et instantané",
    ),
    ("Forward", "Avancer"),
    ("Site security and address", "Sécurité et adresse du site"),
    ("Stop loading", "Arrêter le chargement"),
    ("Reload", "Actualiser"),
    (
        "This page can’t be a favourite",
        "Cette page ne peut pas être un favori",
    ),
    ("Add to favourites", "Ajouter aux favoris"),
    ("Remove from favourites", "Retirer des favoris"),
    ("AERO menu", "Menu d’AERO"),
    ("Address and search", "Adresse et recherche"),
    ("Address and search: {}", "Adresse et recherche\u{A0}: {}"),
    (", secure connection", ", connexion sécurisée"),
    (", connection not secure", ", connexion non sécurisée"),
    (", certificate refused", ", certificat refusé"),
    (", selected", ", sélectionné"),
    ("Minimise", "Réduire"),
    ("Maximise", "Agrandir"),
    ("Restore", "Restaurer"),
    ("AERO Document", "Document AERO"),
    (
        "A fast, calm browser for Windows.",
        "Un navigateur rapide et calme pour Windows.",
    ),
    // Suggestions de la barre d'adresse.
    ("Open {}", "Ouvrir {}"),
    ("Favourite", "Favori"),
    ("Bookmark", "Favori"),
    ("Tab", "Onglet"),
    ("navigate", "parcourir"),
    ("open", "ouvrir"),
    ("close", "fermer"),
    // Menus.
    ("New space", "Nouvel espace"),
    ("Quit", "Quitter"),
    ("Pin tab", "Épingler l’onglet"),
    ("Unpin tab", "Désépingler l’onglet"),
    ("Add to group", "Ajouter à un groupe"),
    ("Move to space", "Déplacer vers un espace"),
    ("Duplicate tab", "Dupliquer l’onglet"),
    ("Close other tabs", "Fermer les autres onglets"),
    ("Close tabs to the right", "Fermer les onglets à droite"),
    ("Manage favourites", "Gérer les favoris"),
    ("Spaces", "Espaces"),
    ("Rename this space", "Renommer cet espace"),
    ("Delete this space", "Supprimer cet espace"),
    ("Move to", "Déplacer vers"),
    ("Back to its first page", "Revenir à sa première page"),
    ("Close its page", "Fermer sa page"),
    ("Open in new tab", "Ouvrir dans un onglet"),
    ("Copy address", "Copier l’adresse"),
    ("Change address", "Modifier l’adresse"),
    ("Move back", "Placer avant"),
    ("Move forward", "Placer après"),
    ("Rename group", "Renommer le groupe"),
    ("New tab in group", "Nouvel onglet dans le groupe"),
    ("Expand", "Déplier"),
    ("Collapse", "Replier"),
    ("Ungroup tabs", "Dégrouper les onglets"),
    ("Close tabs in group", "Fermer les onglets du groupe"),
    ("Add to", "Ajouter à"),
    ("Remove from group", "Retirer du groupe"),
    ("Appearance: {}", "Apparence\u{A0}: {}"),
    ("Colour: {}", "Couleur\u{A0}: {}"),
    ("AERO page", "Page d’AERO"),
    (
        "It is part of the browser.",
        "Elle fait partie du navigateur.",
    ),
    ("Secure connection", "Connexion sécurisée"),
    (
        "What you send and receive is encrypted.",
        "Vos échanges avec le site sont chiffrés.",
    ),
    ("Connection not secure", "Connexion non sécurisée"),
    (
        "Don’t enter passwords or card numbers.",
        "Ni mot de passe ni carte bancaire ici.",
    ),
    ("Certificate refused", "Certificat refusé"),
    (
        "The site’s identity is not verified.",
        "L’identité du site n’est pas vérifiée.",
    ),
    ("File on this computer", "Fichier de cet ordinateur"),
    ("It doesn’t come from the web.", "Il ne vient pas du web."),
    ("Security unknown", "Sécurité inconnue"),
    (
        "The site hasn’t answered yet.",
        "Le site n’a pas encore répondu.",
    ),
    ("Certificate: {}", "Certificat\u{A0}: {}"),
    ("Valid until {}", "Valable jusqu’au {}"),
    ("Paste and go", "Coller et ouvrir"),
    ("Edit address", "Modifier l’adresse"),
    ("Use a strong password", "Créer un mot de passe fort"),
    ("Manage passwords", "Gérer les mots de passe"),
    (
        "Update this password?",
        "Mettre à jour ce mot de passe\u{A0}?",
    ),
    ("Save this password?", "Enregistrer ce mot de passe\u{A0}?"),
    ("Save", "Enregistrer"),
    ("Not now", "Pas maintenant"),
    ("Never for this site", "Jamais pour ce site"),
    ("Remove this password?", "Supprimer ce mot de passe\u{A0}?"),
    ("This can’t be undone.", "C’est définitif."),
    ("Add to dictionary", "Ajouter au dictionnaire"),
    ("Copy link address", "Copier l’adresse du lien"),
    ("Save link target", "Enregistrer la cible du lien"),
    ("Open image in new tab", "Ouvrir l’image dans un onglet"),
    ("Copy image address", "Copier l’adresse de l’image"),
    ("Save image", "Enregistrer l’image"),
    ("Search {} for “{}”", "Sur {}\u{A0}: «\u{A0}{}\u{A0}»"),
    ("Undo", "Annuler"),
    ("Redo", "Rétablir"),
    ("Cut", "Couper"),
    ("Copy", "Copier"),
    ("Paste", "Coller"),
    ("Paste as plain text", "Coller sans mise en forme"),
    ("Select all", "Tout sélectionner"),
    ("Print…", "Imprimer…"),
    ("Group name", "Nom du groupe"),
    ("Space name", "Nom de l’espace"),
    ("Favourite name", "Nom du favori"),
    ("Favourite address", "Adresse du favori"),
    // Quitter une page modifiée.
    ("Reload {}?", "Actualiser {}\u{A0}?"),
    ("Leave {}?", "Quitter {}\u{A0}?"),
    ("Leave", "Quitter"),
    ("this page", "cette page"),
    (
        "The changes you made on this page",
        "Vos modifications sur cette page",
    ),
    ("may not be saved.", "pourraient être perdues."),
    // Touches. Les autres sont les mêmes.
    ("Enter", "Entrée"),
    ("Esc", "Échap"),
    ("Del", "Suppr"),
    ("Ctrl+Click", "Ctrl+clic"),
    ("Ctrl+Shift+C", "Ctrl+Maj+C"),
    ("Ctrl+Shift+G", "Ctrl+Maj+G"),
    ("Ctrl+Shift+O", "Ctrl+Maj+O"),
    ("Ctrl+Shift+S", "Ctrl+Maj+S"),
    // Messages brefs, boîtes de Windows et de la page.
    ("Added to favourites", "Ajouté aux favoris"),
    ("Removed from favourites", "Retiré des favoris"),
    (
        "This page is already in your favourites",
        "Cette page est déjà dans vos favoris",
    ),
    (
        "Favourites are full: remove one first",
        "Les favoris sont au complet\u{A0}: retirez-en un",
    ),
    (
        "That space already has this favourite",
        "Cet espace a déjà ce favori",
    ),
    (
        "Favourites are full in that space",
        "Les favoris de cet espace sont au complet",
    ),
    (
        "Its tabs moved to the space next to it",
        "Ses onglets sont passés dans l’espace voisin",
    ),
    (
        "Cruise: everything stays one click away",
        "Cruise\u{A0}: tout reste à portée de clic",
    ),
    (
        "Glide: tabs unload after a minute away",
        "Glide\u{A0}: un onglet quitté se décharge après une minute",
    ),
    (
        "A download is running: close again to stop it",
        "Téléchargement en cours\u{A0}: fermez à nouveau pour l’arrêter",
    ),
    (
        "Enter a web address, such as example.com",
        "Saisissez une adresse web, comme example.com",
    ),
    ("Download started", "Téléchargement commencé"),
    ("Download finished", "Téléchargement terminé"),
    ("Download interrupted", "Téléchargement interrompu"),
    ("Address copied", "Adresse copiée"),
    ("The clipboard is busy", "Le presse-papiers est occupé"),
    (
        "Press Esc to leave full screen",
        "Échap pour quitter le plein écran",
    ),
    (
        "Windows Settings couldn’t be opened",
        "Impossible d’ouvrir les paramètres de Windows",
    ),
    (
        "The tab couldn’t be created",
        "L’onglet n’a pas pu être créé",
    ),
    (
        "This file was moved or deleted",
        "Ce fichier a été déplacé ou supprimé",
    ),
    (
        "Windows couldn’t open this file",
        "Windows n’a pas pu ouvrir ce fichier",
    ),
    (
        "A new version of AERO is available. See Settings.",
        "Une nouvelle version d’AERO vous attend dans les Paramètres.",
    ),
    (
        "An update is ready. It installs when you close AERO.",
        "Une mise à jour est prête. Elle s’installera à la fermeture d’AERO.",
    ),
    ("Pop-up window blocked", "Fenêtre surgissante bloquée"),
    (
        "Too many downloads at once",
        "Trop de téléchargements à la fois",
    ),
    ("Unknown address", "Adresse inconnue"),
    (" (not secure)", " (non sécurisé)"),
    ("Password saved", "Mot de passe enregistré"),
    ("Password updated", "Mot de passe mis à jour"),
    (
        "Strong password saved in AERO",
        "Mot de passe fort enregistré dans AERO",
    ),
    (
        "Windows couldn’t create a password",
        "Windows n’a pas pu créer de mot de passe",
    ),
    ("User name copied", "Nom d’utilisateur copié"),
    (
        "Password copied for 45 seconds",
        "Mot de passe copié pour 45 secondes",
    ),
    (
        "Exported. Delete the file once you have used it: anyone can read it",
        "Export terminé. Ce fichier est lisible par tous\u{A0}: supprimez-le après usage",
    ),
    (
        "The passwords couldn’t be exported",
        "Les mots de passe n’ont pas pu être exportés",
    ),
    ("Export passwords", "Exporter les mots de passe"),
    ("AERO passwords.csv", "Mots de passe AERO.csv"),
    ("Show this password", "Afficher ce mot de passe"),
    ("Copy this password", "Copier ce mot de passe"),
    (
        "Fill in your password",
        "Utiliser votre mot de passe enregistré",
    ),
    (
        "Stop asking before filling in passwords",
        "Ne plus demander avant d’utiliser un mot de passe",
    ),
    // Réponse par IA et panneau : pages.
    ("What do you want to know?", "Que voulez-vous savoir\u{A0}?"),
    (
        "What do you want to know about this page?",
        "Que voulez-vous savoir sur cette page\u{A0}?",
    ),
    (
        "AERO searches the web, reads the best pages and answers with its sources.",
        "AERO cherche sur le web, lit les meilleures pages et répond en citant ses sources.",
    ),
    ("Ask a question", "Poser une question"),
    ("Ask another question", "Poser une autre question"),
    ("Send", "Envoyer"),
    ("Sources", "Sources"),
    ("Stop", "Arrêter"),
    (
        "Your question goes to a web search.",
        "Votre question part vers une recherche web.",
    ),
    (
        "Goes to a web search, then to {}.",
        "Part vers une recherche web, puis chez {}.",
    ),
    ("Goes to {} with this page.", "Part chez {} avec la page."),
    ("Reads this page", "Lit cette page"),
    ("Stop reading this page", "Ne plus lire cette page"),
    ("Add this page", "Ajouter cette page"),
    ("New conversation", "Nouvelle conversation"),
    ("Summarise this article", "Résumez cet article"),
    ("Summarise this page", "Résumez cette page"),
    ("What should I remember?", "Que faut-il en retenir\u{A0}?"),
    (
        "Explain it in simple words",
        "Expliquez-le avec des mots simples",
    ),
    ("What can I do here?", "Que peut-on faire ici\u{A0}?"),
    (
        "What are the main features?",
        "Quelles sont ses caractéristiques\u{A0}?",
    ),
    (
        "Compare it with similar products",
        "Comparez-le à des produits proches",
    ),
    ("What do the reviews say?", "Que disent les avis\u{A0}?"),
    ("What is this page for?", "À quoi sert cette page\u{A0}?"),
    ("Show me a simple example", "Montrez-moi un exemple simple"),
    (
        "What are the usual mistakes?",
        "Quelles sont les erreurs fréquentes\u{A0}?",
    ),
    ("Suggested questions", "Questions proposées"),
    ("Reading this page", "Lecture de cette page"),
    ("Reading one page", "Lecture d’une page"),
    ("Reading {} pages", "Lecture de {} pages"),
    ("Searching the web", "Recherche sur le web"),
    ("Preparing the answer", "Préparation de la réponse"),
    ("Stopped before the end", "Arrêtée avant la fin"),
    (
        "AERO never asks again by itself",
        "AERO ne repose jamais une question tout seul",
    ),
    ("One page found on the web", "Une page trouvée sur le web"),
    ("{} pages found on the web", "{} pages trouvées sur le web"),
    ("Nothing found on the web", "Rien trouvé sur le web"),
    ("From one web page", "D’après une page web"),
    ("From {} web pages", "D’après {} pages web"),
    ("From this page", "D’après cette page"),
    (
        "From this page and one web page",
        "D’après cette page et une page web",
    ),
    (
        "From this page and {} web pages",
        "D’après cette page et {} pages web",
    ),
    ("From {}", "D’après {}"),
    ("From {} and one web page", "D’après {} et une page web"),
    ("From {} and {} web pages", "D’après {} et {} pages web"),
    ("See on {}", "Voir sur {}"),
    ("Continue on", "Continuer sur"),
    (
        "Your question goes there without the page.",
        "Votre question y part sans la page.",
    ),
    (
        "This question had no answer",
        "Cette question est restée sans réponse",
    ),
    (
        "No AI account was connected at the time.",
        "Aucun compte d’IA n’était connecté à ce moment-là.",
    ),
    (
        "Your {} free questions for today are used up",
        "Vos {} questions gratuites du jour sont épuisées",
    ),
    (
        "Today’s free questions are used up",
        "Les questions gratuites du jour sont épuisées",
    ),
    (
        "New ones come every day.",
        "De nouvelles arrivent chaque jour.",
    ),
    ("New ones come at {}.", "De nouvelles arrivent à {}."),
    (
        "The free models are busy",
        "Les modèles gratuits sont très demandés",
    ),
    (
        "Many people are using them right now.",
        "Beaucoup de personnes s’en servent en ce moment.",
    ),
    ("Try again in a moment.", "Réessayez dans un instant."),
    (
        "Google AI and ChatGPT can answer for free, on their own site.",
        "Google IA et ChatGPT peuvent répondre gratuitement, sur leur propre site.",
    ),
    (
        "Until then, Google AI and ChatGPT answer for free on their own site.",
        "D’ici là, Google IA et ChatGPT répondent gratuitement sur leur propre site.",
    ),
    (
        "Your account blocks the free models",
        "Votre compte bloque les modèles gratuits",
    ),
    (
        "Allow free models in the privacy settings of {}, then ask again.",
        "Autorisez les modèles gratuits dans les réglages de confidentialité de {}, puis reposez la question.",
    ),
    (
        "Your account has a negative balance",
        "Votre compte a un solde négatif",
    ),
    (
        "{} refuses even free models until it is above zero.",
        "{} refuse même les modèles gratuits tant qu’il n’est pas repassé au-dessus de zéro.",
    ),
    ("Open the settings", "Ouvrir les réglages"),
    ("AERO couldn’t connect", "AERO n’a pas pu se connecter"),
    (
        "Check your Wi-Fi or Ethernet connection, then ask again.",
        "Vérifiez votre connexion Wi-Fi ou Ethernet, puis reposez la question.",
    ),
    (
        "The answer couldn’t be read",
        "La réponse n’a pas pu être lue",
    ),
    (
        "Ask again, or word the question differently.",
        "Reposez la question, ou formulez-la autrement.",
    ),
    ("Accept in the {} tab", "Acceptez dans l’onglet {}"),
    (
        "AERO brings you back here, and the answer continues by itself.",
        "AERO vous ramène ici, et la réponse reprend toute seule.",
    ),
    ("Open that tab again", "Rouvrir cet onglet"),
    ("Connect a free AI", "Connectez une IA gratuite"),
    (
        "It writes the answers from the pages AERO finds. Once only: pick your account, accept, and AERO brings you back here. Up to 50 questions a day with {}, no payment card, adults only.",
        "Elle rédige les réponses à partir des pages trouvées par AERO. Une seule fois\u{A0}: choisissez votre compte, acceptez, et AERO vous ramène ici. Jusqu’à 50 questions par jour avec {}, sans carte bancaire, réservé aux adultes.",
    ),
    (
        "Your questions go to a web search, Parallel or Exa, then with the pages found to {} and to the company that runs the model, which may keep them and learn from them. The page you have open only goes to a company that keeps nothing.",
        "Vos questions partent vers une recherche web, Parallel ou Exa, puis avec les pages trouvées chez {} et chez l’hébergeur du modèle, qui peut les garder et s’en servir pour l’améliorer. La page que vous avez ouverte ne part que chez un hébergeur qui ne garde rien.",
    ),
    ("Continue with Google", "Continuer avec Google"),
    ("GitHub or email", "GitHub ou e-mail"),
    // Champ d'un nouvel onglet, réglages de la recherche.
    (
        "Ask a question or enter an address",
        "Poser une question ou saisir une adresse",
    ),
    ("Enter goes to", "Entrée cherche avec"),
    (
        "In the bar, Tab picks another one for a single search. Google AI and ChatGPT open on their own site, for free. An address always opens.",
        "Dans la barre, Tab en choisit un autre pour une seule recherche. Google IA et ChatGPT s’ouvrent sur leur propre site, gratuitement. Une adresse s’ouvre toujours.",
    ),
    ("Search predictions", "Prédictions de recherche"),
    (
        "{} receives a search as you type it. AERO holds back what looks like a web address, an email, a password or a phone number.",
        "{} reçoit la recherche pendant que vous la tapez. AERO retient ce qui ressemble à une adresse web, un e-mail, un mot de passe ou un numéro de téléphone.",
    ),
    (
        "{} has none to offer, so nothing is sent while you type.",
        "{} n’en propose pas\u{A0}: rien ne part pendant que vous tapez.",
    ),
    ("AERO’s answers", "Réponses d’AERO"),
    (
        "Free with your own {} account: up to 50 questions a day, no card, 18 and over.",
        "Gratuites avec votre compte {}\u{A0}: jusqu’à 50 questions par jour, sans carte, dès 18 ans.",
    ),
    (
        "Your question goes to a web search, Parallel or Exa, then to {} with the results and the page open beside the assistant. Without a page, the company that runs the model may keep your question and learn from it.",
        "Votre question part vers une recherche web, Parallel ou Exa, puis vers {} avec les résultats et la page ouverte à côté de l’assistant. Sans page, l’hébergeur du modèle peut garder votre question et s’en servir pour l’améliorer.",
    ),
    (
        "{} is waiting for your agreement in its own tab.",
        "{} attend votre accord dans son onglet.",
    ),
    ("Connected to {}.", "Compte {} connecté."),
    (
        "Connected to {}. Questions left today: {} of {}.",
        "Compte {} connecté. Questions restantes aujourd’hui\u{A0}: {} sur {}.",
    ),
    ("Show the tab", "Voir l’onglet"),
    ("Disconnect", "Déconnecter"),
    (
        "You are signed in. Your question opens there, and ChatGPT waits for one more Enter.",
        "Compte connecté. Votre question s’y ouvre, et il faut encore appuyer sur Entrée.",
    ),
    (
        "Your question opens on its site, with your free account or without one. Once you are signed in, ChatGPT waits for one more Enter.",
        "Votre question s’ouvre sur son site, avec votre compte gratuit ou sans compte. Une fois connecté, il faut encore appuyer sur Entrée.",
    ),
    ("Sign in", "Se connecter"),
    // Barre de recherche : destinations et prédictions.
    ("Ask AERO", "Demander à AERO"),
    ("Google AI", "Google IA"),
    ("Ask Google AI", "Demander à Google IA"),
    ("Ask ChatGPT", "Demander à ChatGPT"),
    ("Search with {}", "Rechercher sur {}"),
    ("change", "changer"),
    // Assistant : bouton, panneau et raccourci.
    ("Ask about this page", "Poser une question sur cette page"),
    ("Ctrl+Shift+A", "Ctrl+Maj+A"),
    (
        "The conversation is on this page",
        "La conversation est sur cette page",
    ),
    ("Open the assistant", "Ouvrir l’assistant"),
    ("Close the assistant", "Fermer l’assistant"),
    ("Assistant opened", "Assistant ouvert"),
    ("Assistant closed", "Assistant fermé"),
    (
        "The assistant couldn’t be opened",
        "L’assistant n’a pas pu s’ouvrir",
    ),
    (
        "The assistant stopped. Open it again to carry on",
        "L’assistant s’est arrêté. Rouvrez-le pour continuer",
    ),
    // Assistant : messages et compte.
    ("Answer copied", "Réponse copiée"),
    ("Your account is connected", "Votre compte est connecté"),
    (
        "The account couldn’t be connected. Try again.",
        "Le compte n’a pas pu être connecté. Réessayez.",
    ),
    ("Account disconnected", "Compte déconnecté"),
    (
        "AERO can’t read this page",
        "AERO ne peut pas lire cette page",
    ),
    (
        "Its text is out of reach, as in some PDFs, or still loading. Ask again, or remove the page above to search the web instead.",
        "Son texte est inaccessible, comme dans certains PDF, ou se charge encore. Reposez la question, ou retirez la page en haut pour chercher sur le web.",
    ),
    // Protection et navigation privée.
    ("Ctrl+Shift+N", "Ctrl+Maj+N"),
    ("Private browsing", "Navigation privée"),
    ("AERO ({})", "AERO ({})"),
    ("Private window", "Fenêtre privée"),
    (
        "Close the private window first",
        "Fermez d’abord la fenêtre privée",
    ),
    ("Close this window", "Fermer cette fenêtre"),
    (
        "The private window couldn’t be opened",
        "La fenêtre privée n’a pas pu s’ouvrir",
    ),
    (
        "This page opens in a normal window",
        "Cette page s’ouvre dans une fenêtre normale",
    ),
    (
        "AERO forgets this window when you close it",
        "AERO oublie cette fenêtre quand vous la fermez",
    ),
    (
        "Passwords are changed in a normal window",
        "Les mots de passe se modifient dans une fenêtre normale",
    ),
    (
        "Favourites are changed in a normal window",
        "Les favoris se modifient dans une fenêtre normale",
    ),
    (
        "A private window has a single space",
        "Une fenêtre privée n’a qu’un espace",
    ),
    (
        "When you close this window, AERO forgets its history, cookies and sign-ins. Your downloads stay. Sites, your internet provider, and your school or employer can still see what you visit.",
        "Quand vous fermez cette fenêtre, AERO oublie son historique, ses cookies et ses connexions. Vos téléchargements restent. Les sites, votre fournisseur d’accès et votre école ou employeur peuvent toujours voir ce que vous visitez.",
    ),
    (
        "Ads and trackers allowed here",
        "Publicités et traqueurs permis ici",
    ),
    (
        "Ads and trackers blocked",
        "Publicités et traqueurs bloqués",
    ),
    (
        "Other sites’ cookies allowed here",
        "Cookies des autres sites permis ici",
    ),
    (
        "Other sites’ cookies blocked",
        "Cookies des autres sites bloqués",
    ),
    ("1 ad or tracker blocked", "1 publicité ou traqueur bloqué"),
    (
        "{} ads and trackers blocked",
        "{} publicités et traqueurs bloqués",
    ),
    ("Erase site data?", "Effacer les données des sites\u{A0}?"),
    (
        "Every site signs you out and forgets your choices.",
        "Chaque site vous déconnecte et oublie vos choix.",
    ),
    (
        "Your history, favourites and passwords stay in AERO.",
        "Votre historique, vos favoris et vos mots de passe restent dans AERO.",
    ),
    ("Erase", "Effacer"),
    (
        "Sites have forgotten you. AERO erases the rest when it next starts",
        "Les sites vous ont oublié. AERO efface le reste à son prochain démarrage",
    ),
    ("Dangerous site", "Site dangereux"),
    (
        "A public list says this site steals passwords or tricks people. AERO didn’t open it.",
        "Une liste publique signale ce site pour vol de mots de passe ou tromperie. AERO ne l’a pas ouvert.",
    ),
    ("Open anyway", "Ouvrir quand même"),
    ("Protection", "Protection"),
    ("Block ads and trackers", "Bloquer publicités et traqueurs"),
    (
        "Pages carry less, and fewer companies follow you from one site to the next.",
        "Les pages sont plus légères, et moins d’entreprises vous suivent d’un site à l’autre.",
    ),
    (
        "Block cookies from other sites",
        "Bloquer les cookies des autres sites",
    ),
    (
        "The site you visit keeps its own. The ads and buttons placed on it don’t get theirs.",
        "Le site visité garde les siens. Les publicités et les boutons posés dessus n’ont pas les leurs.",
    ),
    ("Warn about dangerous sites", "Avertir des sites dangereux"),
    (
        "AERO compares each address, on this PC, with public lists of sites known to steal passwords or trick people. No list knows them all.",
        "AERO compare chaque adresse, sur ce PC, à des listes publiques de sites connus pour voler des mots de passe ou tromper. Aucune liste ne les connaît tous.",
    ),
    ("Sites left alone", "Sites laissés tels quels"),
    (
        "Ads and other sites’ cookies are allowed there. To add one, open it and click the icon before its address.",
        "Les publicités et les cookies d’autres sites y sont permis. Pour en ajouter un, ouvrez-le et cliquez sur l’icône devant son adresse.",
    ),
    ("Protect {} again", "Protéger de nouveau {}"),
    ("None", "Aucun"),
    ("Site data", "Données des sites"),
    (
        "Cookies, sign-ins and files that sites keep on this PC.",
        "Cookies, connexions et fichiers que les sites gardent sur ce PC.",
    ),
];

/// La page, ses phrases en français. Une phrase inconnue reste en anglais.
pub fn page(html: &str) -> String {
    each(html, |text| {
        say(text).unwrap_or_else(|| {
            missed(text);
            text.into()
        })
    })
}

/// Remplace chaque texte de la page, et ce que lit un lecteur d'écran. Une balise `translate="no"`
/// et le texte qui la suit restent tels quels.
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
    let mut kept = false;
    // Chaque morceau est un texte, puis sa balise. `escape_html` garde « > » hors des attributs.
    for part in html.split_inclusive('>') {
        let (text, tag) = part.split_at(part.find('<').unwrap_or(part.len()));
        out += &if kept { text.into() } else { told(text) };
        kept = tag.contains(" translate=\"no\"");
        if kept {
            out += tag;
            continue;
        }
        let mut tag = tag.to_string();
        for name in [" aria-label=\"", " title=\"", " placeholder=\""] {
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
    let one = |text: &str| {
        // « This is version {}. » convient aussi à une phrase plus longue : la plus précise gagne.
        let fits = WORDS
            .iter()
            .filter_map(|(en, fr)| Some((en.len(), fill(text, en, fr)?)));
        let filled = || fits.max_by_key(|(len, _)| *len).map(|(_, said)| said);
        known(text).map(String::from).or_else(filled)
    };
    one(text).or_else(|| {
        let all = text.split_inclusive(". ").map(|part| one(part.trim_end()));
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
    use crate::ai::{Finder, Mind};
    use crate::app::dates::{DAY, unix_now};
    use crate::app::state::{Bookmark, Download, Fetch, Progress, Source, Summary};
    use crate::import::{Browser, Profile};
    use crate::lang::{same, take_missed};
    use crate::navigation::{CRASHED, Engine, Page, error_page_url, escape_html, percent_encode};
    use crate::pages::talk::tests::desks;
    use crate::pages::{Link, Rendered, Snapshot, render, respond};
    use crate::settings::{ENGINE, target_arch_label};
    use crate::update::Status;
    use crate::vault::{DRAFT, Overview, Report};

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
        // Une balise réservée garde son texte et ses attributs, pas ce qu'il y a après elle.
        let own = "<b translate=\"no\" title=\"Yes\">Yes</b>";
        assert_eq!(page(&format!("{own}Yes")), format!("{own}Oui"));
    }

    /// Chaque page dans tous ses états. `own` est partout où va une donnée de la personne.
    fn pages(own: &str) -> Vec<(String, Snapshot)> {
        let url = "https://exemple.fr/";
        let link = |at| Link {
            title: own.into(),
            url: url.into(),
            at,
        };
        let found = |bookmarks, visits| Progress::Done(Summary { bookmarks, visits });
        let states = [
            Progress::Idle,
            Progress::Running,
            Progress::Failed,
            found(0, 0),
            found(1, 1),
            found(214, 1830),
        ];
        // Deux profils par navigateur : leur nom est alors montré.
        let browsers = Browser::ALL.into_iter().flat_map(|b| [b, b]);
        let sources = browsers.zip(states.into_iter().cycle());
        let sources = sources.map(|(browser, progress)| Source {
            profile: Profile {
                browser,
                name: own.into(),
                path: "".into(),
                icon: String::new(),
            },
            progress,
        });
        let file = |(id, state, total)| Download {
            id,
            url: url.into(),
            path: format!("C:\\{own}\\{own}"),
            received: 1_400_000,
            total,
            speed: 1000,
            state,
        };
        let now = unix_now();
        let mut full = Snapshot {
            french: true,
            favorites: (0..12).map(link).collect(),
            history: [0, 1, 2, 40].map(|days| link(now - days * DAY)).to_vec(),
            bookmarks: vec![Bookmark {
                folder: own.into(),
                link: link(0),
            }],
            sources: sources.collect(),
            downloads: [
                (1, Fetch::Running, 2_100_000_000),
                (2, Fetch::Running, 0),
                (3, Fetch::Paused, 2_000_000),
                (4, Fetch::Done, 1),
                (5, Fetch::Stopped, 1),
                (6, Fetch::Failed, 1),
            ]
            .map(file)
            .to_vec(),
            folder: own.into(),
            ..Default::default()
        };
        full.passwords = Overview {
            logins: [own, "", DRAFT]
                .map(|user| (1, url.into(), user.into()))
                .to_vec(),
            never: vec![url.into()],
            found: Some(own.into()),
            report: Some(Report {
                added: 3,
                same: 2,
                skipped: 1,
                kept: 4,
                file: Some(own.into()),
            }),
            ..Default::default()
        };
        let mut other = Snapshot {
            default: true,
            ..full.clone()
        };
        other.options.history = false;
        other.history = (0..501).map(link).collect();
        other.passwords.open = true;
        other.passwords.logins.truncate(1);
        other.passwords.report = Some(Report {
            added: 1,
            same: 1,
            kept: 1,
            ..Default::default()
        });
        let mut empty = Snapshot {
            french: true,
            ..Default::default()
        };
        empty.passwords.locked = true;
        let version = || "1.2.3".to_string();
        let updates = [
            Status::Unmanaged,
            Status::Checking,
            Status::Latest,
            Status::Found(version()),
            Status::Fetching(version(), 40),
            Status::Ready(version()),
            Status::Failed,
        ];
        let updates = updates.map(|update| Snapshot {
            update,
            ..empty.clone()
        });
        // Chaque destination, et chaque état des comptes d'IA.
        let mut asked = Vec::new();
        for (finder, mind) in [
            (Finder::Aero, Mind::Linking),
            (Finder::ChatGpt, Mind::Ready(None)),
            (Finder::Engine, Mind::Ready(Some((38, 50)))),
        ] {
            let mut data = empty.clone();
            data.options.finder = finder;
            data.options.engine = Engine::Startpage;
            data.chatgpt = finder == Finder::Engine;
            data.desk.mind = mind;
            asked.push(data);
        }
        let mut all = Vec::new();
        for data in [full, other, empty].into_iter().chain(updates).chain(asked) {
            all.extend(Page::ALL.map(|page| (page.url(), data.clone())));
        }
        for desk in desks(own) {
            let data = Snapshot {
                french: true,
                chatgpt: true,
                desk,
                ..Default::default()
            };
            all.extend([Page::Ask, Page::Chat].map(|page| (page.url(), data.clone())));
        }
        for code in [-105, -106, -7, -102, -200, -2, CRASHED] {
            all.push((
                error_page_url(code, url),
                Snapshot {
                    french: true,
                    ..Default::default()
                },
            ));
        }
        all
    }

    fn shown(url: &str, data: &Snapshot) -> Rendered {
        render(url, data).expect("page")
    }

    #[test]
    fn no_page_leaves_a_word_in_english() {
        // Tous les textes, y compris ceux que la page a traduits elle-même.
        let texts = |url: &str, data: &Snapshot| {
            let Rendered { title, main, .. } = shown(url, data);
            let mut all = vec![title.to_string()];
            each(&main.replace(" translate=\"no\"", ""), |text| {
                all.push(text.into());
                String::new()
            });
            all
        };
        for (url, data) in pages("§") {
            let french = texts(&url, &data);
            assert_eq!(shown(&url, &data).lang, "fr");
            let english = texts(
                &url,
                &Snapshot {
                    french: false,
                    ..data
                },
            );
            assert_eq!(french.len(), english.len(), "{url}");
            for (en, fr) in english.iter().zip(&french) {
                // Adresse, donnée de la personne, nom de fabrique, pastille ou code d'erreur.
                // Un renvoi se lit « 1, exemple.fr ».
                let site = en.trim_start_matches("1, ");
                let own = !site.contains(' ') && (en.contains('§') || en.contains("exemple.fr"));
                let code = en.starts_with("ERR_") || en.starts_with("Code -");
                let about = [ENGINE, target_arch_label(), env!("CARGO_PKG_VERSION")];
                let kept = own || code || same(en) || about.contains(&en.as_str());
                assert!(en != fr || kept, "{url} sans traduction : {en}");
            }
        }
        let missed = take_missed();
        let missed: Vec<_> = missed.iter().filter(|text| !same(text)).collect();
        assert!(missed.is_empty(), "sans traduction : {missed:#?}");
    }

    #[test]
    fn what_belongs_to_the_person_is_never_translated() {
        // Un favori, un fichier, un dossier ou un compte nommé comme une phrase d'AERO.
        let hostile = "\"><b title=\"Yes\">Yes";
        for own in [
            "Search",
            "Yes",
            "No downloads",
            "Version 2 is available.",
            hostile,
        ] {
            for ((url, named), (_, marked)) in pages(own).iter().zip(&pages("§")) {
                let marked = shown(url, marked).main.replace('§', &escape_html(own));
                assert!(
                    shown(url, named).main == marked.replace("%C2%A7", &percent_encode(own)),
                    "{url} {own}"
                );
            }
        }
    }

    #[test]
    fn the_script_of_a_page_is_the_same_in_both_languages() {
        let script = |french| {
            let data = Snapshot {
                french,
                ..Default::default()
            };
            let body = respond("aero://settings/", &data).body;
            let script = body
                .split("<script")
                .nth(1)
                .unwrap_or_default()
                .split_once('>');
            script.map(|(_, script)| script.to_string())
        };
        assert!(script(true).is_some_and(|text| text.contains("dataset.unit")));
        assert_eq!(script(true), script(false));
    }

    #[test]
    fn the_table_says_each_thing_once_and_keeps_its_holes() {
        let mut seen = std::collections::HashSet::new();
        for (en, fr) in WORDS {
            assert!(seen.insert(en), "en double : {en}");
            assert_eq!(en.matches("{}").count(), fr.matches("{}").count(), "{en}");
            // Remplie, chaque phrase retrouve sa traduction et non celle d'une phrase voisine.
            let filled = |text: &str| text.replace("{}", "7");
            assert_eq!(say(&filled(en)), Some(filled(fr)), "{en}");
            // Apostrophe et espaces du français : jamais ceux du clavier.
            assert!(!fr.contains(['\'', '"']) && !fr.contains("« "), "{fr}");
            for (at, _) in fr.match_indices([':', ';', '?', '!', '»']) {
                assert!(fr[..at].ends_with(['\u{A0}', '\u{202F}']), "{fr}");
            }
        }
    }
}

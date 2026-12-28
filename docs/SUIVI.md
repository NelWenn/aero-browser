# Suivi d'AERO

Mis à jour : 28 décembre 2026

AERO se souvient maintenant de tout : onglets, groupes, espaces, favoris et historique reviennent au redémarrage. Les onglets se déplacent à la souris, les téléchargements fonctionnent, la page Paramètres agit et le clic droit a les couleurs d'AERO. La fenêtre a les boutons de Windows 11, AERO a son logo et parle français ou anglais, selon Windows. La navigation et l'adresse sont maintenant en haut de la page, et la barre latérale a trois modes : dépliée, compacte et immersive. Les favoris du haut se gèrent entièrement : clic droit, glisser, ou page Favoris. Le chargement d'une page ne fait plus saccader l'interface, et AERO a deux allures : Cruise, animée et instantanée, et Glide, qui libère la mémoire pour jouer. AERO a maintenant son installateur, un accueil en sept étapes, l'import depuis les autres navigateurs, ses propres mots de passe chiffrés et des mises à jour automatiques. La 0.2.0 bêta est publiée sur GitHub avec ses installateurs. Depuis, les favoris du haut sont devenus de vrais onglets, à la couleur de leur logo, qui gardent la musique mais rendent leur mémoire ; la barre latérale a un nouveau verre et de vraies transitions ; le moteur de recherche se choisit parmi neuf. La 0.3.0 bêta les a apportés. Nouveau dans la 0.4.0 bêta : la barre prédit ce que tu cherches et te laisse choisir entre l'IA d'AERO, ton moteur et ChatGPT ; l'IA répond avec de vraies sources, et une bulle en haut à droite ouvre un assistant qui lit la page. Depuis, le nouvel onglet est devenu un paysage vivant, Panorama : chaque dossier de sites y a son endroit, et rien de l'historique ne s'y voit. Il est essayé sous Windows et publié dans la 0.5.0 bêta. Nouveau dans la 0.6.0 bêta : AERO bloque de lui-même les publicités, les traqueurs et les cookies des autres sites, avertit avant un site dangereux, et ouvre des fenêtres privées qui oublient historique, cookies et connexions à la fermeture. Aucune de ses économies ne touche plus la page affichée. L'accueil suit l'heure et la météo, montre un agenda si tu le veux, et bouge maintenant au rythme de l'écran. Il a quatre paysages au choix : la Côte, les Toits de Paris, la Forêt de Fontainebleau et les Sommets. Prochain travail : les essais sur plusieurs écrans et sur un vrai PC x64.

<!-- Lu par « AERO Suivi.exe ». [x] fait et vérifié, [~] en cours, [ ] à faire. -->

## Étape 0 : prototypes
- [x] Dessin natif et icônes Lucide
- [x] Barre de titre et menus au-dessus des pages
- [x] Banc d'essai avec 10, 30 et 50 onglets
- [x] Essai du pont sécurisé des pages internes

## Étape 1 : fenêtre et identité visuelle
- [x] Fenêtre translucide et page flottante arrondie
- [x] Navigation et adresse en haut de la page, avec les boutons de Windows 11
- [x] Barre latérale dépliée, compacte et immersive
- [x] Thèmes clair, sombre et système
- [x] Menus, ombres et animations
- [x] Dessin par la carte graphique, au rythme de l'écran
- [x] Mode immersif : la barre latérale flotte au-dessus de la page au survol du bord
- [x] Logo, identité visuelle et icône du programme
- [ ] Essais sur plusieurs écrans et aux échelles 125 et 150 %

## Étape 2 : onglets, groupes et espaces
- [x] Ouvrir, fermer, épingler et rouvrir un onglet
- [x] Pages gardées actives selon la mémoire, les autres en veille
- [x] Nouvel onglet préparé d'avance
- [x] Mode Glide : onglets déchargés après une minute, ni animation ni transparence
- [x] Son en arrière-plan : la vidéo masquée garde le son et enchaîne, sans décoder ses images
- [x] Une page déchargée revient à la même hauteur et à la même seconde
- [x] Onglets gardés s'ils contiennent un texte tapé
- [x] Six favoris ouverts puis quittés : 320 Mo après cinq minutes, contre 258 sans favori et 880 au plus haut
- [x] Transitions : le sélecteur glisse, la ligne s'ouvre et se referme, sans éclair
- [x] Espaces de travail et groupes repliables
- [x] Question avant de quitter une page avec un brouillon
- [x] Déplacer les onglets à la souris
- [x] Créer, renommer et dissoudre un groupe
- [x] Renommer, colorer et supprimer un espace

## Étape 3 : navigation et barre d'adresse
- [x] Précédent, suivant, actualiser et arrêter
- [x] Barre de commande avec suggestions
- [x] Menu principal et raccourcis clavier
- [x] Pages d'erreur
- [x] Chargement sans saccade de l'interface
- [x] Informations de sécurité du site
- [x] Menu « Coller et aller » de la barre d'adresse
- [x] Choix du moteur de recherche parmi neuf
- [x] Prédictions du moteur choisi pendant la frappe, désactivables
- [x] Choix de la destination dans la barre (AERO, moteur, Google IA, ChatGPT) et de celle par défaut dans les Paramètres
- [x] Recherche avec une IA, à la manière de Dia : vraies sources et réponse en direct. Confirmée par le propriétaire avec son compte
- [x] Google IA et ChatGPT à un clic de chaque réponse, sur leur propre site, gratuits et sans attente
- [x] Modèles gratuits saturés ou muets : AERO passe de lui-même au suivant, trois essais, puis Google IA en bouton principal. Relais essayés avec un faux service ; vraie réponse confirmée par le propriétaire
- [x] Connexion avec Google dès l'accueil : AERO va droit chez Google, puis revient seul. Confirmée par le propriétaire avec son compte
- [x] Google moteur de recherche par défaut
- [~] Assistant de page : résumé, questions, comparaison avec le web. Essayé avec un faux service d'IA ; reste une vraie page avec un vrai compte
- [x] Plantage sur ChatGPT et les sites qui proposent « Continuer en tant que… » avec Google : corrigé
- [~] ChatGPT : ouvre et pose la question. Essayé sans compte ; reste un compte connecté

## Étape 4 : favoris, historique et téléchargements
- [x] Page Nouvel onglet
- [x] Nouvelle page d'accueil « Panorama » : un paysage où chaque dossier de sites a son endroit, avec l'heure, la recherche et les sites souvent ouverts
- [x] Personnaliser sur place : ranger, renommer, créer, supprimer et rétablir un dossier ; couleur, apparence, vent
- [x] Rien de l'historique à l'écran : ni titre, ni image, ni recherche. Un site proposé se masque d'un clic
- [x] Le ciel de l'accueil suit l'heure, le lever et le coucher du soleil, et la saison
- [x] Accueil au rythme de l'écran : 120 images par seconde au repos, 119 en passant d'une catégorie à l'autre (76 avant)
- [x] La météo ne saute plus quand on glisse d'une catégorie à l'autre : ciel, pluie, neige et brume restent vivants en route
- [x] Recherche de l'accueil : le champ se déroule en barre de verre, et se replie avec Échap
- [x] Météo dans le paysage : pluie, neige qui se pose sur le verre, brouillard, orage, nuages et vent de la ville
- [x] Trois nouveaux paysages au choix, à côté de la Côte : Toits de Paris, Forêt de Fontainebleau et Sommets
- [x] Changer de paysage sans figer l'écran : 113 images par seconde (68 avant)
- [ ] Accueil : supprimer l'arrêt bref (0,2 s) qui peut suivre l'ouverture d'un onglet
- [x] Widget Météo (Open-Meteo), éteint au départ
- [x] Widget Agenda : adresse Google ou iCloud, chiffrée par Windows, essayé avec les jours fériés de chacun
- [ ] Agenda : un vrai agenda privé Google, iCloud et Outlook
- [ ] Panorama : lecteur d'écran, contraste élevé dans Windows et vrai PC x64
- [x] Favoris enregistrés
- [x] Favoris du haut : de vrais onglets qui ne se ferment pas, à la couleur de leur logo
- [x] YouTube, Gmail, Figma, Spotify, Amazon et Google Docs au départ
- [x] Favoris du haut : ranger à la souris, renommer, changer d'adresse, envoyer dans un autre espace, retirer
- [x] Historique, et onglets retrouvés au redémarrage
- [x] Téléchargements
- [x] Page Paramètres
- [x] Actions sécurisées dans les pages internes

## Étape 5 : finitions
- [x] Mode Glide : dégradés et ombres des pages sans taches
- [x] Pas d'éclair blanc entre deux pages d'AERO en thème sombre
- [x] Interface en français ou en anglais, selon Windows, réglable
- [x] Nouveau verre : transparence, lumière et grain doux
- [x] Menu du clic droit aux couleurs d'AERO
- [ ] Narrateur et contraste élevé
- [ ] Fluidité mesurée sur un vrai PC
- [ ] Validation sur un PC Windows x64

## Étape 6 : installation et arrivée
- [x] Installateur « Marée » : ouverture sur tout l'écran calée sur le son, puis l'encre reste dans la fenêtre, qui ne bouge pas
- [x] « L'envol », le passage de l'installateur à AERO : la carte devient la page d'accueil, une vague la découvre et la barre latérale se déplie
- [x] Animations fluides : 115 images par seconde à l'ouverture et pendant l'installation, 50 à 60 pendant l'envol vers AERO, sans arrêt visible
- [x] Installateur et accueil en français ou en anglais, selon la langue de Windows
- [x] Bouton « Tester l'installateur » dans AERO Suivi, dans un dossier à part
- [x] Accueil en sept étapes, dans la même encre que l'installateur : compte Google (facultatif), import, mots de passe, couleur et apparence, Cruise ou Glide, navigateur par défaut et mises à jour
- [x] Import automatique des favoris et de l'historique, essayé avec Chrome et Firefox
- [ ] Même essai avec de vrais profils Edge, Brave et Zen
- [x] Mots de passe : import CSV (Apple, autres gestionnaires), remplissage, enregistrement, mot de passe solide
- [ ] Windows Hello essayé sur un PC où il est configuré
- [x] Apparence : couleur, transparence, grain, densité, thème
- [~] Mises à jour depuis GitHub : automatiques, signalées ou désactivées. Essayées avec un serveur local ; reste à voir une vraie mise à jour, vers la 0.6.0
- [x] Désinstallation, avec ou sans les données
- [ ] Installateur signé, sans avertissement de Windows
- [ ] Synchronisation directe avec Mots de passe d'Apple : impossible aujourd'hui, Apple n'ouvre rien

## Étape 7 : protection et navigation privée
- [x] Publicités et traqueurs bloqués par défaut, avec les listes d'EasyList, Liste FR et uBlock
- [x] Cookies des autres sites bloqués, et signal « ne vendez pas mes données » envoyé
- [x] Avertissement avant un site dangereux, avec « Ouvrir quand même »
- [x] Un clic sur l'icône devant l'adresse : nombre de demandes bloquées, et interrupteur pour ce site
- [x] Fenêtre privée (Ctrl+Maj+N) : un AERO à part, en mémoire. Aucune trace retrouvée sur le disque, ouverte ou fermée
- [x] « Données des sites : Effacer » dans les Paramètres
- [x] Les sites restés en http s'ouvrent de nouveau
- [x] WebGL et sites animés : même rendu et même fluidité avec ou sans le bloqueur, en Cruise comme en Glide
- [x] Mémoire de Glide mesurée de nouveau, sans plus brider la page affichée : 805 Mo avec quinze sites et YouTube affiché, contre 1 626 en Cruise
- [x] Licences de tout ce qu'AERO contient, livrées avec le programme
- [ ] Connexion à un vrai compte et paiement avec le bloqueur, sur des sites courants
- [ ] Pub sur YouTube : laissée telle quelle, YouTube ralentit les bloqueurs

# Décisions techniques — AERO

## ADR-001 : `cef-rs` verrouillé en `=158.1.1+158.0.7`
- **Choix** : dépendance exacte `cef = "=158.1.1+158.0.7"` (CEF `158.0.7` / Chromium `158.0.8127.108`).
- **Raison** : les binaires officiels précompilés existent à l'identique pour `windowsarm64` (`cef_windows_aarch64`) et `windows64` (`cef_windows_x86_64`), ainsi que les bindings Rust pour les deux cibles.
- **Écarté** : compiler Chromium depuis ses sources (coût excessif et inutile).

## ADR-002 : Fenêtre native Win32 directe (`windows-sys 0.61`)
> Les contrôles `BUTTON` et la barre d'adresse provisoire sont remplacés par la coque dessinée (ADR-009). Le reste demeure.

- **Choix** : fenêtre `HWND` native avec contrôles Win32 standards (`EDIT` + `BUTTON`) et navigateur enfant en `RuntimeStyle::ALLOY`.
- **Raison** : zéro dépendance graphique tierce (`windows-sys 0.61` est déjà embarqué par `cef`), contrôle direct de `WM_SIZE`, `WM_DPICHANGED`, `WM_CLOSE`, du focus et du clavier. Idéal pour la phase de fondations sans figer la future UI.
- **Écarté** : `egui` / `winit` à ce stade (complexité et surcoût prématurés).

## ADR-003 : Sandbox Windows activé par défaut (`bootstrap.exe` + `AERO.dll`)
- **Choix** : feature `default = ["sandbox"]`, cible `[lib] crate-type = ["cdylib"]` exportant `RunWinMain`, packagée avec `bootstrap.exe` de CEF renommé `AERO.exe` et `aero.dll` renommée `AERO.dll`.
- **Raison** : respecte le modèle officiel de sécurité Chromium / `cef-rs 158` sans désactiver le sandbox.
- **Conséquence** : nécessite l'exécution depuis un disque NTFS local (`%LOCALAPPDATA%\AERO\`) plutôt que depuis un dossier réseau.

## ADR-004 : `Arc<Mutex<AeroHandler>>` + `WindowHandle(isize)`
> Remplacée par l'ADR-010.

- **Choix** : `AeroHandler` ne détient jamais `Rc<NativeWindow>`, uniquement une poignée opaque `HWND` résolue sur le thread UI via `IsWindow` + `GWLP_USERDATA`.
- **Raison** : évite tout cycle de référence et tout `Drop` de `Rc` depuis un thread CEF secondaire. La durée de vie de `NativeWindow` est strictement bornée entre `create()` et `WM_NCDESTROY`.

## ADR-005 : Caches et builds sur disque local
- **Choix** : `CARGO_TARGET_DIR = %LOCALAPPDATA%\AERO-Build\target`, `CEF_PATH = %LOCALAPPDATA%\AERO-Build\cef`.
- **Raison** : performances de compilation nettement supérieures sur disque local NTFS, sans polluer le dossier des sources ni mélanger les binaires ARM64 et x64.

## ADR-006 : Édition Rust 2024 et profil `release` équilibré
- **Choix** : `edition = "2024"`, `lto = "thin"`, `codegen-units = 1`, `panic = "abort"`, `strip = false` (conserver les symboles de diagnostic en phase 1).

## ADR-007 : Journalisation applicative logfmt sans dépendance externe
- **Choix** : module `src/logging.rs` en bibliothèque standard uniquement ; fichier `%LOCALAPPDATA%\AERO\logs\aero.log` (logfmt, niveau `INFO` par défaut, `AERO_LOG=debug|info|warn|error`), rotation best-effort à 5 Mio avec un seul `aero.log.old`. Le journal CEF `aero-cef.log` reste inchangé (`WARNING`, `INFO` en mode `DEBUG`).
- **Assainissement des URL** : pour `http` et `https`, seuls le schéma, l'hôte et le port éventuel sont conservés (`schéma://hôte[:port]`). Aucun chemin n'est conservé, même partiellement ; les identifiants, `;jsessionid=…`, la requête et le fragment sont supprimés. L'autorité est validée (hôte ASCII, IPv6 entre crochets, port numérique de 1 à 65535) et une autorité malformée devient `<masque>`. `file:` garde le nom de fichier seul et `data:` ne garde aucun contenu.
- **Raison** : aucune dépendance Cargo supplémentaire, format lisible et filtrable, coût mémoire et disque borné. Les erreurs de rotation sont ignorées et le fichier courant reste utilisé en ajout ; seules une erreur d'ouverture ou d'écriture désactive le journal fichier, sans impact sur le démarrage ou la fermeture. Chaque session se termine par un événement `session_stop` (`code`, `duration_ms` ; `reason` en plus pour la seconde instance `already_running`, `cef_init_failed` et `main_process_unexpected_exit`). Seul le processus navigateur écrit dans `aero.log`.
- **Écarté** : ajouter les crates `log` + implémentation tierce (dépendances et configuration supplémentaires pour un besoin couvert par un module court) ; journal unique mélangeant Rust et CEF (rotation et niveaux distincts).

## ADR-008 : Instance unique CEF via le processus singleton
- **Constat** : depuis CEF 120, `CefInitialize()` utilise un verrou de processus unique par `CefSettings.root_cache_path`. Sans traitement, le lancement d'une seconde instance provoque l'ouverture d'une fenêtre Chrome par défaut et bloque la fermeture de la première instance.
- **Choix** : implémenter `CefBrowserProcessHandler::OnAlreadyRunningAppRelaunch` en retournant `true` (1) et journaliser `instance_relaunch_received` sans la ligne de commande. Dans la seconde instance, détecter `CefInitialize() == false` avec `CefGetExitCode() == CEF_RESULT_CODE_NORMAL_EXIT_PROCESS_NOTIFIED` (24), journaliser `instance_already_running` puis `session_stop code=0 reason=already_running`, et quitter sans `CefShutdown()` ni autre appel CEF.
- **Raison** : conforme à la documentation officielle CEF 158, aucune fenêtre Chromium parasite, sortie propre de la seconde instance et distinction explicite avec un vrai échec d'initialisation (`cef_init_failed` + `session_stop code=1 reason=cef_init_failed`).
- **Écarté** : laisser le comportement par défaut (fenêtre Chrome) ; appeler `CefShutdown()` après un `CefInitialize()` en échec (interdit par CEF).

## ADR-009 : Coque dessinée en Direct2D / DirectWrite, rendu logiciel dans un contexte GDI
> La fenêtre principale est désormais dessinée par la carte graphique (ADR-020). Le rendu logiciel reste celui des surfaces flottantes.

- **Choix** : une cible `ID2D1DCRenderTarget` logicielle, partagée par la fenêtre principale et les surfaces flottantes (`src/ui/render.rs`). Seules les zones invalidées **et visibles** sont recalculées : la région système du contexte exclut les fenêtres enfants (page CEF, champ d'adresse), ce que `GetUpdateRgn` ne fait pas. Le fond de la page est un aplat rempli par GDI. Une minuterie ne tourne que pendant une animation. Crate `windows 0.61` pour les seules interfaces COM (Direct2D, DirectWrite, et UI Automation depuis l'ADR-017), retenue par les mesures de l'étape 0 ; `windows-sys` reste utilisé pour tout le reste de Win32.
- **Raison** : la coque est petite et presque toujours immobile, et la mesure dans l'application départage les trois cibles essayées. Animation de la sidebar, fenêtre de 2720 × 1720 px, Windows ARM64, ordinateur chargé :

| Cible | Une image (médiane / p90) | Intervalle entre images (p90) | Mémoire privée |
| --- | --- | --- | --- |
| Contexte GDI, retenu | 14 / 21–23 ms | 23–25 ms | référence |
| Bitmap persistante + `BitBlt` | 11–13 / 18–21 ms | 26–33 ms | +21 Mo |
| `ID2D1HwndRenderTarget` (GPU) | 4–6 / 47–50 ms | 54–59 ms | +20 à 27 Mo |

- **Piège évité** : isolée, la cible GPU semblait 12 à 20 fois plus rapide. Dans AERO, son `EndDraw` attend Chromium pendant qu'il redimensionne la page (jusqu'à 354 ms), d'où une animation saccadée. Une cible ne se choisit donc pas sur un banc isolé.
- **À refaire** : la comparaison sur un PC x64 avec une carte graphique dédiée : la machine d'essai n'en a pas.
- **Écarté** : DirectComposition (seconde chaîne d'affichage pour une interface statique) ; GDI seul (courbes, dégradés et Segoe UI Variable insuffisants) ; tout cadre d'interface tiers.

## ADR-010 : Modèle pur, événements en file, un seul thread (remplace l'ADR-004)
- **Constat** : `Arc<Mutex<AeroHandler>>` était verrouillé pendant des appels CEF et Win32, qui peuvent rappeler le même gestionnaire : risque d'interblocage dès le deuxième onglet.
- **Choix** : `app::state::State::update(événement) -> effets`, sans Win32 ni CEF. Les rappels CEF et les messages Win32 déposent un événement ; `app::controller` les traite un par un et exécute les effets. Tout vit sur le thread UI de CEF, sans verrou. Aucun emprunt de `RefCell` ne dure pendant un appel CEF ou Win32.
- **Raison** : le cycle de vie des onglets, les raccourcis, les suggestions et les pages internes se testent sans Windows. `cef`, `windows-sys` et `windows` sont déclarés pour la seule cible Windows : `cargo test` s'exécute donc aussi sur le Mac.
- **Écarté** : un gestionnaire par onglet avec état partagé et verrous ; une bibliothèque d'état.

## ADR-011 : Un `Browser` CEF par onglet vivant, trois au plus
> Le plafond dépend maintenant de la mémoire de la machine, et une page « Nouvel onglet » est gardée d'avance (ADR-020). Le reste demeure.

- **Choix** : un onglet ACTIVE et deux WARM ; au-delà, le moins récemment utilisé est PARKED (`Browser` détruit, fiche conservée). Réglage : variable `AERO_WARM_TABS`. L'onglet actif n'est jamais parqué ; un onglet qui se charge ne l'est qu'après les autres, et la page qu'on vient de quitter en dernier. Chaque `Browser` porte une clé ; une notification dont la clé n'a plus d'onglet est ignorée.
- **Raison** : les mesures de l'étape 0 donnent environ 49 Mo privés par onglet vivant et un total stable quel que soit le nombre d'onglets avec ce plafond.
- **Conséquence** : un onglet parqué perd formulaire, défilement et historique de navigation ; il se recharge à son retour. CEF n'indique pas qu'un onglet joue du son : cette protection reste à faire.
- **Clavier** : les fenêtres CEF sont créées avec `WS_EX_NOACTIVATE`. Sans ce style, CEF donne le focus à chaque navigateur créé, même masqué, et les raccourcis se perdent.
- **Veille** : masquer la surface CEF ne suffit pas. La page se croit toujours visible (`document.visibilityState`) et garde ses animations ; `was_hidden` ne vaut que pour le rendu hors écran, et Chromium ne voit pas non plus la réduction de la fenêtre. AERO masque donc aussi la fenêtre que Chromium pose dans cette surface, par `SetWindowPos` : `ShowWindow` ne prévient pas une fenêtre dont le parent est déjà masqué. Vérifié avec une page qui affiche son état.
- **Piège évité** : fermer un navigateur pendant `on_after_created` fait planter `libcef.dll`. Un navigateur dont plus personne ne veut est refermé au tour de boucle suivant.
- **Question « Quitter ce site ? »** : une page qui retient des modifications (`beforeunload`) pose sa question par AERO, dans une surface flottante de la famille des menus. CEF le prévoit : `on_before_unload_dialog` garde le rappel et y répond plus tard. La fenêtre de la page est désactivée jusqu'à la réponse. Le titre nomme le site ; `Entrée` quitte, `Échap` et `Alt+F4` restent sur la page, comme dans Chrome. La question peut surgir en pleine frappe ou sous un double clic : `Entrée`, `Espace` et les clics n'y répondent qu'après une demi-seconde, que chaque lettre tapée prolonge. Une seule question est à l'écran, les autres attendent leur tour. Si Chromium retire lui-même la question, la page reste ouverte : personne n'a accepté de la quitter.
- **Raison** : détruire une page alors que la fenêtre de question de Chromium existe encore fait tomber tout AERO (code `0xFFFF7003`, violation d'accès dans `libcef.dll`, rien dans les journaux). Or Chromium la détruit jusqu'à une seconde après la réponse, ne dit pas laquelle a été donnée, et ferme une page trop lente sous sa propre question. Une première version surveillait cette fenêtre par minuterie : six cas restaient faux, tous dus à cette surveillance. Aucune maquette ne montre cette question ; elle reprend les composants, les couleurs et l'ombre `shadow.dialog` de `UI_DESIGN.md`.
- **Limite** : Chromium n'attend la réponse de la page à `beforeunload` qu'environ une demi-seconde. Une page plus lente, ou un PC saturé, la fait fermer sans tenir compte de la question, comme dans Chrome.
- **Pages du même moteur** : la question d'une page bloque celles qui partagent son moteur (même site, ouvertes l'une par l'autre). AERO interroge donc une par une ses fenêtres indépendantes, puis ses onglets. Restent « Fermer les autres onglets » et « Fermer les onglets à droite », qui interrogent toutes les pages à la fois comme dans Chrome, et un onglet fermé pendant la question d'une fenêtre indépendante du même site : la page bloquée se ferme alors sans poser la sienne.
- **Écarté** : garder tous les onglets vivants ; geler un onglet (absent de l'API CEF 158).

## ADR-012 : Surfaces flottantes en fenêtres superposées
- **Choix** : menus, suggestions, questions, infobulles et notifications sont des fenêtres possédées `WS_EX_LAYERED` dont l'image, ombre comprise, est préparée une fois. À l'ouverture comme à la fermeture, l'animation ne fait varier que l'opacité et la position (4 DIP).
- **Raison** : une fenêtre enfant ne peut pas recouvrir la page CEF ; une fenêtre superposée le peut, et Windows compose l'ombre au-dessus de la page sans rien redessiner.
- **Écarté** : la région GDI du prototype (coins crénelés, pas d'ombre).

## ADR-013 : Pages internes `aero://` sans JavaScript
- **Choix** : sept pages (`newtab`, `favorites`, `history`, `downloads`, `settings`, `about`, `error`) générées par Rust, sans script ni ressource externe, avec une CSP à nonce. Hôtes en liste blanche, chemin interdit. Une page web ne peut ni ouvrir ni charger `aero://`. Les commandes d'une page interne sont de simples liens et formulaires interprétés par la coque.
- **Raison** : à cette étape rien n'exige un pont JavaScript ; ne pas l'ouvrir supprime sa surface d'attaque. Le pont à jeton validé à l'étape 0 reste prévu à l'étape 4.
- **Écarté** : `data:` codées en dur (thème figé, origine opaque) ; pont global exposé à toutes les pages.

## ADR-014 : Icônes Lucide converties à la compilation
- **Choix** : `build.rs` transforme les SVG officiels Lucide 1.94.0 de `assets/icons/lucide/` en tracés Rust. Une icône absente ou une instruction SVG inconnue arrête la compilation.
- **Noms** : les fichiers gardent les noms de `UI_DESIGN.md`. Lucide 1.94.0 en a renommé neuf, livrés encore sous leur ancien nom ; seul l'attribut `class` du SVG porte le nouveau : `circle-alert` → `circle-exclamation-point`, `circle-help` → `circle-question-mark`, `file-audio` → `file-headphone`, `file-video` → `file-play`, `history` → `rotate-ccw-clock`, `shield-alert` → `shield-exclamation-point`, `text-select` → `square-dashed-text`, `trash-2` → `trash`, `triangle-alert` → `triangle-exclamation-point`.
- **Écarté** : un analyseur SVG embarqué ; une police d'icônes.

## ADR-015 : Première image d'une page neuve ou réveillée
- **Constat** : mesurée au pixel en thème sombre, une surface CEF neuve reste blanche 45 à 60 ms, puis grise (`#1F1F1F`), avant la première image de la page ; une page sortie de veille reste blanche 10 à 25 ms. `BrowserSettings.background_color` supprimerait le blanc mais assombrirait aussi le fond des sites qui n'en déclarent pas, dont le texte noir deviendrait illisible.
- **Choix** : la surface peint d'abord sous le bord de la fenêtre, puis se met en place. Page neuve en thème sombre : 96 ms après la fin du chargement, ou au plus tard 250 ms après l'arrivée du document ; en thème clair, aussitôt. Page réveillée : 64 ms, dans les deux thèmes. La page quittée ou fermée reste à l'écran pendant ce temps, sauf si la suivante doit encore se charger : le fond de la coque la remplace alors, repeint sans attendre `WM_PAINT`.
- **Mesuré** (thème sombre, version Release) : aucun éclair sur 9 ouvertures et fermetures d'affilée ; une image grise de 8 ms au rechargement d'un onglet parqué.
- **Limite** : CEF n'annonce pas la première image ; un délai la remplace. Sur une machine très chargée, une image grise peut réapparaître.

## ADR-016 : Écarts assumés avec le dossier de conception
- **Icône de la barre d'adresse** : l'icône de sécurité reste visible jusqu'à la première frappe, puis laisse place à la loupe. La maquette 06 montre un cadenas pendant la saisie, mais UI_DESIGN le réserve à la barre au repos : un cadenas à côté d'un texte non envoyé serait trompeur.
- **Actualiser** : `rotate-cw` (UI_DESIGN), et non `refresh-cw` (prototype).
- **Plein écran demandé par une page** : `Échap` en sort et un message l'annonce. CEF laisse ce rôle à l'application en mode Alloy.
- **Animation de la sidebar** : la page ne change de taille qu'une fois par bascule, au lieu de suivre chaque image : Chromium ne tient pas ce rythme (ADR-009).
- **Ligne de chargement** : elle défile, comme le décrit la fiche de la barre d'adresse. Deux autres passages d'`UI_DESIGN.md` écartent toute animation pendant un chargement ; ils sont lus comme visant le contenu de la page, puisque la même conception anime l'icône de l'onglet. Sans animations Windows, la ligne est pleine et immobile.
- **Pages d'erreur** : un même titre, « Cette page est inaccessible », pour toute panne de réseau ; la cause est dans la phrase et dans le titre de l'onglet.
- **Bouton Fermer survolé, thème sombre** : croix foncée et non blanche, pour garder le contraste de 3:1 exigé par le dossier.
- **« Gérer les espaces… »** : visible dans le menu des espaces mais désactivé, la gestion des espaces relevant de l'étape 2.
- **Second lancement** : l'ADR-008 est complétée. La fenêtre existante revient au premier plan et ouvre l'adresse reçue dans un nouvel onglet.

## ADR-017 : Base UI Automation écrite directement
> Dans la barre, Tab change maintenant la destination de la recherche (ADR-041).

- **Constat** : la coque est dessinée ; sans fournisseur UI Automation, un lecteur d'écran n'y voit qu'une fenêtre vide. UI_DESIGN demande cette base dès l'étape 1 (critères d'accessibilité), mais son plan la place à l'étape 5 : les critères l'emportent.
- **Choix** : `src/window/accessibility.rs` décrit à la demande les zones déjà calculées pour le dessin et le clic : nom, rôle, état, rectangle, action par défaut, sélection et focus. Menus et suggestions exposent leurs lignes. Rien n'est calculé tant qu'aucun client n'interroge la fenêtre. Seule dépendance déclarée en plus : `windows-core`, déjà compilée avec `windows`, exigée par sa macro `#[implement]`.
- **Nouvel onglet** : tant qu'aucune adresse n'est demandée, la fenêtre garde le clavier et la première lettre tapée ouvre la barre d'adresse, même si la page n'est pas prête. Le champ de la page n'a donc pas d'`autofocus`, conformément à la maquette 05 ; un clic l'active. La règle suit l'onglet : elle reprend si « Précédent » le rend vierge, et la barre d'adresse sort AERO du plein écran `F11`, où elle est masquée.
- **Clavier** : une zone qui disparaît (onglet fermé, sidebar repliée) passe le clavier à sa voisine. Un bouton qui change de rôle en gardant le clavier (groupe, favori, thème) fait lire son nouvel état. Une suggestion est lue avec son domaine : son titre est choisi par la page.
- **Piège évité** : `IAccPropServices` accepte de nommer le champ d'adresse natif, mais aucun lecteur ne voit ce nom. Il passe donc par `IRawElementProviderHwndOverride`.
- **Limites** : liste plate, sans position dans la liste d'onglets, sans événement d'ajout ou de retrait, sans thème à contraste élevé. Vérifiée avec un client UI Automation, annonces et contenu des pages compris, mais pas encore à l'oreille avec le Narrateur.
- **Écarté** : `accesskit` (une bibliothèque et son adaptateur pour une cinquantaine d'éléments).

## ADR-018 : Ce que la barre d'adresse a le droit d'afficher
- **Choix** : une adresse demandée par l'utilisateur s'affiche aussitôt. Une adresse ouverte par une page (nouvel onglet, `window.open`) ne s'affiche que lorsque le site a répondu. Les identifiants d'une URL (`https://banque.fr@pirate.fr`) ne sont jamais affichés, et une adresse trop longue garde visible la fin du nom de domaine. `blob:` affiche le site qui l'a créée ; pour les autres adresses sans site (`about:`, `file:`), la partie que la page peut écrire est toujours coupée par la fin. Le cadenas fermé attend la réponse du site.
- **Fenêtres indépendantes** : leur titre est la seule trace du site. Il commence par les 24 derniers caractères du domaine, et leur largeur minimale (360 DIP) laisse la place de les lire.
- **Schéma déduit** : comme Chrome, `http` pour une adresse IPv4, `localhost`, `.local`, `.test` ou un port explicite autre que 443 ; `https` pour les autres sites. HTTP affiche un cadenas ouvert orange, un certificat refusé un bouclier.
- **Ligne de commande** : AERO n'accepte que `--url=`, `--demo`, ou une adresse ou un fichier à ouvrir. Tout commutateur Chromium est ignoré : un raccourci modifié avec `--no-sandbox` ou `--disable-web-security` affaiblirait le navigateur sans que rien ne le montre.
- **Limite** : un lien ouvert par `Ctrl`+clic ou clic du milieu l'est comme une adresse tapée. Le site ne reçoit pas l'origine du clic (`Sec-Fetch-Site: none`) et ses cookies `SameSite=Strict` sont envoyés. À revoir avec un gestionnaire de création d'onglet CEF.

## ADR-019 : La fenêtre reprend la mise en page d'Arc sur macOS
- **Demande** : retour du propriétaire du 24 décembre 2026 (« exactement le même visuel que Arc sur macOS »). Elle remplace la consigne initiale de ne pas s'inspirer d'Arc, ainsi que les cotes et couleurs de `UI_DESIGN.md` et des maquettes pour la fenêtre principale. Aucun logo ni élément de marque d'Arc n'est repris.
- **Une seule surface** : la fenêtre est un fond continu, teinté par la couleur de l'espace, où la page flotte (marge de 8 DIP, coins de 12 DIP, halo). La barre du haut disparaît : navigation et adresse sont dans la sidebar. Quand celle-ci est réduite ou masquée, une bande de 44 DIP les accueille au-dessus de la page.
- **Transparence** : fond acrylique de Windows 11 (`DWMWA_SYSTEMBACKDROP_TYPE`). La coque est peinte dans une image 32 bits qui garde son opacité, puis copiée dans la fenêtre. Si Windows ne connaît pas l'attribut, le fond est opaque ; si l'utilisateur a coupé les effets de transparence, Windows le remplace lui-même par une couleur unie.
- **Boutons de fenêtre** : ceux de Windows 11 (demande du propriétaire du 24 décembre 2026, qui remplace les trois pastilles de macOS). Réduire, agrandir et fermer occupent le coin haut-droit, 46 DIP de large chacun, dans une bande de 32 DIP au-dessus de la page, ou 44 DIP quand elle porte la navigation. Symboles « Segoe Fluent Icons » de Windows (« Segoe MDL2 Assets » sous Windows 10), seule exception aux icônes Lucide. Ils répondent toujours `HTCLOSE`, `HTMINBUTTON` et `HTMAXBUTTON` : Snap Layouts fonctionne. Sans `WS_SYSMENU`, sinon Windows dessine les siens sous le fond translucide ; le style n'est remis que le temps d'ouvrir le menu système (`Alt+Espace`, clic droit).
- **Coins de la page** : une région Windows arrondit la fenêtre de CEF, sans lissage. La carte dessinée dessous, elle, est lissée et porte la couleur de fond des pages : le crénelage ne se voit pas sur une page de cette couleur.
- **Barre de commande** : la saisie d'adresse s'ouvre au-dessus de la page. Le champ reste le contrôle `EDIT` de Windows ; la surface des suggestions l'entoure et laisse un trou à sa place. Un contrôle Windows écrivant une opacité nulle, le centre de la page est déclaré opaque pendant la saisie. Le bouton « Effacer » disparaît : le texte est déjà sélectionné à l'ouverture.
- **Mouvements** : courbe de ressort sans rebond pour la sidebar (380 ms) et pour les lignes de la liste, qui glissent vers leur nouvelle place (300 ms) ; la teinte suit l'espace en fondu. Tout s'arrête si Windows désactive les animations.
- **Barres de défilement des pages** : deux réglages de Chromium 158, `OverlayScrollbar` activé (barre fine posée sur la page) et `RootScrollbarFollowsBrowserTheme` désactivé (couleur de la page et non de Windows). Ce sont des noms internes, à revérifier à chaque mise à jour de CEF : un nom inconnu est ignoré sans erreur.

## ADR-020 : Fluidité de la coque et ouverture immédiate des onglets
- **Demande** : le propriétaire trouve AERO lent et saccadé partout (24 décembre 2026).
- **Mesures** : version précédente et nouvelle l'une après l'autre, même parcours, fenêtre de 2400 × 1560 px, thème sombre, Windows ARM64 à 120 Hz. `AERO_LOG=debug` écrit la durée de chaque étape (`event=span`) et le délai d'arrivée d'une page (`event=page_shown`).

| | Avant | Après |
| --- | --- | --- |
| Nouvel onglet, page à l'écran | 338 à 464 ms | 3 à 7 ms |
| Retour sur un onglet récent | 352 à 371 ms | 70 à 101 ms |
| Dessin d'une image, ouverture d'onglets (médiane / p90) | 11,1 / 27,5 ms | 0,6 / 0,9 ms |
| Dessin d'une image, sidebar qui glisse (médiane / p90) | 15,0 / 24,2 ms | 1,4 / 5,4 ms |
| Dessin d'une image, redimensionnement (médiane) | 27 ms | 1,5 ms |
| Intervalle entre deux images animées (médiane) | 17 ms | 8 à 9 ms |
| Une lettre dans la barre de commande (médiane / p90) | 7,3 / 17,4 ms | 4,8 / 8,4 ms |
| Première page au démarrage | 1 266 à 1 448 ms | 1 023 à 1 222 ms |
| Mémoire privée en fin de parcours, six onglets | 349 Mo | 469 Mo |

- **Dessin** : la fenêtre principale passe par une chaîne d'images DXGI que DirectComposition place derrière la page (`src/window/screen.rs`). La cible GPU rejetée par l'ADR-009 attendait Chromium dans son `EndDraw` ; ici rien n'attend : une image qui ne peut pas partir (`DXGI_PRESENT_DO_NOT_WAIT`) est refaite au battement suivant. Sans carte graphique, Windows calcule la même chaîne avec le processeur (WARP, essai par `AERO_GPU=warp` : 0,8 ms au milieu, 13 ms au p90).
- **Rythme** : un thread attend la composition de Windows et demande une image à la fois aux seules fenêtres qui bougent (`src/window/clock.rs`). `WM_TIMER`, précis à 15 ms et servi en dernier, sautait des images.
- **Onglet d'avance** : quand AERO est au repos depuis 400 ms, une page « Nouvel onglet » est chargée et dessinée sous le bord de la fenêtre ; ouvrir un onglet ne fait que la déplacer. Elle suit le thème, les favoris et l'historique. Elle ne se prépare jamais pendant que l'utilisateur attend une page.
- **Plafond d'onglets vivants** : un par Go de mémoire vive moins un, entre 2 et 10 (5 avec 6 Go). `AERO_WARM_TABS` l'impose toujours ; `0` supprime aussi l'onglet d'avance. Le plafond est fixé au démarrage : il ne baisse pas encore si Windows manque de mémoire.
- **Surfaces flottantes** : l'ombre n'est plus recalculée à chaque changement de taille, elle étire celle d'un petit panneau gardée en mémoire. La barre de commande est dessinée une fois hors de vue après le démarrage.
- **Démarrage** : le navigateur est demandé avant que la fenêtre se dessine.
- **Pièges évités** : le premier envoi d'un tampon neuf doit le couvrir en entier, sinon Windows le refuse et toute la chaîne est recréée à chaque image (17 ms). La surface GDI de la fenêtre reste visible sous le verre : elle est effacée à chaque dessin, sans quoi elle éclaircit la sidebar et garde des traces de la page au retour du plein écran.
- **À faire** : mêmes mesures sur un PC x64 avec une carte graphique dédiée : la machine d'essai n'en a pas.

## ADR-021 : Session et historique en fichiers texte
- **Décision** : `session.txt` (espaces, favoris, groupes, onglets, téléchargements) et `history.txt` (2 000 pages au plus) à côté de `shell.conf`. Une ligne par élément, champs séparés par des tabulations. Lecture et écriture sont dans `src/app/state/session.rs`, pur et testé.
- **Raison** : aucune dépendance de plus, quelques dizaines de kilo-octets, lisible en cas de souci. Une base de données (SQLite) ne se justifiera qu'avec une recherche dans un historique bien plus long.
- **Écriture** : deux secondes après un changement et à la fermeture, seulement si le contenu a changé, par un fichier provisoire renommé : une coupure laisse l'ancienne version entière.
- **Ce qui n'est pas gardé** : les identifiants contenus dans une adresse, les pages « Nouvel onglet », d'erreur et `blob:`. Les fichiers ne sont pas chiffrés : ils ont la protection du compte Windows, comme le profil de Chromium.
- **Au démarrage** : seul le dernier onglet utilisé se recharge ; les autres attendent un clic. Une ligne abîmée est ignorée, pas le reste. `--demo` ne lit ni n'écrit la session.
- **Icônes** : `icons.bin`, à côté, garde celles des sites que `session.txt` nomme (128 au plus, 1 Mo) ; c'est un cache, relu comme un fichier non fiable. Quelques sites connus ont leur logo dans AERO.

## ADR-022 : Pages internes qui agissent, téléchargements et menu du clic droit
- **Actions sans JavaScript** : complète l'ADR-013. Un bouton d'une page `aero://` est un lien `?do=…&v=…&key=…`. `on_before_browse` l'intercepte, vérifie la clé (128 bits tirés au démarrage), traduit l'action par une liste fermée (`src/pages/actions.rs`) et annule la navigation. Une page web ne peut ni ouvrir `aero://` ni connaître la clé.
- **Mise à jour sur place** : AERO remplace le contenu de la page par `execute_java_script`, sans la recharger : ni éclair, ni défilement perdu, et le focus reste sur le même bouton. La politique de sécurité des pages interdit toujours leur propre JavaScript.
- **Téléchargements** : CEF transfère, le modèle garde la liste. Un fichier n'en remplace jamais un autre (`nom (1).ext`), son nom est assaini, 20 transferts au plus en même temps. La marque Internet de Windows (`Zone.Identifier`, zone 3) est posée par Chromium, vérifié sur un disque NTFS. Un dossier réseau peut ne pas la conserver.
- **Onglet fermé pendant un transfert** : CEF n'annonce plus rien d'un transfert dont le navigateur est détruit. La page fermée est donc gardée, cachée et muette, jusqu'à la fin, puis détruite. Un onglet ouvert seulement pour un téléchargement se ferme tout seul. Fermer AERO pendant un transfert demande un second essai.
- **Menu du clic droit** : celui d'AERO remplace celui de Chromium dans les onglets ; une fenêtre indépendante garde celui de Chromium.
- **Barre masquée au survol** : elle flotte au-dessus de la page depuis l'ADR-025.
- **Vitesse** : un seul passage du parcours court de l'ADR-020, sans comparaison à la suite avec la version précédente. Écart entre deux images animées : 8 ms (médiane) ; première page au démarrage : 906 ms ; mémoire privée : 343 Mo en fin de parcours court.

## ADR-023 : Identité d'AERO
- **Demande** : un logo, une identité complète et une présentation publique en anglais (24 décembre 2026). Règles dans `docs/BRAND.md`.
- **Logo** : deux profils d'aile forment un A, séparés par une fente de largeur constante. Tracés propres au projet, dans `assets/brand/`. La même géométrie, ramenée à la grille de 24, sert à la coque et aux pages internes (`assets/icons/aero/`, convertie par `build.rs`) : aucune image à charger.
- **Couleur** : le logo peut prendre la couleur de l'espace, comme la fenêtre. L'icône reste bleue.
- **Icône d'`AERO.exe`** : l'exécutable est l'amorce de CEF renommée. `scripts/win/set-icon.ps1` y remplace l'icône par les fonctions de ressources de Windows, sans outil à installer. À faire avant une éventuelle signature, que cette modification annulerait.

## ADR-024 : Interface en anglais
- **Demande** : traduire l'interface (24 décembre 2026). Anglais britannique, comme la présentation et `docs/BRAND.md`.
- **Une seule langue** (remplacé par l'ADR-039) : les textes restent écrits dans le code. Un système de traduction n'aurait qu'une entrée ; à ajouter le jour où une deuxième langue est demandée.
- **Langue des sites** : elle ne suit plus l'interface. AERO annonce aux sites les langues choisies dans Windows (`util::languages`), au lieu d'une liste française fixe. Sans réponse de Windows, il annonce `en-GB`.
- **Textes de Chromium** (boîtes de dialogue, champs de formulaire) : `en-GB` ou `fr`, fixé par `settings::LOCALES` (ADR-039).
- **Noms déjà enregistrés** : un espace nommé « Personnel » garde son nom. AERO ne renomme rien dans une session existante.

## ADR-025 : Barre dans la carte de la page et sidebar flottante
- **Demande** : navigation et adresse en haut de la page comme dans Dia, et trois modes de sidebar : déplié, compact, immersif (24 décembre 2026). Remplace la bande de navigation et la sidebar réduite de l'ADR-019.
- **Barre** : 44 DIP, dans la carte de la page, présente dans les trois modes. De gauche à droite : précédent, suivant, actualiser, domaine en texte simple, puis favori, menu et boutons de Windows. La zone de l'adresse a la largeur de son texte : le reste de la barre déplace la fenêtre. Le rouge de « Fermer » suit le coin de la carte.
- **Bouton de la sidebar** : au même point de l'écran dans les trois modes, pour les parcourir sans bouger la souris.
- **Compact** : 60 DIP, cellules de 40 DIP au même pas. Déplié et compact sont deux dispositions complètes ; pendant le repli, un élément commun glisse de l'une à l'autre et les autres fondent. Les textes gardent leur largeur et sont découpés : DirectWrite n'a rien à recomposer à chaque image.
- **Immersif** : la sidebar flotte au-dessus de la page dès que la souris touche le bord gauche, et repart 200 ms après sa sortie. Un menu ouvert, un onglet tenu ou le clavier la retiennent. La page ne bouge pas.
- **Fenêtre superposée** : la sidebar flottante est une fenêtre possédée (`WS_POPUP`) avec sa propre image DirectComposition. Une fenêtre enfant ne convient pas : Windows découpe la page autour d'elle, et l'ombre laisse voir un rectangle gris. Elle partage la carte graphique, la géométrie et le traitement de la souris de la fenêtre principale.
- **Glisser sans redessiner** : la position et l'opacité sont confiées à Windows (`IDCompositionVisual`, `IDCompositionEffectGroup`). La fenêtre est créée d'avance en mode immersif : le premier survol n'attend rien.
- **Page pendant le repli** : elle garde la plus grande de ses deux tailles et n'est redimensionnée qu'une fois ; sa région la coupe au bord de la carte entre-temps.
- **Pièges évités** : `BeginPaint` rend toujours un rectangle vide pour une fenêtre `WS_EX_NOREDIRECTIONBITMAP` superposée, d'où `GetUpdateRect` avant lui. `Present1` refuse un rectangle vide (`DXGI_ERROR_INVALID_CALL`). Remonter la sidebar à chaque calcul la ferait passer devant ses propres menus : elle ne prend le premier plan qu'en arrivant.
- **Mesures** (Windows ARM64, 2400 × 1560 px, écran à 120 Hz, sans carte graphique dédiée), écart entre deux images : sidebar flottante, 9 à 12 ms, 28 ms au pire, même sur une machine saturée ; repli, 12 à 15 ms, 29 ms au pire. Sur une machine saturée, le repli monte à 13–25 ms avec des pauses de 80 à plus de 300 ms : c'est le seul mouvement qui redessine la fenêtre et replace la page. À refaire sur un vrai PC.

## ADR-026 : Favoris gérables depuis la sidebar
- **Demande** : « pouvoir gérer totalement les favoris en haut » (25 décembre 2026). Jusque-là, l'étoile et `Ctrl+D` ajoutaient ou retiraient, rien de plus.
- **Sur place** : clic droit, `Maj+F10` ou glisser. La page `aero://favorites` offre les mêmes actions avec des boutons toujours visibles : rien n'est réservé à la souris.
- **Un onglet lâché sur les favoris y entre et reste dans la liste** : l'ajouter ne le ferme pas (remplacé par l'ADR-034 : il quitte la liste). Au-dessus de la grille, il devient une tuile sous la souris et sa ligne reprend sa place.
- **Adresses** : pages web seulement, identifiants retirés (`user:pass@`), doublons refusés avec un message. L'icône est oubliée si le site change.
- **Pages à jour** : `controller.rs` compare les favoris avant et après chaque commande, puis rafraîchit la page Favoris et le nouvel onglet s'ils ont changé. Une seule règle au lieu d'un appel par action.
- **Limite** : 12 tuiles affichées par espace, 8 auparavant. Au-delà, les favoris restent sur leur page.

## ADR-027 : Chargement sans saccade, et deux allures : Cruise et Glide
- **Demande** : supprimer le scintillement et les saccades pendant le chargement d'une page, alléger les onglets sans perdre leur retour immédiat, et offrir un mode qui libère le plus de mémoire possible pour jouer (25 décembre 2026).
- **Cause des saccades** : l'anneau de l'onglet et la ligne de la barre étaient redessinés à chaque image sur le thread de Chromium, au moment où il travaille le plus. S'y ajoutaient la fenêtre entière redessinée à chaque icône reçue, la lettre du site affichée un instant entre l'anneau et l'icône, et la page « Nouvel onglet » d'avance rechargée à chaque changement de titre.
- **Correction** : `window/loading.rs` donne deux petites images à DirectComposition, qui les anime seul. Une icône ne redessine que son onglet et les favoris. L'icône d'un site déjà connu s'affiche tout de suite ; sinon l'anneau reste jusqu'à son arrivée. La page d'avance attend la fin du chargement, et l'historique garde le titre des 10 premières secondes.
- **Mesuré** (Windows 11 ARM64, 120 Hz, 7 s de film par site), temps passé à dessiner la coque : YouTube 1 609 → 42 ms, Le Monde 837 → 28 ms, GitHub 1 388 → 73 ms. Pire image : 145 → 7 ms, 115 → 3 ms, 89 → 20 ms.
- **Cruise** (par défaut) : l'AERO animé et translucide. Un onglet masqué est déchargé après 30 minutes, ou 2 minutes quand Windows a moins de 15 % de mémoire libre. Le nombre d'onglets gardés prêts ne change pas (ADR-020).
- **Glide** : ni animation, ni transparence, ni page d'avance ; deux onglets masqués au plus, déchargés après une minute. Fenêtre réduite, la page affichée l'est aussi et revient à la restauration. Au démarrage suivant, Chromium reçoit en plus `enable-low-end-device-mode`, `force-prefers-reduced-motion`, `--optimize-for-size` et 128 Mo pour ses images.
- **Une page occupée n'est pas déchargée** : `tabs.rs` lui demande d'abord, par les outils de développement de CEF, si elle joue un son, retient une saisie ou s'oppose à sa fermeture (`beforeunload`). Une page qui filme ou enregistre est gardée d'office, et une page qui ne répond pas aussi. Complète l'ADR-011, qui laissait le son sans protection.
- **Sécurité** : l'isolation des sites reste entière en Glide, vérifiée avec une page et deux cadres d'autres sites (trois processus).
- **Mesuré**, 15 sites ouverts à la suite, YouTube affiché, mémoire privée : version précédente 1 313 Mo après 50 s, Cruise 1 308 Mo, Glide 583 Mo après 65 s (8 processus au lieu de 16). Processeur : 10 à 12 % d'un cœur en Cruise, 1 à 4 % en Glide. En Cruise, le gain n'arrive donc qu'avec le temps ou quand la mémoire manque. Bascule entre trois onglets, médiane de 15 : 158 ms avant, 145 ms en Cruise.
- **Essayé et écarté** : ramasser la mémoire des pages masquées (`HeapProfiler.collectGarbage`), aucun gain ; les geler (`Page.setWebLifecycleState`), 5 % au plus, contre une messagerie ou un minuteur arrêtés en arrière-plan ; `Memory.forciblyPurgeJavaScriptMemory`, qui détruit les scripts de la page.
- **Limite** : un onglet déchargé se recharge en haut de page, sans son historique « Précédent ». Mesures à refaire sur un vrai PC.
- **Corrigé par l'ADR-050** : les quatre réglages de Chromium cités plus haut sont retirés. Glide n'allège plus que les pages quittées.
- **Couleurs** (26 décembre 2026) : le mode des petites machines de Chromium peint les pages en 16 nuances par couleur ; dégradés et ombres s'y tachaient. `disable-rgba-4444-textures` rend les couleurs entières. Mesuré avant et après sur deux sites, deux fois chacun : 190 puis 171 à 176 Mo avant, 190 à 194 puis 172 Mo après, aucun écart mesurable.

## ADR-028 : Reprise des favoris et de l'historique
- **Demande** : reprendre automatiquement les données de Firefox, Chrome, Edge, Brave et Zen, ou un fichier choisi à la main (25 décembre 2026).
- **Principe** : AERO lit les fichiers de l'autre navigateur dans le compte de l'utilisateur, sans jamais y écrire. La base SQLite est copiée puis lue avec `winsqlite3.dll`, fournie par Windows : ni dépendance de plus, ni blocage si l'autre navigateur est ouvert.
- **À la main** : un export HTML de favoris, le format que tous savent produire.
- **Mots de passe exclus** : Chrome, Edge et Brave les chiffrent pour eux seuls depuis 2024 (App-Bound Encryption). Contourner cette protection est ce que font les logiciels voleurs de mots de passe : AERO ne le fait pas et passe par l'export de chaque navigateur (ADR-029).

## ADR-029 : Mots de passe gardés par AERO
- **Demande** : utiliser dans AERO les mots de passe d'Apple, idéalement synchronisés ; sinon un gestionnaire propre à AERO et un import, « attention à la sécurité surtout » (25 décembre 2026).
- **Pas de liaison directe avec Apple** : iCloud pour Windows ne parle qu'à ses extensions pour Chrome, Edge et Firefox, vérifiées par leur identifiant. Aucune API publique ne donne accès aux mots de passe d'Apple. L'échange se fait par fichier CSV, dans les deux sens.
- **Sur le disque** : chaque mot de passe est chiffré par Windows pour le compte (DPAPI) et lié à son site et à son nom d'utilisateur : déplacer une ligne d'un site à l'autre la rend illisible. Écriture dans un second fichier, puis échange.
- **En mémoire** : chiffré aussi, déchiffré le temps de s'en servir.
- **Remplissage** : seulement sur le site exact de l'enregistrement, d'après l'adresse connue du processus principal, après un clic dans un menu dessiné par AERO, hors de portée de la page. Windows Hello est demandé, puis une fois toutes les deux minutes au plus.
- **Montrer, copier, exporter** : Windows Hello à chaque fois hors de ce délai. Une copie quitte le presse-papiers après 45 secondes et n'entre pas dans son historique.
- **Aucun mot de passe** dans une page interne, une adresse, la session ou le journal.
- **Limite assumée** : un logiciel malveillant qui tourne déjà dans le compte Windows peut demander à Windows de déchiffrer le fichier. C'est la limite de tout navigateur sans service à part.

## ADR-030 : Mises à jour depuis GitHub
- **Demande** : recherche et installation au démarrage, ou désactivées, le tout réglable (25 décembre 2026).
- **Fonctionnement** : AERO lit la dernière publication du dépôt, télécharge l'installateur de son architecture, puis vérifie sa taille et son empreinte SHA-256, à l'arrivée et juste avant de le lancer. Il s'installe à la fermeture d'AERO, ou tout de suite si l'utilisateur redémarre.
- **WinHTTP** : la pile réseau de Windows, avec ses certificats et son proxy ; aucune dépendance de plus.
- **Limite assumée** : la confiance repose sur le compte GitHub du projet. Une clé de signature hors ligne protégerait aussi d'un compte volé ; à faire avec le certificat de signature.

## ADR-031 : Un installateur natif, et une direction artistique : la marée
- **Demande** : « une expérience ultra propre à la Apple et Arc, avec une animation d'entrée, une DA recherchée » (25 décembre 2026). Une première version, la soufflerie (des filets d'air autour du logo), a été refusée : « je n'aime pas du tout le design avec les lignes ». Le propriétaire a choisi « Marée » parmi huit maquettes : « marée à 100 % », avec le son à l'ouverture seulement.
- **La matière** : une encre bleue et soyeuse sur du papier blanc, qui contourne le logo de porcelaine. C'est un fluide simulé (advection, projection, tourbillons) sur la carte graphique, que le logo repousse vraiment. Pas une vidéo : l'encre prend la couleur choisie, suit la souris et la taille de la fenêtre.
- **Une seule source** : `ui/tide/tide.glsl`, écrite dans la part commune au GLSL et au HLSL. L'accueil la donne à WebGL 2 ; `build.rs` la traduit et la compile pour Direct3D 11. `setup/show.glsl` ajoute ce que l'installateur seul montre : l'onde sur l'écran, la carte, l'envol vers AERO (ADR-033).
- **Piège de cette source** : ne jamais imbriquer deux appels qui reçoivent des textures différentes (`flow(u_hat, trace(u_v, …))`). Sous Direct3D, Chromium lisait la première à la place de la seconde, et l'encre se couvrait de stries que le Mac ne montrait pas. Le premier résultat passe par une variable. Toute retouche se regarde dans AERO sous Windows.
- **Deux fenêtres** : la carte (880 × 560), qui reçoit la souris et le clavier et ne dessine rien ; et un voile de la taille de l'écran, qui dessine tout, laisse passer les clics et ne prend jamais le focus. Il ne passe au-dessus du reste que pendant l'ouverture et l'envol.
- **L'écran sous l'encre** : l'image de l'écran est prise juste avant l'envol, puis quand AERO est affiché dessous. Elle reste en mémoire vive et vidéo, n'est jamais écrite ni envoyée. La carte graphique la donne (duplication du bureau) ; à défaut, une capture ordinaire se fait sur un autre fil d'exécution. Sans elle, la carte s'efface simplement sur AERO.
- **Le son** : 2,7 secondes, jouées une fois, à l'ouverture. L'image suit la position réelle de la carte son, pas une minuterie. Il est inclus dans le programme.
- **La progression est vraie** : le chiffre est celui de l'installation, lissé, et n'atteint 100 % qu'à la fin.
- **Trois qualités** : l'installateur mesure de vraies images avant d'ouvrir, et patiente jusqu'à 0,4 s si la carte est prise ailleurs. Fine, légère au-delà de 16 ms, ou image fixe au-delà de 40 ms et quand les animations de Windows sont coupées. Sans carte graphique, il passe à l'image fixe sans mesurer : la mesure prenait 12 secondes. L'accueil fait de même, puis recommence sa mesure quatre secondes après l'arrivée : l'installateur occupe encore la carte pendant la première, qui rendait l'encre moins fine, voire figée, pour de bon.
- **Deux langues** : français si Windows est affiché en français, anglais sinon (`window::util::french`, demandé avant l'ouverture). L'accueil suit la même réponse : `pages/french.rs` remplace ses phrases après coup, et un test échoue s'il en manque une. Le reste d'AERO est en anglais.
- **Écarté** : une vidéo (poids, couleur figée, bord visible), Lottie ou un moteur 3D (dépendance de plus), une toile 2D (9 images par seconde dans AERO, processeur seul).
- **Pourquoi pas WiX, Inno Setup ou MSIX** : une dépendance de plus, une fenêtre qui n'est pas la nôtre, ou une signature obligatoire. Le programme réutilise le dessin d'AERO et porte l'archive à sa suite, compressée par Windows (LZMS).
- **Dans le compte de l'utilisateur** : `%LOCALAPPDATA%\Programs\AERO`, sans droit d'administrateur. La version en place reste entière jusqu'à l'échange des dossiers, et revient s'il échoue.
- **Accessibilité** : les commandes sont de vrais boutons Windows, invisibles, sous ceux qui sont dessinés : clavier, Narrateur et activation viennent avec. Sans les animations de Windows, rien ne bouge.
- **Bibliothèque C++ liée dans le programme** (`crt-static`) : `VCRUNTIME140.dll` manque sur un Windows neuf, où ni l'installateur ni `AERO.dll` n'auraient démarré.
- **Essai à part** : la variable `AERO_TRIAL` déplace le programme et les données dans un dossier donné, sans raccourci ni registre. Elle reste active en `release`, pour essayer le vrai installateur ; elle n'ouvre aucun droit, puisqu'il faut déjà agir au nom de l'utilisateur pour la poser.
- **Limite assumée** : sans certificat de signature, SmartScreen avertit au premier lancement.

## ADR-032 : La marée sans saccade
- **Demande** : « optimiser les animations avec le même rendu […] à fond pour un rendu fluide » (25 décembre 2026).
- **Causes, mesurées** : une image d'ouverture coûtait 12,8 ms quand l'écran en laisse 8,3 ; la capture de l'écran le gelait 100 ms et plus ; AERO se dessinait pour la première fois sous la marée (200 ms et plus d'arrêt) ; les images partaient à un rythme irrégulier.
- **Moins de calcul pour la même image** : la pression se résout en 7 passes rouge-noir sur des cellules regroupées par quatre, au lieu de 30 passes simples ; les chemins de l'encre sont cherchés une fois ; les bruits de l'onde sont calculés sur une petite image. Une image d'ouverture coûte 6 ms, les autres scènes environ deux fois moins qu'avant. Écart avec l'ancienne image : au plus 3 sur 255 en moyenne pendant l'ouverture, où les plis se posent un peu autrement ; la marée finale est identique.
- **Un rythme tenu** : `Tempo` avance d'un nombre entier de périodes de l'écran, compté sur l'horloge de Windows. Une image par période si la carte suit, sinon une sur deux exactement, jamais moins de 60 par seconde. Après un arrêt, la marée reprend où elle était au lieu de sauter.
- **AERO se peint sous un voile** : lancé par l'installateur, il s'affiche voilé (`DWMWA_CLOAK`), se dessine en entier, puis paraît d'un coup. Il prend le clavier (`SetForegroundWindow` : déjà montré, `ShowWindow` ne suffirait pas) et anime son accueil 0,6 s plus tard. Agrandi, il attend caché, car il prendrait aussitôt le premier plan. Ses préparatifs (onglet d'avance, icônes) attendent la fin de la marée.
- **Le miroir de l'écran est gardé, avec son image** : le rendre arrête la marée 30 ms, et sans tenir d'image, Windows recopie l'écran à chaque affichage.
- **L'accueil se prépare sans bloquer** : par tranches de 8 ms, en retenant la fin du chargement par un cadre vide. Il joue aussi à blanc, en boucle et à peine peint, le passage du premier au deuxième écran : à sa première apparition, le flou des textes faisait perdre cinq ou six images ; plus aucune sur huit essais. L'accueil paraît pour cela 1,1 s au plus tôt, sous la marée. Ces copies sont hors de `main`, qu'AERO réécrit quand il a trouvé les autres navigateurs.
- **Écarté** : dessiner sans copie dans l'image de l'écran (0,3 à 0,6 ms de gain estimé) ; apprendre la période de l'écran en cours de route (faussé dès que la machine est chargée) ; la simulation en nombres de 16 bits (stries au repos).
- **Depuis** : la marée finale a laissé la place à l'envol (ADR-033), qui déplace ces arrêts avant le mouvement.

## ADR-033 : L'envol, de l'installateur au navigateur
- **Demande** : « la transition après l'installation vers le browser […] est complètement saccadée, […] revois la formation et la transition pour que ce soit fluide mais avec une meilleure composition » (26 décembre 2026). La marée finale couvrait l'écran, puis se retirait sur AERO.
- **La scène** : la carte devient la page d'AERO. À 100 %, l'air retient son souffle ; une vague d'encre traverse la feuille et découvre la vraie page pendant qu'elle grandit jusqu'à sa place ; sur l'élan, la barre latérale se déplie de derrière elle comme le volet d'une aile, prend la lampe et se pose. Le logo passe de la carte à la page sans jamais disparaître. 1,6 seconde, d'un seul geste.
- **Rien ne travaille pendant le mouvement** : c'était la cause des saccades. Tout ce qui fait attendre Windows (montrer AERO, le peindre, photographier l'écran) se fait avant, sous une image gardée du Bureau, pendant que l'encre est presque immobile. L'envol ne lit ensuite que deux photos et se dessine en une seule passe. Sa dernière image est celle d'AERO en place : l'installateur s'efface sans que rien ne change.
- **AERO dit quand il est peint** : Chromium ne dessine rien tant que sa fenêtre est voilée, puis met plus de 100 ms à reprendre. L'accueil écrit donc « aero:painted » dans la console après sa première image ; AERO le relaie par la propriété de fenêtre `READY`, et seulement quand l'accueil est à l'écran. Sans nouvelles, l'installateur attend 1,5 s et continue.
- **L'accueil d'abord** : l'onglet d'avance et les autres préparatifs d'AERO attendent qu'on quitte l'accueil ; ils figeaient son encre jusqu'à 300 ms, une à trois secondes après l'arrivée.
- **Sans déranger** : si l'on travaille dans un autre programme quand AERO est prêt, il n'y a pas d'envol ; AERO paraît et l'installateur s'efface. Encore caché, AERO ne prend le clavier qu'à l'installateur, jamais à un autre programme. Il en a besoin : Windows réserve la carte graphique à la fenêtre active, et sans elle l'accueil met cinq secondes à se préparer au lieu de deux.
- **La barre des tâches reste vivante** : elle passe au-dessus d'AERO, et l'image gardée s'arrête donc à la zone de travail.
- **L'air reste dans la fenêtre**, sur demande : « je ne veux plus que l'animation de l'air sorte de la fenêtre ». Le voile d'encre sur le Bureau pendant l'installation est retiré ; seule la zone de la carte est repeinte.
- **La vague se compte depuis la feuille**, pas depuis l'écran : elle va du même pas sur un petit écran, un écran vertical ou un 4K.
- **Écarté** : des bords de fenêtre souples, poussés par l'air (essayé sous Windows puis refusé : « reste fixe, ça rend pas bien ») ; des dizaines de fragments de l'interface qui s'assemblent, moins lisibles.
- **Piège** : une constante globale (`const float X = …;`) vaut zéro une fois traduite en HLSL, où elle devient une variable de la passe. Écrire `#define`.

## ADR-034 : Les favoris sont des onglets qui restent
- **Demande** : « le même système que Dia, des onglets qui ne se ferment pas et qui se stackent proprement » (26 décembre 2026). Une tuile n'est plus un raccourci : elle possède un onglet (`Favorite::tab`), affiché à sa place et absent de la liste.
- **Gestes** : cliquer revient à l'onglet où on l'avait laissé, ou l'ouvre. `Ctrl+W` ferme la page et garde la tuile. « Back to its first page », dans son menu, ramène à l'adresse du favori. Une adresse d'un autre site, tapée depuis un favori, s'ouvre à côté.
- **Étoile et glisser** : l'onglet monte dans la grille. Retirer un favori ouvert le rend à la liste, sans rien recharger.
- **Clavier** : `Ctrl+Tab` et `Ctrl+9` suivent les favoris ouverts, puis la liste (`Space::ring`). `Ctrl+1` à `8` comptent toutes les tuiles, puis la liste, et ouvrent un favori fermé.
- **Fermer un onglet** revient à la page d'où l'on vient si c'est un favori : un lien ouvert depuis Gmail ramène à Gmail. Sinon, la ligne voisine.
- **Limite** : 12 tuiles par espace. Au-delà, un favori reste sur sa page et ne possède pas d'onglet (`Space::settle`).
- **Départ** : YouTube, Gmail, Figma, Spotify, Amazon et Google Docs, avec leur logo dessiné dans AERO. Un profil qui avait encore les huit favoris d'avant les reçoit ; un profil modifié garde les siens. Amazon suit le pays choisi dans Windows.

## ADR-035 : Ce qui reste en mémoire
- **Demande** : « le moins possible d'impact sur la mémoire », mais un lecteur continue en fond et la vidéo d'un onglet masqué ne coûte rien.
- **Vidéo en fond** : Chromium cesse de décoder et de dessiner l'image d'une page masquée et garde le son. AERO n'y ajoute rien : ni gel, ni vidage forcé de la mémoire, qui feraient hoqueter le son.
- **Délais** avant de décharger une page masquée : favori 5 minutes, onglet 30, lecteur en pause 30. En Glide ou quand Windows manque de mémoire : 1, 1 (2 en Cruise) et 10. Deux favoris masqués au plus restent chargés, sans compter ceux qu'on écoute.
- **La page a le dernier mot** : décharger passe toujours par une question (`Effect::Probe`), même quand un onglet de trop doit partir. Elle répond « libre », « en pause », « en lecture » ou « retient un texte », et `beforeunload` est consulté. Si elle refuse, la suivante est interrogée. Sans réponse, elle reste.
- **Son sans lecteur visible** (cadre d'un autre site, Web Audio) : Chromium dit quand un son commence, jamais quand il finit. Windows le sait : `window/audio.rs` lit son mélangeur toutes les 15 secondes, seulement si un onglet s'est fait entendre. Tant qu'AERO sonne et qu'aucun autre onglet ne l'explique, la page reste.
- **Entre deux morceaux** : il faut deux silences à une minute d'intervalle pour qu'un son soit fini. Le délai repart de là.
- **Texte commencé** : `forms.js`, présent dans chaque cadre qui a une adresse web, retient les champs où l'on a tapé et le dit quand la page quitte l'écran. Lire `value` et `defaultValue` ne suffit pas : React les garde égaux, et un éditeur n'en a pas. Une recherche seule n'est pas un brouillon.
- **Au retour** : même défilement, même seconde. YouTube la reçoit dans son adresse (`t=`), retirée aussitôt de l'historique et des favoris ; ailleurs, AERO avance le lecteur s'il est encore au début. Une page de connexion à la place s'ouvre en haut.
- **Tampon vidéo** : 50 Mo au lieu de 150, 30 en Glide. Retiré par l'ADR-050.
- **Mesuré** (Windows 11 ARM64, Cruise, Wikipédia à l'écran, mémoire privée de tous les processus) : 258 Mo sans favori ouvert, 880 Mo juste après avoir ouvert les six, 320 Mo cinq minutes et demie plus tard. Au repos, AERO prend 0 à 2 % d'un cœur ; une page animée coûte ce qu'elle anime.
- **Écarté** : geler les pages (`Page.setWebLifecycleState`), qui coupe les notifications et garde la mémoire.

## ADR-036 : Moteurs de recherche, et la place d'une IA
- **Choix** : Google (par défaut depuis le 26 décembre 2026, à la demande du propriétaire ; DuckDuckGo avant, et qui l'a déjà le garde), DuckDuckGo, Bing, Brave Search, Ecosia, Qwant, Startpage, Perplexity et Yahoo, dans Paramètres. Aucun compte, aucun code d'affiliation.
- **Deux portes** : `navigation::Intent` dit si une saisie est une adresse (`Open`) ou une question (`Search`) ; toute recherche (barre, suggestion, page Nouvel onglet, clic droit) finit dans `navigation::search_url`. L'IA s'est branchée sur ces deux points (ADR-040).

## ADR-037 : Le verre
- **Demande** : « une vraie belle transparence, un grain smooth, matcher le glassmorphism / liquid glass de Windows ».
- **Une seule feuille** : la fenêtre est en acrylique ; ce qu'on pose dessus est une surface éclairée, jamais un second verre. Le volume vient de l'ombre et de la lumière des bords (`ui/glass.rs`), jamais d'un trait.
- **Grain** : bruit bleu gaussien de 256 pixels, calculé une fois. Ses points ne se touchent pas : l'œil voit une matière, pas du sable.
- **Couleur d'un site** : prise dans son icône à son arrivée (`theme::dominant`), adoucie selon le thème pour que le titre reste lisible (4,5:1 vérifié par un test). Le sélecteur la porte : YouTube rouge, Google Docs bleu.
- **Pages internes** : le même verre que la coque, sur un fond toujours opaque. En Glide, elles perdent leurs nappes de couleur et leur grain ; en contraste élevé, tout redevient uni.

## ADR-038 : Animations des onglets
- **Sélecteur** : une seule surface glisse d'une ligne ou d'une tuile à l'autre et s'étire à peine dans le mouvement. Partie d'une ligne hors de l'écran, elle apparaît en fondu à sa place.
- **Ouvrir et fermer** : la ligne s'ouvre en hauteur, ou se replie pendant que les autres se rapprochent (300 ms). Un mouvement interrompu repart d'où il était.
- **Coût** : seule la zone qui bouge est redessinée, et l'horloge s'arrête avec le mouvement. En Glide, ou si Windows demande moins d'animations, tout est immédiat.
- **Trois images en réserve** : avec deux, AERO redessinait parfois celle que Windows montrait encore, et la sidebar se vidait le temps d'une image, presque à chaque ouverture ou fermeture d'onglet. Filmé image par image sur douze ouvertures et fermetures : aucun éclair de la sidebar depuis. Coût : une image de la fenêtre en mémoire graphique.
- **Heure des animations** : elle avance de 25 ms au plus par image (`Window::time`). Afficher une page retient le fil 50 à 70 ms : avec l'heure réelle, le sélecteur apparaissait déjà à mi-chemin, et la ligne d'un onglet fermé sautait.

## ADR-039 : Français et anglais
- **Demande** : « la traduction globale en français en plus de l'anglais, langue automatique selon l'OS, paramétrable ». Remplace « une seule langue » de l'ADR-024.
- **Réglage** : Paramètres, « Language » : automatique (celle de Windows), English ou Français. Appliqué aussitôt à la coque et aux pages ouvertes. Les boîtes dessinées par Chromium suivent au redémarrage.
- **Un seul tableau** : l'anglais reste écrit dans le code et sert de clé ; `pages::french::WORDS` donne le français. `lang::tr` traduit les mots de la coque, `french::page` ceux des pages.
- **Rien d'oublié** : un test lit le code source et refuse tout texte passé à `tr`, `Toast` ou `Notice` sans traduction ; d'autres comparent chaque page et chaque menu dans les deux langues.
- **Ce qui vient de l'utilisateur ne se traduit pas** : ses titres et ses noms portent `translate="no"`. Un espace créé garde le nom de sa langue de naissance.
- **Paquet** : `locales\fr.pak` accompagne `en-GB.pak` ; `package.ps1` refuse un paquet sans lui.

## ADR-040 : Une réponse écrite par une IA, avec de vraies sources
- **Demande** : « comme Dia, une question posée et une IA répond avec les recherches qu'elle a faites sur internet, avec de vraies sources », et « ça doit être gratuit ».
- **Choix** : AERO cherche lui-même sur le web, affiche les sources, puis les donne à un modèle gratuit d'OpenRouter, avec le compte gratuit de la personne (sans carte, 18 ans et plus, 50 questions par jour). La page `aero://ask/` montre le tout. C'est une destination de plus pour `navigation::Intent::Search` (ADR-036), pas un moteur.
- **Pourquoi pas une clé dans AERO** : le dépôt est public et une clé partagée serait vidée en une heure. **Pourquoi pas un modèle sur le PC** : 2,6 Go à télécharger et 16 à 35 secondes avant le premier mot sur un processeur courant. **Pourquoi pas les services sans compte** : leurs conditions réutilisent les questions pour l'entraînement.
- **Sources sans compte** : Parallel, puis Exa s'il ne répond pas. Ils ne reçoivent que la question, et la précédente pour une suite. Sans compte OpenRouter, la page montre donc déjà les sources. Leurs conditions pour un usage anonyme ne sont pas écrites noir sur blanc : à leur demander avant une diffusion large.
- **La page lue ne part pas en recherche** : l'IA peut réclamer une recherche, mais jamais en choisir les mots, qu'une page aurait pu lui dicter ; seule la question de la personne part. Une question proposée par l'IA ne cherche que si elle ne reprend aucun mot parlant de la page (`Talk::offered`).
- **Numéros** : une citation renvoie à une source qu'AERO a trouvée. Le modèle ne peut ni inventer un lien, ni afficher une image : `ai/prose.rs` n'écrit que des paragraphes, listes, tableaux et citations.
- **Clé** : reçue par OAuth avec PKCE sur une adresse que la page de consentement rappelle et qu'AERO intercepte avant toute requête ; chiffrée par Windows (DPAPI) dans `ai.dat`, effacée par « Déconnecter ».
- **Connexion** (26 décembre 2026) : « simplifier la démarche en un seul clic », puis « demander de connecter un compte Google pendant l'installation ». L'accueil a une deuxième étape, « Se connecter avec Google », facultative, reprise dans la carte de la page de réponse et dans Paramètres. OpenRouter n'offre aucun moyen de désigner Google dans l'adresse : sur sa page d'inscription, dans l'onglet qu'AERO vient d'ouvrir, un script constant (`ai::brain::ENTER`) appuie une fois sur son bouton Google, que la personne vient de choisir dans AERO. Un geste de sa part, quinze secondes ou un passage par un autre site l'arrêtent. Si OpenRouter change sa page, le script ne trouve rien et la page reste utilisable à la main. Chromium saute en silence une page quittée sans un geste de la personne : dans cet onglet seulement, `Retour` passe par l'historique de la page.
- **Ce qu'AERO ne fait pas à la place de la personne** : choisir le compte, accepter les conditions, donner l'accord. La même connexion ouvre aussi les sites Google, puisqu'elle se fait dans le navigateur ; AERO n'a pas de compte à lui et ne lit rien de celui de Google.
- **Au redémarrage** : l'onglet garde sa question, pas la réponse. AERO ne repose jamais une question de lui-même.
- **Écarté** : deviner entre question et recherche. Entrée va à la destination choisie, visible en permanence.
- **Serveur d'AERO, écarté** (26 décembre 2026, choix du propriétaire) : il éviterait de relier un compte, comme Dia, mais il faudrait payer chaque question (0,15 à 0,35 centime de dollar, estimé) et faire passer celles de tout le monde par AERO. Pour dépasser 50 questions par jour, 10 $ de crédit achetés une fois chez OpenRouter en donnent 1 000.

## ADR-041 : Une barre qui prédit
- **Demande** : « des prédictions basées sur les prédictions Google, une vraie barre de recherche avec option IA ».
- **Remplace** les suggestions purement locales : rien ne partait pendant la frappe. Les prédictions viennent maintenant du moteur choisi, 110 ms après la dernière touche.
- **Ce qui ne part jamais** : une adresse, un nom de groupe, un e-mail, une longue suite de chiffres (`ai::guess::may_send`). Un mot de passe tapé là par erreur est retenu s'il en a la forme ; un mot de passe fait d'un simple mot ne se reconnaît pas. Startpage n'en propose pas : rien n'est envoyé à un autre moteur à sa place. Un réglage coupe tout.
- **Entrée ne ment pas** : la première ligne dit ce qu'elle fait. Une réponse tardive ne change jamais la ligne choisie au clavier.
- **Tab** change la destination (AERO, le moteur, Google IA, ChatGPT) ; Échap et F6 sortent du champ, ce que Tab faisait depuis l'ADR-017.

## ADR-042 : L'assistant de page
- **Demande** : « un bouton en haut à droite, une petite fenêtre de chat, l'IA a le contexte de la page ».
- **Choix** : un second navigateur CEF, `PANEL`, dans la carte de la page. Il affiche `aero://chat/` avec le même moteur de texte que la page de réponse : une conversation par onglet, la même aux deux endroits, en mémoire seulement. Refermé, il est détruit après un moment ; la conversation reste.
- **Ce qui part** : rien à l'ouverture. Avec une question, le texte de la page (40 000 caractères au plus), et seulement vers un hébergeur qui ne garde rien (`zdr`). Une pastille dit « Lit cette page », avec une croix. Dès qu'une page a été lue, toute la suite de la conversation suit la même règle.
- **Page hostile** : son texte est donné comme une donnée. Le modèle ne peut ni ouvrir, ni cliquer, ni envoyer. Un lien, une page ou une ligne de commande ne peuvent pas poser de question.

## ADR-043 : ChatGPT est une destination
- **Demande** : « si mon compte est configuré, il va ouvrir ChatGPT et faire la recherche demandée ».
- **Choix** : ouvrir `chatgpt.com` avec la question et la recherche web demandée. AERO sait si une session existe au seul nom d'un cookie ; sa valeur n'est ni lue, ni gardée, ni journalisée.
- **Limite** : quand on est connecté, ChatGPT remplit la question et attend une pression sur Entrée. C'est une protection d'OpenAI ; AERO ne la contourne pas et le dit dans Paramètres.
- **Écarté** : « Sign in with ChatGPT » pour répondre dans AERO. Les comptes gratuits y sont refusés en pratique.

## ADR-044 : Une réponse sans attendre
- **Demande** : « les modèles gratuits sont très demandés, donc j'ai pas de réponse », « un bouton pour passer la recherche par notre compte ChatGPT, pas par l'API », « l'IA de Google ne pourrait pas avoir une option gratuite ? ».
- **Ce qui se passait** : d'abord un refus (429), après lequel AERO abandonnait. Puis, GLM 5.3 mis en premier, un silence : OpenRouter acceptait (200) et rien ne s'écrivait pendant 91 s. OpenRouter passe au modèle suivant après un refus, jamais après un silence, et aucun réglage ne le lui demande.
- **Choix** : quatre destinations toujours proposées, AERO, le moteur, **Google IA** et **ChatGPT**. Les deux dernières ouvrent leur propre site avec la question ; elles sont gratuites et ne demandent ni compte ni clé ; Google IA cite ses sources. Elles sont dans la barre, sur la page Nouvel onglet, à côté de chaque réponse et dans l'assistant. Elles reçoivent la question, et la précédente pour une suite, jamais la page lue. Une question proposée par l'IA qui reprend des mots d'une page n'y part pas non plus : même règle que pour la recherche web (`Talk::offered`).
- **Trois essais, minutés par AERO** (`brain::tries`) : INTELLECT-4, puis Gemma 4, huit secondes de silence au plus chacun, puis GLM 5.3, quarante-cinq. Un refus, un silence, un modèle retiré ou interdit par le compte passe au suivant ; la limite par minute du compte, non. D'après OpenRouter, un appel refusé compte dans les 50 du jour : AERO écrit « jusqu'à 50 ». Une réponse vide passe aussi au suivant. Il est refait à partir de l'état du moment : une page retirée ou un compte déconnecté entre-temps ne repartent pas. Ensuite, « Demander à Google IA » devient le bouton principal.
- **Mesures du 26 décembre 2026, au soir**, sans clé, par une passerelle publique : INTELLECT-4 écrit en 0,6 à 1,7 s mais refuse par vagues (9 appels sur 12, puis 10 sur 10) ; Nemotron 3.5 répond en 0,4 à 0,9 s, 20 fois sur 20 ; Flint a mis 40 s. Chiffres publics d'OpenRouter pour GLM : début en 3,6 s une fois sur deux, plus de 24 s une fois sur dix.
- **Le prix de la vitesse** : d'après OpenRouter, l'hébergeur d'INTELLECT-4 garde les questions et peut s'entraîner dessus (ses propres conditions disent le contraire) ; Gemma les garde 55 jours sans s'entraîner ; GLM ne garde rien. AERO le dit avant la connexion et dans les Paramètres. Une question avec une page ne part toujours que chez GLM, même si c'est plus lent.
- **Nemotron, écarté malgré sa fiabilité** : les conditions d'essai de NVIDIA excluent la production et les données personnelles. **Particle-1**, écarté : ses conditions excluent les particuliers.
- **Journal** : `assistant_answer` nomme l'hébergeur qui a refusé, la limite du compte, un silence ou un modèle interdit par le compte (`policy`), avec le délai du premier mot, jamais la question.
- **API Gemini, écartée** : son offre gratuite n'est pas permise pour une application proposée en Europe, ses conditions y imposent l'offre payante. Le Mode IA de Google est, lui, ouvert à tous sur son site. AERO ne recopie pas sa réponse dans sa propre page.
- **OVHcloud, écarté** : sans compte, il refuse plus de 1 000 caractères, et AERO en envoie vingt fois plus. **Vireonix**, rapide et sans compte, écarté : opérateur inconnu, qui s'entraîne sur les questions. **AI Horde**, écarté : attente et bénévoles inconnus.
- **Pour plus tard** : Cloudflare Workers AI avec le compte de chacun (90 à 180 réponses par jour, estimé), s'il existe un domaine à AERO ; un modèle sur le PC (Gemma 4 E2B, 2,6 Go), la seule solution qui ne dépende de personne.

## ADR-045 : Sans la bulle de connexion des sites (FedCM)
- **Ce qui se passait** : ChatGPT faisait tomber AERO, cinq secondes après son ouverture, chez une personne connectée à Google. Tout site qui affiche la bulle « Continuer en tant que… » était touché, 0.3.0 comprise.
- **Cause** : pour dessiner cette bulle, Chromium 158 demande la fenêtre Chrome qui entoure la page. Les pages d'AERO sont en style Alloy, sans cette fenêtre : pointeur nul, `libcef.dll+0x59d27d8`. Défaut connu de CEF (chromiumembedded/cef#4373). Reproduit à la même adresse avec un faux service de connexion sur `localhost`.
- **Choix** : `FedCm` est désactivé au démarrage. Le site voit que la fonction n'existe pas et montre son bouton de connexion habituel. À réactiver quand AERO passera à une version de CEF corrigée, après avoir rejoué l'essai.
- **Vérifié** : le même essai tient, et 33 autres fonctions qui ouvrent une bulle ou un sélecteur (clés d'accès, micro, partage, paiement, USB, fichiers…) aussi.

## ADR-046 : Un nouvel onglet est un lieu (Panorama)
- **Demande** (27 décembre 2026) : « revoir l'entièreté de la page d'accueil, pouvoir la personnaliser », « bien animé », « plus compact », avec « les favoris et sites souvent consultés » et jamais l'historique, « même flouté ». Vingt maquettes, puis : « part sur panorama ».
- **Choix** : un paysage d'un seul tenant, de la mer aux hauts plateaux. Favoris, sites souvent ouverts et dossiers y ont chacun leur endroit ; la caméra voyage de l'un à l'autre. Remplace le logo, « Where to? », la grille de favoris et les trois pages récentes.
- **Rien de l'historique ne s'y voit** : ni titre, ni image, ni recherche, ni heure. `Snapshot::home` ne contient que des sites. Un favori s'appelle par son site (`home::site_name`), sauf si la personne l'a renommé elle-même : le nom donné d'office est souvent le titre d'une page.
- **Souvent ouverts** : huit sites au plus, calculés à chaque fois depuis l'historique et jamais enregistrés. Sans page de connexion, moteur de recherche, adresse locale ni favori déjà montré. On peut en masquer un, ou tout éteindre ; rien si l'historique est coupé. Effacer l'historique oublie aussi les sites masqués.
- **Peint d'avance** : les cinq plans, le grain et les nuages sont calculés une fois pour toutes par `outils/panorama` et rangés dans `assets/home` (2,6 Mo depuis l'ADR-051). La maquette les peignait à l'ouverture : plusieurs secondes la première fois. La page ne fait que les éclairer et les déplacer, en une passe WebGL 2.
- **Ces images ne sont pas des photos** mais des mesures (relief, matière, ombre) : une seule série donne le jour, la nuit et toutes les couleurs.
- **Images servies par `aero://`** : douze noms exacts (ADR-051), à la page Nouvel onglet seulement (`home::image`). Sa CSP gagne `connect-src 'self'` et `img-src 'self'` ; celle des autres pages ne change pas.
- **Réglée sur place** : la page envoie son état entier (`?do=home`), AERO le relit, le refuse en bloc si une valeur est fausse, et l'écrit dans `home.json`. Refusée, la page reçoit l'accueil d'à présent : elle ne garde pas à l'écran un réglage perdu. Aucun pont entre JavaScript et Rust (ADR-013).
- **Deux nouveaux onglets ouverts** : l'état entier de l'un effacerait les dossiers rangés dans l'autre. Chaque envoi porte donc le tour de l'accueil dont il est parti (`State::home_turn`) ; un tour dépassé est ignoré, et la page mise à jour.
- **Rien ne se perd d'un geste** : un dossier supprimé se rétablit (« Rétablir … ») tant qu'on reste dans Personnaliser. Douze favoris et vingt-quatre sites par dossier ; ceux qui ne tiennent pas dans la fenêtre sont derrière « +N ».
- **Au repos** : 30 images par seconde au plus, plus aucune après 45 secondes sans geste, ni quand la page est cachée ou préparée d'avance (ADR-020). Une seule image en Glide.
- **Barre du haut** : la page dit quel ciel elle montre (`?do=sky`), la barre le prolonge. Elle dit aussi la couleur de ses deux coins du bas : la carte, qui les lisse sous la page, y laissait un liseré blanc. Un nouvel onglet s'ouvre sous le dernier ciel connu, oublié quand le thème change. Le champ de la page et la vraie barre suivent la même règle de place, écrite deux fois (`pages::home::field`, `home.js`) et vérifiée par un test.
- **Fluidité** : à chaque image d'un voyage, seuls le paysage et des calques déjà peints bougent. L'encre des textes ne change en route que pour passer du clair au foncé : la suivre partout les repeignait tous à chaque image (312 images sur 480, contre 460 depuis). La finesse baisse si l'ordinateur ne suit pas, mais seulement à l'arrêt.
- **Mesures** (27 décembre 2026, Windows 11 ARM64, `release`, page de 915 × 714 px à 200 %, écran à 120 Hz) : une image du paysage coûte environ 1 ms de carte graphique ; pendant un voyage, 96 % des images à l'heure, la plus longue attend 34 à 42 ms, au départ ; les premiers voyages après l'ouverture sont moins réguliers. Le paysage prend 60 Mo de mémoire graphique par page. Immobile, il occupe un quart de cœur pendant 45 secondes, puis plus rien. En Glide : trois dessins par voyage, aucun au repos.
- **Sans carte graphique** : le même ciel en dégradé, et tout le reste marche.

## ADR-047 : Ce que Chromium garde sur le disque, et comment l'effacer
- **Demande** (27 décembre 2026) : la navigation privée et des « bloqueurs un peu de tout, de sécurité ». En cherchant ce que laisse une page, AERO s'est trouvé moins discret qu'il ne le disait.
- **Trouvé** : Chromium tenait son propre journal des pages, que « Effacer l'historique » n'atteignait pas (`History`, `Top Sites`, `Favicons`…). Il en tenait un second à côté du profil, `segmentation_platform\ukm_db`, avec adresses et titres.
- **Choix** : `profile.rs` règle les préférences du contexte avant la première page. L'historique coupé dans AERO l'est aussi dans Chromium ; ses gestionnaires de mots de passe et de formulaires sont éteints, AERO a le sien. `SegmentationPlatformUkmEngine` est désactivé, avec `SegmentationPlatform`, le service qui le lit, et l'ancien fichier est supprimé à chaque démarrage. Le premier sans le second arrêtait AERO deux secondes après l'ouverture, sur un profil neuf ou en fenêtre privée, mais pas sur un ancien profil : à essayer désormais sur les trois.
- **Effacer** : Chromium tient ses fichiers ouverts tant qu'il tourne. La demande est écrite (`erase`) et exécutée au démarrage suivant, avant lui : ses journaux pour l'historique, tout le profil pour « Données des sites ». Les cookies, eux, partent tout de suite. Si un fichier est tenu par un autre programme, la demande reste écrite et reprend au démarrage d'après.
- **Deux AERO** : un verrou nommé d'après le dossier (`Claim`) interdit d'effacer un profil dont un autre AERO se sert. Un second (`OPEN`) dit s'il répond encore : rouvert aussitôt fermé, AERO attend que l'ancien ait fini au lieu de s'adresser à lui.
- **À savoir** : `set_preference` refuse sans un mot une chaîne d'erreur nulle, ce que donne `CefString::default()`. Tous les réglages étaient ignorés au premier essai.

## ADR-048 : Une fenêtre privée est un autre AERO
- **Choix** : « Fenêtre privée » (Ctrl+Maj+N) lance le même programme avec `--private`. Un second processus, son propre dossier, un contexte en mémoire. Écarté : un contexte privé dans le même processus. Il coûterait moins de mémoire, mais un seul oubli dans le code ouvrirait un lien privé dans le profil normal.
- **Elle prend** : les favoris, les préférences, les sites laissés sans bloqueur et les mots de passe, à remplir seulement. **Elle ne rend rien** : ni visite, ni onglet, ni favori, ni réglage, ni mot de passe, ni journal. Ce qui n'a pas de sens ici dit pourquoi (`State::refused`).
- **L'IA d'AERO s'y tait** : elle passe par un compte à son nom. Google IA et ChatGPT restent, sur leur site.
- **Windows** : ni les touches de lecture, qui montreraient le titre d'une vidéo, ni le compte Windows proposé aux sites, ni l'historique du presse-papiers, barre d'adresse comprise. `SetInputScope(IS_PRIVATE)` demande à Recall de ne pas la photographier ; Chromium le fait pour ses pages, pas pour la barre latérale.
- **Portes fermées** : un fichier reçu qu'AERO sait lire (page, PDF, SVG) s'ouvre dans la fenêtre privée, car Windows le confierait à l'AERO normal ; « Afficher la source », qui écrit la page dans un fichier temporaire, est retiré partout.
- **Ménage** : son dossier est vidé à la fermeture, puis de nouveau au démarrage suivant de n'importe quel AERO, si la fermeture s'est mal passée.
- **Dit simplement** : la page d'accueil privée annonce ce qui est oublié, ce qui reste (les téléchargements) et qui voit encore (sites, fournisseur d'accès, école, employeur). Jamais « anonyme » ni « invisible ».
- **Vérifié** : un mot placé dans l'adresse, un cookie et le stockage d'une page n'est dans aucun fichier, fenêtre ouverte comme fermée. Son dossier est vide après la fermeture.
- **Prix** : environ 460 Mo de plus tant qu'elle est ouverte.

## ADR-049 : Le bloqueur
- **Choix** : le moteur de Brave, `adblock` 0.14, et des listes publiques livrées avec AERO : EasyList, EasyPrivacy, Liste FR, uBlock. Première dépendance hors Windows et CEF : réécrire un moteur de filtres serait plus long et moins sûr. Écarté : une extension, que CEF ne charge pas en style Alloy.
- **Où** : le contexte partagé répond aux demandes de toutes les pages, sur le thread réseau (`guard.rs`), en 4 à 7 µs. Le moteur tout prêt est gardé dans `shield.dat` : 0,85 à 3,65 s à construire la toute première fois, 42 à 58 ms ensuite, sur un autre thread. Rien n'est chargé si le bloqueur est éteint.
- **Ne rien casser** : un script bloqué dont la page a besoin est remplacé par une version sans effet (`neutral.list`, tirée d'uBlock Origin). La place vide est cachée par `hide.js`, seulement dans les temps morts de la page.
- **Cookies d'autres sites** : bloqués par Chromium lui-même (`cookie_controls_mode`). Un cadre qui en a besoin (connexion, commentaires) peut les demander : accordé, car Chromium exige déjà un clic dans ce cadre et une visite précédente de son site. Les exceptions s'écrivent dans la préférence de Chromium : `set_content_setting` ne sait pas dire « n'importe quel site, dans une page de celui-ci » et ne faisait rien. Avec ce blocage part le signal « ne vendez pas mes données » (`Sec-GPC`).
- **Sites dangereux** : comparés sur ce PC à une liste publique, rien n'est envoyé. Cette liste a son propre moteur, prêt avant la première page. La page d'avertissement laisse « Ouvrir quand même », valable jusqu'à la fermeture, pour cette page seulement quand elle est chez un hébergeur (Google Sites). Un lien qui ouvrirait une nouvelle fenêtre ouvre un onglet qui avertit. Écarté : Google Safe Browsing, dont la clé est interdite à une application publiée ainsi. AERO dit qu'aucune liste ne les connaît tous.
- **Un site à la fois** : l'icône devant l'adresse montre combien de demandes ont été arrêtées et les rétablit d'un clic. YouTube est laissé tel quel au départ : il ralentit ou refuse la lecture aux bloqueurs, qui se périment en quelques jours.
- **Sites en `http://`** : ils ne s'ouvraient plus. Chromium attendait la réponse à une question que CEF ne pose pas. L'essai en `https://` a toujours lieu d'abord.
- **Listes** : le moteur lit `domain=site.*` comme un nom ordinaire ; `scripts/filters.py` écrit ces règles pour une cinquantaine de terminaisons. Sans cela, 89 exceptions d'uBlock ne servaient à rien.
- **Gain mesuré** (Windows 11 ARM64, mêmes pages avec et sans, médianes) : 523 demandes deviennent 406, soit 22 % de moins, et 12,1 Mo deviennent 9,2, soit 24 % de moins.
- **Limites** : ni WebSocket ni WebTransport. Les listes ont l'âge de la version d'AERO ; `scripts/filters.py` les rafraîchit.

## ADR-050 : La page affichée a toujours tout Chromium
- **Demande** (27 décembre 2026) : « il ne faut pas avoir de compromis sur la qualité ; si la personne veut aller loin dans le WebGL ou un site super animé, il n'y a rien qui bloque ou qui rend différent à cause de nos optimisations ».
- **Choix** : aucune économie ne se voit dans la page affichée, même en Glide. Corrige l'ADR-027 : `enable-low-end-device-mode`, `disable-rgba-4444-textures`, `force-prefers-reduced-motion`, `--optimize-for-size` et les plafonds de mémoire graphique et vidéo sont retirés.
- **Où AERO gagne alors** : dans ce qu'il ne charge pas (publicités, traqueurs, connexion d'avance à Google quand on cherche ailleurs) et dans les onglets quittés.
- **Un onglet quitté qui montre une scène** n'est plus déchargé : un canevas de plus de 60 000 pixels le garde, comme un son ou un texte tapé. `forms.js` le dit pour chaque cadre, même celui d'un autre site, où vivent la plupart des jeux en ligne.
- **Le bloqueur cède la place** : `hide.js` lit la page par parts de 50 éléments, dans ses temps morts ; une page qui n'en a pas lui donne 2 ms par seconde.
- **Mesuré** (Windows 11 ARM64, 120 Hz), scène WebGL 2 calculée au pixel, 40 éléments créés et 24 000 nombres déplacés à chaque image, 9 s, quatre passages de chaque : 117 à 119 images par seconde avec le bloqueur, 114 à 120 sans, 119 en Glide. Mêmes extensions, mêmes tailles, `prefers-reduced-motion` jamais forcé. Les rares images longues (jusqu'à 137 ms) viennent aussi sans le bloqueur.

## ADR-051 : Un ciel à l'heure, du verre et deux widgets
- **Demande** (27 décembre 2026) : que le paysage suive l'heure « comme sur macOS », « soigner le paysage avec de meilleurs effets en restant optimisé », mieux intégrer l'heure et la recherche, ajouter la météo et un agenda Google ou iCloud.
- **Le ciel est celui d'ici** : hauteur et direction du soleil et de la lune calculées dans la page (`heavens`), pour la ville de la météo si elle est choisie, sinon pour le fuseau de Windows (`ZONES`). Aucune localisation demandée. Sept heures de référence, du fond de la nuit à midi, le soir ayant ses propres couleurs. Repassé chaque minute, en un fondu. « Suit l'apparence » rend l'ancien réglage : un jour en clair, une nuit en sombre.
- **Une image, trois lumières** : chaque plan porte sa lumière du matin, et `jour-*` celles du soir et de midi. La page les mélange selon le soleil : les ombres tournent vraiment. Tout reste peint d'avance (`outils/panorama`).
- **Le temps qu'il fait** se voit si la météo est allumée : nuages selon la part de ciel couvert, sens et force du vent de la ville, pluie, neige, brouillard, orage. Chaque goutte et chaque flocon est un objet à sa distance : la pluie rebondit sur le verre et fait des ronds dans l'eau, la neige s'y amasse et blanchit le sol, un éclair passe rarement et jamais deux de suite. Rendu dans l'ADR-053.
- **L'heure est dans le ciel** : date et chiffres sont écrits dans une image à la place exacte de ceux de la page (qui restent, transparents, pour les lecteurs d'écran), et le nuanceur les éclaire : l'air prend leur pied, une ombre douce les détache. Un astre derrière eux ne laisse que sa lueur.
- **Le verre est dans l'image** : la recherche, les widgets et leurs panneaux sont cinq plaques du nuanceur, qui floutent le paysage lu en 150 × 100 et courbent leur bord. Un `backdrop-filter` par élément aurait refait un flou par image. Sans carte graphique ou en contraste élevé, un fond ordinaire les remplace.
- **Widgets éteints au départ**, dans Personnaliser. Rien ne part sur le réseau tant qu'aucun n'est allumé, ni en fenêtre privée, ni page cachée ou fenêtre réduite.
- **Météo : Open-Meteo**, gratuit, sans compte ni clé pour un usage non commercial, avec sa mention obligatoire. Il reçoit la ville tapée, puis une position arrondie au centième de degré ; comme tout serveur, il voit l'adresse IP. Toutes les 20 minutes au plus.
- **Agenda : l'adresse iCal** de Google (« adresse secrète ») ou d'iCloud (« Calendrier public »). La connexion Google demanderait une application vérifiée par Google et une clé livrée dans un dépôt public ; CalDAV d'iCloud, un mot de passe d'application. L'adresse vaut un mot de passe : chiffrée par Windows (DPAPI, `calendars.dat`), jamais donnée à la page ni au journal, `https` seulement, y compris après une redirection. Réponses compressées acceptées en `gzip` : le serveur d'Apple l'impose, et WinHTTP échoue sur le `deflate` d'Open-Meteo. Une adresse locale tapée est refusée ; un serveur choisi par la personne pourrait encore y rediriger, sans rien pouvoir en lire. AERO ne fait que lire. Un fichier qu'AERO ne sait pas déchiffrer est mis de côté (`calendars.old`), jamais écrasé, et repris dès qu'il s'ouvre de nouveau. Toutes les 15 minutes au plus.
- **Répétitions** : `agenda.js` les déplie avec `Temporal`, que Chromium fournit : heure d'été et fuseaux justes sans dépendance. Vérifié par `outils/panorama/agenda.essai.js`.
- **Discrétion** : l'historique reste invisible (ADR-046). Un agenda, lui, est montré parce que la personne l'a posé là ; « Masquer les titres sur l'accueil » ne laisse que l'heure.
- **Écarté** : un widget musique, qui montrerait un titre de page ; la position de Windows ; les cartes à rubans de lignes.

## ADR-052 : Où va la mémoire, et ce qu'apprend Gunwale
- **Demande** (27 décembre 2026) : étudier [Gunwale](https://github.com/Hansolox80/gunwale), « capable de vraiment rien consommer », et s'en rapprocher.
- **Constat** : sous Windows, Gunwale est lui aussi Chromium (WebView2). Ses chiffres comptent la mémoire de travail privée, plus basse de 30 à 40 % que la mémoire privée qu'AERO publie, sur des pages d'essai de 21 à 87 Ko. Comptée comme ici, une fenêtre vide y prend 165 Mo et dix onglets légers 586 Mo. Sa vraie économie est de fermer les onglets au bout de 15 minutes ; AERO le fait déjà, après une minute en Glide et trente en Cruise, sans perdre un texte tapé ni une scène 3D.
- **Repris de l'étude, chez nous** : le plus gros poste évitable était l'accueil. La page préparée d'avance garde son paysage à moitié fin, soit un quart de sa mémoire, et s'affine une fois vue, un plan à la fois et à l'arrêt. Quittée depuis une minute, elle rend tout le paysage. En Glide, Chromium ne garde plus de processus de page d'avance.
- **Mesuré** (Windows 11 ARM64, mémoire privée de tous les processus) : cinq sites calmes, 70 secondes après, 700 Mo en Cruise (environ 850 avant) et 304 en Glide (444 à 458 avant que les onglets quittés soient fermés). Quinze sites avec YouTube affiché, 75 secondes après : 1 626 Mo en Cruise, 805 en Glide. La 0.5.0 y donnait 1 307 et 565 : YouTube seul varie de 200 à 400 Mo d'un essai à l'autre, et Glide ne bride plus la page affichée (ADR-050).
- **Écarté** : vider la mémoire de travail (`EmptyWorkingSet`), qui n'améliore que le chiffre et ralentit le retour ; un seul processus, ou la carte graphique dans le processus principal, moins sûrs et moins stables ; un processus par site, qui affaiblit l'isolation ; plafonner JavaScript ou la carte graphique, contraire à l'ADR-050 ; passer à WebView2.

## ADR-053 : L'accueil au rythme de l'écran
- **Demande** (27 décembre 2026) : « je veux que ce soit ultra fluide, on dirait que c'est 10 images par seconde ; fais mieux le rendu direct de la météo ».
- **Causes trouvées** : le décor entier était recalculé à chaque image, donc plafonné exprès à 30 par seconde au repos ; la pluie avançait à l'horloge ralentie du vent ; le mouvement se figeait après 45 secondes ; sur une carte graphique modeste, un paysage complet prend plus de temps qu'une image n'en a.
- **Trois couches** (`home.glsl`, séparées par des lignes `////`) : *le paysage*, seule passe chère ; *la vitre*, qui fond deux paysages l'un dans l'autre et pose brume, éclair, heure et verre ; *ce qui tombe*, des rectangles tracés en une fois par lot, chacun à sa place dans l'espace.
- **Au repos**, le paysage est peint par tranches horizontales, une par image, dans une troisième texture, une quinzaine de fois par seconde ; la vitre montre le passage de l'un à l'autre à chaque image. Nuages, eau et herbe bougent assez lentement pour que ce fondu ne se voie pas.
- **En voyage** : remplacé par l'ADR-054. Le paysage n'est repeint en entier que si la personne le tient (glisser, pavé tactile) ou le règle dans Personnaliser ; si la carte ne suit pas, c'est sa finesse qui baisse, jusqu'à la moitié, jamais le rythme. Le coût est lu sur la carte elle-même (`EXT_disjoint_timer_query_webgl2`), ou déduit des images en retard.
- **Ce qui tombe suit de vraies secondes**, pas l'horloge du vent. Le mouvement dure trois minutes après le dernier geste, puis le décor s'endort.
- **La page d'avance** ne garde qu'une image du paysage sur trois.
- **L'affinage ne se sent plus** : une page qu'on vient d'ouvrir passe ses images à pleine finesse sous les yeux de quelqu'un. `createImageBitmap` les réduisait sur le fil de la page (40 à 80 ms chacune) et `texImage2D` les donnait d'un coup. `drip` les donne par bandes, une par image de l'écran, et c'est la carte graphique qui les réduit et les retourne.
- **Deux petits paysages** : celui que floute le verre, et un autre pour lire la couleur des textes ailleurs. Avec un seul, le verre clignotait pendant cette lecture.
- **Le fond de secours** (`--plain`), caché derrière le paysage, n'est plus recalculé tant que celui-ci est là : chaque minute, il faisait repeindre toute la fenêtre.
- **Mesuré** (Windows 11 ARM64, écran à 120 Hz, sans carte graphique dédiée, fenêtre de 1793 × 1251 points) : 118 à 120 images par seconde au repos, en voyage, sous une forte pluie et sous la neige, chacune peinte (3 583 sur 3 583 en trente secondes) ; avant, 30 au repos. **Corrigé par l'ADR-054** : ces chiffres comptent les images que la page demande, pas celles qui arrivent à l'écran ; en voyage, 76 par seconde seulement y arrivaient. Dans les 3,5 secondes qui suivent l'ouverture d'un onglet : 399 à 422 images sur 420 attendues, sans trou de plus de 67 ms quand l'ordinateur est calme ; avant ces deux corrections, 357 à 382 avec des trous de 133 ms. Sur le Mac, à finesse égale, une image coûte 2,8 à 3,3 ms de carte graphique au repos, contre 5,9 à 6,5.
- **Reste** : un changement de météo, ou la relecture des couleurs toutes les cinq minutes, coûte encore deux ou trois images (17 à 50 ms). Quand l'ordinateur est très chargé par autre chose, des images se perdent encore.
- **Écarté** : baisser la définition au repos ; une vidéo ; une couche HTML par goutte.

## ADR-054 : Les voyages de l'accueil sont des images
- **Demande** (27 décembre 2026) : « la page d'accueil n'est vraiment pas fluide, surtout dans les transitions quand on va dans les catégories » ; ne plus calculer « une vraie montagne, mais plutôt une image » avec des effets par-dessus, « comme dans les jeux vidéo ».
- **Constat** : la mesure de l'ADR-053 comptait les images demandées par la page. Comptées à leur arrivée à l'écran (`DXGISwapChainImageBacking::Present` dans une trace de Chromium), un voyage n'en donnait que 76 par seconde, avec 47 trous de plus de 20 ms et le fil de la page occupé à 77 %.
- **Le paysage est peint d'avance, puis il glisse** : au repos, `home.js` peint chaque plan du sol (montagnes, eau, plage, herbe) en une longue image déjà éclairée, à l'heure et au temps du moment, un morceau par image de l'écran. Un voyage ne fait que faire glisser ces images à des vitesses différentes. Ce sont des animations de Chromium, jouées hors du fil de la page : un script occupé ne les arrête pas.
- **Le ciel et le temps restent vivants** : dans la première version, le ciel était dans l'image du fond, et l'heure, la brume et les rideaux de pluie dans une image posée devant. « Quand on change de catégorie en slide, la météo bug, elle saute » : les nuages avaient jusqu'à 160 points de retard sur ceux du paysage, la brume et la pluie jusqu'à une minute. Le ciel, si loin qu'il bouge à peine, se peint maintenant à chaque image derrière celles du sol (`heights`) ; la vitre (heure, verre, pluie, neige, brume, éclairs) devant, sur un fond qui devient transparent (`u_bare`), avec le même nuanceur qu'à l'arrêt. Si la page prend du retard, seuls le ciel et la pluie attendent, jamais le sol.
- **Aucun raccord visible** : au départ puis à l'arrivée, l'écart du ciel avec le paysage calculé passe de 11 à 13 sur 255 à 1,1 à 1,6, par temps nuageux, de pluie, de brume et de neige. Le flou du verre est un `backdrop-filter`, sur quatre plaques au plus et le temps du voyage.
- **Au réveil** d'une page endormie, l'averse revient en une seconde et demie ; elle surgissait d'un coup à la fin du premier voyage.
- **Une seule boucle d'images** (`loop`) : relâcher un glissé en lançait une de plus à chaque fois, et chaque image de l'écran était calculée deux fois, puis trois, puis cinq. C'était une bonne part des saccades de la version publiée.
- **Une répétition**, une fois par page, sous le paysage : la carte graphique prépare ses programmes et ses morceaux d'image avant le premier voyage, qui s'arrêtait 336 ms.
- **À l'arrêt**, le paysage vivant de l'ADR-053 reprend : nuages, eau, herbe et lumière bougent encore.
- **À la main** (glisser, pavé tactile), ce sont les mêmes images, placées par la page. Restent calculés en direct : Personnaliser, et un voyage lancé pendant que la page change de taille ou de lumière.
- **La page parle à AERO par une requête** (`XMLHttpRequest` vers `?do=…`), plus par un lien : pour un lien, Chromium prépare toute une page (jusqu'à 65 ms d'arrêt). Les contrôles sont les mêmes : page Nouvel onglet, cadre principal, adresse d'AERO, clé vérifiée sur le fil de l'interface (`act`). Les autres pages internes gardent leurs liens.
- **Mesuré** (Windows 11 ARM64, écran à 120 Hz, fenêtre agrandie de 2480 × 1634 pixels, cinq voyages de suite, images arrivées à l'écran) : 119 par seconde contre 76, un ou deux trous de plus de 20 ms contre 47, le pire de 24 à 46 ms contre 156 ; 120 au repos contre 104. Avec le ciel vivant, de nuit et par temps clair : 119, pire 37 ms ; sous une forte pluie : 119, pire 46 ; sous une forte neige : 119, pire 39 ; en glissant sous la pluie : 119, pire 24 à 30. Ces temps sont forcés dans la page d'essai.
- **À savoir** : sur batterie faible (20 % sur le PC d'essai), l'économiseur d'énergie de Windows limite Chromium à 30 images par seconde, accueil compris. AERO n'y peut rien.
- **Écarté** : des cartes de relief (« normal maps ») : les plans portent déjà leur lumière et leurs ombres, peintes d'avance et colorées selon l'heure, et éclairer un relief à chaque image ramènerait le calcul qu'on voulait éviter ; une vidéo, figée à une heure et à un temps ; un défilement CSS, qui n'a pas la bonne courbe.

## ADR-055 : La recherche se déroule depuis son champ
- **Demande** (27 décembre 2026) : « la barre de recherche, quand on clique dessus j'ai encore l'ancienne ; retravaille-la, fais une belle animation de transition ».
- **Le champ devient la barre** : le verre reste celui de la page, qui l'allonge (`home.field`), pendant qu'AERO pose par-dessus, au même endroit et dans les mêmes encres, sa barre sans fond. Le champ, l'invite et le texte tapé ne bougent pas d'un point ; les choix de moteur puis les suggestions apparaissent dessous. Échap la replie de la même façon.
- **Un seul champ de saisie** : c'est toujours le contrôle de Windows (IME, presse-papiers, lecteurs d'écran), rendu transparent. Son invite est peinte par AERO : le gris de Windows était illisible sur un fond sombre.
- **Ailleurs que sur l'accueil**, même barre sur fond plein. En contraste élevé, ou sans carte graphique, le fond plein sert aussi sur l'accueil.
- **La couleur du verre** arrive de la page avec celle du ciel (troisième valeur de `sky`), vérifiée comme elle.
- **Mesuré** (mêmes conditions) : 115 à 118 images par seconde à l'ouverture, pire trou de 31 à 37 ms, contre 91 ms avant le nouveau canal.
- **Le verre retient la souris** : Windows donne à la fenêtre du dessous tout point où rien n'est peint ; un voile invisible (0,8 %) évite qu'un clic entre deux lettres ferme la barre.
- **Écarté** : une seconde barre dans la page, qui aurait donné deux saisies à tenir égales, et à la page le texte tapé et l'historique des suggestions.

## ADR-056 : Quatre paysages au choix pour l'accueil
- **Demande** (27 décembre 2026) : « trois nouveaux environnements bien travaillés, attention à ce que ça ne fasse pas IA, soigne vraiment le tout ».
- **Choix** : la Côte reste le paysage de départ ; s'y ajoutent les Toits de Paris, la Forêt de Fontainebleau et les Sommets. On en change dans Personnaliser, d'un clic, avec un fondu de 0,9 s. Le choix est `land` dans `home.json` (`coast`, `roofs`, `forest`, `peaks`) ; absent, c'est la Côte.
- **Aucune image générée par une IA, aucune photo, rien à créditer** : chaque lieu est modelé en code (`outils/panorama/lieux/<Lieu>.swift` pour les formes, `.metal` pour les matières), puis calculé par un lanceur de rayons écrit pour l'occasion, sur la carte graphique du Mac.
- **La lumière n'est pas peinte** : pour chaque point, l'atelier mesure la teinte propre, puis ce qu'il reçoit du soleil du matin, de midi et du soir, du ciel, et des lampes. La page mélange ces mesures à l'heure, à la saison et à la météo du moment. Un même jeu d'images sert donc du lever à la nuit, sous la pluie comme sous la neige.
- **Le code d'un lieu tient dans un fichier** (`src/pages/lands/<clé>.js`) : ses plans, sa couleur de sol, et le bout de shader qui lui est propre (fenêtres allumées, feuillages selon la saison, brume). Le voyage, le ciel, la météo, le verre et les textes sont communs. La Côte garde son ancien format, au point près.
- **Chargement** : seules les images du lieu choisi sont décodées. Le nouveau se prépare en entier derrière l'ancien ; s'il ne peut pas être dessiné, l'ancien reste.
- **Encre des textes** : dans les nouveaux lieux, le bas de la page garde la même encre d'un bout à l'autre du voyage, celle qui demande le moins de voile en tout. Sur la Côte, l'eau et le sable alternent : chacun la sienne.
- **Ciel commun revu**, donc aussi celui de la Côte : les nuages cachent les étoiles, la lune ne se voit plus en plein jour, le brouillard est gris perle, la pluie a un plafond bas, et le couchant va de l'or au bleu ardoise au lieu du violet.
- **Changer de lieu sans figer l'écran** : les images partent vers la carte graphique par bandes, une par image affichée, et les couleurs où se lisent les textes sont demandées ensemble, pour ne l'attendre qu'une fois. La page préparée d'avance attend quatre secondes avant de suivre le choix, et envoie elle aussi par bandes : elle partage la carte graphique avec la page qu'on regarde, et c'est surtout elle qui la figeait.
- **La page préparée d'avance se charge endormie** (`set_awake(false)` dans `tabs.rs` jusqu'à la fin de son chargement) : elle croyait s'ouvrir sous les yeux de quelqu'un, et envoyait ses images d'un bloc, deux fois. **Ce qui reste** : environ deux secondes après l'ouverture d'un onglet, l'animation peut marquer un arrêt de 200 ms environ, une fois, quand cette page trace son premier paysage. Ce temps est celui du pilote graphique ; un premier tracé d'un seul point, fait d'avance, n'y change rien (essayé, retiré).
- **Heure et date** : leur ombre est faite de deux flous, l'un serré, l'autre large, qui s'efface sous la date. Elle se lit sur les quatre lieux sans dessiner de contour.
- **Mesuré** (Windows 11 ARM64, écran à 120 Hz, fenêtre de 2480 × 1634 pixels, images arrivées à l'écran). Cinq voyages de suite, deux séries : 117 par seconde sur la Côte (une seule série), 117 et 118 aux Toits, 117 et 111 en Forêt, 118 et 117 aux Sommets ; quatre à douze trous de plus de 20 ms, le pire de 43 à 86 ms. Quatre changements de lieu de suite, trois séries : 112, 116 et 113 par seconde, contre 68 avant l'envoi par bandes ; le pire trou passe de 376 ms à 117, 133 et 118 ms, juste avant que le fondu ne commence. Ouvrir un onglet : pas de gain démontré, les séries se recouvrent (0,97 et 1,10 s d'images perdues avant la page endormie, 0,87, 0,73 et 1,30 s après).
- **Écarté** : Blender et des relevés d'altitude (téléchargements), des photos libres (éclairage figé, une seule heure), un lieu calculé en direct (saccades, voir ADR-054).

# Architecture technique — AERO

## Vue d'ensemble

AERO est un navigateur autonome Windows reposant sur une **base de code Rust commune** pour `aarch64-pc-windows-msvc` (ARM64) et `x86_64-pc-windows-msvc` (x64). Seuls les binaires natifs CEF, la bibliothèque `AERO.dll` et le package final sont produits séparément par architecture.

La **coque** (sidebar, barre de navigation, menus, contrôles de fenêtre) est native : Win32 pour les fenêtres, Direct2D et DirectWrite pour le dessin. **CEF** n'affiche que les pages, dans une fenêtre enfant par onglet vivant.

```
AERO.exe (bootstrap.exe CEF)
  └─ charge AERO.dll → RunWinMain(instance, ..., sandbox_info)
       ├─ sous-processus Chromium (--type=renderer|gpu-process|utility)
       │    └─ execute_process() → sortie immédiate avec le code CEF
       └─ processus navigateur principal
            ├─ initialize(Settings { no_sandbox: 0, root_cache_path, log_file })
            ├─ on_context_initialized()
            │    ├─ scheme::install()              [pages internes aero://]
            │    └─ controller::start()            [préférences, fenêtre, modèle, premier onglet]
            ├─ run_message_loop()                  [boucle Win32 gérée par CEF]
            └─ shutdown()                          [arrêt ordonné multi-processus]
```

## Circulation des événements

```
 souris, clavier, DPI, thème (window/)      rappels CEF (engine/handler.rs)
                 │ dispatch                        │ post (file + WM_APP_EVENTS)
                 └───────────────┬─────────────────┘
                 file d'événements, un à la fois (app/controller.rs)
                                 │
                 State::update(Event) → Vec<Effect>  (app/state.rs, sans Win32 ni CEF)
                                 │
                 ┌───────────────┴─────────────────┐
     effets sur les navigateurs              zones de la coque à redessiner
         (engine/tabs.rs)         (window/win32.rs → ui/shell.rs → ui/render.rs)
```

- **Un seul thread** : la fenêtre, le modèle et les rappels CEF vivent sur le thread UI de CEF. Seule exception, le gestionnaire du schéma `aero://` répond sur le thread IO à partir d'une copie des données protégée par un `Mutex`.
- **Aucun rappel CEF ne modifie le modèle** : il dépose un événement. `do_close` est le seul à agir sur place : il détruit la surface de l'onglet que CEF ferme.
- **Aucun emprunt de `RefCell` ne dure pendant un appel Win32 ou CEF**, qui peut rappeler la coque.

## Rôle des modules

| Module | Responsabilité | Dépendances |
|---|---|---|
| `src/lib.rs`, `src/main.rs` | Export `RunWinMain` requis par `bootstrap.exe` (sandbox) ; point d'entrée de secours | `cef`, `engine` |
| `src/engine/mod.rs` | Initialisation API CEF, sous-processus, `Settings`, boucle et `shutdown` | `cef`, `settings`, `logging` |
| `src/engine/app.rs` | `CefApp` : schéma interne, démarrage de la coque, relance par une seconde instance | `cef`, `app::controller` |
| `src/engine/handler.rs` | `CefClient` d'un navigateur : traduit chaque rappel en événement, filtre les navigations vers `aero://`, calcule Précédent et Suivant en sautant les pages d'erreur | `cef`, `app`, `navigation` |
| `src/engine/guard.rs` | Bloqueur : juge chaque demande d'une page sur le thread réseau, cache les places vides (ADR-049) | `cef`, `shield` |
| `src/engine/profile.rs` | Contexte normal ou privé, préférences de Chromium, effacement au démarrage (ADR-047, 048) | `cef`, `settings` |
| `src/shield.rs` | Listes de blocage et moteur, sans CEF ni Windows | `adblock` |
| `src/engine/tabs.rs` | Navigateurs vivants : création, affichage, veille, parcage, fermeture | `cef`, `windows-sys` |
| `src/engine/chatgpt.rs` | Une session ChatGPT existe-t-elle ? Au seul nom d'un cookie (ADR-043) | `cef` |
| `src/engine/downloads.rs` | Emplacement, suivi et commandes des téléchargements (ADR-022) | `cef`, `app` |
| `src/engine/scheme.rs` | Transport des pages `aero://` | `cef`, `pages` |
| `src/app/state.rs` | **Modèle** : espaces, onglets, groupes, favoris, historique, téléchargements, réglages ; règle ACTIVE / WARM / PARKED | pur |
| `src/app/state/session.rs` | Session et historique en texte (ADR-021) | pur |
| `src/app/icons.rs`, `src/app/state/icons.rs` | Icônes des sites de la session, gardées dans `icons.bin` | pur |
| `src/app/controller.rs` | File d'événements, exécution des effets, mise à jour de la coque | tous |
| `src/app/{shortcuts,suggest,prefs,dates,files}.rs` | Raccourcis, suggestions locales, préférences (`shell.conf`), dates, noms de fichiers | pur |
| `src/ai/` | L'IA sans réseau : `brain.rs` choix du modèle et erreurs, `web.rs` sources, `guess.rs` prédictions et ce qui a le droit de partir, `talk.rs` la conversation et ce qu'on envoie, `prose.rs` le texte du modèle en HTML sûr (ADR-040 à 042) | pur |
| `src/app/assistant.rs` | Compte, clé chiffrée, recherches et réponses en flux, une conversation par onglet | tous |
| `src/net.rs` | Demandes HTTPS par WinHTTP, communes à l'IA, aux prédictions et aux mises à jour | `windows-sys` |
| `src/ui/theme.rs` | Source unique des couleurs, rayons et durées (UI_DESIGN A.2 à A.6) | pur |
| `src/ui/glass.rs` | La matière des surfaces : corps, lumière de bord, ombre et grain (ADR-037) | pur |
| `src/ui/{layout,view,anim,menu,tips,tiles,shadow,icons}.rs` | Géométrie, état d'affichage éphémère, animations, contenu des menus, infobulles, pastilles et logos des sites, ombres, icônes | pur |
| `src/ui/{render,shell,popup}.rs` | Primitives Direct2D / DirectWrite ; dessin de la fenêtre et des surfaces flottantes | `windows` |
| `src/window/win32.rs` | Fenêtre principale sans barre de titre native : cadre, souris, clavier, focus, DPI | `windows-sys` |
| `src/window/win32/gestures.rs` | Glisser un onglet, survol du bord en mode immersif | `windows-sys` |
| `src/window/win32/float.rs` | Sidebar flottante du mode immersif | `windows-sys`, `windows` |
| `src/window/clipboard.rs` | Texte du presse-papiers | `windows-sys` |
| `src/window/screen.rs` | Image de la fenêtre principale : chaîne DXGI composée derrière la page (ADR-020) | `windows` |
| `src/window/clock.rs` | Horloge des animations, au rythme de l'écran | `windows-sys` |
| `src/window/popup.rs` | Menus, suggestions, questions, infobulles et notifications en fenêtres superposées | `windows-sys` |
| `src/window/address.rs` | Champ `EDIT` natif de la barre d'adresse (IME, sélection, presse-papiers) | `windows-sys` |
| `src/window/accessibility.rs` | Fournisseurs UI Automation de la coque et des menus (ADR-017) | `windows` |
| `src/pages/` | Pages internes : HTML autonome, CSP à nonce ; `manage.rs` et `passwords.rs` celles qui agissent, `actions.rs` leurs actions, `setup.rs` les réglages d'apparence, `talk.rs`, `talk.css` et `talk.js` la page de réponse et le panneau de l'assistant, `home.rs`, `home.css`, `home.js` et `home.glsl` la page Nouvel onglet (ADR-046, 051, 053 à 056), `lands/` ses quatre paysages, `agenda.js` les répétitions d'un agenda, `welcome.rs` l'accueil, `french.rs` le tableau français de tout AERO | pur |
| `src/app/home.rs` | Lieux de la page Nouvel onglet : lecture, limites, sites souvent ouverts, noms des sites | pur |
| `src/app/{weather.rs,calendar.rs}` | Réponses d'Open-Meteo et format iCalendar : lecture, limites ; `zones.txt`, les noms de fuseaux de Windows | pur |
| `src/app/state/widgets.rs` | Quand demander la météo et les agendas | pur |
| `src/app/widgets.rs` | Les demandes, et le fichier chiffré des agendas | WinHTTP, DPAPI |
| `src/lang.rs` | Langue du moment, `tr`, `fill` (ADR-039) | pur |
| `src/import/` | Favoris et historique des autres navigateurs, lus sans rien y écrire (ADR-028) | pur ; `sqlite.rs` : `winsqlite3` |
| `src/vault/` | Coffre des mots de passe : règles, fichier, CSV ; `seal.rs` chiffre par DPAPI (ADR-029) | pur ; `seal.rs` : `windows-sys` |
| `src/app/keeper.rs` | Quand proposer, remplir, montrer, copier ou exporter un mot de passe | tous |
| `src/engine/{forms.rs,forms.js,fill.js}` | Repérage des champs de connexion et remplissage | CEF |
| `src/update/` | Dernière publication, téléchargement et vérification (ADR-030) | pur ; `fetch.rs` : WinHTTP |
| `src/ui/tide/` | La marée (ADR-031) : `tide.glsl` les passes, communes à l'accueil et à l'installateur ; `tide.js` l'accueil | WebGL 2 |
| `src/setup/` | Installateur : `install.rs` fichiers et registre, `pack.rs` archive, `stage.rs` fenêtres et textes, `show.rs` et `show.glsl` la mise en scène, `tide.rs` Direct3D 11, `sound.rs` le son | `windows-sys`, `windows` |
| `src/navigation.rs` | Normalisation des adresses, recherche, liste blanche `aero://`, échappement HTML | pur |
| `src/settings.rs`, `src/logging.rs` | Chemins locaux et options ; journal logfmt et assainissement des URL | std |
| `build.rs` | Convertit les SVG Lucide de `assets/icons/lucide/` et les logos de `assets/icons/sites/` en tracés Rust ; compile les passes de la marée pour Direct3D | std |

« Pur » : sans Win32 ni CEF, donc testé par `cargo test` sur Mac comme sous Windows.

## Coque

- **Géométrie unique** : `ui/layout.rs` calcule une liste de zones qui sert au dessin, au test de clic, au parcours clavier et à UI Automation.
- **Dessin** : seules les zones invalidées sont recalculées, par la carte graphique pour la fenêtre principale (ADR-020), dans un contexte GDI pour les surfaces flottantes (ADR-009). Aucune boucle de rendu : l'horloge ne tourne que pendant une animation, au rythme de l'écran, et les animations sont supprimées si Windows le demande.
- **Verre** : une surface sélectionnée passe toujours par `shell::selection`, et sa matière par `Canvas::pane` (ADR-037).
- **Superposition** : la page CEF est un rectangle opaque. Tout ce qui passe devant (menus, suggestions, questions, infobulles, notifications) est une fenêtre superposée séparée (ADR-012).

## Onglets

| État | `Browser` CEF | Remarque |
|---|---|---|
| ACTIVE | vivant, affiché | jamais parqué |
| WARM (2 à 10 au plus selon la mémoire, `AERO_WARM_TABS`) | vivant, masqué et **en veille** (`document.visibilityState = "hidden"`) | retour immédiat, état de la page conservé |
| PARKED | détruit | fiche conservée ; la page se recharge au retour |
| COLD | jamais créé | onglet d'arrière-plan différé ou de démonstration |

Le plafond vaut quel que soit le nombre d'onglets : l'onglet affiché, les onglets WARM et une page « Nouvel onglet » préparée d'avance (ADR-020), un de plus pendant un instant lors d'un échange.

- **Favoris** (ADR-034) : l'onglet d'un favori vit dans `Space::tabs` comme les autres ; `Favorite::tab` le désigne. `Space::rows` donne la liste sans eux, `Space::ring` l'ordre du clavier, favoris ouverts d'abord. Deux favoris masqués au plus restent WARM.
- **Décharger** (ADR-035) : `Event::Tick`, toutes les 15 secondes, demande à une page au repos depuis assez longtemps où elle en est (`Effect::Probe`). Sa réponse (`Hold` : libre, en pause, en lecture, texte commencé) décide. `Event::Heard` signale un son dès qu'il commence, et `window/audio.rs` demande à Windows s'il dure encore. `Event::Draft` signale un texte commencé, même dans un cadre. Une page qui joue ou retient un texte n'est jamais parquée, même au-delà du plafond : `enforce_limit` interroge avant de décharger.

## Assistant

```
barre ou panneau → app/assistant.rs → ai/talk.rs (que faire ?) ┬ lire la page   engine/tabs.rs
                                                               ├ chercher       Parallel, puis Exa
                                                               └ écrire         OpenRouter, en flux
                                 pages/talk.rs ← ai/prose.rs ← texte du modèle ┘
```

- **Le modèle décide, le réseau obéit** : `Talk` reçoit la question, la page et les sources, et rend une seule tâche (`Task`). Tout ce qui choisit ce qui part est donc testé sans réseau.
- **Panneau** : un second navigateur CEF (`PANEL`) posé dans la carte de la page, hors du compte des onglets vivants. Il disparaît en plein écran et revient ensuite.
- **Écriture en direct** : le texte arrive par morceaux, regroupés toutes les 70 ms. `pages::push` envoie la page entière, et `talk.js` ne remplace que ce qui a changé.

## Sécurité et cycle de vie des processus

- **Architecture multi-processus préservée** : les processus `renderer`, `gpu-process` et `utility` restent séparés et isolés.
- **Sandbox activé par défaut** (`feature = "sandbox"`). Sur Windows, `cef-rs 158` utilise l'architecture officielle `bootstrap.exe` (renommé en `AERO.exe`) + `AERO.dll` exportant `RunWinMain`.
- **Contrainte NTFS locale** : le sandbox Chromium peut bloquer l'exécution depuis un partage réseau. Les scripts `run-arm64.ps1` et `LANCER-AERO.cmd` copient donc automatiquement le package et placent le profil Chromium sous `%LOCALAPPDATA%\AERO\`.
- **Pages internes** : `aero://` est isolé (`DISPLAY_ISOLATED`), limité à une liste blanche et refusé à toute navigation venue d'une page web. Cinq scripts à nonce font exception : `tide.js` dessine l'accueil, `home.js` la page Nouvel onglet, `agenda.js` y déplie les agendas, `live.js` anime les glissières et le filtre des mots de passe, `talk.js` suit une réponse qui s'écrit. Leurs demandes portent la même clé que les liens ; celles de la page Nouvel onglet passent par une requête, vérifiée de la même façon (ADR-054). Aucun pont JavaScript → Rust n'existe (ADR-013). Leurs boutons sont des liens à clé, interceptés avant la navigation (ADR-022).
- **Adresse affichée** : une page ne peut pas faire apparaître une adresse qui n'a pas répondu, et la ligne de commande n'accepte que `--url=`, `--demo`, ou une adresse ou un fichier à ouvrir (ADR-018).
- **Fermer un onglet** : `close_browser()` laisse la page demander confirmation (`beforeunload`). `do_close()` ne détruit que la surface de cet onglet, jamais la fenêtre principale ; `on_before_close()` retire le navigateur de la liste. La question d'une page qui retient des modifications est dessinée par AERO, qui garde le rappel CEF et y répond quand l'utilisateur a choisi (ADR-011).
- **Fenêtres indépendantes** : `window.open` avec des dimensions (connexion à un compte, par exemple) garde une vraie fenêtre Windows, au thème et à l'icône d'AERO. Son titre commence toujours par le site, elle s'ouvre entière à l'écran, reçoit le clavier et se ferme avec `Ctrl+W` ; `Échap` y quitte le plein écran demandé par la page.
- **Fermer AERO** : les fenêtres indépendantes répondent d'abord, l'une après l'autre, puis chaque page vivante est interrogée à son tour, celle à l'écran en premier ; une page masquée qui retient un brouillon passe au premier plan pour poser sa question. « Annuler » arrête tout, et les onglets déjà fermés gardent leur place. Un second essai ne force que la page restée muette plus de trois secondes, jamais les suivantes ni une page dont la question attend son tour ; une touche maintenue ne compte que pour un appui. Toute commande donnée entre-temps, ou un second lancement, abandonne la fermeture. Chromium n'attend lui-même qu'environ une demi-seconde la réponse d'une page : au-delà, il la ferme sans tenir compte de sa question, comme Chrome. Après le dernier `on_before_close()`, la fenêtre est détruite et `quit_message_loop()` est appelé hors des rappels CEF. Toute référence CEF est libérée avant `shutdown()`. Après la boucle, `engine::run_main` détruit en dernier recours une fenêtre restante.
- **Page plantée** : l'arrêt d'un processus de rendu affiche « La page s'est arrêtée » avec un bouton Réessayer ; les autres onglets ne sont pas touchés.
- **Instance unique (process singleton)** : CEF 158 utilise un verrou de processus unique par `CefSettings.root_cache_path`. Lorsqu'une seconde instance est lancée avec le même profil, elle transmet sa ligne de commande à la première instance puis `CefInitialize()` retourne `false` avec le code de sortie `CEF_RESULT_CODE_NORMAL_EXIT_PROCESS_NOTIFIED` (24). La seconde instance appelle alors uniquement `CefGetExitCode()`, journalise `instance_already_running` puis `session_stop code=0 reason=already_running`, et quitte sans `CefShutdown()` ni autre appel CEF. La première instance reçoit `on_already_running_app_relaunch`, retourne `1` (relance traitée) et journalise `instance_relaunch_received` : aucune fenêtre Chrome par défaut n'est créée, la fenêtre AERO revient au premier plan et l'adresse reçue (`--url=`) s'ouvre dans un nouvel onglet. Le contenu brut de la ligne de commande de la seconde instance n'est jamais journalisé ; seul l'`initial_url` assaini (schéma et hôte) figure dans `session_start`.
- **Points `unsafe` limités** : appels FFI de `src/window/`, `src/ui/render.rs`, `src/engine/{tabs,scheme,handler}.rs` et `src/app/controller.rs`, chacun commenté `// SAFETY:`, et `RunWinMain` dans `src/lib.rs` (`# Safety`).

## Journalisation

- **Deux journaux distincts** dans `%LOCALAPPDATA%\AERO\logs\` : `aero-cef.log` (messages CEF/Chromium, réglage `WARNING` par défaut, `INFO` lorsque `AERO_LOG=debug`) et `aero.log` (journal applicatif Rust, format logfmt, une ligne par événement).
- **Format** : `horodatage UTC ISO 8601 niveau pid=N mod=module event=nom cle=valeur…` ; les valeurs contenant espaces, guillemets ou caractères de contrôle sont échappées.
- **Niveaux** : `INFO` par défaut, ajustable avec `AERO_LOG=debug|info|warn|error` sans recompilation. Les événements `DEBUG` sont filtrés avant tout formatage.
- **Cycle de vie** : les événements couvrent le démarrage (`session_start`, `cef_init_*`), la fenêtre et le navigateur (`context_initialized`, `window_*`, `browser_*`), la navigation (`navigate_requested`, `loading_state`, `address_change`, `load_error_*`) et la fermeture (`wm_close`, `close_requested`, `unload_prompt` et son suivi `unload_prompt_shown`, puis `unload_prompt_answered` ou `unload_prompt_dropped`, `browser_do_close`, `browser_before_close`, `last_browser_closed`, `window_destroyed`, `shutdown_*`, `session_stop`). Les chemins d'échec émettent aussi un événement final `session_stop` avec `code`, `reason` et `duration_ms` (`cef_init_failed`, `main_process_unexpected_exit`, seconde instance `already_running`). Une panique Rust laisse un événement `panic` avec le fichier et la ligne ; un plantage natif n'en laisse aucun : le journal s'arrête alors sans `session_stop`.
- **Robustesse** : seul le processus navigateur ouvre `aero.log` (rotation au démarrage au-delà de 5 Mio vers `aero.log.old`, un seul ancien fichier conservé). Les erreurs de rotation sont ignorées et le fichier courant reste utilisé en ajout ; seules une erreur d'ouverture ou d'écriture désactive le journal fichier pour la session, sans bloquer ni faire paniquer le navigateur.
- **Données sensibles** : toutes les URL passent par `logging::sanitize_url`. Pour `http` et `https`, seuls le schéma, l'hôte et le port éventuel sont conservés (`schéma://hôte[:port]`) : identifiants, chemin (y compris `;jsessionid=…`), requête et fragment sont toujours supprimés, et `/`, `\`, `;`, `?`, `#` terminent l'autorité. L'autorité est validée (hôte ASCII `[A-Za-z0-9._-]`, IPv6 entre crochets, port numérique de 1 à 65535) ; toute autorité malformée devient `<masque>`. `data:` est réduit à `data:` sans contenu et `file:` au nom de fichier. Aucun titre de page, contenu, cookie, jeton ni donnée de formulaire n'est journalisé. De l'assistant, seuls le service, le code de réponse et la durée le sont : ni question, ni réponse, ni source.

## Séparation ARM64 / x64

- `cef-dll-sys` résout automatiquement les bindings (`aarch64_pc_windows_msvc.rs` ou `x86_64_pc_windows_msvc.rs`) et les binaires précompilés (`cef_windows_aarch64` ou `cef_windows_x86_64`) en fonction de `TARGET`.
- `CEF_PATH` stocke les deux architectures dans des sous-dossiers distincts : `<CEF_PATH>/158.0.7/cef_windows_aarch64` et `<CEF_PATH>/158.0.7/cef_windows_x86_64`.
- `package.ps1` refuse tout packaging incomplet et vérifie les fichiers critiques (`AERO.exe`, `AERO.dll`, `AERO.exe.manifest`, `libcef.dll`, `chrome_elf.dll`, `icudtl.dat`, `resources.pak`, `v8_context_snapshot.bin`, `locales\en-GB.pak`, `locales\fr.pak`).

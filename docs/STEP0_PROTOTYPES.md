# Étape 0 — Prototypes techniques : résultats, mesures et recommandations

État au 20 décembre 2026. Ce document clôt l'étape 0 (prototypes A à F) : il
consigne les mesures obtenues, les captures, les difficultés rencontrées, les
limites et les recommandations pour l'étape 1. **L'étape 1 n'a pas été
commencée et aucun commit n'a été créé.**

- Code des prototypes : `prototypes/step0/` (crate isolée `aero-step0`, aucune
  modification du moteur ni de la coque de l'application racine).
- Scripts : `scripts/win/step0-build.ps1`, `scripts/win/step0-run.ps1`.
- Mesures : `docs/step0/measurements/` ; captures : `docs/step0/screenshots/`.
- Références de conception : `docs/UI_DESIGN.md` (E.2 à E.6, F.3).

## 1. Environnement de test

| Élément | Valeur |
|---|---|
| Système | Windows 11 Professionnel 10.0.26300 (build 26300) ARM64, profil de test dédié |
| Écran | 3024 × 1898 px, DPI 192 (200 %), zone de travail 3024 × 1755 px |
| CEF | `cef = "=158.1.1+158.0.7"` (version strictement identique à l'application) |
| Crates | `windows` 0.61, `windows-sys` 0.61, `windows-numerics` 0.2 |
| Compilateur | Rust 1.100.1 (édition 2024, `rust-version = "1.85"`), MSVC ARM64 et x64 (Build Tools 2022) |
| Packaging | `bootstrap.exe` CEF renommé `AERO-STEP0.exe` + cdylib `AERO-STEP0.dll` (export `RunWinMain`), même modèle sandbox que l'application |
| DLL ARM64 mesurée | `dist/step0/windows-arm64/AERO-STEP0/AERO-STEP0.dll`, 2 253 824 octets, 20/12 22:41 |
| Copie exécutée | `%LOCALAPPDATA%\AERO\step0\AERO-STEP0-ARM64` (disque NTFS local) |

**Condition particulière de la session.** L'ordinateur a été fortement chargé
pendant une partie de la session (charge moyenne 10–12, jeu en arrière-plan).
Il a alors ralenti au point que les délais de chargement d'onglets et les
appels PowerShell dépassaient les valeurs habituelles (jusqu'à 40 s par appel
PowerShell, 15 s par page `aero://`). Les mesures retenues ci-dessous ont été
relevées après le retour à un régime normal : la suite du banc a tourné de
22:41:52 à 22:43:25, les rapports coque/icônes/rendu de 22:44 à 22:51. Les
temps absolus viennent d'une machine ARM64 sans carte graphique dédiée : ils
sont indicatifs et à confirmer sur d'autres machines ARM64 et sur x64.

## 2. Prototype A — rendu natif Direct2D / DirectWrite

Fichiers : `src/render_mode.rs`, `src/d2d_win.rs` (COM typé, crate `windows`),
`src/d2d_sys.rs` (FFI brute, `windows-sys`). Mode : `--mode=render --backend=win|sys`.
Scène commune : sidebar, en-tête, favoris, onglets, carte, liste virtualisée,
bouton accent, icônes vectorielles, thème clair. Mesures : 300 images en
rafale, 90 images cadencées à 15 ms, 24 redimensionnements.

### 2.1 Résultat à 100 % (DPI 96, fenêtre 1100 × 720 DIP)

| Mesure | `windows` (win) | `windows-sys` (sys) | Fichier |
|---|---:|---:|---|
| Création fenêtre (ms) | 3,27 | 3,77 | `render-win-arm64.json`, `render-sys-arm64.json` |
| Création factory D2D/DW (ms) | 0,31 | 0,81 | |
| Création cible de rendu (ms) | 16,41 | 52,04 | |
| Premier rendu (ms) | 73,80 | 121,19 | |
| Rafale : moyenne (ms) | 3,28 | 3,09 | |
| Rafale : p50 / p95 (ms) | 2,31 / 6,68 | 2,27 / 6,31 | |
| Rafale : p99 / max (ms) | 14,80 / 55,32 | 8,95 / 39,23 | |
| Cadencé 15 ms : moyenne / p95 (ms) | 2,54 / 4,64 | 3,05 / 6,62 | |
| Redimensionnement : moyenne (ms) | 7,12 | 5,90 | |
| Redimensionnement : p95 = max (ms) | 25,69 | 19,44 | |
| Effacements GDI (`WM_ERASEBKGND`) | 25 | 25 | |
| `WM_DPICHANGED` réels | 0 | 0 | |
| Recréations de cible | 0 | 0 | |
| Erreur | aucune | aucune | |

### 2.2 Variantes DPI (DPI cible simulé par `--dpi-scale`, sans changement d'écran)

| DPI cible | Fenêtre (px) | win : rafale moy. / p95 (ms) | win : resize moy. (ms) | sys : rafale moy. / p95 (ms) | sys : resize moy. (ms) | Effacements GDI |
|---:|---|---:|---:|---:|---:|---:|
| 96 (100 %) | 1100 × 720 | 3,28 / 6,68 | 7,12 | 3,09 / 6,31 | 5,90 | 25 |
| 120 (125 %) | 1375 × 900 | 2,99 / 7,22 | 15,27 | 2,66 / 6,07 | 12,85 | 25 |
| 144 (150 %) | 1650 × 1080 | 4,22 / 8,29 | 5,32 | 4,37 / 9,02 | 5,75 | 25 |
| 192 (200 %) | 2200 × 1440 | 3,79 / 7,71 | 3,68 | 3,62 / 7,39 | 3,64 | 1 |

Fichiers : `render-{win,sys}-dpi{125,150,200}-arm64.json`. Captures :
`docs/step0/screenshots/rendu-win-100.png`, `rendu-win-125.png`,
`rendu-win-150.png`, `rendu-win-200.png`, `rendu-sys-150.png`,
`rendu-sys-200.png`.

### 2.3 Enseignements

- Les deux backends tiennent des temps de rendu faibles : 2 à 4 ms par image en
  moyenne, p95 inférieur à 10 ms en rafale, redimensionnement moyen de 3 à
  15 ms. Le rendu natif Direct2D/DirectWrite est viable sur ARM64.
- `windows` (COM typé) est retenu comme base : code plus lisible, création de
  cible 3 fois plus rapide (16 ms contre 52 ms) et premier rendu plus précoce
  (74 ms contre 121 ms). `windows-sys` (FFI brute, tables vtbl manuelles) a une
  rafale un peu plus régulière (p99 9,0 ms contre 14,8 ms) mais un code plus
  risqué à maintenir. `d2d_sys.rs` reste comme témoin de comparaison.
- Limites : une seule machine (rendu logiciel, sans carte graphique
  dédiée), une seule exécution par variante ; le DPI simulé ne déclenche pas de
  vrai `WM_DPICHANGED` (couvert par le prototype coque). À 200 % simulé, la
  fenêtre dépasse l'écran (1100 × 720 DIP × 2 × virtualisation 200 % d'un
  processus non DPI-aware), d'où 1 effacement GDI au lieu de 25 et une capture
  partielle ; à vérifier sur écran réel de résolution suffisante.

## 3. Prototype B — icônes Lucide natives

Fichiers : `src/icons_mode.rs`, `src/icons.rs`, `build.rs`,
`assets/icons/` (SVG officiels Lucide 1.94.0, licence conservée). Le build
convertit les SVG en commandes vectorielles (`Move`, `Line`, `Cubic`, `Close`).
Mode : `--mode=icons [--dpi-scale=…]`. Scène : 8 icônes demandées
(`panel-left`, `plus`, `x`, `arrow-left`, `arrow-right`, `refresh-cw`,
`search`, `settings`) en tailles 16 / 20 / 24 / 32 / 48 px, thème clair
« Papier » et sombre « Nuit », couleur accent 24 px, contrôles de fenêtre
16 px ; 3 icônes supplémentaires (`copy`, `minus`, `square`) sont aussi
générées (11 au total).

### 3.1 Mesures

| DPI cible | Constructions de géométries | Succès de cache | Construction moy. (ms) | 1re image (ms) | Cible recréée | Erreur | Fichier |
|---:|---:|---:|---:|---:|---:|---|---|
| 96 | 43 | 165 | 0,0033 | 65,9 | 0 | aucune | `icons-arm64.json` |
| 120 | 43 | 165 | 0,0038 | 156,2 | 0 | aucune | `icons-dpi125-arm64.json` |
| 144 | 43 | 165 | 0,0044 | 74,1 | 0 | aucune | `icons-dpi150-arm64.json` |
| 192 | 40 | 152 | 0,0040 | 70,7 | 0 | aucune | `icons-dpi200-arm64.json` |

- Total construction des géométries : 0,141 ms pour 43 constructions.
- Création factory : 0,21 ms ; cible de rendu : 15,4 ms.
- Captures : `icones-100.png`, `icones-125.png`, `icones-150.png`,
  `icones-200.png`.

### 3.2 Enseignements

- Le pipeline « SVG Lucide officiel → géométries au build → Direct2D natif »
  produit des traits nets à toutes les tailles ; le coût de construction est
  négligeable (quelques microsecondes) et le cache par (icône, taille) évite
  l'essentiel des reconstructions (165 succès pour 43 constructions).
- Limites : comparaison visuelle avec la référence HTML seulement (pas de
  comparaison pixel par pixel) ; pas de test en contraste élevé ; à
  200 % simulé la fenêtre dépasse l'écran (capture partielle, comme pour le
  prototype A) ; DPI réel du processus non pris en charge (DPI simulé).
- Écart de nom à corriger dans `docs/UI_DESIGN.md` (A.4, lignes 182, 228, 233,
  361, 421, 459, 486, 487) : le design cite `rotate-cw` alors que l'icône
  Lucide utilisée et demandée pour l'étape 0 est `refresh-cw`.

## 4. Prototypes C et D — coque, barre de titre personnalisée, popover, repli natif

Fichiers : `src/shell_mode.rs` (coque D2D/DW, barre personnalisée, popover,
worker de tests par injections réelles `SendInput`/`SetCursorPos`), pages
`aero://ui` (`src/cef_common.rs`, `web/index.html`, `app.js`, `style.css`).
Modes : `--mode=shell` (barre personnalisée) et `--mode=shell --native-titlebar`
(barre native Windows, repli E.6). Rapports : `shell-arm64.json` (14/14) et
`shell-native-arm64.json` (7/7).

### 4.1 Mesures et tests — barre personnalisée (14/14)

| Élément | Valeur observée |
|---|---|
| DPI | 192 (200 %), `dpi_events` = 192, 2 `WM_DPICHANGED` synthétiques (144 puis retour 192) |
| En-tête | 44 DIP = 88 px ; premier dessin 226,5 ms après le lancement ; fenêtre créée à 184,7 ms |
| Fenêtre | 2100 × 1460 px (client = fenêtre, `WM_NCCALCSIZE` = 0) |
| Boutons de légende | min [1824,0,1916,64], max [1916,0,2008,64], close [2008,0,2100,64] (46 × 32 DIP) |
| Enfant CEF | (72,128,2248,1548), soit 6 DIP (12 px) de bord et 88 px d'en-tête, conforme à ±0 px |
| Popover | possédé, `WS_POPUP` + `WS_EX_TOOLWINDOW`, région arrondie, 300 × 264 DIP (600 × 528 px), 4 ouvertures testées |
| Timings | création fenêtre 184,7 ms ; premier en-tête peint 226,5 ms |

Tests réussis (14) : `page_bridge_ready`, `cef_child_below_header`,
`hit_test_map` (légende, Paramètres, min/max/close, bordures gauche/droite/
haut/bas/coins, corps), `popover_open_focus`, `popover_above_cef`
(`WindowFromPoint` au centre = popover), `popover_keyboard_nav_escape`
(flèche bas puis Échap, focus rendu à la fenêtre), `popover_outside_click_closes`,
`popover_reposition_on_owner_move`, `drag_move` (+70,+45 px),
`resize_border` (−100,−60 px), `maximize_click_layout` (3024 × 1755 px,
conforme à la zone de travail), `double_click_caption_restores`,
`alt_space_system_menu` (menu système ouvert, Échap), `dpi_message_layout_scale`
(DPI 144 : en-tête 66 px, popover recalculé, hit-test max = 9, retour à 192).

### 4.2 Repli natif (7/7)

`page_bridge_ready`, `cef_child_below_header` (client 2200 × 1520, décalage
natif 73,98), `drag_move`, `resize_border`,
`native_double_click_caption_maximizes`, `native_double_click_caption_restores`,
`alt_space_system_menu`. Fenêtre 2126 × 1531 px (cadre natif), DPI 192.

### 4.3 Snap Layouts et captures

- Hit-test : `WM_NCHITTEST` renvoie `HTMAXBUTTON` sur toute la zone du bouton
  Agrandir (9/9 points), aucun sur Réduire/Fermer ; le curseur est laissé sur
  le bouton Agrandir.
- Le flyout DWM des dispositions Snap ne s'observe pas par message Win32 : il
  est vérifié par capture, `docs/step0/screenshots/snap-layouts.png` (flyout
  ouvert près du bouton Agrandir, 4 dispositions proposées).
- Captures : `coque-personnalisee.png` (barre personnalisée, page
  `aero://ui`), `popover.png` (menu AERO au-dessus du contenu CEF),
  `snap-layouts.png`, `barre-native.png` (repli natif, thème sombre).

### 4.4 Enseignements, limites, points d'arbitrage

- La barre personnalisée passe les tests visés (hit-test, clic, glisser,
  redimensionner, double-clic, agrandissement conforme à la zone de travail,
  `Alt+Espace`, `WM_DPICHANGED`, popover au-dessus du CEF, Snap Layouts au
  survol).
- **Accessibilité** : les boutons de légende dessinés en D2D ne sont exposés
  ni à UIA ni au focus Tab (relevé dans le rapport : `caption_buttons_uia =
  false`, `caption_buttons_tab_focus = false`). C'est l'écart principal par
  rapport à E.6 ; le menu système `Alt+Espace` reste accessible et le repli
  natif est opérationnel.
- Non testés : multi-écrans (un seul écran disponible), DPI mixtes entre
  écrans, débranchement d'écran, tactile, contraste élevé, changement de thème
  système à chaud. Le changement de DPI est synthétique (`WM_DPICHANGED`
  envoyé à la fenêtre), pas un vrai déplacement entre écrans.
- **Recommandation** : conserver la barre personnalisée pour le rendu et Snap
  Layouts, mais ajouter en étape 1 l'exposition UIA et le focus clavier des
  boutons de légende (ou basculer sur la barre native si ce travail n'est pas
  planifié) ; trancher par un ADR avant l'étape 1, comme prévu en E.6.

## 5. Prototype E — pont `aero://`

Fichiers : `src/bridge_mode.rs`, `src/cef_common.rs` (factory `aero://`,
routeur de messages), pages `web/bridge.html`, `bridge.js`, `iframe.html`,
`iframe.js`. Mode : `--mode=bridge`. Rapport : `bridge-arm64.json`,
`overall_pass = true`.

| Mesure | Résultat |
|---|---|
| Jeton de session | 256 bits, 64 caractères hexadécimaux, tournant à chaque chargement |
| Schéma | `aero` — `STANDARD \| SECURE \| FETCH_ENABLED`, CORS désactivé, CSP bypass désactivé, fabrique Rust à liste blanche |
| CSP page interne | `default-src 'none'; script-src aero://ui; style-src aero://ui; img-src aero://ui data:; connect-src aero://ui; frame-src aero://ui/iframe.html; frame-ancestors 'none'; base-uri 'none'; form-action 'none'; object-src 'none'` ; aucun script ni style en ligne, aucun `eval` |
| Commandes autorisées | `ui.ready`, `theme.get`, `settings.get`, `navigation.open` |
| Vérifications Rust | 16 / 16 (`scheme_factory_registered`, `allowed_commands_accepted`, `unknown_command_rejected` 4005, `bad_token_rejected` 4003, `bad_envelope_rejected` 4004, `bad_payload_rejected` 4006, `oversized_message_rejected` 4007, `duplicate_id_rejected` 4008, `duplicate_json_key_rejected`, `malformed_json_rejected`, `subframe_rejected` 4002, `external_origin_rejected` 4001, `external_navigation_blocked`, `external_scheme_access_blocked`, `internal_page_tests_all_pass`, `external_page_tests_all_pass`) |
| Page interne `aero://ui` | 37 / 37 tests |
| Page externe (`http://127.0.0.1` local) | 9 / 9 tests : `cefQuery` présent mais appels rejetés 4001, `fetch` vers `aero://ui` bloqué, iframe `aero://` bloquée, navigation vers `aero://ui/index.html` bloquée (3 blocages de navigation enregistrés) |
| Accès direct au schéma | 0 requête refusée par la factory (les contrôles d'origine et de navigation suffisent) ; aucune erreur |

- Décisions tracées : 29 décisions (`rust_decisions`) et 18 événements
  (`events`). Chaque refus porte un code générique (4001 origine, 4002 frame,
  4003 jeton, 4004 enveloppe, 4005 commande, 4006 charge utile, 4007 taille,
  4008 identifiant dupliqué) sans détail sensible.
- Le transport `cefQuery` via `BrowserSideRouter` + jeton de session remis par
  `aero://assets/session.js` fonctionne : le repli « requêtes `aero://` » n'est
  pas nécessaire.
- Limites : les tests « externes » utilisent un serveur HTTP local
  (`127.0.0.1:50123`), pas un site public ; pas de test de limite de débit ni
  de charge concurrente ; la production devra ajouter la limite de débit, la
  journalisation `logging` de l'application et l'injection du jeton par frame
  dans la factory.

## 6. Prototype F — banc multi-onglets CEF (ACTIVE / WARM / PARKED / COLD)

Fichiers : `src/bench_mode.rs` (+ page `aero://bench/tab.html`, `web/tab.js`).
Mode : `--mode=bench --tabs=N --cycles=C [--all-live]`. Modèle : un `Browser`
CEF enfant par onglet vivant ; ACTIVE = visible ; WARM = `was_hidden(1)` +
HWND masqué ; PARKED = `Browser` fermé + fiche en mémoire ; COLD = fiche
persistée ; plafond `K_WARM = 2` (au plus 3 `Browser` vivants) ; machine à
états pilotée par `WM_TIMER` de 25 ms sur le thread UI, verrou `ctx` jamais
tenu pendant un appel Win32/CEF. Mélange : pages `heavy` / `medium` / `light`
(ballast mémoire contrôlé) : 10 onglets = 1/2/7, 30 = 4/8/18, 50 = 6/14/30,
3 = 0/0/3, ordre heavy puis medium puis light.

### 6.1 Blocage initial : diagnostic et correction

Premier essai (3 onglets) : la fenêtre s'ouvre, les onglets chargent, mais le
banc ne rend pas la main. La journalisation persistante au fil de l'eau
(`trace_line` : ajout immédiat dans `<out>.trace.log`, ou
`%LOCALAPPDATA%\AERO\step0\logs\bench-trace.log` sans `--out`) a montré deux
causes, confirmées par la lecture du code CEF (branche master) :

1. **Onglet 0 rejeté en 403.** `serve_request` refusait l'index `i=0`
   (`if n == 0 || n > 999`). L'onglet 0 ne chargeait jamais, ni à l'ouverture
   ni à la restauration COLD. Corrigé : `if n > 999` (index 0 accepté).
2. **Fermeture d'onglet qui n'aboutissait pas.** `close_tab_now` envoyait
   `WM_CLOSE` au HWND CEF de l'onglet. CEF l'intercepte (`TryCloseBrowser` →
   `DoClose` par défaut qui renvoie 0 → `CloseHostWindow()` poste `WM_CLOSE` à
   la fenêtre racine `GA_ROOT`, c'est-à-dire la fenêtre hôte du banc, qui
   l'ignore). `on_before_close` n'était donc jamais appelé : `pending_closes`
   restait non vide, `CloseAll` expirait après 12 s (`timeout_fermeture
   live=3 pending_closes=3`, `all_closed pass=false`), les navigateurs
   restaient vivants et la fin du scénario (restauration COLD, `CloseAll`
   final) travaillait sur des états incohérents.
   **Correction** : `close_tab_now` appelle `host.close_browser(1)` ; un hook
   `ModeHooks::on_do_close` (retourne `false` par défaut, donc coque et pont
   inchangés) est appelé par le `LifeSpanHandler` du prototype ; le banc y
   détruit le HWND CEF enfant de **cet** onglet (`DestroyWindow(child)`) et
   retourne `true` pour empêcher CEF de fermer la fenêtre hôte. CEF reçoit
   alors `WM_NCDESTROY` → `WindowDestroyed()` → `CloseBrowser(true)` →
   `OnBeforeClose()` de façon synchrone. La trace le confirme pour chaque
   fermeture : `close_tab_close_browser idx=0` → `hook on_do_close id=1
   child=0x…` → `hook on_before_close begin id=1` → `tab_closed idx=0
   browser_id=1 expected=true state=PARKED` → `wait_done Closes`.
3. **Concessions à la lenteur du moment, sans effet sur les critères** : délais de
   création/activation portés de 20 s à 45 s (toujours bornés, consignés dans
   le rapport), et recoupement PowerShell limité aux instantanés `baseline`,
   `after_open` (ou `all_live_after_open`) et `after_close` ; `after_sweep`,
   `after_cycles`, `before_close`, `after_cold_restore` et `final` n'ont plus
   de recoupement PowerShell (chaque appel coûtait 30 à 60 s quand l'hôte
   était chargé), mais restent relevés par Toolhelp32 + GetProcessMemoryInfo.

Aucun délai artificiel ne masque une fermeture : `pending_closes` est vidé par
le callback `on_before_close`, pas par une attente. La trace de l'essai
défaillant (`bench-dev.json.trace.log`) a été supprimée après validation de la
correction ; les traces des scénarios validés sont conservées.

### 6.2 Résultats des scénarios (ARM64)

Log de la suite : `docs/step0/measurements/bench-suite-arm64.log`. Chaque
rapport a sa trace `bench-*-arm64.json.trace.log`.

| Scénario | Durée interne | Vérifications | Vivants max | WARM max | Orphelins après sortie | Rapport |
|---|---:|---|---:|---:|---:|---|
| 3 onglets, 1 cycle | 7,4 s | 7/7 (`overall_pass=true`) | 3 | 2 | 0 | `bench-3-arm64.json` |
| 10 onglets, 3 cycles | 11,8 s | 7/7 (`overall_pass=true`) | 3 | 2 | 0 | `bench-10-arm64.json` |
| 30 onglets, 3 cycles | 21,1 s | 7/7 (`overall_pass=true`) | 3 | 2 | 0 | `bench-30-arm64.json` |
| 50 onglets, 3 cycles | 27,5 s | 7/7 (`overall_pass=true`) | 3 | 2 | 0 | `bench-50-arm64.json` |
| « Tous vivants », 10 onglets | 7,0 s | 3/3 (`overall_pass=true`) | 10 | 9 | 0 | `bench-all-live-10-arm64.json` |

La colonne « Durée interne » est `duree_totale_ms` du rapport (mesurée par le
banc après l'initialisation CEF). La durée de la suite, démarrage et sortie du
processus compris, est de 7,8 s (3), 12,2 s (10), 21,5 s (30), 27,9 s (50) et
7,4 s (« tous vivants ») dans `bench-suite-arm64.log`. Le contrôle des
orphelins est fait 2,5 s après la sortie du processus (`ORPHELINS … =0` dans
le même journal).

Vérifications communes (7/7) : `verif_after_open` (vivants = 3, actifs = 1,
WARM = 2, plafond respecté), `verif_after_sweep`, `verif_after_cycles`,
`verif_all_closed` (`vivants=0 pending_closes=0`), `verif_cold_active`
(onglet 0 ACTIVE, chargé), `verif_final_closed`, `sans_erreur`
(`erreurs=0 timeouts=0 fermetures_inattendues=0`). Tous les scénarios :
0 expiration d'attente, 0 fermeture inattendue, `hook on_do_close` et
`hook on_before_close` appelés pour chaque fermeture (4, 26, 66, 106 et 10
fois respectivement), `finish_bench` atteint une fois.

### 6.3 Mémoire (Mo ; working set / mémoire privée, Toolhelp32 + GetProcessMemoryInfo)

| Scénario | Instantané | Temps | Vivants (A/W/P/C) | Processus | WS (Mo) | Privée (Mo) | Recoupement PowerShell (WS / privée) |
|---|---|---:|---|---:|---:|---:|---|
| 3 | baseline | 1,0 s | 0/0/3/0 | 4 | 147,0 | 40,2 | 189,7 / 52,7 |
| 3 | after_open | 3,3 s | 1/2/0/0 | 8 | 520,3 | 166,3 | 520,3 / 166,3 |
| 3 | after_close | 5,9 s | 0/0/3/0 | 5 | 323,4 | 104,0 | 323,5 / 104,0 |
| 10 | baseline | 0,6 s | 0/0/10/0 | 4 | 131,2 | 35,5 | 189,6 / 52,8 |
| 10 | after_open | 4,1 s | 1/2/7/0 | 8 | 521,8 | 167,9 | 521,8 / 167,9 |
| 10 | after_sweep | 7,2 s | 1/2/7/0 | 8 | 559,3 | 187,3 | – |
| 10 | after_cycles | 8,6 s | 1/2/7/0 | 8 | 558,9 | 186,6 | – |
| 10 | after_close | 10,1 s | 0/0/3/7 | 5 | 331,6 | 113,2 | 331,6 / 113,2 |
| 10 | after_cold_restore | 10,8 s | 1/0/3/6 | 6 | 493,3 | 234,0 | – |
| 10 | final | 11,8 s | 0/0/4/6 | 5 | 318,1 | 113,2 | – |
| 30 | baseline | 0,9 s | 0/0/30/0 | 4 | 114,8 | 30,0 | 186,5 / 52,6 |
| 30 | after_open | 9,4 s | 1/2/27/0 | 8 | 532,7 | 178,8 | 532,7 / 178,9 |
| 30 | after_cycles | 17,8 s | 1/2/27/0 | 8 | 555,9 | 182,9 | – |
| 30 | after_close | 19,4 s | 0/0/3/27 | 5 | 328,7 | 111,3 | 328,7 / 111,3 |
| 30 | after_cold_restore | 20,1 s | 1/0/3/26 | 6 | 493,0 | 233,6 | – |
| 30 | final | 21,1 s | 0/0/4/26 | 5 | 318,2 | 114,4 | – |
| 50 | baseline | 1,2 s | 0/0/50/0 | 4 | 119,7 | 35,1 | 187,1 / 51,6 |
| 50 | after_open | 12,6 s | 1/2/47/0 | 8 | 537,8 | 183,0 | 537,8 / 183,0 |
| 50 | after_sweep | 22,8 s | 1/2/47/0 | 8 | 560,5 | 187,9 | – |
| 50 | after_cycles | 24,2 s | 1/2/47/0 | 8 | 558,3 | 186,7 | – |
| 50 | after_close | 25,9 s | 0/0/3/47 | 5 | 335,4 | 117,9 | 335,4 / 117,9 |
| 50 | after_cold_restore | 26,5 s | 1/0/3/46 | 6 | 510,1 | 251,4 | – |
| 50 | final | 27,5 s | 0/0/4/46 | 5 | 321,7 | 117,7 | – |
| 10 « tous vivants » | baseline | 2,0 s | 0/0/10/0 | 4 | 126,3 | 31,1 | 187,8 / 50,9 |
| 10 « tous vivants » | all_live_after_open | 5,6 s | 1/9/0/0 | 15 | 1262,5 | 523,7 | 1260,8 / 522,0 |
| 10 « tous vivants » | after_close | 7,0 s | 0/0/10/0 | 5 | 425,5 | 160,0 | 425,5 / 160,0 |

(A = actifs, W = WARM, P = PARKED, C = COLD.)

- **Coût d'un onglet vivant** (scénario « tous vivants » 10 onglets) :
  +1136,3 Mo de WS et +492,6 Mo de mémoire privée par rapport au baseline,
  avec 11 processus en plus (un renderer par onglet, ~69–71 Mo WS et ~22–26 Mo
  privés pour les pages légères ; le navigateur passe de 96 à 143 Mo WS et le
  processus GPU de 14 à 185 Mo WS). Soit environ **114 Mo WS et 49 Mo privés
  par onglet vivant** dans ce mélange.
- **Effet du plafond `K_WARM = 2`** : après ouverture, la mémoire est stable
  quel que soit N (3, 10, 30 ou 50 onglets) : 520–538 Mo WS et 166–183 Mo
  privés, 8 processus. WARM ne libère rien (un WARM garde son renderer) ; seul
  PARKED libère les renderers : après `CloseAll`, on retombe à 323–335 Mo WS,
  104–118 Mo privés et 5 processus, quel que soit N.
- **Caches CEF non rendus** : après fermeture de tous les onglets, les
  5 processus restants (navigateur, GPU, réseau, utilitaires) conservent
  300 Mo WS et 130 Mo privés de plus que le baseline (processus GPU 182 Mo WS /
  82 Mo privés, navigateur 137 Mo WS / 41 Mo privés dans le « tous vivants »).
  Le baseline n'est pas retrouvé : à prendre en compte dans les budgets.
- **PARKED → ACTIVE** : la restauration crée un nouveau `Browser` et recharge
  l'URL ; la fiche mémoire de l'onglet est conservée, l'état DOM/JS est perdu
  (comportement attendu, E.4.1).
- **COLD** : fichier de session `bench-session-cold.json` de 495 octets
  (3 onglets), 1 489 (10), 4 387 (30), 7 285 (50), soit environ 145 octets par
  onglet. Restauration de l'onglet 0 : 96,5 ms (3 onglets, page `light`) ;
  327,8 ms (10), 336,0 ms (30) et 310,3 ms (50) — dans ces trois cas l'onglet 0
  est une page `heavy` (~120 Mo privés, d'où le bond mémoire de
  `after_close` à `after_cold_restore`).
- Recoupement PowerShell : identique au relevé Toolhelp à ±0,1 Mo sur
  `after_open` et `after_close`. Au baseline, PowerShell voit ~50 Mo WS et
  ~15 Mo privés de plus : il s'exécute quelques centaines de ms après le
  relevé Toolhelp, le temps que les processus utilitaires CEF finissent de
  démarrer.

### 6.4 Temps mesurés (ms)

| Scénario | Création onglet (moy. / méd. / p90 / max) | Bascule WARM (moy. / max) | Restauration PARKED (moy. / méd. / p90 / max) | COLD (onglet 0) |
|---|---|---|---|---|
| 3 onglets | 208,8 / 138,7 / 363,2 / 363,2 | 0,57 / 0,63 | – (aucune éviction) | 96,5 |
| 10 onglets | 166,1 / 123,4 / 249,3 / 465,9 | – (10/10 PARKED) | 227,5 / 155,8 / 383,1 / 496,6 | 327,8 |
| 30 onglets | 212,3 / 159,3 / 457,3 / 828,4 | – | 193,4 / 161,0 / 355,0 / 477,9 | 336,0 |
| 50 onglets | 178,6 / 137,0 / 342,8 / 554,4 | – | 173,2 / 148,2 / 306,4 / 402,3 | 310,3 |
| 10 « tous vivants » | 174,3 / 145,8 / 176,8 / 458,9 | – | – | – |

- Cycles (4 onglets tirés par tour, 3 tours ; un onglet PARKED est rechargé, un
  WARM est basculé) :
  - 10 onglets : tour 0 [0,89 ; 0,71 ; 146,34] ; tour 1 [1,33 ; 0,83 ; 150,69 ;
    147,21] ; tour 2 [0,53 ; 130,73 ; 0,94 ; 123,03].
  - 30 onglets : tour 0 [0,76 ; 0,73 ; 145,26] ; tour 1 [1,41 ; 0,69 ; 137,68 ;
    163,38] ; tour 2 [0,71 ; 130,93 ; 1,17 ; 155,36].
  - 50 onglets : tour 0 [0,66 ; 0,64 ; 157,66] ; tour 1 [0,99 ; 1,94 ; 155,70 ;
    139,80] ; tour 2 [0,92 ; 125,04 ; 0,76 ; 121,86].
- **Bascule WARM : 0,5 à 2 ms** (très en dessous du budget perçu de 100 ms).
  **Restauration PARKED : 110 à 500 ms** (médiane ~150 ms), soit la recréation
  d'un `Browser` + chargement de la page locale `aero://` ; sur des sites
  réels, le délai dépendra du réseau et du cache.

### 6.5 Interprétation, limites, recommandations

- Le plafond `K_WARM = 2` remplit son rôle : quel que soit le nombre d'onglets
  (jusqu'à 50), la mémoire reste bornée à ~520–560 Mo WS / 170–190 Mo privés
  tant que les `Browser` vivants sont limités à 3, et la fermeture des onglets
  ramène à ~330 Mo WS / ~110 Mo privés. Les budgets provisoires d'E.4.3
  (≤ 450–550 Mo WS) sont proches : **le plafond mesuré est ~520–560 Mo WS
  (175–190 Mo privés) pour 3 vivants**, soit un peu au-dessus du budget
  provisoire à 10 onglets ; à arbitrer (budget à réviser ou `K_WARM` à 1).
- PARKED est le seul levier mémoire réel : `was_hidden(1)` ne réduit rien de
  mesurable. Le surcoût d'un onglet vivant (~114 Mo WS / ~49 Mo privés ici,
  page de ballast) justifie de garder un plafond bas.
- La fermeture `close_browser` + destruction du HWND CEF enfant dans
  `DoClose` est propre et synchrone sur ARM64 : `on_before_close` est appelé,
  aucun processus orphelin ne reste, aucune attente ne dépasse.
- Écarts avec le déroulé E.4.4, à connaître :
  - 3 cycles de 4 onglets (au lieu de « 5 tours » prévus en E.4.4) ;
  - pages internes `aero://` avec ballast simulé (pas de sites réels ni
    réseau) ; le mélange heavy/medium/light respecte les proportions 1/2/7,
    4/8/18 et 6/14/30 ;
  - pas de test « renderer tué » ni de détection d'onglets protégés
    (audio, formulaire, téléchargement) : reportés à l'étape 2 ;
  - une seule fenêtre hôte, un seul profil ;
  - la restauration PARKED/COLD ne couvre que la dernière URL (pas
    d'historique de navigation).
- Recommandations étape 2 : conserver `K_WARM = 2` (ou 1) avec éviction LRU
  vers PARKED ; ne pas compter sur WARM pour la mémoire ; prévoir le
  nettoyage des caches CEF à la fermeture des fenêtres ou assumer ~300 Mo WS
  résiduels ; ajouter la journalisation `tab_lifecycle` dans `aero.log` et
  les tests 10/30/50 sur sites réels ; définir le comportement des onglets
  protégés ; chiffrer/localiser la session COLD ; étudier les commutateurs
  Chromium de processus (renderer par site ou partagé) après mesures.

## 7. Tests unitaires et build x64

- `cargo test --manifest-path prototypes\step0\Cargo.toml --target
  aarch64-pc-windows-msvc --lib` : **2 tests réussis, 0 échec**
  (`icons::tests::required_icons_are_generated`,
  `util::tests::strict_json_parses_and_rejects`), 12,2 s. Journal :
  `docs/step0/measurements/cargo-test-arm64.log`.
### 7.1 Build x64

- Commande : `scripts\win\step0-build.ps1 -Target x86_64-pc-windows-msvc` ;
  journal : `docs/step0/measurements/build-x64.log`.
- Résultat : **succès** (`RC=0`), compilation en 432,4 s (7 min 12 s, MSVC
  `arm64_amd64`, `cef-dll-sys` a récupéré les binaires CEF x64 et compilé
  `libcef_dll_wrapper`), mêmes 11 avertissements qu'en ARM64, aucune erreur.
- Paquet : `dist/step0/windows-x64/AERO-STEP0/` (DLL `AERO-STEP0.dll` de
  2 525 184 octets, 20/12 23:01), copie locale
  `%LOCALAPPDATA%\AERO\step0\AERO-STEP0-x64`.
- **Essai réel du binaire x64 sous Windows 11 ARM64 (émulation x64)** :
  banc 3 onglets / 1 cycle → `overall_pass = true`, 7/7, 20,8 s
  (`bench-3-x64-emule.json` + `.trace.log`). Mêmes fermetures propres
  (`on_do_close` et `on_before_close` 4 fois, 0 expiration, 0 erreur,
  0 processus AERO-STEP0 restant après la sortie).
  - Temps : création d'onglet 1 847 ms en moyenne (1 126–3 164 ms) contre
    209 ms en ARM64 natif ; bascule WARM 0,9 ms (0,6–1,3) ; restauration COLD
    1 133 ms contre 96,5 ms.
  - Mémoire : baseline 290,3 Mo WS / 208,2 Mo privés ; après ouverture
    867,4 / 620,3 Mo (3 vivants) ; après fermeture 530,4 / 376,3 Mo.
    L'émulation x64 gonfle fortement les relevés mémoire (processus émulés).
- Limites du volet x64 : le build n'a pas tourné sur une machine x64 native ;
  seul le banc 3 onglets a été exécuté en x64 (pas les scénarios 10/30/50, ni
  coque, icônes, rendu, pont). Les performances et la mémoire natives x64
  restent à mesurer sur du matériel x64 avant de figer les budgets. Le
  comportement ARM64/x64 du code Rust est identique ; ce sont les binaires CEF
  et le coût de l'émulation qui diffèrent.

## 8. Difficultés rencontrées

- **Blocage du banc F** : voir 6.1 (index 0 en 403, `WM_CLOSE` qui n'atteint
  jamais `on_before_close`, finalisation sur des états incohérents). Résolu par
  `serve_request` (`n > 999`), `close_browser(1)` + hook `on_do_close` qui
  détruit le HWND CEF enfant, et une trace persistante au fil de l'eau.
- **Ordinateur chargé** (jeu en arrière-plan, charge 10–12) :
  les chargements d'onglets sont passés de ~0,3 s à 8–15 s et PowerShell à
  30–60 s, ce qui a fait expirer le premier essai à 120 s. Mesures finales
  relevées après retour à la normale ; délais du banc portés à 45 s et
  recoupement PowerShell réduit à 3 instantanés.
- **Build** : chaque build ARM64 prend ~4 à 10 min (lien du cdylib
  inclus) et le packaging ~1 min ; `cargo build` émet un avertissement de
  métadonnées semver sur la version `cef` (sans effet).
- **Captures** : faites en 3024 × 1898 px dans la session Windows elle-même.
- **Arrêt de la coque** : après `WM_CLOSE`, le processus AERO-STEP0 reste
  visible ~1 à 2 s le temps de l'arrêt CEF ; avec une attente de 2,5 s, aucun
  orphelin n'est relevé (coque, icônes, rendu, banc).

## 9. Recommandations pour l'étape 1 (à arbitrer)

1. **Rendu** : retenir `windows` (COM typé) + Direct2D/DirectWrite ; garder
   `d2d_sys.rs` comme témoin ; refaire les mesures sur matériel ARM64 natif et
   x64 avant de figer les budgets.
2. **Icônes** : conserver le générateur au build et le cache par
   (icône, taille, DPI) ; corriger `rotate-cw` → `refresh-cw` dans
   `docs/UI_DESIGN.md` ; ajouter un test visuel de référence.
3. **Barre de titre** : barre personnalisée retenue sous réserve d'ajouter
   UIA + focus clavier des boutons de légende ; sinon repli natif
   (`--native-titlebar`) qui passe 7/7. Trancher dans un ADR. Tester le
   multi-écrans et les DPI mixtes sur une machine à deux écrans.
4. **Pont `aero://`** : transport `cefQuery` + jeton de session retenu ;
   ajouter en production la limite de débit, la journalisation des refus et
   les tests sur un vrai site externe.
5. **Onglets** : `K_WARM = 2` (ou 1) avec éviction LRU vers PARKED ; ne pas
   compter sur `was_hidden` pour la mémoire ; prévoir le coût résiduel des
   caches CEF (~300 Mo WS) ; généraliser les scénarios 10/30/50 aux sites
   réels, aux renderers tués, aux onglets protégés et à la session COLD ;
   mesurer le banc 10/30/50 en x64 natif.
6. **Processus** : vérifier l'absence de processus orphelins après chaque
   fermeture (déjà vérifié ici : 0 sur tous les modes) et ajouter un contrôle
   automatisé dans les tests de l'étape 1.

## 10. Reproduction

Depuis la racine du projet :

```powershell
# Build ARM64 (ou -Target x86_64-pc-windows-msvc)
powershell -ExecutionPolicy Bypass -File scripts\win\step0-build.ps1

# Un scénario du banc (l'application écrit le rapport et la trace a cote)
powershell -ExecutionPolicy Bypass -File scripts\win\step0-run.ps1 -Mode bench -Tabs 10 -Cycles 3 `
  -Out docs\step0\measurements\bench-10-arm64.json -TimeoutSec 480 -KillExisting -Wait

# Autres modes
powershell -ExecutionPolicy Bypass -File scripts\win\step0-run.ps1 -Mode shell -Out <chemin>\shell-arm64.json -Wait
powershell -ExecutionPolicy Bypass -File scripts\win\step0-run.ps1 -Mode shell -NativeTitlebar -Out <chemin>\shell-native-arm64.json -Wait
powershell -ExecutionPolicy Bypass -File scripts\win\step0-run.ps1 -Mode icons -DpiScale 1.5 -Out <chemin>\icons-dpi150-arm64.json -Wait
powershell -ExecutionPolicy Bypass -File scripts\win\step0-run.ps1 -Mode render -Backend win -DpiScale 1.5 -Out <chemin>\render-win-dpi150-arm64.json -Wait
powershell -ExecutionPolicy Bypass -File scripts\win\step0-run.ps1 -Mode bridge -Out <chemin>\bridge-arm64.json -Wait
powershell -ExecutionPolicy Bypass -File scripts\win\step0-run.ps1 -Mode bench -Tabs 10 -AllLive -Out <chemin>\bench-all-live-10-arm64.json -Wait

# Tests unitaires
cargo test --manifest-path prototypes\step0\Cargo.toml --target aarch64-pc-windows-msvc --lib
```

- Chaque rapport du banc a sa trace persistante `<rapport>.trace.log` (mêmes
  marqueurs horodatés : création, chargements, fermetures, attentes,
  instantanés, `finish_bench`).
- Les fichiers `docs/step0/measurements/*.log` sont exclus par `*.log` dans
  `.gitignore` ; une exception a été ajoutée pour
  `docs/step0/measurements/*.log` afin de conserver ces journaux.
- Les scripts d'orchestration de session sont dans `dist/step0/` (dossier
  ignoré par git) : `bench-suite.ps1` (les 5 scénarios du banc + orphelins),
  `scenes.ps1` (rapports coque/icônes/rendu et variantes DPI),
  `captures.ps1` (captures 3024 × 1898, capture DPI-aware dans la session) et
  `cargo-test.ps1`. Ils ne modifient pas le dépôt et réutilisent les mêmes
  exécutables.

## 11. Fichiers modifiés et créés (étape 0, sans commit)

- Prototypes : `prototypes/step0/` (crate complète : `Cargo.toml`,
  `Cargo.lock`, `build.rs`, `src/*.rs`, `web/*`, `assets/icons/*`).
  Modifiés pendant cette session :
  - `prototypes/step0/src/cef_common.rs` : hook `on_do_close`, validation
    d'index `i=0` acceptée ;
  - `prototypes/step0/src/bench_mode.rs` : fermeture via `close_browser(1)` +
    `on_do_close` (destruction du HWND CEF enfant), trace persistante
    `trace_line`, délais 45 s, instantanés PowerShell réduits.
- Scripts : `scripts/win/step0-build.ps1`, `scripts/win/step0-run.ps1`.
- Mesures : `docs/step0/measurements/` (rapports JSON ARM64 et
  `bench-3-x64-emule.json`, traces `.trace.log`, journaux
  `bench-suite-arm64.log`, `scenes-arm64.log`, `captures-arm64.log`,
  `cargo-test-arm64.log`, `build-x64.log`).
- Paquets : `dist/step0/windows-arm64/AERO-STEP0/` et
  `dist/step0/windows-x64/AERO-STEP0/` (dossier ignoré par git).
- Captures : `docs/step0/screenshots/` (14 PNG).
- Documentation : `docs/STEP0_PROTOTYPES.md`, exception `*.log` dans
  `.gitignore`.

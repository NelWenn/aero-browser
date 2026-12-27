# AERO Browser — Dossier de conception de l'interface

> **Statut : version 2, validée. Étape UI 1 (coque visuelle) réalisée** sous Windows ARM64 ; écarts assumés dans l'ADR-016 de `docs/DECISIONS.md`, état et reste à faire dans `docs/CONTEXT.md`.
> **Depuis le 24 décembre 2026, la fenêtre principale suit l'ADR-019** (mise en page d'Arc sur macOS) : ses cotes et ses couleurs remplacent celles décrites ici et dans les maquettes. La barre du haut et les trois modes de sidebar suivent l'ADR-025 ; la barre de recherche, la page de réponse et l'assistant, les ADR-040 à 044.
> Le texte ci-dessous est la référence de conception : il décrit la cible, pas l'état du code.
> Cette version intègre les compléments techniques (Direct2D, cycle de vie des onglets, sécurité du pont `aero://`, barre de titre), la bibliothèque d'icônes **Lucide** et les **maquettes graphiques** haute définition.

## Sommaire

- [A. Direction artistique](#a-direction-artistique)
- [B. Architecture de l'interface](#b-architecture-de-linterface)
- [Composants détaillés](#composants-détaillés)
- [C. Wireframes](#c-wireframes)
- [C.6 Maquettes graphiques](#c6-maquettes-graphiques-haute-définition)
- [D. Interactions](#d-interactions)
- [E. Recommandations techniques](#e-recommandations-techniques)
- [F. Découpage de l'implémentation](#f-découpage-de-limplémentation)
- [Choix graphiques définitifs proposés](#choix-graphiques-définitifs-proposés)
- [Risques techniques restants](#risques-techniques-restants)
- [Points nécessitant encore mon arbitrage](#points-nécessitant-encore-mon-arbitrage)

---

## A. Direction artistique

### A.1 Identité visuelle

**Nom de travail du langage visuel : « AERO Air ».**

AERO doit donner une impression de calme, de précision et de légèreté. L'interface ressemble à une feuille de papier bien réglée : des surfaces chaudes et neutres, une seule couleur d'accent, une typographie nette et des mouvements courts. La personnalité vient de trois partis pris :

1. **La sidebar comme colonne vertébrale.** Toute la navigation vit à gauche : espaces de travail, favoris, onglets, outils. La zone de droite reste entièrement dédiée au web.
2. **Un accent unique, jamais décoratif.** Le bleu « Horizon » signale seulement l'action, la sélection et le focus. Il n'est jamais utilisé comme fond décoratif massif.
3. **La profondeur par la lumière, pas par les bordures.** Les surfaces se distinguent par leur ton (papier, blanc, graphite). Les traits sont rares, les ombres douces et réservées aux éléments flottants (menus, popovers).

Ce qui distingue AERO de ses inspirations :

- Pas de barre d'onglets horizontale ni de barre de favoris classique.
- Pas de coins arrondis sur la surface web : le contenu web reste net et rectangulaire.
- Pas de transparence généralisée ni d'effet « verre ».
- Un espace de travail (workspace) regroupe favoris et onglets, avec une couleur propre discrète.
- Une page de nouvel onglet qui est un lieu : un paysage vivant où chaque dossier de sites a son endroit, sans flux d'actualités, sans publicité et sans historique.

### A.2 Palettes de couleurs

Deux thèmes complets, conçus séparément. Le thème clair est chaud (papier), le thème sombre est un graphite légèrement bleuté (nuit). Ils ne sont pas une inversion automatique l'un de l'autre.

#### Thème clair — « Papier »

| Rôle | Token | Valeur | Usage |
|---|---|---|---|
| Fond sidebar | `surface.sidebar` | `#ECEAE4` | Colonne de navigation |
| Fond barre | `surface.chrome` | `#F8F7F3` | Barre d'outils, en-tête |
| Fond contenu | `surface.content` | `#FFFFFF` | Zone web et pages internes |
| Surface flottante | `surface.raised` | `#FFFFFF` | Menus, popovers, dialogues |
| Surface creusée | `surface.sunken` | `#E7E4DD` | Champ d'adresse au repos |
| Survol | `surface.hover` | `#1A1E240D` (5 % encre) | Lignes, boutons, onglets |
| Sélection | `surface.selected` | `#FFFFFF` | Onglet actif, ligne sélectionnée |
| Texte principal | `text.primary` | `#1A1E24` | Titres, libellés |
| Texte secondaire | `text.secondary` | `#4B535F` | URL, métadonnées |
| Texte tertiaire | `text.tertiary` | `#5B6370` | Aide, raccourcis, états désactivés |
| Accent | `accent` | `#2E63E7` | Fonds des actions primaires, icônes, liseré actif, focus |
| Accent survol | `accent.hover` | `#2553C7` | Boutons primaires au survol |
| Accent pressé | `accent.pressed` | `#1E45A8` | Boutons primaires pressés |
| Accent discret | `accent.subtle` | `#E3EBFC` | Fonds de sélection, badges |
| Accent texte | `accent.text` | `#2454C4` | Texte accentué (liens) sur clair |
| Bordure faible | `border.subtle` | `#DDD9D0` | Séparateurs rares, contours de champs |
| Bordure forte | `border.strong` | `#C6C1B6` | Contour au survol d'un champ |
| Succès | `semantic.success` | `#0F7046` | Connexion sécurisée, téléchargement terminé |
| Avertissement | `semantic.warning` | `#8F5305` | HTTP non sécurisé, erreur légère |
| Danger | `semantic.danger` | `#B5302B` | Erreur, fermeture, suppression |
| Anneau de focus | `focus.ring` | `#2E63E7` (2 px) | Navigation clavier |
| Texte sur accent | `text.on-accent` | `#FFFFFF` | Boutons pleins |

#### Thème sombre — « Nuit »

| Rôle | Token | Valeur | Usage |
|---|---|---|---|
| Fond sidebar | `surface.sidebar` | `#12151A` | Colonne de navigation |
| Fond barre | `surface.chrome` | `#15191F` | Barre d'outils, en-tête |
| Fond contenu | `surface.content` | `#0C0E12` | Zone web et pages internes |
| Surface flottante | `surface.raised` | `#1C212A` | Menus, popovers, dialogues |
| Surface creusée | `surface.sunken` | `#0F1319` | Champ d'adresse au repos |
| Survol | `surface.hover` | `#FFFFFF12` (7 % blanc) | Lignes, boutons, onglets |
| Sélection | `surface.selected` | `#252C39` | Onglet actif, ligne sélectionnée |
| Texte principal | `text.primary` | `#ECEEF3` | Titres, libellés |
| Texte secondaire | `text.secondary` | `#A7AEBB` | URL, métadonnées |
| Texte tertiaire | `text.tertiary` | `#929BAA` | Aide, raccourcis, états désactivés |
| Accent | `accent` | `#3566DA` | Fonds des actions primaires (texte blanc) |
| Accent clair | `accent.text` | `#8FB4FF` | Icônes, liens, liseré actif et focus sur sombre |
| Accent survol | `accent.hover` | `#3F6EE4` | Boutons primaires au survol |
| Accent pressé | `accent.pressed` | `#2F5BC9` | Boutons primaires pressés |
| Accent discret | `accent.subtle` | `#1B2A4A` | Fonds de sélection, badges |
| Bordure faible | `border.subtle` | `#232934` | Séparateurs rares, contours de champs |
| Bordure forte | `border.strong` | `#333C4C` | Contour au survol d'un champ |
| Succès | `semantic.success` | `#4CC38A` | Connexion sécurisée, téléchargement terminé |
| Avertissement | `semantic.warning` | `#E2A857` | HTTP non sécurisé, erreur légère |
| Danger | `semantic.danger` | `#FF7B72` | Erreur, fermeture, suppression |
| Anneau de focus | `focus.ring` | `#8FB4FF` (2 px) | Navigation clavier |
| Texte sur accent | `text.on-accent` | `#FFFFFF` | Boutons pleins |

#### Couleurs des espaces de travail et des groupes

Six teintes, ajustées par thème pour rester lisibles sur les surfaces sombres. Elles servent de pastille (8 px), de liseré de groupe ou de repère d'espace, jamais de couleur de texte.

| Nom | Token | Clair | Sombre | Contraste sur sidebar (clair / sombre) |
|---|---|---|---|---|
| Bleu | `workspace.blue` | `#2E63E7` | `#8FB4FF` | 4,31:1 / 8,83:1 |
| Sauge | `workspace.sage` | `#2F7657` | `#7FC8A2` | 4,53:1 / 9,31:1 |
| Ambre | `workspace.amber` | `#8F5305` | `#E2A857` | 5,12:1 / 8,69:1 |
| Corail | `workspace.coral` | `#B84A3F` | `#F08F84` | 4,27:1 / 7,81:1 |
| Prune | `workspace.plum` | `#724596` | `#C39BE0` | 5,80:1 / 7,91:1 |
| Ardoise | `workspace.slate` | `#566273` | `#A9B4C4` | 5,15:1 / 8,72:1 |

#### Règles de contraste et d'usage

- Cible : **≥ 4,5:1** pour tout le texte et **≥ 3:1** pour les icônes, indicateurs et contours de champs (WCAG AA).
- `text.tertiary` est réservé aux informations non essentielles (raccourcis clavier, aides) ; jamais pour un message d'erreur ou une action.
- La couleur ne porte jamais seule un état : un libellé, une icône ou une forme l'accompagne toujours (exemple : cadenas + « Connexion sécurisée »).
- Le thème suit le système par défaut (`Système`), avec choix manuel `Clair` / `Sombre` dans le menu AERO et les paramètres.
- Le contenu web n'est jamais recoloré par AERO. Seules les pages internes AERO et la coque native utilisent ces tokens.

Ratios mesurés (WCAG 2.x) sur les surfaces de repos les plus défavorables — clair : `surface.sunken` ; sombre : `surface.selected` :

| Paire | Clair | Sombre |
|---|---|---|
| `text.primary` | 13,18:1 | 12,08:1 |
| `text.secondary` | 6,12:1 | 6,29:1 |
| `text.tertiary` | 4,78:1 | 5,00:1 |
| `accent.text` (texte accentué) | 5,27:1 | 6,77:1 |
| `semantic.success` / `.warning` / `.danger` | 4,83 / 4,85 / 4,83:1 | 6,33 / 6,66 / 5,56:1 |
| `text.on-accent` sur `accent` / `accent.hover` / `accent.pressed` | 5,18 / 6,69 / 8,50:1 | 5,17 / 4,60 / 6,07:1 |
| `accent` (icône, liseré, focus) en clair ; `accent.text` (idem) en sombre | 4,08:1 | 6,77:1 |

- Au survol d'une ligne interactive, le texte passe à `text.primary` ; les ratios ci-dessus valent pour les états de repos. Les contrastes des états de survol sont vérifiés au prototype.
- Les pages internes et la coque native consomment exactement les mêmes tokens (voir E.3).

### A.3 Typographie

| Rôle | Police | Taille / interligne | Graisse | Usage |
|---|---|---|---|---|
| Affichage | Segoe UI Variable Display | 30 / 38 px | 600 | Grands titres. L'heure et les lieux d'un nouvel onglet suivent la hauteur de la page (`home.css`) |
| Titre | Segoe UI Variable Display | 20 / 28 px | 600 | Titres de pages internes |
| Section | Segoe UI Variable Text | 15 / 22 px | 600 | En-têtes de sections |
| Courant | Segoe UI Variable Text | 14 / 20 px | 400 | Texte d'interface |
| Onglet / adresse | Segoe UI Variable Text | 13 / 18 px | 500 | Titre d'onglet, URL |
| Libellé | Segoe UI Variable Text | 12 / 16 px | 600 | Boutons, libellés de champs |
| Métadonnée | Segoe UI Variable Text | 11,5 / 15 px | 400 | URL secondaire, tailles, dates |
| Technique | Cascadia Mono | 12 / 16 px | 400 | Code d'erreur, informations techniques |

- Pile de polices native : `"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif`. Aucune police n'est téléchargée ni embarquée dans la première version.
- Pile web interne : identique, avec `"Segoe UI Variable Display"` pour les titres.
- Interlettrage (tracking) : `-0,01em` sur les titres ≥ 20 px ; `0` sur le texte courant ; `+0,06em` sur les libellés de section en capitales (11 px, 600).
- Chiffres tabulaires pour les tailles de fichiers, durées et compteurs.
- Un titre d'onglet tient sur une ligne avec ellipsis ; une URL secondaire est tronquée par le milieu (domaine toujours visible).
- Aucun texte d'interface sous 11 px. Les tailles suivent le DPI système (mise à l'échelle Périmètre par moniteur v2, déjà activée dans `config/aero.manifest`).

### A.4 Icônes — Lucide

**Bibliothèque de référence : Lucide officielle, version épinglée `lucide-static@1.94.0`.** Aucune icône d'interface n'est redessinée. Les tracés proviennent des fichiers SVG officiels `icons/<nom>.svg` ; les noms exacts utilisés par AERO sont listés en A.4.2.

#### A.4.1 Règles d'utilisation

- **Style** : contour uniquement (`fill="none"`), `viewBox="0 0 24 24"`, extrémités et jonctions rondes (`stroke-linecap="round"`, `stroke-linejoin="round"`), trait source `stroke-width="2"`. Aucune déformation, rotation décorative ni modification des tracés.
- **Tailles** : 16 px pour les éléments secondaires (effacer, chevrons, fermer, sous-menus, sécurité), 18 px pour les onglets et les commandes de navigation courantes, 20 px pour les actions de la barre d'outils et les outils de la sidebar, 24 px pour les en-têtes de pages internes, les types de fichiers et les états vides, 32 px pour les illustrations d'état (erreur, hors ligne). Les contrôles de fenêtre utilisent 16 px dans des boutons de 46 × 32 px.
- **Épaisseur de trait** : le trait effectif reste entre 1,5 et 2 px. Sur le viewBox de 24, seul `stroke-width` est ajusté, sans toucher aux tracés : 2,25 à 16 px (1,5 px effectif), 2 à 18–24 px (1,5 à 2 px effectifs), 1,5 à 32 px (2 px effectifs). Le rendu est contrôlé à 100, 125, 150 et 200 % de DPI. **Aucune icône sous 16 px** ; les maquettes (C.6) appliquent exactement ces tailles et ces traits.
- **Couleurs** : les icônes utilisent `currentColor` et les tokens AERO : `text.secondary` au repos, `text.primary` pour l'élément actif, `accent` (thème clair) ou `accent.text` (thème sombre) pour l'action et le liseré actif, `semantic.*` pour les états de sécurité et d'erreur, opacité 35 % pour le désactivé. Une icône accompagne toujours un libellé ou une forme : la couleur ne porte jamais seule l'état.
  - Étoile de favori active : même tracé officiel `star`, avec `fill="currentColor"` dans la couleur d'accent (seule variante de remplissage admise).
- **Interdits** : emojis, caractères Unicode utilisés comme icônes (par exemple `×`, `★`, `⚙`, `⌄`, `···`), mélange avec une autre bibliothèque, icônes décoratives. Les symboles entre crochets des wireframes ASCII (C) sont de simples repères schématiques : les maquettes (C.6) et l'implémentation utilisent exclusivement Lucide.
- **Favicons et marque** : les favicons des sites sont du contenu, pas des icônes d'interface ; repli avec Lucide `globe` ou pastille à l'initiale. Le mot-symbole AERO est une marque de la coque, hors bibliothèque d'icônes.
- **Licence** : Lucide est publié sous licence ISC (les icônes dérivées de Feather restent sous MIT). La notice complète est conservée dans `docs/mockups/LUCIDE_LICENSE.txt` et devra être reprise dans les notices de l'application lors de l'embarquement.

#### A.4.2 Nomenclature des icônes

Toutes les icônes ci-dessous ont été vérifiées présentes dans `lucide-static@1.94.0` (fichier officiel `icons/<nom>.svg`). Aucun équivalent existant n'est redessiné.

| Domaine | Emploi dans AERO | Nom exact Lucide | Taille |
|---|---|---|---|
| Navigation et fenêtre | Bouton panneau (sidebar masquée) | `panel-left` | 18–20 px |
| Navigation et fenêtre | Réduire la sidebar | `panel-left-close` | 18 px |
| Navigation et fenêtre | Agrandir la sidebar réduite | `panel-left-open` | 18 px |
| Navigation et fenêtre | Précédent / Suivant | `arrow-left`, `arrow-right` | 18 px |
| Navigation et fenêtre | Actualiser, réessayer | `rotate-cw` | 16–18 px |
| Navigation et fenêtre | Arrêter le chargement, fermer, effacer | `x` | 16–18 px |
| Navigation et fenêtre | Menu AERO | `ellipsis` | 18 px |
| Navigation et fenêtre | Réduire / agrandir / restaurer la fenêtre | `minus`, `square`, `copy` | 16 px |
| Onglets et espaces | Nouvel onglet, ajouter | `plus` | 16–18 px |
| Onglets et espaces | Espace de travail, déplacer vers l'espace | `layers` | 18–20 px |
| Onglets et espaces | Épingler / désépingler | `pin`, `pin-off` | 16 px |
| Onglets et espaces | Chargement | `loader-circle` | 16 px (24 px pour les pages) |
| Onglets et espaces | Onglet audible | `volume-2` | 16 px |
| Onglets et espaces | Erreur d'onglet | `circle-alert` | 16 px |
| Onglets et espaces | Groupe déplié / replié | `chevron-down`, `chevron-up` | 16 px |
| Onglets et espaces | Dupliquer un onglet | `copy` | 16 px |
| Onglets et espaces | Fermer les autres onglets | `circle-x` | 16 px |
| Onglets et espaces | Fermer les onglets à droite | `chevrons-right` | 16 px |
| Onglets et espaces | Favori (ajouter / retirer) | `star` | 16–18 px |
| Onglets et espaces | Sous-menu, ligne cliquable | `chevron-right` | 16 px |
| Barre d'adresse et sécurité | HTTPS valide | `lock` | 16 px |
| Barre d'adresse et sécurité | HTTP non sécurisé | `lock-open` | 16–18 px |
| Barre d'adresse et sécurité | Certificat invalide, avertissement | `shield-alert` | 16–18 px |
| Barre d'adresse et sécurité | Page interne, confidentialité et sécurité | `shield-check` | 16–18 px |
| Barre d'adresse et sécurité | Page interne `aero://` | `shield` | 16 px |
| Barre d'adresse et sécurité | Informations du site, à propos | `info` | 16–18 px |
| Barre d'adresse et sécurité | Favicon de repli | `globe` | 16–18 px |
| Barre d'adresse et sécurité | Fichier local | `file-text` | 16 px |
| Barre d'adresse et sécurité | Paramètres du site | `sliders-horizontal` | 16 px |
| Barre d'adresse et sécurité | Cookies et données du site | `cookie` | 16 px |
| Barre d'adresse et sécurité | Effacer la saisie | `x` | 16 px |
| Menus | Nouvel onglet | `plus` | 18 px |
| Menus | Nouvel espace de travail | `layers` | 18 px |
| Menus | Favoris / Historique / Téléchargements | `star`, `history`, `download` | 18 px |
| Menus | Paramètres / Apparence / À propos / Quitter | `settings`, `palette`, `info`, `power` | 18 px |
| Menus | Apparence : Système / Clair / Sombre | `monitor`, `sun`, `moon` | 16 px |
| Menus | Épingler / désépingler, dupliquer | `pin`, `pin-off`, `copy` | 16 px |
| Menus | Déplacer vers l'espace, fermer l'onglet | `layers`, `x` | 16 px |
| Menus | Fermer les autres onglets / les onglets à droite | `circle-x`, `chevrons-right` | 16 px |
| Menus | Ouvrir dans un nouvel onglet | `external-link` | 16 px |
| Menus | Édition : couper, copier, coller, coller et aller, tout sélectionner | `scissors`, `copy`, `clipboard`, `clipboard-paste`, `text-select` | 16 px |
| Favoris, historique, téléchargements, paramètres | Rechercher / recherche sans résultat | `search`, `search-x` | 18–20 px / 24 px |
| Favoris, historique, téléchargements, paramètres | Liste vide | `inbox` | 24 px |
| Favoris, historique, téléchargements, paramètres | Favoris (page et état vide) | `star` | 24 px |
| Favoris, historique, téléchargements, paramètres | Dossier, ouvrir le dossier, nouveau dossier | `folder`, `folder-open`, `folder-plus` | 16–18 px |
| Favoris, historique, téléchargements, paramètres | Modifier / renommer, supprimer | `pencil`, `trash-2` | 16 px |
| Favoris, historique, téléchargements, paramètres | Historique (page, section, reprendre) | `history` | 16–24 px |
| Favoris, historique, téléchargements, paramètres | Téléchargements (page, section, outil) | `download` | 16–24 px |
| Favoris, historique, téléchargements, paramètres | Types de fichiers | `file`, `file-text`, `file-image`, `file-video`, `file-audio`, `file-archive`, `file-code` | 24 px |
| Favoris, historique, téléchargements, paramètres | Mettre en pause / reprendre | `pause`, `play` | 16 px |
| Favoris, historique, téléchargements, paramètres | Réessayer / annuler | `rotate-cw`, `x` | 16 px |
| Favoris, historique, téléchargements, paramètres | Sections des paramètres | `palette` (Apparence), `compass` (Navigation), `shield-check` (Confidentialité et sécurité), `download` (Téléchargements), `languages` (Langue), `info` (À propos) | 18–20 px |
| Favoris, historique, téléchargements, paramètres | Option choisie, confirmation | `check` | 16 px |
| États et erreurs | Hors ligne | `cloud-off`, `wifi-off` | 32 px |
| États et erreurs | Erreur, avertissement | `triangle-alert`, `circle-alert` | 32 px (page) / 16 px (intégré) |
| États et erreurs | Réessayer, retour à l'accueil | `rotate-cw`, `house` | 16–18 px |
| États et erreurs | Aide | `circle-help` | 16 px |
| Divers | Palette de commandes (option future) | `command` | 18 px |

#### A.4.3 Intégration native (Direct2D) et pages internes

- **Constat vérifié** : chaque SVG Lucide officiel ne contient que des éléments simples (`path`, `line`, `circle`, `ellipse`, `rect`, `polyline`, `polygon`), sans `transform`, `filter`, couleur fixe ni `<use>`. Les fichiers sont autonomes et n'exigent aucun runtime JavaScript.
- **Pages internes (`aero://`)** : les SVG officiels des seules icônes utilisées sont copiés dans les ressources embarquées (version épinglée) et rendus en SVG inline avec `currentColor` et les variables CSS des tokens. Aucun CDN, aucune police d'icônes, aucun sprite global.
- **Coque native (Direct2D)** : pipeline proposé, sans dépendance nouvelle à ce stade :
  1. vendoriser les SVG officiels sous un dossier d'assets (étape 1) ;
  2. générer, à partir des seules icônes de la nomenclature, une table Rust statique de commandes vectorielles (générateur déterministe hors application ou étape de build ; aucun parseur SVG à l'exécution) ;
  3. dans `src/ui/icons.rs`, convertir chaque commande en géométrie `ID2D1PathGeometry` mise en cache par (nom, taille, DPI), puis dessiner avec un trait rond de largeur mise à l'échelle ou un remplissage pour l'étoile active.
- **Alternatives écartées pour l'instant** : parseur SVG à l'exécution (surface de risque et charge inutiles), crate de rendu SVG (dépendance supplémentaire à n'évaluer que si le générateur pose problème), bitmaps pré-rendus (qualité dégradée selon le DPI, multiplication des fichiers).
- **Compatibilité** : aucune icône n'impose de framework web. Le même jeu de SVG sert de source unique à la coque Direct2D et aux pages internes ; une montée de version de Lucide se fait par revue visuelle et régénération, jamais automatiquement.
- **Prototype à prévoir (étape 0)** : rendu natif de six icônes représentatives (`star`, `panel-left-close`, `loader-circle`, `lock`, `x`, `layers`) à 16, 18, 20 et 24 px et à 100/125/150/200 % de DPI, comparaison visuelle avec le rendu HTML, mesure du coût de génération et de cache des géométries.
- Les icônes purement décoratives sont évitées. Chaque icône de la barre d'outils a une infobulle avec son libellé et son raccourci. Les favicons gardent 18–20 px dans un cadre arrondi (repli : `globe`).

### A.5 Surfaces, bordures, ombres et rayons

| Token | Valeur | Usage |
|---|---|---|
| `radius.xs` | 6 px | Boutons d'icône, pastilles |
| `radius.sm` | 8 px | Onglets, boutons, champs compacts |
| `radius.md` | 10 px | Barre d'adresse, champs |
| `radius.lg` | 12 px | Cartes de pages internes |
| `radius.xl` | 14 px | Menus, popovers |
| `radius.search` | 18 px | Champ de recherche du nouvel onglet (hauteur 56 px) |
| `radius.pill` | 999 px | Badges, segments de thème |
| `shadow.tab` | `0 1px 2px rgba(20,24,32,.08)` | Onglet actif (clair) |
| `shadow.popover` | `0 8px 24px rgba(9,12,18,.14), 0 1px 2px rgba(9,12,18,.06)` | Menus, popovers |
| `shadow.popover.dark` | `0 12px 32px rgba(0,0,0,.48)` | Menus, popovers (sombre) |
| `border.popover` | `1px solid rgba(26,30,36,.08)` (clair) · `1px solid rgba(255,255,255,.06)` (sombre) | Bordure des menus et popovers |
| `shadow.dialog` | `0 24px 56px rgba(9,12,18,.22)` | Dialogues (confirmation, à propos) |
| `surface.tooltip` | `#1A1E24`, texte `#FFFFFF` | Infobulles |
| `shadow.tooltip` | `0 12px 28px rgba(10,12,16,.28), 0 2px 6px rgba(10,12,16,.18)` | Infobulles |

- **Espacement** : grille de 4 px. Valeurs usuelles : 4, 8, 10, 12, 16, 20, 24, 32, 40, 48, 64.
- **Bordures** : trait de 1 px réservé aux champs, aux popovers (`border.popover`) et aux rares séparateurs de sections. Jamais de bordure autour de chaque ligne ou carte.
- **Séparation sidebar / contenu** : par le changement de ton (`#ECEAE4` → `#FFFFFF` en clair ; `#12151A` → `#0C0E12` en sombre), sans trait vertical.
- **Profondeur maîtrisée** : la zone web est plate. Les ombres n'apparaissent que pour les éléments qui flottent au-dessus (menus, popovers, dialogues, onglet actif en clair).
- **Pas de transparence** sur les surfaces principales. Les popovers sont opaques pour rester lisibles au-dessus de n'importe quelle page.

### A.6 Principes d'animation

| Token | Durée | Usage |
|---|---|---|
| `motion.micro` | 100 ms | Changement de couleur, survol, icône |
| `motion.state` | 140 ms | Sélection d'onglet, appui bouton |
| `motion.overlay` | 180 ms | Ouverture/fermeture de menu, popover |
| `motion.panel` | 220 ms | Réduction/agrandissement de la sidebar |

- Courbe standard : `cubic-bezier(0.2, 0, 0, 1)`. Entrée : `cubic-bezier(0, 0, 0.2, 1)`. Sortie : `cubic-bezier(0.4, 0, 1, 1)`.
- Les animations ne dépassent jamais 240 ms. Pas de rebond, pas de parallaxe, pas d'animation décorative en boucle.
- Propriétés animées : opacité, translation de 4 px maximum, couleur, largeur de la sidebar. Jamais le contenu web.
- Les menus apparaissent en fondu + 4 px vers le haut. La sidebar glisse et le contenu web se redimensionne en même temps (pas de décalage).
- La barre de chargement n'apparaît qu'après **150 ms** de chargement pour éviter un clignotement sur les pages rapides.
- Respect de « Afficher les animations » dans Windows (`SPI_GETCLIENTAREAANIMATION`) : si désactivé, les animations deviennent des fondus de 80 ms ou des changements instantanés.
- En vol plané (« Glide », ADR-027), rien ne bouge et le fond est opaque.
- L'anneau et la ligne de chargement sont animés par Windows, sans redessiner la coque (ADR-027).
- Objectif : 60 images par seconde pendant le redimensionnement et les animations de la sidebar ; aucune animation pendant le chargement d'une page.

---

## B. Architecture de l'interface

### B.1 Organisation générale de la fenêtre

Fenêtre par défaut : **1360 × 860 px**, minimum **980 × 640 px**. La taille et la position sont mémorisées.

```
┌───────────────────────────────┬────────────────────────────────────────────────────────────────┐
│ En-tête sidebar (48 px)       │ Barre de navigation (48 px)                          contrôles │
│ Espace de travail  [réduire]  │ [<] [>] [R]   [ cadenas | adresse | * ]   [menu]   ─  □  ×   │
├───────────────────────────────┼────────────────────────────────────────────────────────────────┤
│ Sidebar (264 px, extensible)  │ Zone de contenu (CEF)                                          │
│                               │                                                                │
│  Favoris                      │  - onglet actif : page web ou page interne AERO                │
│  Onglets                      │  - surface rectangulaire, sans marge ni bordure AERO           │
│  Nouvel onglet                │  - popovers et menus s'affichent au-dessus dans des fenêtres   │
│  ───────────────────────────  │    flottantes dédiées                                          │
│  Historique                   │                                                                │
│  Téléchargements              │                                                                │
│  Paramètres                   │                                                                │
└───────────────────────────────┴────────────────────────────────────────────────────────────────┘
```

- **Pas de barre d'onglets horizontale.** La sidebar porte toute la navigation.
- **En-tête unifié de 48 px** : l'en-tête de la sidebar et la barre de navigation sont alignés sur la même hauteur. Cela crée une ligne de repos visuelle en haut de la fenêtre.
- **Barre de titre personnalisée** : la zone vide de la barre sert de zone de glissement ; double-clic = agrandir/restaurer. Les boutons réduire, agrandir et fermer sont dessinés par AERO en haut à droite (46 × 32 px chacun), avec les états survol et pressé. Le bouton Fermer passe au rouge `danger` au survol.
- **Snap Layouts de Windows 11** : le survol du bouton Agrandir doit proposer les dispositions de fenêtres. Cela impose de traiter correctement `WM_NCHITTEST` (`HTMAXBUTTON`) et les messages non-client. À valider par un prototype (voir section E).
- **Zone de contenu** : elle commence à `x = largeur sidebar`, `y = 48 px` et occupe tout le reste. Le navigateur CEF y est un enfant natif. Aucun élément AERO n'est dessiné par-dessus en permanence.
- **Couches** :
  1. Coque native (sidebar, barre de navigation) ;
  2. Surface web CEF (onglet actif) ;
  3. Surfaces flottantes (menus, popovers, dialogues), dans des fenêtres de niveau supérieur possédées par la fenêtre principale, pour passer au-dessus de la surface CEF.

### B.2 Structure détaillée de la sidebar

Largeur développée : **264 px** (redimensionnable de 240 à 320 px par une poignée de 4 px sur le bord droit ; double-clic = 264 px). Largeur réduite : **64 px**. Masquée : **0 px**.

De haut en bas :

1. **En-tête (48 px)** : bouton espace de travail (pastille de couleur, nom « Personnel », chevron Lucide `chevron-down`, 32 px de haut) et bouton réduire/agrandir (32 × 32 px, icône Lucide `panel-left-close`). En mode réduit, seule la pastille reste.
2. **Favoris** : titre de section discret (« FAVORIS », 11 px, capitales) avec bouton « Tout afficher » à droite, puis grille de 4 colonnes. Chaque raccourci : tuile de 36 px avec favicon, libellé 11 px sur une ligne. Maximum 8 visibles dans la sidebar (2 rangées). Un clic sur un raccourci navigue dans l'onglet actif ; « Tout afficher » (ou un clic sur le titre) ouvre la page complète des favoris. En mode réduit, la section est masquée (accessible par le menu et la page Favoris).
3. **Onglets** : titre de section « ONGLETS » avec compteur discret et bouton d'ajout (icône Lucide `plus`, 28 × 28 px). La liste défile verticalement avec une barre de défilement fine, visible seulement au défilement.
   - Onglets épinglés en tête (rangée de 32 px, favicon + titre court, repère `pin` 16 px, sans bouton fermer visible).
   - Groupes d'onglets éventuels : en-tête repliable (chevron `chevron-down`/`chevron-up` + pastille de couleur + nom), mémorisé par espace de travail.
   - Onglet standard : 34 px de haut, rayon 8 px, marge intérieure 8 px, favicon 18 px, titre 13 px, bouton fermer 24 px (icône Lucide `x` 16 px) révélé au survol ou sur l'onglet actif.
   - **Onglet actif** : surface `surface.selected`, fin liseré vertical de 3 px à gauche (courbé avec le rayon ; token `accent` en clair, `accent.text` en sombre), ombre `shadow.tab` en clair. L'icône et le texte passent en texte principal.
   - **Onglet inactif** : surface transparente, texte secondaire ; au survol, `surface.hover` et bouton fermer.
   - **En chargement** : le favicon laisse place à l'icône Lucide `loader-circle` (16 px, couleur `accent` en clair ou `accent.text` en sombre, rotation 800 ms par tour) ; le titre reste celui de la page ou « Chargement… ».
   - **Erreur** : icône Lucide `circle-alert` (16 px) discrète à la place du favicon, sans couleur agressive.
   - **Audio** : icône Lucide `volume-2` (16 px) à droite du titre (état futur, prévu dans la mise en page).
4. **Bouton Nouvel onglet** : rangée dédiée sous la liste (icône Lucide `plus` + « Nouvel onglet », 34 px, style fantôme). Raccourci `Ctrl+T`. En mode réduit : bouton `plus` de 40 × 40 px.
5. **Outils en bas** : trois rangées de 34 px (`Historique`, `Téléchargements`, `Paramètres`) avec icônes Lucide `history`, `download`, `settings` (20 px) et libellé 13 px ; au survol, surface `surface.hover`. Séparées du reste par un espace, pas par un trait. En mode réduit : trois boutons d'icône de 40 × 40 px centrés, avec infobulle.

Comportement de la sidebar :

- **États** : développée (264 px), réduite (64 px, rail d'icônes), masquée (0 px).
- **Cycle** : le bouton d'en-tête ou `Ctrl+Shift+S` cycle développée → réduite → masquée → développée. Le dernier état est mémorisé par fenêtre.
- **Mode masqué** : un bouton panneau (icône Lucide `panel-left`) reste visible à gauche de la barre de navigation pour rouvrir la sidebar. Pas de zone de survol cachée sur le bord de la page (risque de déclenchements accidentels au-dessus du web).
- **Mode réduit** : seuls les favicons des onglets sont affichés (36 × 36 px, centrés), l'onglet actif garde sa pastille et son liseré d'accent. Une infobulle au survol donne le titre complet ; le bouton `x` n'apparaît qu'au survol de l'onglet actif, et le clic milieu ferme n'importe quel onglet. L'en-tête affiche la pastille d'espace de travail et l'icône `panel-left-open` ; les favoris sont masqués.
- **Défilement des onglets** : la liste des onglets défile indépendamment des outils du bas (qui restent fixes).
- **Espaces de travail** : chaque espace a un nom, une couleur (6 choix : bleu, sauge, ambre, corail, prune, ardoise ; tokens `workspace.*` en A.2) et un ensemble d'onglets et de favoris. Le sélecteur en haut ouvre un popover (liste, création, gestion). Changer d'espace remplace la liste d'onglets et de favoris affichée.

### B.3 Organisation de la zone de navigation

Barre de navigation (48 px de haut, fond `surface.chrome`) de gauche à droite :

1. Si sidebar masquée : bouton panneau 30 × 30 px (icône Lucide `panel-left`).
2. **Précédent, Suivant, Actualiser/Arrêter** : boutons d'icône 30 × 30 px (Lucide `arrow-left`, `arrow-right`, `rotate-cw`, `x`), espacement 2 px, rayon 8 px. Désactivés : opacité 35 %, sans survol. Actualiser devient Arrêter pendant un chargement (fondu croisé de 100 ms).
3. **Barre d'adresse** : hauteur 34 px, rayon 10 px, fond `surface.sunken`, largeur extensible (min 280 px), marge 8 px de chaque côté.
   - Au repos : icône de sécurité à gauche (Lucide `lock`, `lock-open`, `shield-alert`, `shield` ou `file-text`), URL sans `https://` ni `www.` si le domaine est clair, texte tronqué proprement, étoile Favori (Lucide `star`) à droite.
   - Au focus : anneau de focus 2 px, texte complet sélectionné, fond `surface.content`/`surface.raised`, ombre discrète. Un panneau de suggestions s'ouvre sous la barre (rayon 14 px, ombre `shadow.popover`, largeur alignée sur la barre, 8 px d'écart).
   - Contenu des suggestions : « Ouvrir » pour une URL valide, recherche web, onglets ouverts, favoris, historique récent. Chaque ligne : icône Lucide ou favicon, titre, domaine secondaire ; navigation clavier avec les flèches haut/bas, `Entrée`, `Échap`.
4. **Actions à droite** (avant les contrôles de fenêtre) : bouton Menu AERO (30 × 30 px, icône Lucide `ellipsis`, ouvre le menu principal), puis un espace de 8 px et les contrôles de fenêtre (138 px réservés, icônes Lucide `minus`, `square`, `copy`, `x`).
5. **Indicateur de chargement** : ligne fine de 2 px en bas de la barre de navigation, uniquement après 150 ms ; animation indéterminée, disparition en fondu 140 ms. Le favicon de l'onglet actif montre aussi son icône `loader-circle`.

Panneau de suggestions et popovers : jamais dessinés dans la surface CEF ; ce sont des fenêtres flottantes natives au-dessus de la zone web.

---

## Composants détaillés

Pour chaque composant : apparence, comportement, états. Les tokens renvoient à la section A.

### 1. Fenêtre principale

- **Apparence** : coque personnalisée, fond `surface.chrome`, sidebar `surface.sidebar`, contenu web plat. Angles de fenêtre Windows 11 arrondis gérés par DWM (coins 8 px) ; le contenu web reste rectangulaire à l'intérieur.
- **Comportement** : déplacement par la zone vide de l'en-tête, double-clic pour agrandir, aimantation Windows, `Alt+Espace` pour le menu système, ombre DWM native. Taille et position mémorisées.
- **États** : normale, agrandie, réduite (icône barre des tâches), inactive (boutons de fenêtre et accent atténués), thème clair/sombre/système.

### 2. Sidebar

- **Apparence** : voir B.2. Surface pleine hauteur, sans bordure droite, texte et icônes alignés sur une grille de 10 px de marge intérieure.
- **Comportement** : cycle d'états, redimensionnement (240–320 px), défilement de la liste d'onglets, persistance de l'état et de la largeur.
- **États** : développée, réduite, masquée ; survol d'une ligne ; focus clavier ; défilement ; espace de travail actif.

### 3. Liste des onglets

- **Apparence** : lignes de 34 px (épinglés 32 px), séparées par l'espace, sans séparateur. Pastille de couleur de groupe/favori discrète.
- **Comportement** : clic = activer ; clic milieu = fermer ; bouton fermer au survol ; glisser-déposer pour réordonner (ligne d'insertion de 2 px en accent) ; épingler ; menu contextuel. Fermer l'onglet actif active le voisin de droite, sinon celui de gauche ; fermer le dernier onglet ouvre la page de nouvel onglet.
- **États** : actif, inactif, survolé, épinglé, en chargement, en erreur, audio, titre tronqué (infobulle), glissé (opacité 70 %, image fantôme légère), zone de dépôt.

### 4. Onglet actif, inactif et en chargement

- **Actif** : fond `surface.selected`, liseré de 3 px à gauche (token `accent` en clair, `accent.text` en sombre), texte principal, ombre `shadow.tab` (clair).
- **Inactif** : fond transparent, texte secondaire ; survol → `surface.hover`, texte principal.
- **Chargement** : anneau accent autour de l'emplacement du favicon ; si le chargement dure, le titre existant reste affiché (pas de remplacement brutal). Si la page échoue, l'icône d'erreur remplace l'anneau.
- **Focus clavier** : anneau de focus 2 px autour de la ligne (pas seulement la couleur de fond).

### 5. Bouton Nouvel onglet

- **Apparence** : rangée fantôme `+ Nouvel onglet` (34 px) sous la liste ; en mode réduit, bouton `+` 40 × 40 px. Fond transparent, texte secondaire ; survol `surface.hover`, texte principal.
- **Comportement** : clic ou `Ctrl+T` ouvre un nouvel onglet sur la page de nouvel onglet, dans l'espace courant, et place le focus dans la barre d'adresse si l'utilisateur commence à taper. Un clic milieu sur `+` n'a pas d'effet.
- **États** : repos, survol, pressé, focus clavier, désactivé (jamais, sauf fermeture en cours).

### 6. Barre d'adresse

- **Apparence** : voir B.3. 34 px, `surface.sunken`, rayon 10 px, texte 13 px medium.
- **Comportement** :
  - Affiche l'URL nettoyée au repos (sans schéma `https://`, sans `www.` si le domaine reste lisible) ; au focus, affiche l'URL complète et sélectionne tout.
  - Saisie : normalisation via `navigation::normalize_user_input` (URL, hôte local, recherche Google). Le panneau de suggestions se met à jour sans clignoter.
  - `Échap` restaure l'URL courante et rend le focus à la page. `Entrée` navigue dans l'onglet actif.
  - Clic droit : couper, copier, coller, coller et aller, tout sélectionner (icônes Lucide `scissors`, `copy`, `clipboard`, `clipboard-paste`, `text-select`).
  - Étoile (Lucide `star`, 16 px) : ajoute/retire des favoris ; active, elle utilise le tracé officiel avec `fill="currentColor"` et une petite animation de 140 ms.
- **États** : repos, survol, focus, saisie, chargement (non bloquant), URL vide, erreur de schéma (message discret dans le panneau), favori ajouté.

### 7. Boutons Précédent, Suivant et Actualiser

- **Apparence** : icônes Lucide 18 px (`arrow-left`, `arrow-right`, `rotate-cw`, `x`), boutons 30 × 30 px, rayon 8 px, centrés verticalement. Précédent/Suivant désactivés à 35 % d'opacité. Actualiser devient Arrêter (`x`) pendant le chargement.
- **Comportement** : clic = action ; infobulle avec raccourci (`Alt+←`, `Alt+→`, `F5`). Appui long sur Précédent/Suivant : historique rapide (option future, non requise en première version).
- **États** : repos, survol, pressé, focus, désactivé, chargement (Actualiser → Arrêter).

### 8. Indicateurs de sécurité et informations du site

- **Apparence** : à gauche de la barre d'adresse, icône Lucide 16 px cliquable :
  - HTTPS valide : `lock`, couleur `text.secondary` (pas de vert criard).
  - HTTP non sécurisé : `lock-open` ou `shield-alert`, couleur `semantic.warning` + libellé « Non sécurisé » dans le popover.
  - Page interne AERO (`aero://`) : `shield`, couleur `text.secondary`.
  - Fichier local (`file:`) : `file-text`.
  - Certificat invalide / erreur : `shield-alert` ou `triangle-alert`, couleur `semantic.warning` ou `danger`.
- **Popover « Informations du site »** (ancré sous l'icône, largeur 320 px) :
  - En-tête : icône de statut (`lock`, `lock-open`, `shield-alert` ou `shield`) + « Connexion sécurisée » (ou « Connexion non sécurisée ») + domaine en 15 px.
  - Ligne secondaire : « Certificat valide · HTTPS » ou explication simple en cas de problème.
  - Actions (icônes Lucide 16 px et chevron `chevron-right`) : « Cookies et données du site » (`cookie`), « Autorisations du site » (`shield-check`), « Paramètres du site » (`sliders-horizontal`) ; elles ouvrent les pages internes correspondantes ou des sous-panneaux.
- **États** : sécurisé, non sécurisé, interne, fichier, mixte (contenu non sécurisé sur page HTTPS), certificat invalide.

### 9. Menu principal AERO

- **Apparence** : bouton 30 × 30 px dans la barre de navigation (icône Lucide `ellipsis`) ; popover de 260 px, rayon 14 px, fond `surface.raised`, ombre `shadow.popover`. Lignes de 34 px avec icône Lucide 18 px, libellé 13 px et raccourci en métadonnée à droite. Séparateurs fins (1 px, `border.subtle`) en nombre limité.
- **Contenu** (icônes en A.4.2) : Nouvel onglet (`plus`, `Ctrl+T`), Nouvel espace de travail (`layers`), séparateur, Favoris (`star`, `Ctrl+Shift+O`), Historique (`history`, `Ctrl+H`), Téléchargements (`download`, `Ctrl+J`), Paramètres (`settings`, `Ctrl+,`), séparateur, Apparence (`palette` ; segmenté `monitor` Système / `sun` Clair / `moon` Sombre), séparateur, À propos d'AERO (`info`), Quitter (`power`, `Alt+F4`).
- **Comportement** : clic sur le bouton Menu AERO ; navigation clavier avec les flèches haut/bas, `Entrée`, `Échap`, fermeture par clic extérieur. Aucun raccourci global dédié en première version (recommandation) ; le bouton reste accessible par `F6`/`Tab`. Un seul popover ouvert à la fois.
- **États** : fermé, ouvert, élément survolé, focus clavier, thème actif coché.

### 10. Favoris

- **Dans la sidebar** : grille de 4 colonnes (tuiles 36 px + libellé). Clic = navigation dans l'onglet actif ; clic milieu = nouvel onglet ; bouton « Tout afficher » = page `aero://favorites` ; glisser-déposer pour réordonner. **Livré (ADR-026)** : jusqu'à 12 tuiles sans libellé ; clic droit pour tout gérer ; un onglet lâché sur la grille y entre à l'endroit visé.
- **Page interne `aero://favorites`** : titre « Favoris », champ de recherche (icône `search`), grille de cartes regroupée par dossier (`folder`, `folder-open`, `folder-plus` ; un seul groupe à la racine par défaut ; favicon 24 px, titre 14 px, domaine 12 px). Actions au survol : ouvrir, modifier (`pencil`), supprimer (`trash-2`) ; bouton « Ajouter un favori » (`plus`). **Livré (ADR-026)** : une ligne par favori, boutons toujours visibles (monter, descendre, renommer, changer l'adresse, retirer), sans dossiers.
- **États** : vide (« Vos pages préférées apparaîtront ici » + bouton d'ajout), recherche sans résultat, édition du titre/URL, favori ajouté depuis l'étoile.

### 11. Historique

- **Page interne `aero://history`** : titre « Historique », champ de recherche (`search`), bouton « Effacer l'historique » discret avec icône `trash-2` (rouge au survol), liste groupée par jour (Aujourd'hui, Hier, date). Chaque ligne : heure 11,5 px, favicon 18 px, titre 14 px, domaine 12 px, bouton supprimer (`trash-2`) au survol. Regroupement des visites successives sur la même page (option).
- **États** : vide, recherche, chargement, confirmation avant effacement (dialogue), jour sans résultat masqué.

### 12. Téléchargements

- **Page interne `aero://downloads`** : titre « Téléchargements », liste groupée par jour. Ligne : icône Lucide de type de fichier 24 px (`file`, `file-text`, `file-image`, `file-video`, `file-audio`, `file-archive`, `file-code`), nom 14 px (ellipsis), taille et état 12 px, barre de progression fine (3 px, accent) pendant le téléchargement. Actions : ouvrir, ouvrir le dossier (`folder-open`), mettre en pause/reprendre (`pause`/`play`), annuler (`x`), réessayer (`rotate-cw`).
- **États** : en cours, en pause, terminé, échoué (message + Réessayer), annulé, vide (« Aucun téléchargement »).

### 13. Paramètres

- **Page interne `aero://settings`** : navigation latérale interne (180 px) ou sections empilées sur fenêtre étroite. Chaque section porte son icône Lucide (A.4.2 : `palette`, `compass`, `shield-check`, `download`, `languages`, `info`). Sections :
  - **Apparence** : thème (Système / Clair / Sombre) en cartes segmentées avec aperçu ; « Réduire les animations » (suit le système par défaut) ; densité (Standard / Compact — option).
  - **Navigation** : page de démarrage (Nouvel onglet / page précise), comportement de la barre d'adresse (recherche), restauration des onglets (option future).
  - **Confidentialité et sécurité** : autorisations, cookies, protection contre le pistage (libellés simples, sans jargon).
  - **Téléchargements** : dossier de destination, demander où enregistrer.
  - **Langue** : français par défaut, langue de l'interface.
  - **À propos** : version AERO, version CEF/Chromium, architecture, lien vers les journaux.
- **Apparence** : champs et cartes au rayon 12 px, contrôles segmentés en pilule, enregistrement immédiat (pas de bouton « Enregistrer » global).
- **États** : contrôle modifié (feedback bref), focus clavier, option désactivée avec explication.

### 14. Page de nouvel onglet

Panorama (ADR-046), page interne `aero://newtab`.

- **Principe** : un paysage bien plus large que la fenêtre, du bord de mer aux hauts plateaux. Les favoris, les sites souvent ouverts et chaque dossier y ont leur endroit ; la caméra voyage de l'un à l'autre. L'heure et le nom du lieu sont le seul titre de la page.
- **Champ de recherche** : 56 px de haut, rayon 18 px, à droite de l'heure, ou dessous quand il lui resterait moins de 480 px. Ce n'est qu'un lien : la vraie barre s'ouvre par-dessus, à la même place (`pages::home::field`, même calcul dans `home.js`). À droite, les destinations : AERO, le moteur choisi, Google IA et ChatGPT ; celle par défaut est soulevée, et reste seule dans un champ étroit. Les deux dernières sont aussi à droite de la ligne d'état d'une réponse (« Continuer sur »), en pastilles discrètes, dès la recherche. Quand c'est AERO, le champ porte la même lumière que la barre (`theme::GLOW`).
- **Lieux** : le nom de celui où l'on est, en grand, les voisins de part et d'autre, plus petits. Un clic, les flèches, la molette ou un glisser y mènent.
- **Sites** : logo et nom du site, jamais le titre d'une page ; 24 au plus par lieu, sur deux rangées ; « +N » montre ceux qui ne tiennent pas.
- **Encre** : blanche ou sombre selon l'image, lue sous chaque texte ; un voile, le plus léger possible, garantit un contraste d'au moins 4,5.
- **Barre du haut** : elle prolonge le ciel de la page, avec la même encre, et change avec lui.
- **Mouvement** : nuages, eau et lumière avancent lentement ; une bourrasque suit les frappes dans la barre ; la caméra plonge vers le site ouvert. Rien ne bouge en Glide, ni si Windows demande moins d'animations.
- **Personnaliser** : la caméra recule et montre tout le paysage. On y déplace, renomme, crée et retire un dossier, on range les sites d'un lieu à l'autre ; vent, couleur, apparence, lieu d'ouverture et sites souvent ouverts se règlent au même endroit.
- **États** : lieu vide (phrase d'aide), aucun site souvent ouvert (le lieu disparaît), sans carte graphique (dégradé du même ciel), dossier supprimé (« Rétablir … »), contraste élevé (page unie aux couleurs de Windows).
- **Jamais** : titre de page visitée, image, recherche passée, heure de visite.

### 15. États de chargement, erreur et absence de connexion

- **Chargement web** : la page précédente reste visible ; indicateur fin après 150 ms ; bouton Actualiser devient Arrêter. L'onglet actif affiche `loader-circle` (16 px, rotation 800 ms/tour). Pas de voile blanc ni de spinner plein écran.
- **Chargement d'une page interne** : pas de squelette si le rendu est immédiat ; sinon blocs neutres animés en fondu lent.
- **Erreur de page interne AERO** (frame principale uniquement) : page `aero://error` (paramètres : URL en échec, code) ; repli technique `data:` UTF-8 si le schéma n'est pas disponible. Centrée, icône Lucide `triangle-alert` ou `cloud-off` (32 px), titre « Cette page est inaccessible » (20 px), explication en une phrase, code technique en Cascadia Mono 12 px (`ERR_NAME_NOT_RESOLVED -105`), deux boutons : « Réessayer » (`rotate-cw`, accent) et « Retour à l'accueil » (`house`, fantôme). Le domaine/URL affiché est celui de la page en échec.
- **Absence de connexion** : même gabarit, variante « Vous êtes hors ligne », icône Lucide `cloud-off` (ou `wifi-off`), texte « Vérifiez votre connexion Wi-Fi ou Ethernet, puis réessayez. », bouton « Réessayer » (`rotate-cw`).
- **Erreur de certificat** : variante dédiée avec ton `warning` et icône `shield-alert`, explication simple et bouton « Informations avancées » qui ouvre l'avertissement CEF existant.
- **Erreurs d'iframe** : jamais de remplacement de la page principale ; comportement actuel conservé.

---

## C. Wireframes

> Les wireframes sont des schémas de structure en texte. Les couleurs sont indiquées par annotations ; les proportions sont respectées (sidebar 264 px, barre 48 px). Les symboles entre crochets sont de simples repères schématiques : les maquettes graphiques (C.6) et l'implémentation utilisent exclusivement les icônes Lucide listées en A.4.2.

### C.1 Fenêtre principale — thème clair, sidebar développée

```
┌───────────────────────────────┬────────────────────────────────────────────────────────────────┐
│  AERO   ● Personnel      [▤]  │  [<] [>] [R]   [ #  aero://newtab                * ]  [···]  ─ □ × │
│                               ├────────────────────────────────────────────────────────────────┤
│  FAVORIS                      │                                                                │
│  [◉]     [◉]     [◉]     [◉]  │                                                                │
│  GitHub  Rust    Docs    Mail │                                                                │
│                               │                                                                │
│  ONGLETS                  [+] │                                                                │
│  ┌───────────────────────────┐│                                                                │
│  │▌[●] AERO — Nouvel onglet ×││             ZONE DE CONTENU WEB (CEF)                          │
│  └───────────────────────────┘│             fond #FFFFFF, sans marge ni bordure AERO           │
│    [o] Documentation Rust     │                                                                │
│    [o] Rust Blog              │             (page web de l'onglet actif, ou page interne)      │
│    [o] GitHub — Aero          │                                                                │
│                               │                                                                │
│    [+] Nouvel onglet          │                                                                │
│                               │                                                                │
│                               │                                                                │
│  ───────────────────────────  │                                                                │
│  [◷] Historique               │                                                                │
│  [↓] Téléchargements          │                                                                │
│  [⚙] Paramètres               │                                                                │
└───────────────────────────────┴────────────────────────────────────────────────────────────────┘
  sidebar #ECEAE4, 264 px         barre #F8F7F3, 48 px ; onglet actif #FFFFFF + liseré #2E63E7
```

### C.2 Fenêtre principale — thème sombre

```
┌───────────────────────────────┬────────────────────────────────────────────────────────────────┐
│  AERO   ● Personnel      [▤]  │  [<] [>] [R]   [ #  aero://newtab                * ]  [···]  ─ □ × │
│                               ├────────────────────────────────────────────────────────────────┤
│  FAVORIS                      │                                                                │
│  [◉]     [◉]     [◉]     [◉]  │                                                                │
│  GitHub  Rust    Docs    Mail │                                                                │
│                               │                                                                │
│  ONGLETS                  [+] │                                                                │
│  ┌───────────────────────────┐│                                                                │
│  │▌[●] AERO — Nouvel onglet ×││             ZONE DE CONTENU WEB (CEF)                          │
│  └───────────────────────────┘│             fond #0C0E12 (le site garde ses propres couleurs)  │
│    [o] Documentation Rust     │                                                                │
│    [o] Rust Blog              │             teinte de page interne : #0C0E12                   │
│    [o] GitHub — Aero          │                                                                │
│                               │                                                                │
│    [+] Nouvel onglet          │                                                                │
│                               │                                                                │
│                               │                                                                │
│  ───────────────────────────  │                                                                │
│  [◷] Historique               │                                                                │
│  [↓] Téléchargements          │                                                                │
│  [⚙] Paramètres               │                                                                │
└───────────────────────────────┴────────────────────────────────────────────────────────────────┘
  sidebar #12151A   barre #15191F   onglet actif #252C39 + accent #8FB4FF   texte #ECEEF3 / #A7AEBB
  popovers #1C212A + ombre 0 12px 32px rgba(0,0,0,.48) + liseré haut 1 px rgba(255,255,255,.06)
```

### C.3 Sidebar développée, réduite et masquée

```
DÉVELOPPÉE (264 px)                    RÉDUITE (64 px)            MASQUÉE (0 px)
┌───────────────────────────┐          ┌──────┐                   ┌───────────────────────────────┐
│ AERO  ● Personnel    [▤]  │          │ [◆]  │ espace           │ [▤] [<] [>] [R]  [ adresse ]  │
│ FAVORIS                   │          │ [▤]  │ réduire          │                               │
│ [◉] [◉] [◉] [◉]           │          │      │                   │      contenu web pleine       │
│ GitHub Rust Docs Mail     │          │ [●]  │ onglet actif     │      largeur                  │
│ ONGLETS               [+] │          │ [o]  │                  │                               │
│ ▌[●] AERO — Nouvel onglet×│          │ [o]  │                  │                               │
│   [o] Documentation Rust  │          │ [+]  │ nouvel onglet    │                               │
│   [o] Rust Blog           │          │      │                  │                               │
│   [+] Nouvel onglet       │          │ [◷]  │ historique       │                               │
│ ───────────────────────── │          │ [↓]  │ téléchargements  │                               │
│ [◷] Historique            │          │ [⚙]  │ paramètres       │                               │
│ [↓] Téléchargements       │          └──────┘                   └───────────────────────────────┘
│ [⚙] Paramètres            │          favicons 36 px,            bouton [▤] dans la barre
└───────────────────────────┘          infobulles au survol        pour rouvrir la sidebar
```

### C.4 Page de nouvel onglet

```
┌───────────────────────────────┬────────────────────────────────────────────────────────────────┐
│  AERO   ● Personnel      [▤]  │  [<] [>] [R]   [ #  aero://newtab               * ]  [···]  ─ □ × │
│  ...sidebar...                │        (la barre prolonge le ciel de la page)                  │
│                               │  Dimanche 27 décembre                                          │
│                               │  ██ ██ · ██ ██       ┌──────────────────────────────────────┐  │
│                               │  ██ ██ · ██ ██       │ [⌕]  Rechercher…     AERO [Google] … │  │
│                               │                      └──────────────────────────────────────┘  │
│                               │                                                                │
│                               │     ~ ~ ~          ciel, soleil, montagnes, mer          ~ ~   │
│                               │                                                                │
│                               │                                                                │
│                               │                     Favoris              Souvent ouverts       │
│                               │         [◉]   [◉]   [◉]   [◉]   [◉]   [◉]                      │
│                               │        YouTube Gmail Figma Spotify …                           │
│                               │                                              [✎ Personnaliser] │
└───────────────────────────────┴────────────────────────────────────────────────────────────────┘
```

### C.5 Menus principaux

**Menu principal AERO** (popover ancré sous `[···]`, largeur 260 px) :

```
                         ┌──────────────────────────────┐
                         │  AERO                        │
                         │  ──────────────────────────  │
                         │  [+] Nouvel onglet    Ctrl+T │
                         │  [◆] Nouvel espace           │
                         │  [★] Favoris    Ctrl+Shift+O│
                         │  [◷] Historique        Ctrl+H│
                         │  [↓] Téléchargements   Ctrl+J│
                         │  [⚙] Paramètres         Ctrl+,│
                         │  ──────────────────────────  │
                         │  Apparence                   │
                         │  (Système) (Clair) (Sombre)  │
                         │  ──────────────────────────  │
                         │  À propos d'AERO             │
                         │  Quitter                Alt+F4│
                         └──────────────────────────────┘
```

**Menu contextuel d'onglet** (clic droit sur un onglet) :

```
┌──────────────────────────────────┐
│  [pin] Épingler l'onglet         │
│  [⧉]   Dupliquer l'onglet        │
│  [★]   Ajouter aux favoris       │
│  [◆]   Déplacer vers l'espace  > │
│  ──────────────────────────────  │
│  [×]   Fermer l'onglet     Ctrl+W│
│  [×]   Fermer les autres onglets │
│  [×]   Fermer les onglets à droite│
└──────────────────────────────────┘
```

**Popover Informations du site** (clic sur l'icône de sécurité de la barre d'adresse) :

```
┌────────────────────────────────────┐
│  [cadenas]  Connexion sécurisée    │
│  example.com                       │
│  Certificat valide · HTTPS         │
│  ────────────────────────────────  │
│  Cookies et données du site      > │
│  Autorisations du site           > │
│  Paramètres du site              > │
└────────────────────────────────────┘
```

**Sélecteur d'espaces de travail** (clic sur le nom de l'espace en haut de la sidebar) :

```
┌──────────────────────────────┐
│  ESPACES DE TRAVAIL          │
│  [●] Personnel          ✓    │
│  [●] Travail                 │
│  [●] Veille                  │
│  ──────────────────────────  │
│  [+] Nouvel espace           │
│  Gérer les espaces…          │
└──────────────────────────────┘
```

Les pastilles de couleur des espaces de travail utilisent les tokens `workspace.*` (A.2). Les icônes des menus sont celles de la nomenclature A.4.2.

### C.6 Maquettes graphiques haute définition

Huit maquettes rendues en PNG (2× : 3200 × 2080 px pour les fenêtres, 1800 × 2200 px pour les planches de sidebar) à partir de sources HTML/CSS statiques. Ces fichiers sont des **documents de maquettage** : ils ne font pas partie de l'application, n'utilisent aucun framework web et ne sont chargés par aucun composant AERO. Toutes les icônes d'interface affichées sont les SVG officiels **Lucide 1.94.0** (voir A.4) ; les favicons et les illustrations des pages web simulées sont du contenu de démonstration.

- Galerie : [`mockups/index.html`](mockups/index.html) · Sources : `mockups/*.html` et `mockups/aero.css` · Licence des icônes : [`mockups/LUCIDE_LICENSE.txt`](mockups/LUCIDE_LICENSE.txt).
- Les pages web (Morrow en clair, Lumen en sombre) sont des contenus fictifs destinés à montrer la séparation stricte entre la coque native et la surface CEF : elles gardent leurs propres polices, couleurs et mises en page.
- **Rendu et polices** : les PNG ont été produits sur macOS, où Segoe UI Variable n'est pas installée ; le rendu utilise la police système de substitution (SF Pro), très proche en proportions. Le prototype natif sous Windows comparera le rendu réel avec Segoe UI Variable et Cascadia Mono (voir E.2 et F.3).
- Les états de survol, de focus et de sélection sont représentés lorsqu'ils éclairent la conception : onglet survolé en 03, onglet actif en 04 avec infobulle, ligne sélectionnée en 06, élément survolé en 07 et 08.

#### 1. Fenêtre principale — thème clair

![Fenêtre principale AERO, thème clair](mockups/png/01-main-light.png)

#### 2. Fenêtre principale — thème sombre

![Fenêtre principale AERO, thème sombre](mockups/png/02-main-dark.png)

#### 3. Sidebar développée

![Sidebar développée, 264 px](mockups/png/03-sidebar-expanded.png)

#### 4. Sidebar réduite

![Sidebar réduite, 64 px](mockups/png/04-sidebar-reduced.png)

#### 5. Page de nouvel onglet

![Page de nouvel onglet aero://newtab](mockups/png/05-newtab.png)

Première version, remplacée par Panorama (ADR-046).

#### 6. Barre d'adresse avec suggestions ouvertes

![Barre d'adresse et panneau de suggestions](mockups/png/06-address-suggestions.png)

#### 7. Menu principal

![Menu principal AERO](mockups/png/07-main-menu.png)

#### 8. Menu contextuel d'onglet

![Menu contextuel d'onglet en thème sombre](mockups/png/08-tab-context-menu.png)

| # | Vue | Fichier PNG | Source HTML | Contenu à valider |
|---|---|---|---|---|
| 1 | Fenêtre principale, clair | [`01-main-light.png`](mockups/png/01-main-light.png) | `01-main-light.html` | Hiérarchie, tons papier, sidebar, barre, page web |
| 2 | Fenêtre principale, sombre | [`02-main-dark.png`](mockups/png/02-main-dark.png) | `02-main-dark.html` | Tons nuit, contraste, séparation coque/web |
| 3 | Sidebar développée | [`03-sidebar-expanded.png`](mockups/png/03-sidebar-expanded.png) | `03-sidebar-expanded.html` | Favoris, onglets, états, groupes, outils, cotes |
| 4 | Sidebar réduite | [`04-sidebar-reduced.png`](mockups/png/04-sidebar-reduced.png) | `04-sidebar-reduced.html` | Rail 64 px, onglet actif, chargement, infobulle |
| 5 | Page de nouvel onglet | [`05-newtab.png`](mockups/png/05-newtab.png) | `05-newtab.html` | Recherche, 8 favoris, 3 onglets récents |
| 6 | Suggestions | [`06-address-suggestions.png`](mockups/png/06-address-suggestions.png) | `06-address-suggestions.html` | Focus, panneau aligné, sections, clavier |
| 7 | Menu principal | [`07-main-menu.png`](mockups/png/07-main-menu.png) | `07-main-menu.html` | Actions, raccourcis, apparence segmentée |
| 8 | Menu contextuel d'onglet | [`08-tab-context-menu.png`](mockups/png/08-tab-context-menu.png) | `08-tab-context-menu.html` | Actions, icônes 16 px, popover sombre, sidebar développée |

---

## D. Interactions

### D.1 Comportement des onglets

- **Créer** : `Ctrl+T`, bouton `+ Nouvel onglet`, clic milieu sur un favori. Le nouvel onglet s'ouvre dans l'espace courant, devient actif, et la page de nouvel onglet charge.
- **Activer** : clic sur la ligne ; `Ctrl+Tab` / `Ctrl+Shift+Tab` pour l'onglet suivant/précédent ; `Ctrl+1` à `Ctrl+8` pour les onglets 1 à 8 de l'espace courant ; `Ctrl+9` pour le dernier.
- **Fermer** : bouton `×` au survol, clic milieu, `Ctrl+W`. Fermer l'onglet actif active l'onglet à droite, sinon à gauche. Fermer le dernier onglet ouvre la page de nouvel onglet (la fenêtre ne se ferme pas). `Ctrl+Shift+T` rouvre le dernier onglet fermé (URL, titre, position).
- **Réordonner** : glisser un onglet dans la liste ; ligne d'insertion accent de 2 px ; les onglets épinglés restent en tête et ne peuvent pas être déposés après les onglets normaux. En mode réduit, le réordonnancement est désactivé en première version (repasser en mode développé).
- **Épingler** : via le menu contextuel ; un onglet épinglé reste en tête, compact (32 px), sans `×` visible ; il se ferme par clic milieu ou `Ctrl+W`.
- **Groupes** : créer un groupe depuis le menu contextuel (nom + couleur), replier/déplier, glisser des onglets dans un groupe. Un groupe appartient à un espace de travail.
- **Changement d'onglet** : le contenu bascule instantanément ; seul l'état visuel de la ligne s'anime (140 ms). Pas de fondu du contenu web.
- **Chargement** : l'anneau du favicon tourne ; le titre se met à jour ; l'état « en erreur » remplace l'anneau.
- **Limite** : la liste reste fluide jusqu'à plusieurs centaines d'onglets (virtualisation du rendu si nécessaire).

### D.2 Gestion de la sidebar

- **Cycle** : bouton en-tête ou `Ctrl+Shift+S` : développée → réduite → masquée → développée. L'état est mémorisé par fenêtre ; la largeur développée aussi.
- **Redimensionnement** : poignée invisible de 4 px sur le bord droit de la sidebar ; curseur de redimensionnement horizontal ; largeur bornée à 240–320 px ; double-clic = 264 px. Pendant le glissement, le contenu web suit à 60 images par seconde ; pas de re-rendu inutile des onglets.
- **Sidebar masquée** : bouton panneau dans la barre de navigation ; aucun dévoilement automatique au survol du bord.
- **Mode réduit** : boutons d'icônes centrés (36–40 px) avec infobulles ; l'onglet actif garde sa pastille et son liseré, avec bouton `×` au survol ; les favoris et les libellés sont masqués ; le clic milieu ferme un onglet.
- **Clavier** : `F6` / `Maj+F6` cycle le focus entre sidebar, barre d'adresse et contenu web ; flèches pour parcourir les onglets quand la liste a le focus ; `Entrée` active.
- **Espaces de travail** : changer d'espace remplace la liste avec un fondu de contenu de 140 ms (pas de glissement) ; la page active de l'espace devient la page affichée.

### D.3 Navigation

- **Barre d'adresse** : `Ctrl+L` ou `Alt+D` place le focus et sélectionne l'URL. La saisie ouvre le panneau de suggestions. `Entrée` navigue ; `Alt+Entrée` ouvre dans un nouvel onglet ; `Échap` annule et rend le focus à la page.
- **Boutons** : Précédent, Suivant, Actualiser/Arrêter ; `Alt+←`, `Alt+→`, `F5` ou `Ctrl+R`, `Échap` pour arrêter, `Ctrl+Maj+R` pour actualiser sans cache (si exposé par CEF).
- **Liens** : clic = navigation dans l'onglet actif ; clic milieu ou `Ctrl+clic` = nouvel onglet en arrière-plan ; `Maj+clic` = nouvelle fenêtre (phase ultérieure) ; glisser un lien vers la sidebar = nouvel onglet.
- **Favoris** : `Ctrl+D` ajoute/retire le favori de l'onglet actif avec un retour visuel discret (étoile remplie, toast discret en bas à droite, 2 s) ; `Ctrl+Shift+O` ouvre la page `aero://favorites`.
- **Raccourcis réservés au navigateur** : interceptés avant la page web lorsqu'ils utilisent `Ctrl`/`Alt` et ne concernent pas l'édition de texte (ex. `Ctrl+C/V/X/A/Z` restent à la page). À valider avec CEF (`CefKeyboardHandler::on_pre_key_event`).
- **Menu contextuel de la page web** : par défaut celui de CEF (correct, mais visuellement Chromium). Option recommandée à terme : menu natif AERO via `on_before_context_menu` pour les liens, images, sélections et champs ; les commandes d'édition standard sont conservées. Décision à prendre après le prototype.

### D.4 Menus contextuels

- **Onglet** : Épingler, Dupliquer, Ajouter aux favoris, Déplacer vers l'espace, Fermer, Fermer les autres, Fermer les onglets à droite.
- **Favori** : Ouvrir dans un nouvel onglet, Copier l'adresse, Renommer, Changer l'adresse, Reculer, Avancer, Déplacer vers l'espace, Gérer les favoris, Retirer des favoris.
- **Barre d'adresse** : Couper, Copier, Coller, Coller et aller, Tout sélectionner.
- **Page web** : menu natif AERO (option) ou menu CEF par défaut : Ouvrir le lien dans un nouvel onglet, Copier l'adresse du lien, Copier l'image, Ouvrir l'image dans un nouvel onglet, Rechercher le texte sélectionné, Copier.
- **Sidebar vide (liste d'onglets)** : Nouvel onglet, Nouvel espace de travail, Gérer les favoris.
- **Présentation** : rayon 14 px (`radius.xl`), ombre `shadow.popover`, lignes 32 px, icônes 16 px, raccourcis à droite, séparateurs fins. Un seul menu ouvert ; fermeture au clic extérieur, `Échap`, ou perte de focus.

### D.5 Raccourcis clavier à envisager

| Raccourci | Action |
|---|---|
| `Ctrl+T` | Nouvel onglet |
| `Ctrl+W` | Fermer l'onglet actif |
| `Ctrl+Shift+T` | Rouvrir le dernier onglet fermé |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Onglet suivant / précédent |
| `Ctrl+1` … `Ctrl+8`, `Ctrl+9` | Onglet 1 à 8, dernier onglet |
| `Ctrl+L` / `Alt+D` | Focus barre d'adresse |
| `Alt+←` / `Alt+→` | Précédent / Suivant |
| `F5` / `Ctrl+R` | Actualiser |
| `Échap` | Arrêter le chargement (ou fermer le popover) |
| `Ctrl+D` | Ajouter/retirer des favoris |
| `Ctrl+H` | Historique |
| `Ctrl+J` | Téléchargements |
| `Ctrl+,` | Paramètres |
| `Ctrl+Shift+S` | Changer l'état de la sidebar |
| `Ctrl+Shift+G` | Passer de « Cruise » à « Glide » (ADR-027) |
| `F6` / `Shift+F6` | Focus suivant / précédent (sidebar, barre d'adresse, page) |
| `Ctrl+Shift+O` | Page Favoris |
| `Ctrl+K` | Palette de commandes (option future) |
| `Alt+F4` | Fermer la fenêtre |

Les raccourcis globaux sont enregistrés dans la barre de navigation ou via le gestionnaire de clavier CEF selon la zone qui a le focus. Le menu principal n'a pas de raccourci global dédié en première version (recommandation) ; `Alt+F` ou `Ctrl+Shift+M` restent des alternatives à valider.

### D.6 Animations et transitions

| Transition | Durée | Détail |
|---|---|---|
| Survol d'un bouton, d'une ligne | 100 ms | Changement de fond et de couleur |
| Sélection d'onglet | 140 ms | Fond, liseré d'accent, texte |
| Activation/désactivation de bouton | 100 ms | Opacité |
| Actualiser → Arrêter | 100 ms | Fondu croisé des icônes |
| Anneau de chargement | 800 ms / tour | Rotation linéaire, trait 1,5 px |
| Barre de chargement | 180 ms | Apparition après 150 ms |
| Ouverture popover | 180 ms | Fondu + 4 px de translation |
| Fermeture popover | 120 ms | Fondu + 4 px |
| Cycle sidebar | 220 ms | Largeur + contenu redimensionné |
| Bascule thème | 200 ms | Fondu croisé des surfaces de la coque ; pages internes via variables CSS |
| Ajout favori (étoile) | 140 ms | Échelle 1 → 1,15 → 1 |
| Toast (favori ajouté) | Entrée 180 ms / sortie 140 ms | Reste 2 s |

- Réduction des animations (préférence système) : durées ramenées à 0–80 ms, pas de translation, uniquement opacité ou changement instantané.
- Jamais d'animation sur le contenu web, ni sur le chargement des pages, ni en boucle décorative.

---

## E. Recommandations techniques

### E.1 Contraintes de départ

- Rust + Win32 (`windows-sys 0.61`) + CEF 158 (`cef 158.1.1+158.0.7`, CEF 158.0.7, `RuntimeStyle::ALLOY`) sur ARM64 et x64.
- Fenêtre native `HWND` existante (`src/window/win32.rs`), navigateur CEF enfant (`WindowInfo::set_as_child`), gestion de la fermeture et du DPI déjà en place.
- Aucune dépendance ne peut être ajoutée maintenant. Les options ci-dessous décrivent ce qui devra être décidé avant l'implémentation ; toute dépendance future (crate `windows`, crate de rendu SVG, etc.) fera l'objet d'une décision séparée et mesurée.
- Les API citées dans ce chapitre ont été vérifiées dans la documentation et les sources de `cef 158.1.1+158.0.7` (couche safe `cef::*`, `cef::wrapper`, `cef::sys`) et de `lucide-static@1.94.0`. Les points non vérifiés sont explicitement marqués « à confirmer au prototype ».

### E.2 Options pour dessiner l'interface

| Option | Description | Avantages | Inconvénients | Risques | Verdict |
|---|---|---|---|---|---|
| **1. Coque native Direct2D + DirectWrite, contenu CEF, pages internes HTML** | Sidebar et barre dessinées en natif (GPU, texte net), surface web CEF à côté, pages internes en HTML servi par CEF | Contrôle total de l'identité, pas d'apparence Chromium, aucune dépendance à un framework web, texte net HiDPI (DirectWrite), surface web isolée ; fluidité et temps de démarrage **à mesurer** (aucun gain supposé avant prototype) | Beaucoup de code de rendu et d'événements à écrire (hit-testing, focus, accessibilité, IME) ; COM Direct2D à manipuler avec soin ; maintenance plus coûteuse | Moyen à élevé : maîtrise de Direct2D, accessibilité (UIA), routage clavier/souris | **Recommandé** |
| 2. Coque native GDI/GDI+ | Dessin GDI double-buffer avec `windows-sys` déjà présent | Aucun nouveau composant, prototypage rapide | Peu d'anticrénelage, pas d'ombres douces ni de flous, animations limitées, rendu moins premium, scintillement si mal fait | Faible techniquement, mais qualité visuelle insuffisante | Prototype de secours uniquement |
| 3. WinUI 3 / XAML Islands | Contrôles Windows modernes en XAML hébergés dans la fenêtre | Contrôles riches, accessibilité native | Nouveau cadre lourd (Windows App SDK), packaging/MSIX, intégration avec CEF enfant et fenêtre existante complexe, apparence très « Windows » difficile à personnaliser finement | Élevé (dépendances, build ARM64/x64, cycle de vie) | Non recommandé à ce stade |
| 4. Interface 100 % web dans un second CEF | Toute la coque (sidebar + barre) est une page HTML/CSS rendue par un navigateur CEF séparé | Richesse CSS, itération rapide, tokens partagés avec les pages internes | Deux navigateurs CEF, mémoire et démarrage en hausse, routage clavier/souris/focus entre deux HWND, popovers au-dessus de la surface web, accessibilité et sécurité plus complexes | Élevé (complexité, performance, focus, fiabilité) | Alternative possible, non retenue par défaut |
| 5. CEF Views (`CefWindow`, `CefView`, `CefBrowserView`) | Cadre de widgets fourni par CEF | Intégré à CEF, moins de Win32 à écrire | API limitée pour un design sur mesure, apparence proche de Chromium, gestion des vues personnalisées coûteuse, remplace la fenêtre Win32 actuelle | Moyen à élevé | Non recommandé |
| 6. Cadre tiers (egui, Slint, winit…) | Bibliothèque de rendu/UI en Rust | Widgets prêts, prototypage rapide | Dépendance nouvelle, intégration HWND/CEF et IME/accessibilité à vérifier, rendu souvent peu natif | Moyen | Non recommandé pour l'identité recherchée |

#### E.2.1 Difficultés de développement et de maintenance de Direct2D/DirectWrite

L'option 1 reste la recommandation privilégiée (contrôle de l'identité, pas de cadre web, surface CEF isolée), mais elle concentre la complexité sur la coque native. Les difficultés à budgéter sont :

- **API COM et code `unsafe`** : factories, cibles de rendu, formats de texte, brosses et géométries sont des objets COM à libérer explicitement. Avec `windows-sys`, les appels passent par des tables de fonctions virtuelles écrites à la main ; avec la crate `windows`, les interfaces sont typées mais une dépendance de compilation est ajoutée. Les erreurs `HRESULT` doivent être traitées, pas ignorées.
- **Cycle de vie des ressources graphiques** : création et recréation de la cible de rendu, perte de périphérique (`D2DERR_RECREATE_TARGET`), redimensionnement, changement de DPI (`WM_DPICHANGED`), invalidation et repeinture partielle. Une mauvaise coordination avec le HWND CEF enfant provoque scintillement ou décalage pendant le redimensionnement.
- **Texte et édition** : DirectWrite gère la mise en forme, mais la troncature (dont la troncature par le milieu d'une URL), le placement du curseur, la sélection, le copier/coller, l'IME et les touches d'édition de la barre d'adresse sont à écrire. Les métriques doivent être vérifiées avec Segoe UI Variable, Cascadia Mono et les polices de repli.
- **Composants sans boîte à outils** : boutons, listes virtualisées, défilement, survol, appui, focus clavier, navigation par tabulation, infobulles, glisser-déposer, menus : tout est dessiné et hit-testé par AERO. Chaque composant ajoute du code d'état et de test.
- **Popovers séparés** : menus et suggestions sont des fenêtres de niveau supérieur possédées ; il faut gérer leur position (logique et multi-écran), leur taille, le clic extérieur, le focus, les ombres DWM et les arrondis.
- **Icônes Lucide** : conversion des SVG officiels en géométries Direct2D, mise en cache par taille et DPI, rendu des traits arrondis et de l'étoile remplie (A.4.3).
- **Accessibilité** : Direct2D ne fournit ni rôles ni noms. UI Automation, focus visible et ordre de tabulation sont à implémenter et à tester séparément (socle minimal dès l'étape 1, périmètre complet en étape 5).
- **Maintenance et régression** : surface de code et de tests plus large qu'avec des contrôles natifs ; risque de régressions visuelles diffuses. Parades : couche de rendu isolée, composants déclaratifs pilotés par l'état, captures dorées clair/sombre à plusieurs DPI, tests ciblés sur les métriques et le routage d'entrées, revue visuelle à chaque étape.
- **Repli documenté** : si le prototype n'atteint pas ses critères (stabilité, DPI, fluidité mesurée, coût de maintenance), le repli est GDI/GDI+ pour la coque (option 2) et/ou la barre de titre native Windows (E.6). Le repli ne remet pas en cause la palette, les tokens ni la structure de l'interface.

#### E.2.2 Pas de performances supposées : prototype comparatif `windows-sys` / `windows`

Le choix entre `windows-sys` brut et la crate `windows` est figé après un prototype comparatif en **étape 0**, pas avant. Aucune performance (60 images/s, démarrage, mémoire) n'est considérée comme acquise avant mesure.

| Élément du prototype | Contenu | Mesure |
|---|---|---|
| Périmètre identique | Même HWND enfant, même scène : surfaces, texte DirectWrite, 6 icônes Lucide, animation de sidebar et liste virtuelle | Code écrit, lignes `unsafe`, temps de build, taille binaire |
| Fluidité | Défilement de liste et animation de largeur pendant 10 s ; redimensionnement continu | Temps d'image p95/p99, images perdues, usage CPU/GPU (ETW / Windows Performance Recorder) |
| Démarrage | Ouverture de la fenêtre et premier rendu de la coque | Temps jusqu'à la première image, comparé entre les deux approches |
| DPI | 100, 125, 150 et 200 % ; déplacement entre deux écrans | Netteté du texte et des icônes, absence de re-rendu inutile |
| Robustesse | Redimensionnements rapides, changement de thème, perte de périphérique simulée | Absence de scintillement, de fuite ou de plantage |

- **Critères de décision** : d'abord la stabilité et la fidélité visuelle au rendu de référence (maquettes C.6), ensuite la fluidité mesurée sur la machine de référence ARM64 (et x64), puis le coût de maintenance et le temps de build. L'objectif indicatif de 60 images/s (temps d'image ≤ 16,7 ms au 95e centile) est une **cible à vérifier**, pas un résultat annoncé.
- **Recommandation actuelle** : conserver `windows-sys` pour les appels Win32 simples et ne retenir la crate `windows` pour le rendu que si le prototype démontre un gain net de sûreté ou de délai sans dégrader les mesures. Aucune dépendance n'est ajoutée dans cette phase de conception.

### E.3 Architecture cible proposée pour l'interface

```
AERO.exe / AERO.dll (processus navigateur principal)
├── Coque native (thread UI)
│   ├── Fenêtre principale HWND (déplacement, aimantation, DPI, thème DWM)
│   ├── Sidebar HWND enfant (dessin Direct2D/DirectWrite, liste d'onglets virtualisée)
│   ├── Barre de navigation HWND enfant (boutons, barre d'adresse, sécurité, menu)
│   ├── Popovers / menus : fenêtres flottantes possédées, au-dessus de CEF
│   └── Contrôleurs Rust : onglets, espaces, favoris, historique, téléchargements, thème
├── Surface web CEF (HWND enfant, RuntimeStyle::ALLOY)
│   ├── Onglets web (un Browser CEF par onglet ; cycle ACTIVE/WARM/PARKED, COLD en option future — voir E.4)
│   └── Pages internes : aero://newtab, aero://favorites, aero://history,
│       aero://downloads, aero://settings, aero://error
└── Données & services Rust (settings, navigation, logging, historiques, téléchargements)
```

Points d'intégration clés :

1. **Séparation nette des HWND** : la coque et la surface web sont deux enfants distincts de la fenêtre principale. Aucun dessin AERO n'est injecté dans la page web ; aucune page web n'est utilisée pour dessiner la coque.
2. **Redimensionnement** : la sidebar modifie la position et la taille de la surface CEF (`SetWindowPos` sur le HWND enfant) ; le navigateur CEF reçoit `WM_SIZE` et s'adapte.
3. **Popovers au-dessus du web** : les enfants HWND ne se chevauchent pas correctement ; les menus et popovers sont des fenêtres de niveau supérieur, possédées par la fenêtre principale, avec ombre DWM et coins arrondis.
4. **Pages internes dans CEF** : schéma personnalisé `aero://` déclaré via `ImplApp::on_register_custom_schemes` + `ImplSchemeRegistrar::add_custom_scheme` (options passées en `c_int` brut à partir des constantes de `cef::SchemeOptions` : `STANDARD`, `SECURE`, `CORS_ENABLED`, `CSP_BYPASSING`, `FETCH_ENABLED` ; combinaison retenue et effet de `FETCH_ENABLED` à confirmer au prototype) et servi par `SchemeHandlerFactory::create(browser, frame, scheme_name, request)` — la factory reçoit bien `Browser` et `Frame`. Les commandes passent par le routeur de messages CEF disponible dans `cef::wrapper::message_router` (`BrowserSideRouter`, `RendererSideRouter`, `BrowserSideHandler::on_query_str(browser, frame, …)`, `window.cefQuery` fourni) ; le contrat et les contrôles de sécurité sont en E.5. Avantages : URLs propres, navigation interne, CSP stricte, pas de contenu distant.
5. **État et rendu** : un modèle d'état unique en Rust (onglets, espaces, favoris, thème, chargement) ; la coque native et les pages internes le lisent. Les callbacks CEF (`on_address_change`, `on_title_change`, `on_loading_state_change`, `on_load_error`) mettent à jour ce modèle sur le thread UI.
6. **Gestion multi-onglets** : l'architecture actuelle ne crée qu'un `Browser` initial ; le passage à plusieurs onglets (un `Browser` CEF par onglet) est un prérequis fonctionnel. Les états ACTIVE/WARM/PARKED/COLD, leurs transitions, leur coût mémoire et les scénarios de test 10/30/50 onglets sont spécifiés en E.4. CEF 158 n'expose ni gel ni déchargement natifs : `BrowserHost::was_hidden` existe, `WasShown` est absent, PARKED et COLD reposent sur la fermeture puis la recréation du `Browser`.
7. **Thème** : le choix Système/Clair/Sombre est stocké dans les paramètres ; la détection système lit le thème Windows et écoute `WM_SETTINGCHANGE` (`ImmersiveColorSet`). La coque met à jour ses tokens et les attributs DWM ; les pages internes reçoivent les tokens par variables CSS. Les sites web gardent leur propre thème (une synchronisation de `prefers-color-scheme` pourra être étudiée).
8. **Clavier** : les raccourcis navigateur sont interceptés au bon niveau (barre de navigation native ou `CefKeyboardHandler::on_pre_key_event` quand la page a le focus), sans voler les touches d'édition de texte.
9. **Accessibilité** : la coque dessinée à la main doit exposer des rôles et des noms via UI Automation (boutons, onglets, liste) et offrir un focus clavier visible. C'est un chantier à part entière, à prévoir dès la première implémentation (au minimum navigation clavier complète et contraste).
10. **Fenêtre personnalisée** : barre de titre dessinée par AERO, zone de glissement, boutons réduire/agrandir/fermer, Snap Layouts Windows 11, coins arrondis DWM, compatibilité `Alt+Espace` et barre des tâches. Les tests exigés et le repli sur la barre de titre native Windows sont spécifiés en E.6.

#### Découpage indicatif en modules (proposition, à confirmer à l'implémentation)

| Responsabilité | Rôle | Emplacement indicatif |
|---|---|---|
| Hôte de fenêtre | HWND principal, cycle de vie, DPI, barre de titre, Snap Layouts | `src/window/win32.rs` (réduit à l'hôte) |
| Rendu | Direct2D/DirectWrite : surfaces, texte, images, primitives | `src/ui/render.rs` |
| Jetons et thème | Palettes, tokens, résolution Système/Clair/Sombre, export des variables CSS | `src/ui/theme.rs` (source unique) |
| Icônes | Table Lucide générée → géométries Direct2D, cache par taille et DPI | `src/ui/icons.rs` (généré depuis A.4) |
| Mise en page et composants | Sidebar, barre de navigation, listes, popovers, hit-testing, focus | `src/ui/layout.rs`, `sidebar.rs`, `toolbar.rs`, `popover.rs` |
| État et contrôleurs | Onglets, espaces, groupes, favoris, historique, téléchargements | `src/app/state.rs` + contrôleurs par domaine |
| Adaptateur CEF | Un `Browser` par onglet, callbacks → événements d'état, position du HWND | `src/engine/tabs.rs` |
| Pages internes | Schéma `aero://`, ressources embarquées, CSP, pont JS | `src/pages/mod.rs`, `src/pages/assets/` |
| Services existants | Réglages, normalisation d'URL, journalisation | `settings`, `navigation`, `logging` (inchangés) |

- **Sens de dépendance** : `ui → app/state → engine/tabs` (jamais l'inverse) ; le rendu ne connaît ni CEF ni les callbacks. Les pages internes ne parlent qu'au pont (E.5), jamais directement à CEF.
- **Modèle d'état (source unique)** : `Tab { id, workspace_id, group_id, title, url, favicon, loading, error, pinned, audible, can_go_back, can_go_forward }`, `Workspace { id, name, color, tab_ids, active_tab_id }`, `Group { id, workspace_id, name, color, collapsed }`, `Favorite { id, title, url, favicon, folder }`, `UiState { sidebar_mode, sidebar_width, theme_preference, resolved_theme, active_overlay }`.
- **Flux** : callback CEF sur le thread UI → contrôleur → nouvel instantané d'état → repeinture native + événement `state.changed` vers les pages internes. Toute mutation passe par le même thread UI (pas de verrou partagé avec le thread CEF).
- **Tokens** : `ui/theme.rs` fait foi pour couleurs, typographie, espacements, rayons et durées ; les pages internes reçoivent les variables CSS correspondantes à l'initialisation et à chaque bascule (propriétés personnalisées posées sur `:root` par le JS de la page), jamais une copie maintenue à la main. Les icônes suivent la même règle de source unique (A.4).

### E.4 Cycle de vie des onglets et gestion mémoire

CEF 158 (`cef 158.1.1+158.0.7`) ne fournit pas d'API de gel, de mise en veille ou de déchargement d'onglet. `BrowserHost::was_hidden(c_int)` existe (utilisé avec `1` pour masquer, `0` pour réafficher ; `WasShown` n'existe pas), `close_browser` et `try_close_browser` existent, `navigation_entries` existe. Aucune méthode de type freeze, discard ou suspend n'est exposée. Le cycle de vie est donc géré par AERO : **un onglet vivant = un `Browser` CEF et ses processus de rendu ; un onglet déchargé = un enregistrement de métadonnées sans `Browser`**.

#### E.4.1 États d'un onglet

| État | `Browser` CEF | Visibilité | Conservé | Perdu | Coût mémoire | Retour vers ACTIVE |
|---|---|---|---|---|---|---|
| **ACTIVE** | 1 par fenêtre, vivant | Visible, focus | DOM, JS, formulaires, défilement, historique de navigation, médias | — | Référence (100 %) | Immédiat |
| **WARM** | Vivant, caché | Masqué (`was_hidden(1)` + HWND masqué) | Tout l'état de la page (DOM, JS, formulaires, défilement, historique) | Rien | Quasi identique à ACTIVE : **aucun gain mémoire garanti** | Rapide (bascule visuelle, quelques ms à quelques dizaines de ms, à mesurer) |
| **PARKED** | Fermé (`close_browser` / `try_close_browser`), aucun renderer | — | Métadonnées en mémoire : id, titre, URL, favicon, espace, groupe, épinglé ; liste de navigation éventuellement relevée avant fermeture (`navigation_entries`), sans API de réinjection vérifiée | DOM, JS, formulaires, défilement, session de page | Faible (quelques Ko par onglet) | Recréation du `Browser` + chargement de l'URL (dépend du réseau et du cache) |
| **COLD** (option future) | Fermé, aucun renderer | — | Métadonnées persistées sur disque (session) | Tout l'état de la page | Nul tant que non restauré | Chargement de la session au prochain lancement, puis recréation du `Browser` |

- Un seul onglet ACTIVE par fenêtre (pas de vue partagée en v1).
- La fin anormale d'un processus de rendu doit être détectée par les callbacks CEF et transformer l'onglet en état erreur ou déclencher un rechargement ; un onglet ne doit jamais rester affiché comme ACTIVE avec un `Browser` mort.

#### E.4.2 Transitions et politiques

| Action | Transition | Remarque |
|---|---|---|
| Nouvel onglet | `nouveau → ACTIVE` ; ancien ACTIVE → WARM | Si le plafond WARM est dépassé, le WARM le moins récemment utilisé passe en PARKED |
| Changer d'onglet vers un WARM | WARM → ACTIVE (`was_hidden(0)`, HWND affiché) ; ancien ACTIVE → WARM | Conserve la page ; mesurer le temps perçu |
| Changer d'onglet vers un PARKED | PARKED → ACTIVE (nouveau `Browser`, chargement de l'URL) ; ancien ACTIVE → WARM | Afficher immédiatement l'onglet avec titre/favicon mémorisés et squelette de chargement |
| Dépassement du plafond WARM | WARM le moins récent → PARKED (fermeture du `Browser`, conservation de la fiche) | Protection des onglets à ne pas parquer (ci-dessous) |
| Changement d'espace de travail | L'onglet actif du nouvel espace devient ACTIVE ; l'ancien ACTIVE suit la règle WARM/PARKED | Les onglets des autres espaces restent dans leur état |
| Fermeture d'onglet | Fermeture du `Browser` (`close_browser`/`try_close_browser`), attente de la fin propre, suppression de la fiche | Dernier onglet : ouverture de `aero://newtab` (comportement à arbitrer) |
| Fin de vie de la fenêtre | Fermeture de tous les `Browser`, attente de sortie des processus | Vérifier l'absence de processus orphelin (E.4.4) |

- **Plafond WARM en v1 (hypothèse de départ)** : `K_WARM = 2`, soit au plus **1 ACTIVE + 2 WARM = 3 `Browser` vivants par fenêtre**. Au-delà, le WARM le moins récemment utilisé est parqué. Valeur à ajuster après les mesures de E.4.3/E.4.4 ; alternatives : 2 Browser vivants (mémoire) ou 4 (rapidité).
- **Onglets protégés** : un onglet ne doit pas être parqué s'il est en cours de chargement de navigation principal, s'il joue un média audible, s'il utilise caméra/micro, s'il a un téléchargement actif ou s'il contient une saisie non soumise (si détectable). En v1, la détection fiable de l'audio et des formulaires n'est pas garantie : ces protections sont à valider au prototype, et un onglet parqué perd son état dynamique (comportement documenté et testé).
- **Historique de navigation** : `navigation_entries` permet de lire les entrées avant fermeture ; aucune API vérifiée ne permet de réinjecter une liste d'entrées dans un nouveau `Browser`. En v1, un onglet restauré depuis PARKED revient sur sa dernière URL (l'historique de navigation de l'onglet est perdu) ; une restauration complète est un travail futur à évaluer.
- **Fermeture propre** : `close_browser` demande la fermeture ; `try_close_browser` permet de la refuser (par exemple avant de fermer la fenêtre). L'attente de `on_before_close` et la libération de l'état sont prises en charge par le gestionnaire d'onglets.

#### E.4.3 Coût mémoire d'un onglet CEF

- Un `Browser` vivant, c'est un objet côté processus navigateur, **au moins un processus de rendu**, une part des processus partagés (GPU, réseau, utilitaires) et des caches. Le coût d'un onglet dépend donc de la page (DOM/JS, images décodées, tuiles de composition, buffers réseau) et du modèle de processus effectif. Un site riche (application web, vidéo, éditeur) coûte beaucoup plus qu'une page interne.
- **Modèle de processus non réglé par `Settings`** : `cef 158.1.1+158.0.7` n'expose pas de champ limite de renderers dans `Settings` ; des commutateurs Chromium peuvent être passés via `ImplApp::on_before_command_line_processing` et `ImplBrowserProcessHandler::on_before_child_process_launch` (à tester). Ils changent le nombre et le partage des processus, donc le coût total et l'isolation.
- **Ordre de grandeur** : un onglet vivant coûte typiquement **plusieurs dizaines de Mo, et bien davantage pour une page riche**. C'est une fourchette indicative, pas une mesure AERO : les valeurs réelles seront relevées à l'étape 0/2 sur ARM64 et x64. Mesurer l'arbre de processus complet (processus navigateur, renderers, GPU, réseau, utilitaires), en mémoire privée (private working set / private bytes), et non le seul working set total partagé.
- **`was_hidden(1)` n'est pas un levier mémoire** : il masque le `Browser` sans détruire son renderer. Son effet de throttling en mode fenêtré Alloy n'est pas documenté de façon fiable (surtout OSR) ; il sera mesuré, pas supposé. Le seul levier mémoire est de limiter le nombre de `Browser` vivants (ACTIVE + WARM).
- **Budgets provisoires (hypothèses à valider, pas des promesses)** :

| Onglets ouverts | `Browser` vivants max | Budget mémoire provisoire de l'arbre AERO/CEF | Bascule vers WARM | Retour depuis PARKED |
|---|---|---|---|---|
| 10 | 3 | ≤ 450 Mo (hypothèse) | < 100 ms perçu (hypothèse) | Dépend réseau/cache, non borné |
| 30 | 3 | ≤ 500 Mo (hypothèse) | < 100 ms perçu (hypothèse) | Dépend réseau/cache, non borné |
| 50 | 3 | ≤ 550 Mo (hypothèse) | < 100 ms perçu (hypothèse) | Dépend réseau/cache, non borné |

Ces chiffres seront remplacés par les mesures de l'étape 0/2 et les budgets définitifs figés en étape 5. Un scénario de référence « tous les onglets vivants » sera aussi mesuré pour chiffrer le coût unitaire et justifier le plafond.

#### E.4.4 Scénarios de test 10, 30 et 50 onglets

- **Environnement** : Windows 11 ARM64 (machine de référence) et build x64 ; profil de test dédié ; cache et réseau contrôlés ; journal `tab_lifecycle` dans `aero.log` (création, ACTIVE → WARM, WARM → PARKED, activation, temps de bascule) ; mémoire et nombre de processus relevés par ETW / PowerShell sur l'arbre de processus ; les mesures sont répétées 3 fois.
- **Jeu d'onglets reproductible** : un mélange fixe de pages internes, de pages statiques locales servies par un banc d'essai et de sites réels représentatifs (application web lourde, documentation, article, média). Exemple : 10 onglets = 1 site lourd + 2 articles + 7 pages internes/statiques ; 30 = 4 lourds + 8 articles + 18 internes/statiques ; 50 = 6 lourds + 14 articles + 30 internes/statiques. La composition exacte est consignée avec les résultats.
- **Déroulé** : (1) démarrage propre ; (2) ouverture séquentielle des N onglets, attente 10 s, relevé mémoire/processus ; (3) activation de chacun des N onglets une fois (mesure des bascules WARM et des rechargements PARKED ; à la fin, nombre de `Browser` vivants ≤ 3 et nombre de PARKED = N − vivants) ; (4) cycles rapides sur les onglets récents, 5 tours ; (5) fermeture de tous les onglets et de la fenêtre, attente 5 s, vérification qu'aucun processus AERO/CEF ne subsiste ; (6) scénario « N vivants » sur le prototype pour mesurer le coût unitaire.
- **Critères provisoires** :

| Scénario | Ce qui est vérifié | Critère provisoire |
|---|---|---|
| 10 onglets | Stabilité, plafond WARM, bascule, fermeture propre | Aucun plantage, ≤ 3 `Browser` vivants, 0 processus orphelin, interface réactive |
| 30 onglets | Idem + rechargements PARKED sous charge | Idem, bascule WARM < 100 ms perçu (hypothèse), mémoire dans le budget provisoire |
| 50 onglets | Idem + pression mémoire et temps de fermeture | Idem, pas d'OOM ni de blocage, mémoire dans le budget provisoire, fermeture complète |

- **Observations qualitatives** : perte d'état des onglets PARKED (formulaires, défilement), comportement des onglets protégés, récupération après fermeture d'un renderer, impact du nombre de processus sur la mémoire partagée.

#### E.4.5 Ce qui est indispensable en v1 et ce qui peut attendre

| Comportement | Première version (étape 2) | Optimisation future |
|---|---|---|
| ACTIVE unique, création/fermeture des `Browser` | **Indispensable** | — |
| WARM avec plafond `K_WARM` et éviction LRU vers PARKED | **Indispensable** (valeur ajustée après mesures) | Plafond adaptatif selon la RAM disponible ou la pression mémoire |
| PARKED par fermeture et rechargement de l'URL | **Indispensable** | Conservation de l'historique de navigation si une API CEF le permet |
| Protections des onglets actifs/audio/téléchargement | **Indispensable** (périmètre à valider au prototype) | Détection étendue (formulaires, capture, WebRTC) |
| Nettoyage des processus, gestion des renderers terminés | **Indispensable** | Redémarrage supervisé, télémétrie |
| Tests 10/30/50 et budgets mémoire mesurés | **Indispensable** | Banc automatisé à chaque version |
| COLD et restauration de session | Option future (ou v1 si l'arbitrage le décide) | Chiffrement/localisation du fichier de session, reprise après plantage |
| Gel/déchargement natif d'onglet | Non disponible dans CEF 158 | À réévaluer si une future version CEF l'expose |
| Préchargement/prérendu, réglage fin des processus Chromium | — | À étudier après mesures |

### E.5 Pont `aero://` : API disponibles, contrat et sécurité

#### E.5.1 API vérifiées dans `cef 158.1.1+158.0.7`

| Besoin | API disponible (vérifiée) | Statut / limite |
|---|---|---|
| Commandes JS → Rust | `cef::wrapper::message_router` : `MessageRouterConfig`, `BrowserSideRouter::new`, `add_handler(handler: Arc<dyn BrowserSideHandler>, first: bool)`, `BrowserSideHandler::on_query_str(browser: Option<Browser>, frame: Option<Frame>, query_id, request, persistent, callback)`, `BrowserSideCallback` ; `RendererSideRouter` installe `window.cefQuery` / `cefQueryCancel` | Présent dans la couche safe ; câblage dans l'application (RenderProcessHandler, handlers du client) à valider à l'étape 0 |
| Événements Rust → page | `Frame::execute_java_script` sur la frame principale validée ; `ProcessMessage` / `SendProcessMessage` | `execute_java_script` retenu ; constructeur de `ProcessMessage` à confirmer |
| Schéma `aero://` | `ImplApp::on_register_custom_schemes` + `ImplSchemeRegistrar::add_custom_scheme(scheme, options)` où `options` est un `c_int` brut construit à partir des constantes de `cef::SchemeOptions` (`STANDARD`, `SECURE`, `CORS_ENABLED`, `CSP_BYPASSING`, `FETCH_ENABLED`, etc.) ; `SchemeHandlerFactory::create(browser, frame, scheme_name, request)` reçoit `Browser` et `Frame` ; `ImplRequestContext::register_scheme_handler_factory` ; `ResourceHandler` bas niveau | Constantes sûres disponibles ; combinaison de drapeaux retenue et **effet exact de `FETCH_ENABLED` à confirmer au prototype** ; réglage des en-têtes de réponse (dont CSP) à confirmer |
| Identité | `Browser::identifier()`, `Browser::main_frame()`, `Frame::is_main()`, `Frame::is_valid()`, `Frame::identifier()`, `Frame::url()`, `Frame::parent()` ; `Request::url/method/post_data/header_map/first_party_for_cookies` | Présent ; `Frame::identifier()` renvoie une chaîne opaque (`CefStringUserfree`), à stocker telle quelle dans la session ; contrôles d'origine à écrire côté Rust |
| Cycle de vie des onglets | `BrowserHost::was_hidden(c_int)`, `close_browser`, `try_close_browser`, `navigation_entries` | `WasShown` absent (utiliser `was_hidden(0)`) ; pas de freeze/discard/suspend |

#### E.5.2 Transport retenu (proposition)

- **Commandes page → Rust** : routeur de messages CEF (`window.cefQuery`) via `BrowserSideRouter`. C'est l'API prévue pour les requêtes JS, elle fournit `cefQuery` et un callback de réponse asynchrone, et le handler reçoit `Browser` et `Frame` — indispensables pour vérifier l'identité. En contrepartie, `cefQuery` peut être appelé depuis n'importe quelle frame si le routeur est installé globalement : **tout est donc filtré côté Rust** (E.5.3).
- **Événements Rust → page** : appel `Frame::execute_java_script` ciblant la frame principale validée de l'onglet, vers un répartiteur unique `window.__aeroDispatch(texte)` ; le JSON est sérialisé côté Rust et échappé correctement (jamais de concaténation de chaînes non contrôlées).
- **Schéma `aero://`** : sert uniquement les ressources statiques (HTML, CSS, JS, SVG, polices autorisées) et le cache de favicons ; **aucune commande privilégiée n'est portée par une requête `aero://`**. La factory reçoit `Browser` et `Frame`, ce qui permet aussi de refuser les requêtes `aero://` émises par un site externe ou une iframe.
- **Alternative de repli** : si le câblage du routeur de messages s'avère trop coûteux ou instable, les commandes peuvent passer par des requêtes `aero://api/...` validées dans la factory ; le contrat ci-dessous reste identique. Choix confirmé par le prototype de l'étape 0.

#### E.5.3 Règles de sécurité

1. **Origine exacte** : liste blanche stricte des origines internes (`aero://newtab`, `aero://favorites`, `aero://history`, `aero://downloads`, `aero://settings`, `aero://error` — hôte exact, sans correspondance par suffixe ; port, identifiants, encodage et caractères de contrôle refusés). Toute autre origine est rejetée. Les ressources ne sont servies que sous `aero://assets/...` et les favicons sous `aero://favicon/<hôte>` (lecture seule, cache Rust ; aucune requête réseau directe depuis les pages internes).
2. **Identité de la frame** : seules les commandes provenant de la **frame principale** (`Frame::is_main()`, `parent()` nul) d'un onglet interne vivant sont acceptées. L'identité `Browser::identifier()` + `Frame::identifier()` doit correspondre à la session d'onglet interne enregistrée par Rust ; l'URL de la frame doit correspondre à une origine autorisée au moment de la commande. Un changement de navigation principale invalide la session ; les iframes, sous-frames, popups et sites externes sont refusés.
3. **Jeton de capacité par chargement** : à chaque chargement d'une page interne, Rust génère un jeton aléatoire (256 bits) et le transmet à la session de cette frame. Chaque commande doit porter ce jeton, comparé en temps constant côté Rust. Le jeton tourne à chaque navigation, n'est jamais codé dans les fichiers statiques et ne donne accès qu'aux commandes de la page courante.
   - **Remise du jeton sous CSP** : jamais de script en ligne (interdit par la CSP). Deux options à départager à l'étape 0 : (a) **recommandé** — la page charge un script externe par chargement, par exemple `aero://assets/session.js`, que la factory sert dynamiquement à la frame principale concernée avec le jeton de sa session (en-tête `no-store`, corps lié à la frame) ; (b) `Frame::execute_java_script` précoce, avant l'exécution des scripts de la page. La page garde le jeton en mémoire uniquement (jamais dans `localStorage`).
4. **Aucune confiance dans le client** : le JavaScript des pages internes n'est jamais une frontière de sécurité. Même avec `window.cefQuery` disponible dans toutes les frames, **Rust valide chaque commande** : origine, frame, session, jeton, schéma, taille, types, autorisations. Aucune commande privilégiée n'est exposée aux sites web ni aux iframes. Les drapeaux CORS du schéma sont réglés au plus restrictif testé ; même si CORS devait être activé pour le fonctionnement, le contrôle d'origine Rust reste obligatoire.
5. **Validation des données** : enveloppe JSON stricte (champs inconnus refusés), version `1`, taille maximale (64 Ko par message, 4096 caractères par URL), `id` unique par session ; liste fermée des types de commandes ; validation typée de chaque charge utile (énumérations, identifiants existants et appartenant au bon espace/profil, bornes de longueur, valeurs de paramètres sur liste blanche). Aucun chemin de fichier, aucune commande shell, aucun accès arbitraire au système.
6. **Navigation** : toute URL reçue passe par `navigation::normalize_user_input` puis par un contrôle de schéma Rust : `javascript:`, `data:`, `blob:`, `file:` refusés ; les hôtes `aero://` externes à la liste interne sont refusés (évite l'usurpation de pages internes).
7. **Téléchargements et actions sensibles** : uniquement par identifiant connu et transition d'état valide (`open`, `show`, `pause`, `resume`, `cancel`, `retry`) ; aucune ouverture de chemin arbitraire.
8. **Réponses et journalisation** : codes d'erreur génériques (`forbidden`, `invalid`, `not_found`, `internal`), sans détail interne sensible. Tout refus est journalisé via `logging` (catégorie, commande, origine/frame assainies, motif) **sans jeton ni URL sensible en clair**. Limite de débit par session (par exemple 60 requêtes/s avec rafale) pour éviter les boucles.
9. **CSP proposée** : `default-src 'none'; script-src aero:; style-src aero:; img-src aero: data:; font-src aero:; connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'`. Aucun script ni style en ligne, aucun `eval`, aucun `innerHTML` sur des données non assainies. `frame-ancestors 'none'` est ajouté si les en-têtes de réponse sont disponibles ; sinon, les pages internes n'incorporent aucune frame et Rust refuse les frames non principales. Les favicons passent par le cache Rust `aero://favicon/...`.

| Menace | Contrôle principal |
|---|---|
| Un site externe appelle `window.cefQuery` | Rejet origine + frame + session + jeton ; aucune commande enregistrée pour lui |
| Une iframe dans une page interne appelle le pont | Rejet `!is_main()` + CSP `frame-src 'none'` |
| XSS ou injection dans une page interne | CSP sans inline, ressources statiques signées par le schéma, validation Rust, échappement au rendu |
| Charge utile forgée ou rejouée | Enveloppe stricte, liste blanche, identifiants liés au profil, jeton tournant, limite de débit, journalisation |
| Navigation vers `javascript:`, `file:`, `data:` ou un faux `aero://` | `normalize_user_input` + contrôle de schéma et d'hôte côté Rust |
| Fuite de données vers l'extérieur depuis une page interne | `connect-src 'none'`, `img-src aero: data:`, favicons via cache Rust |
| Accès fichier/téléchargement abusif | Identifiants seulement, transitions valides, aucun chemin arbitraire |

#### E.5.4 Contrat minimal (identique quel que soit le transport retenu)

- **Format** : JSON UTF-8. Requête : `{ "v": 1, "id": "<identifiant>", "token": "<jeton de session>", "type": "<domaine.action>", "payload": { … } }`. Réponse : `{ "v": 1, "id", "ok": true|false, "error"?, "payload"? }`. Les événements Rust → page n'ont pas d'`id` et sont livrés via `window.__aeroDispatch`.
- **Commandes (page → Rust)** : `ui.ready`, `theme.get`, `navigation.open { url, disposition: "current" | "newTab" | "newBackgroundTab" }`, `tabs.activate { id }`, `tabs.close { id }`, `favorites.list`, `favorites.add { title, url }`, `favorites.update { id, title, url, folder }`, `favorites.remove { id }`, `history.list { query?, limit? }`, `history.remove { id }`, `history.clear`, `downloads.list`, `downloads.action { id, action: "open" | "show" | "pause" | "resume" | "cancel" | "retry" }`, `settings.get`, `settings.update { key, value }` (clés et valeurs sur liste blanche).
- **Événements (Rust → page)** : `theme.changed { mode, resolved, tokens }` (variables CSS), `state.changed { tabs, activeTabId, workspace }`, `favorites.changed`, `history.changed`, `downloads.changed`, `settings.changed`. En v1, les listes sont renvoyées en instantané complet (volumes faibles) ; une pagination pourra être ajoutée pour l'historique.
- **Thème** : la page applique `theme.changed` en posant les variables CSS sur `document.documentElement` et règle `color-scheme: light|dark` ; elle ne contient aucune couleur AERO en dur (au plus une teinte neutre de repli avant `ui.ready`).
- **Ordre d'initialisation** : chargement de la page → script de session externe (jeton, E.5.3) → `ui.ready` (avec jeton) → Rust vérifie origine, frame, session et jeton, puis répond par un instantané d'état et les tokens et pousse les événements. Aucune commande autre que `ui.ready` n'est acceptée avant l'enregistrement de la session.

### E.6 Barre de titre personnalisée : tests exigés et repli natif

La barre de titre personnalisée AERO reste la cible visuelle (B.1), **sous réserve des tests ci-dessous**. La barre de titre native Windows est le repli documenté, décidé en fin d'étape 0 et avant toute intégration en étape 1. Aucun comportement n'est supposé acquis avant essai sur Windows 11 ARM64 et x64.

| Domaine | Test | Résultat attendu | Point de vigilance |
|---|---|---|---|
| Snap Layouts (souris) | Survole le bouton Agrandir 400 ms (état normal), à plusieurs positions dans la zone 46 × 32 logiques, écran principal et secondaire | Le menu des dispositions s'ouvre ancré près du bouton ; le choix d'une zone aimante la fenêtre ; le clic simple bascule toujours agrandi/restauré ; quitter le bouton ferme le menu | `WM_NCHITTEST` doit renvoyer `HTMAXBUTTON` sur toute la zone, à 100–200 % DPI ; ne pas déclencher sur Réduire/Fermer ; tester souris et tactile |
| Snap Layouts (clavier) | `Win+Z`, `Win+Flèches`, double-clic sur la barre de titre | Dispositions clavier opérationnelles ; aimantation et restauration correctes | Comportement identique à une fenêtre native |
| `Alt+Espace` | Ouvrir le menu système avec le focus dans la barre de titre, la barre d'adresse puis la page web ; parcourir, déplacer, dimensionner, réduire, agrandir, fermer, `Échap` | Menu ancré correctement, entrées actives, fermeture sur `Échap` et second `Alt+Espace` | CEF peut consommer `Alt+Espace` quand la page a le focus : intercepter au niveau fenêtre sans casser la saisie dans les champs |
| DPI | 100, 125, 150 et 200 % en PerMonitorV2 ; déplacement entre écrans de DPI différents | `WM_DPICHANGED` appliqué ; boutons 46 × 32 logiques ; glyphes et traits nets ; zones de glissement et de clic alignées | Pas de décalage entre la zone cliquable et le dessin ; icônes Lucide recalculées au DPI |
| Multi-écrans | Écran à coordonnées négatives (gauche/haut), barres des tâches variables, agrandissement sur écran secondaire, DPI mixtes | Restauration sur le bon écran, rectangles corrects, pas de contenu hors écran | Tester aussi le débranchement d'un écran |
| Redimensionnement | Bordures de 8 px, curseurs, taille minimale 980 × 640 logiques, coins arrondis DWM, redimensionnement rapide et continu | Curseurs corrects, redimensionnement sans scintillement, le HWND CEF suit sans décalage | Coins arrondis et ombre DWM compatibles avec les fenêtres popovers |
| Clavier et accessibilité | Tab jusqu'aux boutons, anneau de focus, noms UIA « Réduire », « Agrandir », « Restaurer », « Fermer », Entrée/Espace, `Alt+F4` | Boutons atteignables et nommés ; `Alt+F4` ferme ; contraste élevé lisible | Vérifier avec le narrateur et en contraste élevé |
| États et focus | Fenêtre active/inactive, plein écran vidéo, réduire/restaurer, changement de thème | Rendu cohérent, bouton Fermer lisible, pas de flash blanc au redimensionnement | Le popover d'un menu ne doit pas être rogné par la barre |

**Repli sur la barre de titre native Windows** :

- **Règle de décision** : si les tests Snap Layouts, `Alt+Espace` ou multi-DPI échouent, ou exigent des contournements fragiles (notamment sur ARM64), la barre de titre native Windows est retenue dès l'étape 1. La coque reste identique en dessous (sidebar, barre de navigation, contenu), simplement décalée de la hauteur de la barre native ; les boutons Réduire/Agrandir/Fermer personnalisés sont retirés.
- **Identité préservée** : le mot-symbole AERO reste dans la sidebar, la page de nouvel onglet et le menu principal ; seuls les contrôles de fenêtre redeviennent natifs.
- **Mise en œuvre** : le prototype de l'étape 0 compare les deux variantes (même matrice de tests, y compris barre native en thème sombre via `DWMWA_USE_IMMERSIVE_DARK_MODE`). La décision est consignée dans un ADR avant l'étape 1 ; elle n'est pas irréversible : le passage ultérieur à la barre personnalisée reste possible si les tests deviennent concluants.

### E.7 Risques techniques principaux et parades

| Risque | Impact | Parade | Étape de validation |
|---|---|---|---|
| Complexité et performances de Direct2D/DirectWrite non acquises | Élevé | Prototype comparatif `windows-sys` / `windows` avec critères mesurés (E.2.2) ; repli GDI/GDI+ | Étape 0 |
| Snap Layouts, `Alt+Espace`, DPI et multi-écrans sur barre personnalisée | Moyen | Matrice de tests E.6 ; repli barre native Windows | Étape 0 puis étape 1 |
| Coût mémoire des onglets CEF, absence de gel/déchargement natif, perte d'état au rechargement | Élevé | Plafond `K_WARM`, PARKED par fermeture, onglets protégés, scénarios 10/30/50 mesurés (E.4) ; comportement documenté | Étape 0 (banc) puis étape 2 |
| Processus orphelins, plantage d'un renderer, fermeture incomplète | Moyen | Journal `tab_lifecycle`, attente de fermeture propre, détection de fin de renderer, test 0 orphelin | Étape 2 |
| Sécurité du pont : `cefQuery` disponible dans toutes les frames, commandes forgées ou rejouées | Élevé | Origine + frame principale + session + jeton tournant, validation Rust intégrale, CSP, limite de débit, journalisation (E.5) | Étape 0 (prototype) puis étape 4 (audit des commandes) |
| Comportement exact du schéma `aero://` dans `cef 158.1.1+158.0.7` (drapeaux, CORS, en-têtes, CSP) | Moyen | Prototype de l'étape 0 ; repli transport par requêtes `aero://` ; aucune API supposée | Étape 0 |
| Focus, clavier et IME entre coque native et contenu CEF | Moyen | Prototype de routage clavier (barre d'adresse, page web, `Alt+Espace`) et tests d'édition | Étape 0 puis étapes 2–3 |
| Popovers au-dessus du contenu CEF (fenêtres possédées) | Moyen | Fenêtres flottantes possédées, ombre DWM, tests de clignotement et de clic extérieur | Étape 0 |
| Accessibilité de la coque native (UIA, focus, contraste) | Moyen | Socle clavier/focus dès l'étape 1, fournisseur UIA et tests narrateur en étape 5 | Étape 1 puis étape 5 |
| Rendu natif des icônes Lucide (traits, DPI, étoile remplie) | Faible à moyen | Générateur SVG officiel → géométries, cache par taille/DPI, comparaison visuelle sur 6 icônes au prototype (A.4.3) | Étape 0 puis étape 1 |
| Apparence « Chromium » résiduelle (menu contextuel de page, sélecteurs) | Faible à moyen | Menu CEF par défaut en v1, menu natif AERO en finition | Étape 5 |
| Écart entre maquettes HTML (polices SF Pro sur macOS) et rendu natif Windows (Segoe UI Variable, Direct2D) | Faible à moyen | Maquettes = référence de mise en page et de tokens ; captures de référence Windows à plusieurs DPI et revue visuelle | Étape 1 puis étape 5 |
| Performances ARM64 (animations, redimensionnement) non mesurées | Moyen | Budgets mesurés, éviter les repeintures complètes, profil ETW en fin de parcours | Étape 0 puis étape 5 |

---

## F. Découpage de l'implémentation

### F.1 Découpage définitif en six étapes

| Étape | Contenu | Dépend de | Critères de sortie |
|---|---|---|---|
| **0. Prototypes techniques** | Direct2D/DirectWrite dans un HWND enfant (comparatif `windows-sys` / `windows`, mesures E.2.2) ; pipeline Lucide → Direct2D (6 icônes témoins) ; barre de titre personnalisée (Snap Layouts, `Alt+Espace`, DPI, multi-écrans) et variante barre native (E.6) ; popovers possédés au-dessus de CEF ; schéma `aero://`, `message_router`, CSP et jeton (E.5) ; banc d'essai multi-onglets CEF (`was_hidden`, fermeture, scénario 10/30/50, E.4) ; routage clavier/focus coque/CEF | — | Décisions consignées en ADR : moteur de rendu, barre de titre, transport du pont ; budgets mémoire et temps mesurés ; prototypes reproductibles sur ARM64 (et x64) |
| **1. Tokens graphiques et coque visuelle** | Tokens Rust couleur, typographie, espacements, rayons, durées + export CSS ; générateur d'icônes Lucide et cache ; thème clair/sombre/système (`WM_SETTINGCHANGE`, DWM) ; fenêtre principale et barre de titre retenue ; sidebar et barre de navigation vides ; boutons de fenêtre et zones de glissement ; persistance taille/état ; focus clavier de base | Étape 0 | Coque fidèle aux maquettes C.1–C.4 sous Windows à 100–200 % DPI ; thèmes complets ; aucune dépendance ajoutée sans décision ; coût de rendu mesuré |
| **2. Gestionnaire multi-onglets CEF et sidebar fonctionnelle** | Gestionnaire `Browser` par onglet : ACTIVE/WARM/PARKED, plafond `K_WARM`, protections, fermeture propre, renderer terminé ; liste verticale virtualisée (tous les états, épinglés, groupes) ; nouvel onglet, réorganisation, espaces de travail ; page de démarrage minimale embarquée pour le nouvel onglet (remplacée par `aero://newtab` en étape 4) ; scénarios de test 10/30/50 onglets | Étape 1 | Ouverture, fermeture et bascule fiables ; page de démarrage affichée dans chaque nouvel onglet ; ≤ 3 `Browser` vivants ; 10/30/50 onglets sans plantage ni processus orphelin ; budget mémoire validé ou ajusté et consigné |
| **3. Navigation et barre d'adresse** | Boutons Précédent/Suivant/Actualiser/Arrêter ; barre d'adresse éditable (normalisation `navigation` existante) ; suggestions clavier (URL/recherche et onglets ouverts ; favoris et historique branchés en étape 4) ; étoile favori (interface et état visuel ; persistance branchée avec le service favoris en étape 4) et popover de sécurité ; menu principal ; raccourcis clavier navigateur ; états chargement/erreur de l'onglet | Étape 2 | Navigation complète au clavier et à la souris ; suggestions fluides et accessibles ; aucune régression de la normalisation/sécurité des URL ; popovers stables au-dessus de CEF |
| **4. Pages internes et services** | Pages `aero://newtab`, `aero://favorites`, `aero://history`, `aero://downloads`, `aero://settings`, `aero://error` ; pont sécurisé complet (origine, frame, jeton, validation, CSP, limite de débit) ; services Rust favoris, historique, téléchargements, paramètres ; branchement des suggestions favorites/historique (étape 3), de l'étoile favori et de la page de démarrage ; cache de favicons ; thème synchronisé ; tests de rejet du pont | Étape 3 | Pages internes complètes en clair et sombre ; toutes les commandes autorisées fonctionnent et toutes les commandes hors liste/forgées sont rejetées et journalisées ; aucune requête réseau directe des pages internes ; thème synchronisé |
| **5. Finitions, accessibilité et performances** | Menu contextuel natif AERO pour les pages web ; animations finales (A.6) ; sidebar réduite/masquée finalisée ; glisser-déposer ; états vides et erreurs ; accessibilité UIA complète et navigation clavier complète ; tests DPI, thème sombre, contraste élevé ; profil de performances ARM64/x64 ; revue visuelle comparative aux maquettes ; documentation | Étape 4 | Checklist clavier/UIA validée ; aucune régression visuelle connue ; mesures de performances conformes aux budgets fixés en étape 0/2 ; builds ARM64 et x64 verts |

### F.2 Dépendances entre composants

- Les **décisions de l'étape 0** (moteur de rendu, barre de titre, transport du pont, coûts mesurés) conditionnent les étapes 1 à 4 ; aucune ne doit être contournée par une implémentation provisoire.
- Les **tokens, le thème et le pipeline d'icônes Lucide** conditionnent tous les composants visuels, la coque et les pages internes.
- La **coque** (fenêtre, barre de titre, sidebar, barre de navigation) précède les composants qui s'y logent.
- Le **gestionnaire d'onglets CEF** (étape 2) précède la barre d'adresse réelle, les suggestions, les pages internes qui lisent l'état des onglets et les favoris ouverts dans un onglet. L'étape 2 embarque une page de démarrage minimale (sans schéma `aero://` ni pont) pour le nouvel onglet.
- La **barre d'adresse** (étape 3) dépend de la navigation et de l'état de l'onglet actif ; ses suggestions couvrent d'abord URL/recherche et onglets ouverts. L'étoile favori est dessinée en étape 3, mais son enregistrement et les suggestions favorites/historique sont branchés en étape 4 avec les services correspondants.
- Les **pages internes** (étape 4) dépendent du schéma `aero://`, du pont sécurisé et des services Rust (favoris, historique, téléchargements, paramètres), définis dans la même étape 4 ; elles remplacent la page de démarrage minimale de l'étape 2.
- Le **menu contextuel natif**, les **animations finales**, l'**accessibilité UIA complète**, le **glisser-déposer** et le **profil de performances** viennent en étape 5, une fois les parcours stables.

### F.3 Points techniques à valider avant de commencer (étape 0)

1. Rendu Direct2D/DirectWrite : trancher `windows-sys` brut ou crate `windows` par le prototype comparatif et ses mesures (E.2.2).
2. Rendu natif des icônes Lucide : géométries, traits, cache par taille/DPI, comparaison visuelle avec la référence HTML (A.4.3).
3. Barre de titre : Snap Layouts, `Alt+Espace`, DPI, multi-écrans, rendu ARM64 ; comparer avec la barre native et décider (E.6).
4. Popovers : fenêtres flottantes possédées au-dessus du HWND CEF (position, ombre, clic extérieur, multi-écrans).
5. Schéma `aero://` et pont : drapeaux du schéma, `message_router`/`cefQuery`, CSP, jeton de session, cache de favicons, repli par requêtes `aero://` (E.5).
6. Gestion multi-onglets CEF : `was_hidden`, fermeture, protections, coût mémoire par onglet, scénarios 10/30/50, modèle de processus, impact ARM64 (E.4).
7. Routage clavier, focus et IME entre coque, barre d'adresse et page web ; raccourcis réservés (`Alt+Espace`, `F6`, `Ctrl+L`, etc.).
8. Thème système et pages internes : détection, événements, variables CSS, contraste.
9. Accessibilité : périmètre minimal UIA et navigation clavier dès l'étape 1.

Les arbitrages de conception (barre de titre, thème par défaut, favoris, session, etc.) sont regroupés dans le tableau « Points nécessitant encore mon arbitrage » ci-dessous.

---

## Choix graphiques définitifs proposés

Ces choix forment le cahier des charges visuel, sauf ajustement demandé. Ils sont référencés aux maquettes `docs/mockups/png/` et à la planche `docs/mockups/index.html` (C.6).

| Domaine | Choix proposé | Référence |
|---|---|---|
| Direction artistique | Langage « AERO Air » : surfaces calmes, accent Bleu Horizon, typographie système, aucune décoration gratuite | A.1, C.1–C.4 |
| Palettes | Papier (clair) et Nuit (sombre) ; accent `#2E63E7` en clair, `#3566DA` pour les actions et `#8FB4FF` pour les accents en sombre ; contrastes AA vérifiés pour le texte | A.2 |
| Typographie | Segoe UI Variable (Display/Text) + Cascadia Mono pour le technique ; aucune police embarquée ; aucun texte d'interface sous 11 px | A.3 |
| Icônes | Lucide officiel `1.94.0` épinglé, uniquement en trait, tailles 16 / 18 / 20 / 24 / 32 px, aucune icône sous 16 px ; trait effectif 1,5–2 px (`stroke-width` 2,25 à 16 px, 2 à 18–24 px, 1,5 à 32 px) ; noms exacts de la nomenclature A.4.2 ; aucune autre bibliothèque, aucun emoji ni glyphe Unicode comme icône | A.4 |
| Structure de fenêtre | En-tête unifié de 48 px (barre de titre et barre de navigation), sidebar verticale 264 / 64 / 0 px, zone de contenu CEF rectangulaire sous l'en-tête ; boutons de fenêtre 46 × 32 px ; fenêtre 1360 × 860 px, minimum 980 × 640 px | B.1–B.3 |
| Surfaces et formes | Rayons 6 / 8 / 10 / 12 / 14 / 18 (recherche) / pilule (999 px) ; ombres `shadow.tab`, `shadow.popover`, `shadow.popover.dark`, `shadow.tooltip`, `shadow.dialog` ; bordures 1 px réservées aux champs et popovers (`border.popover`) ; états de survol et focus discrets et contrastés | A.5 |
| Mouvement | Micro-animations de 100 à 220 ms (maximum 240 ms) : `motion.micro` 100 ms, `motion.state` 140 ms, `motion.overlay` 180 ms, `motion.panel` 220 ms ; aucune animation en boucle ; réduction des animations respectée | A.6, D.6 |
| Pages internes | `aero://newtab`, `aero://favorites`, `aero://history`, `aero://downloads`, `aero://settings`, `aero://error` : mêmes tokens que la coque, thème synchronisé, contenu sobre et aéré | C.4, C.5, composants 10–15 |
| Popovers et menus | Menu principal, suggestions d'adresse, menu contextuel d'onglet : fenêtres possédées, fond `surface.raised`, rayon 14 px (`radius.xl`), bordure `border.popover` et ombre `shadow.popover` / `shadow.popover.dark`, focus clavier visible | A.5, B.3, composants 6, 9, 14 |

### Maquettes produites

| Fichier | Sujet | Format |
|---|---|---|
| `docs/mockups/png/01-main-light.png` | Fenêtre principale, thème clair (Papier), sidebar développée, barre d'adresse au repos | 3200 × 2080 (export 2× de 1600 × 1040) |
| `docs/mockups/png/02-main-dark.png` | Fenêtre principale, thème sombre (Nuit) | 3200 × 2080 |
| `docs/mockups/png/03-sidebar-expanded.png` | Planche de la sidebar développée (264 px) : en-tête, favoris, onglets, onglet épinglé, états, groupes, outils, cotes | 1800 × 2200 |
| `docs/mockups/png/04-sidebar-reduced.png` | Planche de la sidebar réduite (64 px) : rail, onglet actif, chargement, infobulle | 1800 × 2200 |
| `docs/mockups/png/05-newtab.png` | Page `aero://newtab` (thème clair) : recherche, 8 favoris, 3 onglets récents | 3200 × 2080 |
| `docs/mockups/png/06-address-suggestions.png` | Barre d'adresse avec suggestions ouvertes, favori et sécurité (thème clair) | 3200 × 2080 |
| `docs/mockups/png/07-main-menu.png` | Menu principal AERO dans le thème clair (Papier) | 3200 × 2080 |
| `docs/mockups/png/08-tab-context-menu.png` | Menu contextuel d'onglet dans le thème sombre (Nuit), sidebar développée | 3200 × 2080 |

Sources HTML/CSS et licence Lucide : `docs/mockups/` (`.html`, `aero.css`, `LUCIDE_LICENSE.txt`). Les PNG ont été rendus sur macOS avec une police de repli (SF Pro à la place de Segoe UI Variable) : ils fixent la mise en page, les proportions, les couleurs et les états, pas le rendu exact des glyphes Windows.

## Risques techniques restants

Synthèse ; détail et parades en E.7.

| Risque | Impact | Traitement | Validé à |
|---|---|---|---|
| Coque Direct2D/DirectWrite : complexité, maintenance, performances non mesurées | Élevé | Prototype comparatif `windows-sys` / `windows` avec mesures ; repli GDI/GDI+ | Étape 0 |
| Barre de titre personnalisée : Snap Layouts, `Alt+Espace`, DPI, multi-écrans | Moyen | Matrice de tests E.6 ; repli barre native Windows | Étape 0 |
| Onglets CEF : coût mémoire élevé, pas de gel natif, état perdu après PARKED | Élevé | Plafond 3 `Browser` vivants, parcage, protections, tests 10/30/50 et budgets mesurés | Étape 0 puis étape 2 |
| Pont `aero://` : surface d'attaque (`cefQuery` global, frames, commandes forgées) | Élevé | Origine + frame principale + session + jeton tournant + validation Rust + CSP + journalisation | Étape 0 puis étape 4 |
| Comportement exact du schéma `aero://` et des API de `cef 158.1.1+158.0.7` (drapeaux, en-têtes) | Moyen | Prototype de l'étape 0, points marqués « à confirmer », repli par requêtes `aero://` | Étape 0 |
| Focus/clavier/IME entre coque et CEF, accessibilité UIA de la coque native | Moyen | Prototype de routage clavier, socle UIA dès l'étape 1, finitions en étape 5 | Étape 0, 1 et 5 |
| Rendu natif des icônes Lucide et fidélité des maquettes (repli SF Pro sur macOS) | Faible à moyen | Générateur SVG → géométries, cache DPI, captures de référence Windows | Étape 0, 1 et 5 |

## Points nécessitant encore mon arbitrage

Chaque ligne propose une recommandation et l'alternative principale.

| # | Sujet | Recommandation proposée | Alternative / réglage |
|---|---|---|---|
| 1 | Barre de titre | Personnalisée AERO (B.1, E.6) si les tests de l'étape 0 passent ; sinon repli automatique sur la barre native Windows | Barre native Windows dès l'étape 1 (moins de risque, identité portée par la sidebar et le nouvel onglet) |
| 2 | Thème par défaut | `Système` (suit Windows) ; choix `Système` / `Clair` / `Sombre` | `Clair` par défaut |
| 3 | Favoris dans la sidebar | Clic sur un raccourci = navigation dans l'onglet actif ; « Tout afficher » = page `aero://favorites` en grille par dossier | Clic = ouverture de la page Favoris ; liste par dossier plutôt que grille |
| 4 | Nouvel onglet | Page `aero://newtab` (marque, recherche, 8 favoris, 3 onglets récents) avec focus dans le champ de recherche | Page de nouvel onglet vide ou plus minimale |
| 5 | Fermeture du dernier onglet | Ouvre la page de nouvel onglet (la fenêtre reste ouverte) | Ferme la fenêtre |
| 6 | Restauration de session (état COLD) | Hors de la v1 : la session n'est pas persistée au-delà de la fermeture de la fenêtre | Inclure la restauration de session en v1 (fichier de session local, réouverture des onglets en PARKED) |
| 7 | Menu contextuel des pages web | Menu CEF par défaut en v1, menu natif AERO en étape 5 | Menu natif AERO dès l'étape 3 |
| 8 | Raccourci du menu principal | Aucun raccourci global dédié en v1 (bouton + `F6`/Tab) | `Alt+F` ou `Ctrl+Shift+M` |
| 9 | Indicateur de chargement | Ligne de 2 px en bas de la barre de navigation, après 150 ms | Ligne en haut de la zone de contenu |
| 10 | Page d'erreur | Page interne `aero://error` (repli technique `data:` UTF-8) | URI `data:` uniquement |
| 11 | Espaces de travail | 6 couleurs `workspace.*` (A.2), attribuées automatiquement, modifiables | Palette de couleurs libre ou étendue |
| 12 | Plafond d'onglets chauds | 1 actif + 2 chauds = 3 `Browser` vivants par fenêtre (valeur de départ ajustée après mesures E.4) | 2 `Browser` vivants (mémoire) ou 4 (rapidité) |

Le choix `windows-sys` / crate `windows`, le transport exact du pont et la valeur finale de `K_WARM` seront tranchés par les prototypes et mesures de l'étape 0, selon les critères déjà fixés (E.2.2, E.5.2, E.4.4).

**Direction validée par le propriétaire du projet ; l'implémentation a commencé par l'étape UI 1.**

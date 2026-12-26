# Procédure de test — Windows ARM64

## Tests automatiques

Le modèle (onglets, espaces, limites), la géométrie, la navigation, les préférences et les pages internes sont testés sans Windows ni CEF :

```bash
cargo test --bin aero-setup
```

Sous Windows, la même suite se lance ainsi (CEF doit déjà être en cache, donc après une première compilation) :

```powershell
. .\scripts\win\common.ps1
Import-AeroMsvcEnv -Target aarch64-pc-windows-msvc
cargo test --target aarch64-pc-windows-msvc --lib
```

Ces tests ne remplacent pas les listes ci-dessous : le dessin, le focus et CEF ne se vérifient que dans la fenêtre.

## Lancement simple

Après avoir exécuté `scripts\win\build-arm64.ps1` :

### Méthode recommandée (script PowerShell)

```powershell
powershell -ExecutionPolicy Bypass -File scripts\win\run-arm64.ps1
```

Pour ouvrir directement un site précis :

```powershell
powershell -ExecutionPolicy Bypass -File scripts\win\run-arm64.ps1 -Url "https://example.com"
```

### Options utiles pour tester

| Option | Effet |
|---|---|
| `--url=<adresse>` | Ouvre cette adresse. Si AERO tourne déjà, elle s'ouvre dans un nouvel onglet de la fenêtre existante. |
| `--demo` | Remplit la sidebar avec les onglets et le groupe des maquettes. |
| `AERO_WARM_TABS=n` | Nombre d'onglets masqués gardés vivants (2 par défaut). |
| `AERO_LOG=debug` | Journal détaillé. |

Thème, mode et largeur de la sidebar, position de la fenêtre : `%LOCALAPPDATA%\AERO\shell.conf`. Supprimer ce fichier rétablit les valeurs par défaut.

### Méthode double-clic

Ouvrez `dist\windows-arm64\AERO-Windows-ARM64\` dans l'Explorateur Windows et double-cliquez sur **`LANCER-AERO.cmd`**.
Ce lanceur synchronise le package vers `%LOCALAPPDATA%\AERO\AERO-Windows-ARM64\` puis démarre `AERO.exe` depuis le disque NTFS local (évite les lenteurs et blocages sandbox sur un dossier réseau).

Une fois copié dans `%LOCALAPPDATA%\AERO\AERO-Windows-ARM64\`, vous pouvez aussi double-cliquer directement sur **`AERO.exe`**.

## Checklist : moteur

1. **Démarrage** : la fenêtre s'ouvre sur « New tab » ; le menu ⋯ → « About AERO » affiche `ARM64`, la version CEF et l'état du sandbox, sans caractère mal encodé.
2. **Processus Chromium** : dans le Gestionnaire des tâches, vérifier la présence de plusieurs processus `AERO.exe` (principal, GPU, renderer, utility).
3. **Navigation** : `Ctrl+L`, saisir `rust-lang.org`, `Entrée` — `https://` est ajouté, l'adresse, le titre et le favicon se mettent à jour ; Retour, Suivant et Actualiser fonctionnent, et Actualiser devient Arrêter pendant le chargement.
4. **Recherche** : saisir deux mots (ex. `rust cef`), choisir le moteur avec `Tab` et valider — résultats Google.
5. **Onglets ouverts par une page** : clic du milieu, `Ctrl+clic` et `window.open` ouvrent un onglet ; une fenêtre à dimensions imposées (connexion OAuth) reste une fenêtre.
6. **Son en fond** : une vidéo lancée dans un favori continue de s'entendre pendant dix minutes sur un autre onglet, même avec dix onglets ouverts ensuite.
7. **Limite de navigateurs** : ouvrir 10 onglets — `tab_lifecycle … alive=` ne dépasse pas 3 (4 pendant un échange) ; revenir au premier onglet le recharge.
8. **Veille** : une animation ou une minuterie visible dans un onglet ralentit quand il est masqué ou que la fenêtre est réduite.
9. **Page d'erreur** : ouvrir `https://inexistant.invalid/reset/SECRET?token=SECRET#frag` — page interne, « Try again » et « Home » ; `aero.log` ne contient que `https://inexistant.invalid`.
10. **Page plantée** : terminer un processus de rendu dans le Gestionnaire des tâches — « The page stopped », puis « Try again ».
11. **Fermeture propre** : fermer la fenêtre avec la croix — tous les processus `AERO.exe` disparaissent du Gestionnaire des tâches sous quelques secondes. Sur un PC occupé à 100 % par un autre programme, compter jusqu'à 30 s : les derniers fils de Chromium ont une priorité basse.
12. **Journaux** : vérifier `%LOCALAPPDATA%\AERO\logs\aero.log` (journal applicatif logfmt, `INFO` par défaut, `AERO_LOG=debug` pour le détail) et `aero-cef.log` (messages CEF) en cas d'anomalie. La fermeture normale se termine par `session_stop code=0 duration_ms=…`.
13. **Instance unique** : lancer AERO une seconde fois, avec et sans `--url=` — aucune fenêtre Chromium n'apparaît, la fenêtre existante revient au premier plan (même réduite) et l'adresse s'ouvre dans un nouvel onglet. Journal : `instance_relaunch_received` d'un côté, `instance_already_running cef_exit_code=24` puis `session_stop code=0 reason=already_running` de l'autre.
14. **URL sensibles** : lancer avec une URL contenant des marqueurs dans les identifiants, le chemin, `;jsessionid`, la requête et le fragment (domaine inexistant), puis vérifier qu'aucun marqueur n'apparaît dans `aero.log` ni dans `aero-cef.log` et que les champs URL ne contiennent que le schéma et l'hôte.
15. **Brouillon non envoyé** : taper du texte dans une page qui demande confirmation (`beforeunload`), d'abord dans un onglet masqué, puis dans une fenêtre indépendante — la croix d'AERO montre la question à l'endroit concerné, « Cancel » garde tout, « Leave » poursuit la fermeture. Après « Cancel », fermer ce seul onglet le fait disparaître sans fermer AERO.
    - La question vient aussi avec `Ctrl+W`, un lien ou `F5` (le bouton s'appelle alors « Reload ») ; `Entrée` quitte, `Échap` et `Alt+F4` restent, et le texte suivant se tape dans la page sans recliquer.
    - Continuer à taper une phrase pendant que la question s'ouvre n'y répond pas. `Alt+F4` maintenu n'ouvre qu'une question.
    - Deux fenêtres indépendantes ouvertes par la même page, un brouillon dans chacune : la croix d'AERO les interroge l'une après l'autre, même si la seconde montrait déjà sa question.
    - Passer à un autre programme pendant la question, puis revenir par `Alt+Tab` : la question a le clavier.
    - Avec une page dont le `beforeunload` bloque plus d'une demi-seconde, Chromium ferme l'onglet sans attendre la réponse : les autres onglets et AERO doivent rester ouverts.
15. **Mémoire (observation initiale)** : noter la consommation totale de l'arbre de processus `AERO.exe` au repos et sur un site lourd.

## Checklist : coque

L'interface suit la langue de Windows, français ou anglais (ADR-039). Les noms ci-dessus sont ceux de l'anglais. Les sites, eux, s'affichent dans la première langue choisie dans Windows.

Comparer chaque point aux maquettes `docs/mockups/png/01` à `08`.

1. **Thèmes** : clair et sombre depuis le menu ⋯ ; « System » suit le réglage de Windows sans redémarrage, page interne et barre de titre comprises.
2. **Sidebar** : `Ctrl+Shift+S`, ou le bouton qui ne change pas de place, passe de dépliée à compacte puis immersive ; glisser le bord entre 240 et 320 px, double-cliquer rétablit 264 px ; l'état revient au lancement suivant.
3. **Onglets** : fermer (croix, clic du milieu, `Ctrl+W`), rouvrir (`Ctrl+Shift+T`), parcourir (`Ctrl+Tab`, `Ctrl+1` à `9`), épingler, dupliquer, déplacer vers un autre espace, fermer les autres ou ceux de droite ; replier un groupe. Un titre coupé s'affiche en entier dans une infobulle ; pendant un chargement, l'icône tourne et une ligne défile sous la barre de navigation.
4. **Menus** : principal, espaces, onglet, partie vide de la sidebar (clic droit), suggestions — au-dessus de la page, un seul à la fois ; flèches, `Entrée` et `Échap` ; un clic dehors les ferme. La ligne choisie au clavier a un anneau, celle de la souris une simple teinte.
5. **Fenêtre** : glisser par la zone vide, double-cliquer pour agrandir, survoler Agrandir pour Snap Layouts, `Win+flèches`, `Win+Z`, `Alt+Espace`, clic droit sur la barre ; taille minimale 980 × 640. Une fenêtre ancrée à gauche reprend sa moitié d'écran après `F11` deux fois ; position et taille reviennent au lancement suivant.
6. **Clavier** : `F6` et `Maj+F6` font circuler le focus entre sidebar, barre d'adresse et page ; `Tab` et les flèches parcourent la coque avec un anneau visible ; `Suppr` ferme l'onglet désigné et passe au suivant, ou au précédent si c'était le dernier, `Maj+F10` ouvre son menu ; `F11`, puis `Ctrl+L` rend la barre d'adresse ; `Échap` arrête un chargement et quitte le plein écran d'une page, dans une fenêtre indépendante aussi. Sur un nouvel onglet, taper sans cliquer remplit la barre d'adresse.
7. **Fluidité** : ouvrir, fermer et changer d'onglet en thème sombre ne montre pas d'éclair blanc.
8. **DPI** : 100, 125, 150 et 200 % ; texte net, traits de 1 px, fenêtre déplacée entre deux écrans.
9. **Accessibilité** : désactiver les effets d'animation de Windows supprime les transitions. Avec le Narrateur (`Ctrl+Win+Entrée`), la sidebar, un menu, les suggestions et le contenu de la page sont lus avec leur nom, leur rôle et leur état.
10. **Reprise** : fermer puis rouvrir AERO rend espaces, groupes, favoris et onglets ; seul le dernier onglet utilisé se recharge. Couper « Reopen my tabs » dans « Settings » ne garde que les onglets épinglés.
11. **Rangement** : glisser un onglet dans un groupe, hors d'un groupe, tout en haut (épinglé) et sur la pastille d'un autre espace ; `Ctrl+Maj+Page préc.` et `Page suiv.` font de même au clavier. En mode immersif, la souris au bord gauche fait flotter la sidebar au-dessus de la page ; elle repart quand la souris la quitte, sauf menu ouvert ou onglet tenu.
12. **Téléchargements** : pause, reprise, annulation ; un lien qui s'ouvre dans un nouvel onglet referme cet onglet et le transfert va au bout ; un programme téléchargé déclenche l'avertissement de Windows à l'ouverture.
13. **Clic droit** : page, lien, image, texte sélectionné, champ de saisie et mot mal orthographié ; « Paste and go » dans la barre d'adresse.
14. **Favoris du haut** : clic droit sur une tuile (renommer, changer l'adresse, déplacer, envoyer dans un autre espace, retirer) ; glisser une tuile pour la ranger ; glisser un onglet sur la grille l'ajoute à l'endroit visé et le laisse dans la liste. Au clavier : `F6`, flèches, `Maj+F10` pour le menu, `Suppr` pour retirer. La page Favoris suit chaque changement.
15. **Allures** : le planeur en bas de la sidebar, `Ctrl+Shift+G` ou « Settings » passent de « Cruise » à « Glide ». En Glide : fond opaque, aucun mouvement, planeur bleu ; un onglet quitté depuis une minute est déchargé et son icône pâlit, sauf s'il joue un son, filme ou garde un texte tapé. Réduire la fenêtre plus d'une minute décharge aussi la page affichée, qui revient à la restauration. L'allure est gardée au lancement suivant.

## Checklist : recherche par IA et assistant

1. **Barre** : les prédictions du moteur arrivent pendant la frappe et ne déplacent jamais la ligne choisie ; `Tab` change la destination, la première ligne dit ce que fera `Entrée`. Taper un e-mail, un numéro ou une adresse : aucune prédiction.
2. **Réponse** : sans compte, les sources s'affichent puis « Connecter ». Après l'accord d'OpenRouter, la réponse s'écrit d'elle-même ; chaque numéro ouvre sa source. Fermer puis rouvrir AERO : la question est là, rien n'est reposé.
3. **Assistant** : `Ctrl+Shift+A` sur un article, un produit, une documentation ; résumer, demander un détail, puis comparer avec un produit absent de la page. La croix de la pastille retire la page. `F11` cache le panneau et le rend.
4. **Limites** : couper le réseau, arrêter une réponse, dépasser 50 questions, tomber sur des modèles saturés — un message clair et une autre voie à chaque fois ; Google IA et ChatGPT s'ouvrent avec la question, jamais avec la page.
5. **Google IA et ChatGPT** : toujours proposés dans la barre, la page Nouvel onglet et sous la question. Sans compte, chacun répond tout de suite ; ChatGPT connecté, la question est remplie, il reste à appuyer sur `Entrée`.
6. **Connecté à Google** : ouvrir ChatGPT, puis un site qui propose « Continuer en tant que… » (Reddit, Notion). AERO reste ouvert, le site montre son bouton de connexion.

## Checklist : installation, accueil, mots de passe

1. **Ouverture** : l'encre traverse l'écran et ouvre la carte, avec le son, joué une seule fois. Les textes sont en français si Windows est en français, en anglais sinon. `Entrée` installe, `Échap` ferme, `Tab` entoure la commande choisie. Sans les animations de Windows : ni film ni son, l'image est fixe.
2. **Installation** : le pourcentage ne recule jamais et finit à 100 % ; la fenêtre reste fixe et l'encre n'en sort pas. À la fin, la carte s'envole : une vague y découvre la page d'AERO, la barre latérale se déplie, sans éclair, ni saut quand l'installateur s'efface, ni arrêt visible, sans second son. AERO a le clavier dès la fin de l'envol, et garde sa taille s'il était agrandi. Recommencer en passant à un autre programme pendant la copie : ni envol, ni clavier pris. Recommencer sans les animations de Windows : la carte garde son encre et son logo, immobiles. AERO est dans « Applications installées », le menu Démarrer et, si la case est cochée, sur le bureau.
3. **AERO ouvert** : relancer l'installateur propose de le fermer, puis continue.
4. **Accueil** : sept étapes, toutes facultatives ; « Continuer avec Google » ouvre la page d'OpenRouter, passe seul chez Google et ne coche rien ; `Précédent` depuis Google laisse la main ; après l'accord, l'accueil revient et dit « Compte connecté » ; l'encre est lisse, sans stries, et contourne le logo ; `Précédent` et `Suivant` du clavier passent de l'une à l'autre ; thèmes clair et sombre ; couleur, transparence, grain et densité se voient tout de suite ; Glide arrête l'encre.
5. **Import** : chaque navigateur trouvé, ouvert ou fermé ; un fichier HTML choisi à la main ; importer deux fois n'ajoute rien.
6. **Mots de passe** : import d'un CSV, proposition d'enregistrer après une connexion, remplissage, « Suggest a password », Windows Hello, copie effacée du presse-papiers, export. Rien n'est proposé sur un sous-domaine différent, ni dans un cadre d'un autre site.
7. **Mise à jour** : `off`, à la main et automatique depuis les Paramètres ; le profil est intact après l'échange.
8. **Retrait** : les données restent si la case n'est pas cochée ; sinon le profil, les favoris et les mots de passe disparaissent, et rien d'autre du dossier.

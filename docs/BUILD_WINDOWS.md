# Compilation Windows — ARM64 et x64

## Emplacements

Les sources peuvent rester n'importe où, même sur un dossier réseau. Pour compiler et lancer depuis un disque local, les scripts `scripts\win\*.ps1` placent automatiquement :

| Données | Emplacement Windows par défaut |
|---|---|
| Artefacts Cargo (`CARGO_TARGET_DIR`) | `%LOCALAPPDATA%\AERO-Build\target` |
| Cache binaires CEF (`CEF_PATH`) | `%LOCALAPPDATA%\AERO-Build\cef` |
| Exécution locale sandboxée | `%LOCALAPPDATA%\AERO\AERO-Windows-ARM64` |
| Profil Chromium & logs | `%LOCALAPPDATA%\AERO\profile`, `logs\aero.log` (applicatif) et `logs\aero-cef.log` (CEF) |
| Packages finaux | `<Aero>\dist\windows-arm64\` et `<Aero>\dist\windows-x64\` |

Pour surcharger un chemin sans modifier les scripts, copiez `config\aero.env.example.ps1` vers `config\aero.env.ps1` (ignoré par Git).

## Prérequis Windows

Outils installés et vérifiés sous Windows 11 ARM64 (build 26300) :
- `rustup 1.29.4`, `rustc 1.100.1`, cibles `aarch64-pc-windows-msvc` et `x86_64-pc-windows-msvc`.
- `git 2.56.1.windows.2`.
- Visual Studio 2022 Build Tools (composants `VC.Tools.ARM64`, `VC.Tools.x86.x64` et `cmake.exe` intégré).
- **LLVM 23.1.7 (`woa64`)** (`clang-cl.exe`, requis par `aws-lc-sys` lors du build sous Windows ARM64).

Pour diagnostiquer ou réinstaller automatiquement sur une nouvelle machine :

```powershell
powershell -ExecutionPolicy Bypass -File scripts\win\setup-tools.ps1 -Install
```

> **Note de volume** : Visual Studio Build Tools représente plusieurs Go, LLVM quelques centaines de Mo, et le premier téléchargement CEF (`158.0.7`) pour chaque architecture pèse ~200+ Mo (mis en cache dans `%LOCALAPPDATA%\AERO-Build\cef`).

## 1. Compiler Windows ARM64 (cible de développement)

Ouvrez un nouveau terminal PowerShell après l'installation des outils :

```powershell
# Debug (compilation plus rapide pour les tests)
powershell -ExecutionPolicy Bypass -File scripts\win\build-arm64.ps1

# Release (optimisé)
powershell -ExecutionPolicy Bypass -File scripts\win\build-arm64.ps1 -Profile release
```

Sortie vérifiée : `dist\windows-arm64\AERO-Windows-ARM64\`. En `release`, l'installateur s'ajoute à côté : `AERO-Setup-arm64.exe`, ou `AERO-Setup-x64.exe` pour l'autre architecture. Compter deux à trois minutes de compression.

## 2. Compiler Windows x64 (cible de production)

Deux façons de compiler :
- **En compilation croisée** depuis Windows ARM64 si le composant `Microsoft.VisualStudio.Component.VC.Tools.x86.x64` (`vcvarsall.bat arm64_amd64`) est installé. C'est la seule essayée à ce jour.
- **Nativement** sur un PC Windows x64 disposant de Rust + CMake + VS Build Tools (`VC.Tools.x86.x64`).

```powershell
powershell -ExecutionPolicy Bypass -File scripts\win\build-x64.ps1 -Profile release
```

Sortie vérifiée : `dist\windows-x64\AERO-Windows-x64\`.

> **Statut réel** : la version **Windows ARM64** (`debug` et `release`) est compilée, packagée (`dist\windows-arm64\AERO-Windows-ARM64\`) et testée en local (`%LOCALAPPDATA%\AERO\AERO-Windows-ARM64\`). La version **Windows x64** est compilée en croisé (`debug` et `release`), packagée (`dist\windows-x64\AERO-Windows-x64\`) et a été lancée sous l'émulation x64 de Windows ARM64 : démarrage avec sandbox, navigation, sidebar, menu et fermeture. Ce n'est pas une validation x64 : elle reste à essayer sur un vrai PC x64.

## Installateur et publication

`package.ps1` prend `aero-setup.exe`, lui donne l'icône d'AERO et ajoute le package à sa suite (`--pack <dossier> <sortie>`), sans symboles de débogage ni langues inutilisées.

| Commande | Effet |
| --- | --- |
| `AERO-Setup.exe` | Ouvre la fenêtre et installe dans `%LOCALAPPDATA%\Programs\AERO` |
| `--update <pid> [--reopen]` | Attend la fin de cet AERO, le remplace, et le rouvre si demandé |
| `--uninstall` | Se copie dans le dossier temporaire, puis propose de retirer AERO |

AERO cherche ses mises à jour dans la dernière publication GitHub. Pour en faire une :

1. Augmenter `version` dans `Cargo.toml`. Si `Cargo.lock` a changé, refaire les licences : `python3 -I scripts/licences.py`. Compiler les deux architectures en `release`.
2. Créer une publication dont l'étiquette est cette version (`v0.6.0`), sans la marquer « pre-release ».
3. Y joindre `AERO-Setup-arm64.exe` et `AERO-Setup-x64.exe`, sous ces noms : AERO choisit le sien, et GitHub calcule l'empreinte qu'il vérifie.

## Option de diagnostic sans sandbox

En cas de blocage technique isolé du sandbox pendant un débogage, un build temporaire peut être généré explicitement :

```powershell
powershell -ExecutionPolicy Bypass -File scripts\win\build-arm64.ps1 -NoSandbox
```

Ne jamais distribuer un package généré avec `-NoSandbox`.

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

Sortie vérifiée : `dist\windows-arm64\AERO-Windows-ARM64\`.

## 2. Compiler Windows x64 (cible de production)

Deux façons de compiler :
- **En compilation croisée** depuis Windows ARM64 si le composant `Microsoft.VisualStudio.Component.VC.Tools.x86.x64` (`vcvarsall.bat arm64_amd64`) est installé. C'est la seule essayée à ce jour.
- **Nativement** sur un PC Windows x64 disposant de Rust + CMake + VS Build Tools (`VC.Tools.x86.x64`).

```powershell
powershell -ExecutionPolicy Bypass -File scripts\win\build-x64.ps1 -Profile release
```

Sortie vérifiée : `dist\windows-x64\AERO-Windows-x64\`.

> **Statut réel** : la version **Windows ARM64** (`debug` et `release`) est compilée, packagée (`dist\windows-arm64\AERO-Windows-ARM64\`) et testée en local (`%LOCALAPPDATA%\AERO\AERO-Windows-ARM64\`). La version **Windows x64** est compilée en croisé (`debug` et `release`), packagée (`dist\windows-x64\AERO-Windows-x64\`) et a été lancée sous l'émulation x64 de Windows ARM64 : démarrage avec sandbox, navigation, sidebar, menu et fermeture. Ce n'est pas une validation x64 : elle reste à essayer sur un vrai PC x64.

## Option de diagnostic sans sandbox

En cas de blocage technique isolé du sandbox pendant un débogage, un build temporaire peut être généré explicitement :

```powershell
powershell -ExecutionPolicy Bypass -File scripts\win\build-arm64.ps1 -NoSandbox
```

Ne jamais distribuer un package généré avec `-NoSandbox`.

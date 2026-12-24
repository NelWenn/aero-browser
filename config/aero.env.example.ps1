# Modèle de configuration locale Windows pour les scripts AERO.
# Copiez ce fichier vers config/aero.env.ps1 pour surcharger les chemins par défaut.
# aero.env.ps1 est ignoré par Git.

# Répertoire local des artefacts Cargo (recommandé : disque local Windows)
$env:AERO_CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA "AERO-Build\target"

# Cache local partagé des binaires CEF précompilés (organisés automatiquement par version et architecture)
$env:AERO_CEF_PATH = Join-Path $env:LOCALAPPDATA "AERO-Build\cef"

# Dossier local d'exécution Windows (évite les problèmes de performances et de sandbox sur un dossier réseau)
$env:AERO_LOCAL_RUN_DIR = Join-Path $env:LOCALAPPDATA "AERO"

# Dossier de sortie des packages prêts à distribuer (dans le dépôt par défaut : Aero\dist)
# $env:AERO_DIST_DIR = ""

# URL de démarrage par défaut optionnelle (sinon page interne AERO)
# $env:AERO_START_URL = "https://www.wikipedia.org/"

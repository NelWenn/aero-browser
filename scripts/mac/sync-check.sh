#!/usr/bin/env bash
set -euo pipefail

# Vérification légère côté macOS (sans compiler Chromium ni télécharger les binaires CEF).
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

echo "=== Vérification rapide AERO (macOS) ==="
echo "Racine : $ROOT_DIR"
find src scripts config docs assets -maxdepth 3 -type f | sort
echo "---"
cargo --version
rustc --version
rustup target list --installed
echo "---"
# CEF n'est compilé que pour Windows : le reste du code se teste ici, sans rien télécharger de Chromium.
cargo test --bin aero-setup
echo "Compilez et testez sous Windows avec scripts\\win\\build-arm64.ps1."

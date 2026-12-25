# Assets AERO

- `icons/lucide/` : SVG officiels de [Lucide](https://lucide.dev) 1.94.0 et leur licence (`LUCIDE_LICENSE.txt`). `build.rs` les convertit en tracés Rust ; ne pas les modifier. Pour ajouter une icône, déposer son SVG officiel ici : son nom de fichier devient celui de la variante Rust.

- `icons/aero/` : les deux formes du logo et le planeur de l'allure « Glide », dans la même grille de 24. Même conversion.
- `brand/` : logo, nom et icône Windows. Règles d'emploi : [docs/BRAND.md](../docs/BRAND.md). `aero.ico` est posée sur `AERO.exe` par `scripts/win/set-icon.ps1` pendant l'empaquetage.

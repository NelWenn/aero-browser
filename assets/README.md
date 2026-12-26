# Assets AERO

- `icons/lucide/` : SVG officiels de [Lucide](https://lucide.dev) 1.94.0 et leur licence (`LUCIDE_LICENSE.txt`). `build.rs` les convertit en tracés Rust ; ne pas les modifier. Pour ajouter une icône, déposer son SVG officiel ici : son nom de fichier devient celui de la variante Rust.

- `icons/aero/` : les deux formes du logo et le planeur de l'allure « Glide », dans la même grille de 24. Même conversion.
- `icons/sites/`: colour marks of a few well-known websites, redrawn by hand on the same 24 grid, one `<path fill="#RRGGBB">` per layer (even-odd holes). They only identify the sites they stand for in tabs, favourites and suggestions. **They are trademarks of their respective owners (Google, Figma, Spotify, Amazon), are not covered by AERO's GPL licence, and imply no affiliation or endorsement.** To add one, drop its SVG here, then name its exact host in `src/ui/tiles.rs`.
- `brand/` : logo, nom et icône Windows. Règles d'emploi : [docs/BRAND.md](../docs/BRAND.md). `aero.ico` est posée sur `AERO.exe` par `scripts/win/set-icon.ps1` pendant l'empaquetage.

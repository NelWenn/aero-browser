//! Table Lucide générée au build (voir build.rs) et métadonnées.

#[derive(Clone, Copy, Debug)]
pub enum IconCmd {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

include!(concat!(env!("OUT_DIR"), "/lucide_icons.rs"));

/// Noms des icônes exposées par le prototype (ordre de la table générée).
pub static ICON_NAMES: &[&str] = &[
    "arrow-left",
    "arrow-right",
    "copy",
    "minus",
    "panel-left",
    "plus",
    "refresh-cw",
    "search",
    "settings",
    "square",
    "x",
];

/// Les huit icônes explicitement demandées pour l'étape 0.
pub static REQUIRED_ICONS: &[&str] = &[
    "panel-left",
    "plus",
    "x",
    "arrow-left",
    "arrow-right",
    "refresh-cw",
    "search",
    "settings",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_icons_are_generated() {
        for name in REQUIRED_ICONS {
            let found = LUCIDE_ICONS.iter().find(|(n, _)| n == name);
            assert!(found.is_some(), "icône manquante : {name}");
            assert!(!found.unwrap().1.is_empty());
        }
        for (name, cmds) in LUCIDE_ICONS {
            assert!(ICON_NAMES.contains(name), "nom absent de ICON_NAMES : {name}");
            assert!(cmds.len() >= 2, "géométrie vide pour {name}");
        }
    }
}

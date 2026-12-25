//! Préférences de la coque : thème, sidebar, position de la fenêtre, réglages.
//!
//! Fichier texte `clé=valeur` dans `%LOCALAPPDATA%\AERO\shell.conf`. Toute valeur absente
//! ou invalide reprend son défaut : un fichier abîmé n'empêche jamais le démarrage.

use std::fs;
use std::io;
use std::path::Path;

use super::state::{Flight, Options, SIDEBAR_DEFAULT, SIDEBAR_RANGE, SidebarMode};
use crate::navigation::Engine;
use crate::ui::theme::ThemeMode;

/// Rectangle de la fenêtre restaurée, en pixels écran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs {
    pub theme: ThemeMode,
    pub sidebar: SidebarMode,
    pub sidebar_width: f32,
    pub options: Options,
    pub window: Option<Placement>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            sidebar: SidebarMode::Expanded,
            sidebar_width: SIDEBAR_DEFAULT,
            options: Options::default(),
            window: None,
        }
    }
}

impl Prefs {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        write(path, &self.serialize())
    }

    fn parse(text: &str) -> Self {
        let mut prefs = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            let value = value.trim();
            match key.trim() {
                "theme" => {
                    prefs.theme = ThemeMode::ALL
                        .into_iter()
                        .find(|m| m.key() == value)
                        .unwrap_or(prefs.theme);
                }
                "sidebar" => {
                    prefs.sidebar = SidebarMode::ALL
                        .into_iter()
                        .find(|m| m.key() == value)
                        .unwrap_or(prefs.sidebar);
                }
                "sidebar_width" => {
                    if let Some(width) = value.parse::<f32>().ok().filter(|w| w.is_finite()) {
                        prefs.sidebar_width = width.clamp(SIDEBAR_RANGE.0, SIDEBAR_RANGE.1);
                    }
                }
                "flight" => {
                    prefs.options.flight = Flight::ALL
                        .into_iter()
                        .find(|f| f.key() == value)
                        .unwrap_or(prefs.options.flight);
                }
                "restore" => prefs.options.restore = value != "0",
                "history" => prefs.options.history = value != "0",
                "ask" => prefs.options.ask = value == "1",
                "engine" => {
                    prefs.options.engine = Engine::ALL
                        .into_iter()
                        .find(|e| e.label() == value)
                        .unwrap_or(prefs.options.engine);
                }
                "window" => prefs.window = parse_placement(value),
                _ => {}
            }
        }
        prefs
    }

    fn serialize(&self) -> String {
        let mut out = format!(
            "theme={}\nsidebar={}\nsidebar_width={}\nflight={}\nrestore={}\nhistory={}\nask={}\nengine={}\n",
            self.theme.key(),
            self.sidebar.key(),
            self.sidebar_width,
            self.options.flight.key(),
            u8::from(self.options.restore),
            u8::from(self.options.history),
            u8::from(self.options.ask),
            self.options.engine.label(),
        );
        if let Some(w) = self.window {
            out += &format!(
                "window={},{},{},{},{}\n",
                w.x, w.y, w.width, w.height, w.maximized as u8
            );
        }
        out
    }
}

/// Écrit puis renomme : une coupure ne laisse pas un fichier tronqué.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    let temp = path.with_extension("tmp");
    fs::write(&temp, text)?;
    fs::rename(&temp, path)
}

fn parse_placement(value: &str) -> Option<Placement> {
    let numbers: Vec<i32> = value
        .split(',')
        .map(|n| n.trim().parse().ok())
        .collect::<Option<_>>()?;
    let &[x, y, width, height, maximized] = numbers.as_slice() else {
        return None;
    };
    let sane = (200..=20_000).contains(&width)
        && (200..=20_000).contains(&height)
        && (-60_000..=60_000).contains(&x)
        && (-60_000..=60_000).contains(&y);
    sane.then_some(Placement {
        x,
        y,
        width,
        height,
        maximized: maximized != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_survives_garbage() {
        let prefs = Prefs {
            theme: ThemeMode::Dark,
            sidebar: SidebarMode::Rail,
            sidebar_width: 300.0,
            options: Options {
                flight: Flight::Glide,
                restore: false,
                history: false,
                ask: true,
                engine: Engine::Qwant,
            },
            window: Some(Placement {
                x: -1200,
                y: 40,
                width: 1360,
                height: 860,
                maximized: true,
            }),
        };
        assert_eq!(Prefs::parse(&prefs.serialize()), prefs);
        assert_eq!(
            Prefs::parse("theme=rose\nsidebar\nsidebar_width=NaN\nwindow=1,2,3\n\u{0}"),
            Prefs::default()
        );
        assert_eq!(Prefs::parse("sidebar_width=9999").sidebar_width, 320.0);
        assert_eq!(Prefs::parse("window=0,0,1,1,0").window, None);
    }
}

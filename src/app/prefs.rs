//! Préférences de la coque : thème, sidebar, position de la fenêtre, réglages.
//!
//! Fichier texte `clé=valeur` dans `%LOCALAPPDATA%\AERO\shell.conf`. Toute valeur absente
//! ou invalide reprend son défaut : un fichier abîmé n'empêche jamais le démarrage.

use std::fs;
use std::io;
use std::path::Path;

use super::state::{Flight, Options, SIDEBAR_DEFAULT, SIDEBAR_RANGE, SidebarMode, Updates};
use crate::ai::Finder;
use crate::lang::Language;
use crate::navigation::Engine;
use crate::ui::theme::{ThemeMode, parse_hex};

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
        write(path, self.serialize())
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
                "language" => {
                    prefs.options.language = Language::ALL
                        .into_iter()
                        .find(|l| l.key() == value)
                        .unwrap_or(prefs.options.language);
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
                "finder" => {
                    prefs.options.finder = Finder::ALL
                        .into_iter()
                        .find(|f| f.key() == value)
                        .unwrap_or(prefs.options.finder);
                }
                "predict" => prefs.options.predict = value != "0",
                "accent" => prefs.options.look.accent = parse_hex(value),
                "clarity" => {
                    prefs.options.look.clarity = percent(value, prefs.options.look.clarity)
                }
                "grain" => prefs.options.look.grain = percent(value, prefs.options.look.grain),
                "compact" => prefs.options.look.compact = value == "1",
                "passwords" => prefs.options.passwords = value != "0",
                "hello" => prefs.options.hello = value != "0",
                "updates" => {
                    prefs.options.updates = Updates::ALL
                        .into_iter()
                        .find(|u| u.key() == value)
                        .unwrap_or(prefs.options.updates);
                }
                "ads" => prefs.options.ads = value != "0",
                "cookies" => prefs.options.cookies = value != "0",
                "danger" => prefs.options.danger = value != "0",
                "window" => prefs.window = parse_placement(value),
                _ => {}
            }
        }
        prefs
    }

    fn serialize(&self) -> String {
        let mut out = format!(
            "theme={}\nsidebar={}\nsidebar_width={}\nlanguage={}\nflight={}\nrestore={}\nhistory={}\nask={}\nengine={}\nfinder={}\npredict={}\n",
            self.theme.key(),
            self.sidebar.key(),
            self.sidebar_width,
            self.options.language.key(),
            self.options.flight.key(),
            u8::from(self.options.restore),
            u8::from(self.options.history),
            u8::from(self.options.ask),
            self.options.engine.label(),
            self.options.finder.key(),
            u8::from(self.options.predict),
        );
        let look = self.options.look;
        out += &format!(
            "accent={}\nclarity={}\ngrain={}\ncompact={}\n",
            look.accent
                .map_or("space".into(), |hex| format!("{hex:06X}")),
            look.clarity,
            look.grain,
            u8::from(look.compact),
        );
        out += &format!(
            "passwords={}\nhello={}\nupdates={}\n",
            u8::from(self.options.passwords),
            u8::from(self.options.hello),
            self.options.updates.key(),
        );
        out += &format!(
            "ads={}\ncookies={}\ndanger={}\n",
            u8::from(self.options.ads),
            u8::from(self.options.cookies),
            u8::from(self.options.danger),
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

/// Pourcentage, ou `fallback` si ce n'en est pas un.
fn percent(value: &str, fallback: u8) -> u8 {
    value.parse().ok().filter(|n| *n <= 100).unwrap_or(fallback)
}

/// Écrit puis renomme : une coupure ne laisse pas un fichier tronqué.
pub fn write(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    let temp = path.with_extension("tmp");
    fs::write(&temp, content)?;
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
    use crate::ui::theme::Look;

    #[test]
    fn round_trips_and_survives_garbage() {
        let prefs = Prefs {
            theme: ThemeMode::Dark,
            sidebar: SidebarMode::Rail,
            sidebar_width: 300.0,
            options: Options {
                language: Language::French,
                flight: Flight::Glide,
                restore: false,
                history: false,
                ask: true,
                engine: Engine::Qwant,
                finder: Finder::ChatGpt,
                predict: false,
                look: Look {
                    accent: Some(0x00FF88),
                    clarity: 0,
                    grain: 100,
                    compact: true,
                },
                passwords: false,
                hello: false,
                updates: Updates::Notify,
                ads: false,
                cookies: false,
                danger: false,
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
            Prefs::parse(
                "theme=rose\nsidebar\nlanguage=de\nsidebar_width=NaN\nwindow=1,2,3\naccent=+12345\ngrain=101\n\u{0}"
            ),
            Prefs::default()
        );
        assert_eq!(Prefs::parse("sidebar_width=9999").sidebar_width, 320.0);
        assert_eq!(Prefs::parse("window=0,0,1,1,0").window, None);
    }
}

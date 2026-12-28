//! Raccourcis clavier, identiques que le focus soit dans la page, la barre d'adresse ou la
//! coque (docs/UI_DESIGN.md, section D).

use super::state::Command;
use crate::navigation::Page;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Codes de touches virtuelles Windows (valeurs stables de `winuser.h`).
mod vk {
    pub const TAB: u16 = 0x09;
    pub const PAGE_UP: u16 = 0x21;
    pub const PAGE_DOWN: u16 = 0x22;
    pub const LEFT: u16 = 0x25;
    pub const RIGHT: u16 = 0x27;
    pub const F4: u16 = 0x73;
    pub const F5: u16 = 0x74;
    pub const F6: u16 = 0x75;
    pub const F11: u16 = 0x7A;
    pub const COMMA: u16 = 0xBC;
}

/// Commande associée, ou `None` si la touche appartient à la page.
///
/// `Ctrl+Alt` est ignoré : c'est `AltGr`, indispensable aux claviers français.
pub fn shortcut(key: u16, mods: Mods) -> Option<Command> {
    let Mods { ctrl, shift, alt } = mods;
    let letter = u8::try_from(key)
        .ok()
        .filter(|k| k.is_ascii_alphanumeric())
        .map(char::from);
    Some(match (ctrl, shift, alt) {
        (true, false, false) => match (letter, key) {
            (Some('T'), _) => Command::NewTab,
            (Some('W'), _) | (_, vk::F4) => Command::CloseActive,
            (Some('L'), _) => Command::FocusAddress,
            (Some('R'), _) => Command::Reload { hard: false },
            (Some('D'), _) => Command::ToggleFavorite,
            (Some('H'), _) => Command::OpenPage(Page::History),
            (Some('J'), _) => Command::OpenPage(Page::Downloads),
            (_, vk::COMMA) => Command::OpenPage(Page::Settings),
            (Some('9'), _) => Command::ActivateLast,
            (Some(digit @ '1'..='8'), _) => Command::ActivateIndex(digit as usize - '1' as usize),
            (_, vk::TAB) => Command::Cycle { back: false },
            _ => return None,
        },
        (true, true, false) => match (letter, key) {
            (Some('T'), _) => Command::ReopenClosed,
            (Some('N'), _) => Command::OpenPrivate,
            (Some('S'), _) => Command::CycleSidebar,
            (Some('G'), _) => Command::ToggleFlight,
            (Some('R'), _) => Command::Reload { hard: true },
            (Some('O'), _) => Command::OpenPage(Page::Favorites),
            (Some('C'), _) => Command::CopyAddress,
            (Some('A'), _) => Command::ToggleAssistant,
            (_, vk::PAGE_UP) => Command::ShiftTab { back: true },
            (_, vk::PAGE_DOWN) => Command::ShiftTab { back: false },
            (_, vk::TAB) => Command::Cycle { back: true },
            _ => return None,
        },
        (false, false, true) => match (letter, key) {
            (Some('D'), _) => Command::FocusAddress,
            (_, vk::LEFT) => Command::Back,
            (_, vk::RIGHT) => Command::Forward,
            _ => return None,
        },
        (false, shift, false) => match key {
            vk::F5 => Command::Reload { hard: shift },
            vk::F6 => Command::CycleFocus { back: shift },
            vk::F11 if !shift => Command::ToggleFullscreen,
            _ => return None,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_text_editing_and_altgr_to_the_page() {
        let ctrl = Mods {
            ctrl: true,
            ..Mods::default()
        };
        let altgr = Mods {
            ctrl: true,
            alt: true,
            shift: false,
        };
        for key in *b"ACVXZYFBIUPS" {
            assert_eq!(shortcut(key.into(), ctrl), None, "Ctrl+{}", key as char);
        }
        for key in 0..=255 {
            assert_eq!(shortcut(key, altgr), None);
        }
        assert_eq!(shortcut(b'T'.into(), Mods::default()), None);
        assert_eq!(shortcut(b'T'.into(), ctrl), Some(Command::NewTab));
        assert_eq!(shortcut(b'8'.into(), ctrl), Some(Command::ActivateIndex(7)));
        assert_eq!(
            shortcut(vk::COMMA, ctrl),
            Some(Command::OpenPage(Page::Settings))
        );
        let both = Mods {
            shift: true,
            ..ctrl
        };
        assert_eq!(shortcut(b'A'.into(), both), Some(Command::ToggleAssistant));
        assert_eq!(
            shortcut(
                vk::F6,
                Mods {
                    shift: true,
                    ..Mods::default()
                }
            ),
            Some(Command::CycleFocus { back: true })
        );
    }
}

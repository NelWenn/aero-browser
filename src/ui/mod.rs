//! Interface native de la coque AERO.
//!
//! `theme`, `glass`, `icons`, `tiles`, `layout`, `menu`, `tips`, `view`, `anim` et `shadow` sont purs
//! et testables sur toute plateforme ; `render`, `shell` et `popup` dessinent avec Direct2D.

pub mod anim;
pub mod glass;
pub mod icons;
pub mod layout;
pub mod menu;
#[cfg(windows)]
pub mod popup;
#[cfg(windows)]
pub mod render;
pub mod shadow;
#[cfg(windows)]
pub mod shell;
pub mod theme;
pub mod tiles;
pub mod tips;
pub mod view;

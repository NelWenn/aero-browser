//! Fenêtres natives de la coque : fenêtre principale, champ d'adresse, surfaces flottantes.
//!
//! Traduit les messages Win32 en commandes du modèle. Ne connaît pas CEF : la page n'est
//! ici qu'un rectangle réservé.

mod accessibility;
mod address;
mod audio;
pub mod clipboard;
pub mod clock;
mod loading;
pub mod popup;
pub mod screen;
pub mod system;
pub mod util;
pub mod win32;

pub use win32::MainWindow;

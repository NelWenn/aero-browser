//! Logique de l'application : modèle, raccourcis, suggestions, préférences. Seul
//! `controller` touche à Windows et au moteur ; le reste est pur et testé partout.

#[cfg(windows)]
pub mod assistant;
pub mod calendar;
#[cfg(windows)]
pub mod controller;
pub mod dates;
pub mod files;
pub mod home;
pub mod icons;
#[cfg(windows)]
pub mod keeper;
pub mod prefs;
pub mod shortcuts;
pub mod state;
pub mod suggest;
pub mod weather;
#[cfg(windows)]
pub mod widgets;

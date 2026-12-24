//! Paramètres locaux et résolution des répertoires d'exécution.
//!
//! Conçu pour être remplacé ou enrichi ultérieurement par une persistance SQLite
//! sans modifier le moteur CEF ni la fenêtre native. Les préférences de la coque
//! (thème, barre latérale, position) sont dans `app::prefs`.

use std::fs;
use std::path::PathBuf;

/// Moteur fixé par `Cargo.toml` (un test vérifie l'accord). Recopié ici car ce module se compile
/// aussi sans CEF.
pub const ENGINE: &str = "CEF 158.0.7 · Chromium 158.0.8127.108";

/// Configuration runtime lue au démarrage.
#[derive(Debug, Clone)]
pub struct AeroSettings {
    /// Répertoire racine local pour le profil Chromium, caches et cookies.
    /// Doit impérativement résider sur un disque NTFS local (jamais sur `\\Mac\...`).
    pub root_cache_path: PathBuf,
    /// Répertoire local des journaux (`%LOCALAPPDATA%\AERO\logs`).
    pub log_dir: PathBuf,
    /// Fichier journal CEF (avertissements et erreurs).
    pub log_file: PathBuf,
    /// Fichier journal applicatif AERO (logfmt, niveau via `AERO_LOG`).
    pub app_log_file: PathBuf,
    /// Préférences de la coque (thème, barre latérale, position de la fenêtre).
    pub shell_file: PathBuf,
    /// Adresse à ouvrir au démarrage (si `None`, page Nouvel onglet).
    pub initial_url: Option<String>,
    /// Onglets d'arrière-plan gardés vivants (`AERO_WARM_TABS`), sinon la valeur du modèle.
    pub warm_tabs: Option<usize>,
    /// Remplit la barre latérale avec les onglets des maquettes (`--demo`).
    pub demo: bool,
    /// Langue préférée pour Chromium / CEF.
    pub locale: String,
    /// Liste de langues HTTP Accept-Language.
    pub accept_language_list: String,
}

impl AeroSettings {
    /// Construit la configuration par défaut à partir des variables d'environnement.
    pub fn load(cli_url: Option<String>, demo: bool) -> Self {
        let base_dir = default_local_data_dir();
        let root_cache_path = base_dir.join("profile");
        let log_dir = base_dir.join("logs");
        let log_file = log_dir.join("aero-cef.log");
        let app_log_file = log_dir.join("aero.log");
        let shell_file = base_dir.join("shell.conf");

        // Création best-effort des répertoires locaux ; CEF journalisera si un chemin échoue.
        let _ = fs::create_dir_all(&root_cache_path);
        let _ = fs::create_dir_all(&log_dir);

        let initial_url = cli_url.filter(|s| !s.trim().is_empty()).or_else(|| {
            std::env::var("AERO_START_URL")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });

        Self {
            root_cache_path,
            log_dir,
            log_file,
            app_log_file,
            shell_file,
            initial_url,
            warm_tabs: std::env::var("AERO_WARM_TABS")
                .ok()
                .and_then(|n| n.trim().parse().ok()),
            demo,
            locale: "fr".to_string(),
            accept_language_list: "fr-FR,fr,en-US,en".to_string(),
        }
    }
}

/// Retourne le répertoire de données local d'AERO (`%LOCALAPPDATA%\AERO` sous Windows).
pub fn default_local_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("AERO");
        }
        if let Some(user) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(user)
                .join("AppData")
                .join("Local")
                .join("AERO");
        }
    }

    std::env::temp_dir().join("aero-browser")
}

/// Retourne le nom lisible de l'architecture compilée (utilisé dans les diagnostics).
pub const fn target_arch_label() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "ARM64"
    } else if cfg!(target_arch = "x86_64") {
        "x64"
    } else {
        std::env::consts::ARCH
    }
}

/// Indique si le sandbox CEF est activé à la compilation.
pub const fn is_sandbox_enabled() -> bool {
    cfg!(feature = "sandbox")
}

#[cfg(test)]
mod tests {
    #[test]
    fn displayed_engine_matches_the_pinned_dependency() {
        let manifest = include_str!("../Cargo.toml");
        let mut parts = super::ENGINE
            .split(" · ")
            .map(|part| part.split_once(' ').unwrap().1);
        assert!(manifest.contains(&format!("+{}\"", parts.next().unwrap())));
        assert!(manifest.contains(&format!("chromium-{}", parts.next().unwrap())));
    }
}

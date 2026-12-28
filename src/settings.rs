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

/// Textes que Chromium affiche lui-même, quand AERO est en anglais puis en français.
// ponytail: fixés à l'ouverture d'AERO, Chromium ne change pas de langue en route ; dessiner nous-mêmes
// ses boîtes de dialogue si cela gêne.
pub const LOCALES: [&str; 2] = ["en-GB", "fr"];

/// Configuration runtime lue au démarrage.
#[derive(Debug, Clone)]
pub struct AeroSettings {
    /// Répertoire racine local pour le profil Chromium, caches et cookies.
    /// Doit impérativement résider sur un disque NTFS local (jamais sur un partage réseau).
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
    /// Fenêtre privée (`--private`) : un autre processus, qui n'écrit rien de ce qu'on y fait.
    pub private: bool,
}

impl AeroSettings {
    /// Construit la configuration par défaut à partir des variables d'environnement.
    pub fn load(cli_url: Option<String>, demo: bool, private: bool) -> Self {
        let base_dir = default_local_data_dir();
        let root_cache_path = match private {
            true => private_folder(),
            false => base_dir.join("profile"),
        };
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
            private,
        }
    }
}

/// Dossier d'un essai de l'installateur (`AERO_TRIAL`, donné par « AERO Suivi »). Programme et
/// données y vivent à part ; l'AERO en place, ses raccourcis et le registre ne sont pas touchés.
pub fn trial() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("AERO_TRIAL")?);
    folder.is_absolute().then_some(folder)
}

/// Dossier de Chromium pour les fenêtres privées. Leurs pages n'y écrivent rien ; Chromium y met ce
/// qu'il lui faut pour démarrer.
pub fn private_folder() -> PathBuf {
    default_local_data_dir().join("private")
}

/// Retourne le répertoire de données local d'AERO (`%LOCALAPPDATA%\AERO` sous Windows).
pub fn default_local_data_dir() -> PathBuf {
    if let Some(folder) = trial() {
        return folder.join("AERO");
    }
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

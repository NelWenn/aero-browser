//! Mises à jour depuis les publications GitHub du projet (ADR-030).
//!
//! Partie pure : lire la réponse de GitHub et comparer les versions. Le transport et
//! l'installation sont dans `fetch`.

use crate::json::Json;

#[cfg(windows)]
pub mod fetch;

pub const REPO: &str = "NelWenn/aero-browser";
/// Seule origine acceptée pour un installateur.
const DOWNLOADS: &str = "https://github.com/NelWenn/aero-browser/releases/download/";
/// Taille maximale d'un installateur.
const MAX_SIZE: u64 = 600 * 1024 * 1024;

/// Où en est la mise à jour, tel que les Paramètres le montrent.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    /// Rien n'a encore été demandé.
    #[default]
    Idle,
    /// Copie compilée à la main : l'installateur ne la connaît pas.
    Unmanaged,
    Checking,
    Latest,
    /// Une version attend d'être téléchargée.
    Found(String),
    /// Part téléchargée, en pour cent.
    Fetching(String, u8),
    /// Téléchargée et vérifiée : s'installera à la fermeture.
    Ready(String),
    Failed,
}

/// Demandes de l'utilisateur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Check,
    /// Télécharger la version trouvée.
    Get,
    /// Fermer AERO, installer, puis le rouvrir.
    Restart,
}

/// Version publiée plus récente que celle-ci.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub size: u64,
    /// SHA-256 calculé par GitHub, en hexadécimal.
    pub digest: String,
}

fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.trim().trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse().ok();
    let found = [next()?, next()?, next()?];
    parts.next().is_none().then_some(found)
}

pub fn newer(found: &str, current: &str) -> bool {
    version(found)
        .zip(version(current))
        .is_some_and(|(a, b)| a > b)
}

/// Nom de l'installateur d'une architecture.
pub fn asset(arm: bool) -> &'static str {
    if arm {
        "AERO-Setup-arm64.exe"
    } else {
        "AERO-Setup-x64.exe"
    }
}

/// Lit la dernière publication. `Ok(None)` : AERO est à jour, ou rien n'est publié pour cette
/// architecture. `Err` : réponse incompréhensible.
pub fn latest(
    text: &str,
    current: &str,
    asset: &str,
    downloads: &str,
) -> Result<Option<Release>, ()> {
    let json = Json::parse(text).ok_or(())?;
    let tag = json.get("tag_name").and_then(Json::text).ok_or(())?;
    let version = tag.trim_start_matches('v').to_string();
    if !newer(&version, current) {
        return Ok(None);
    }
    let files = json.get("assets").map(Json::list).unwrap_or_default();
    let named = |file: &&Json| file.get("name").and_then(Json::text) == Some(asset);
    let Some(file) = files.iter().find(named) else {
        return Ok(None);
    };
    let url = file
        .get("browser_download_url")
        .and_then(Json::text)
        .ok_or(())?;
    let size = file.get("size").and_then(Json::number::<u64>).ok_or(())?;
    let digest = file.get("digest").and_then(Json::text).ok_or(())?;
    let digest = digest
        .strip_prefix("sha256:")
        .ok_or(())?
        .to_ascii_lowercase();
    let own = url.starts_with(downloads);
    let hex = digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit());
    if !own || !hex || !(1..=MAX_SIZE).contains(&size) {
        return Err(());
    }
    Ok(Some(Release {
        version,
        url: url.into(),
        size,
        digest,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_release_of_this_project_is_accepted() {
        let reply = |tag: &str, host: &str, digest: &str| {
            format!(
                r#"{{"tag_name":"{tag}","assets":[{{"name":"autre.zip"}},{{"name":"AERO-Setup-x64.exe",
                "size":1000,"digest":"{digest}","browser_download_url":
                "https://{host}/NelWenn/aero-browser/releases/download/{tag}/AERO-Setup-x64.exe"}}]}}"#
            )
        };
        let sha = format!("sha256:{}", "aB".repeat(32));
        let read = |text: &str| latest(text, "0.2.0", asset(false), DOWNLOADS);
        let found = read(&reply("v0.10.0", "github.com", &sha))
            .unwrap()
            .unwrap();
        assert_eq!((found.version.as_str(), found.size), ("0.10.0", 1000));
        assert_eq!(found.digest, "ab".repeat(32));
        assert_eq!(read(&reply("v0.2.0", "github.com", &sha)), Ok(None));
        assert_eq!(read(&reply("v0.1.9", "github.com", &sha)), Ok(None));
        assert_eq!(
            latest(
                &reply("v1.0.0", "github.com", &sha),
                "0.2.0",
                asset(true),
                DOWNLOADS
            ),
            Ok(None)
        );
        for bad in [
            reply("v0.3.0", "pirate.com", &sha),
            reply("v0.3.0", "github.com", "sha256:12"),
            reply("v0.3.0", "github.com", ""),
            "<html>".into(),
            "{}".into(),
        ] {
            assert_eq!(read(&bad), Err(()), "{bad}");
        }
        assert!(!newer("1.0", "0.2.0") && !newer("1.0.0-beta", "0.2.0"));
    }
}

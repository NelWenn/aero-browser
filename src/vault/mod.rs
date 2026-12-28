//! Mots de passe gardés par AERO (ADR-029).
//!
//! Règles :
//! - un mot de passe n'est proposé que sur le site exact où il a été enregistré, d'après l'adresse
//!   connue du moteur, jamais d'après ce que dit la page ;
//! - il n'est rempli qu'après un clic dans un menu dessiné par AERO, hors de portée des pages ;
//! - sur le disque et en mémoire il reste chiffré par Windows (`seal`), lié à son site et à son nom
//!   d'utilisateur ; il n'est déchiffré que le temps de s'en servir ;
//! - aucun mot de passe n'entre dans une page interne, une adresse ou le journal.

use std::fmt;
use std::ptr;

use crate::navigation::{is_web, without_credentials};

pub mod csv;
#[cfg(windows)]
pub mod seal;

/// Texte effacé de la mémoire quand il ne sert plus, et absent des messages de débogage.
#[derive(Clone, Default, PartialEq)]
pub struct Secret(String);

impl Secret {
    pub fn text(&self) -> &str {
        &self.0
    }
}

impl From<String> for Secret {
    fn from(text: String) -> Self {
        Secret(text)
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Secret")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        // SAFETY: des zéros restent de l'UTF-8 valable.
        wipe(unsafe { self.0.as_bytes_mut() });
    }
}

/// Efface vraiment : le compilateur ne peut pas supprimer une écriture volatile.
pub fn wipe(bytes: &mut [u8]) {
    for byte in bytes {
        // SAFETY: emprunt exclusif et valide.
        unsafe { ptr::write_volatile(byte, 0) };
    }
}

/// Un compte enregistré. Son mot de passe reste scellé.
#[derive(Clone, Debug, PartialEq)]
pub struct Login {
    pub id: u32,
    /// Origine du site : `https://exemple.fr`.
    pub site: String,
    pub user: String,
    pub sealed: Vec<u8>,
}

/// Ce qu'une page a fait d'un formulaire de connexion.
#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    /// Un champ vient d'être cliqué.
    Field(Field),
    /// Il a été quitté, ou l'utilisateur tape lui-même.
    Left,
    /// Première étape d'une connexion en deux pages : le nom part seul.
    Named { site: String, user: String },
    /// Le formulaire part. `sure` : rien ne dira ensuite si la connexion a réussi.
    Sent {
        site: String,
        user: String,
        password: Secret,
        sure: bool,
    },
    /// La suite est affichée. `asking` : elle demande encore un mot de passe.
    Settled { asking: bool },
}

/// Actions de l'utilisateur sur ses mots de passe, dans une page ou un menu d'AERO.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Show(u32),
    Copy(u32),
    CopyUser(u32),
    /// Demande confirmation, puis supprime.
    AskRemove(u32),
    Remove(u32),
    /// Remplit le formulaire de la page affichée.
    Fill(u32),
    /// Y met un nouveau mot de passe, tiré au hasard.
    Strong,
    /// Réponses à la proposition d'enregistrer.
    Save,
    Never,
    NotNow,
    /// Propose de nouveau d'enregistrer sur ce site.
    Allow(String),
    /// Choisit un export à reprendre, ou prend celui trouvé dans les téléchargements.
    Import,
    ImportFound,
    /// Prend les mots de passe de l'export quand AERO en avait d'autres.
    Replace,
    /// Sort de l'export repris : supprimé, ou gardé.
    DeleteFile,
    KeepFile,
    Export,
    /// Demander ou non Windows Hello avant de remplir.
    Hello(bool),
}

/// Résultat d'une reprise.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub added: usize,
    /// Déjà là, à l'identique.
    pub same: usize,
    /// Déjà là avec un autre mot de passe : celui d'AERO est gardé.
    pub kept: usize,
    /// Lignes sans site ou sans mot de passe.
    pub skipped: usize,
    /// Nom de l'export, encore lisible par tous sur le disque.
    pub file: Option<String>,
}

/// Ce que les pages d'AERO montrent des mots de passe : jamais les mots de passe eux-mêmes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    /// Identifiant, site et nom d'utilisateur.
    pub logins: Vec<(u32, String, String)>,
    pub never: Vec<String>,
    /// Le fichier existe mais ne s'ouvre pas.
    pub locked: bool,
    /// Windows Hello n'est pas configuré.
    pub open: bool,
    /// Export trouvé dans les téléchargements.
    pub found: Option<String>,
    pub report: Option<Report>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Origine du document qui contient le champ.
    pub site: String,
    /// Identifiant CEF de ce document.
    pub frame: String,
    /// Place dans la page, en pixels ; absente dans un cadre, dont la position est inconnue.
    pub at: Option<[i32; 4]>,
    /// Attend un nouveau mot de passe.
    pub fresh: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Put {
    Added,
    Changed,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vault {
    /// Rangés par site puis par nom.
    pub logins: Vec<Login>,
    /// Sites pour lesquels l'utilisateur ne veut rien enregistrer.
    pub never: Vec<String>,
    next: u32,
}

/// Nom d'un mot de passe créé par AERO tant que le formulaire n'est pas parti. Le coffre le garde
/// tel quel : il n'est traduit que pour être montré.
pub const DRAFT: &str = "New password";
/// Première ligne du fichier : une version inconnue n'est ni lue ni remplacée.
const HEADER: &str = "aero-passwords 1";

impl Vault {
    pub fn get(&self, id: u32) -> Option<&Login> {
        self.logins.iter().find(|l| l.id == id)
    }

    /// Comptes à proposer sur cette origine.
    pub fn find(&self, site: &str) -> Vec<&Login> {
        let same = |l: &&Login| serves(&l.site, site);
        self.logins.iter().filter(same).collect()
    }

    /// Ajoute un compte, ou remplace son mot de passe.
    pub fn put(&mut self, site: &str, user: &str, sealed: Vec<u8>) -> Put {
        let key = |l: &Login| (l.site.clone(), l.user.clone());
        let wanted = (site.to_string(), user.to_string());
        if let Some(known) = self.logins.iter_mut().find(|l| key(l) == wanted) {
            known.sealed = sealed;
            return Put::Changed;
        }
        let at = self.logins.partition_point(|l| {
            let rank = |site: &str, user: &str| (bare(host(site)).to_string(), user.to_string());
            rank(&l.site, &l.user) <= rank(site, user)
        });
        self.next += 1;
        let login = Login {
            id: self.next,
            site: wanted.0,
            user: wanted.1,
            sealed,
        };
        self.logins.insert(at, login);
        Put::Added
    }

    pub fn remove(&mut self, id: u32) {
        self.logins.retain(|l| l.id != id);
    }

    pub fn serialize(&self) -> String {
        let mut out = format!("{HEADER}\n");
        for login in &self.logins {
            let sealed: String = login.sealed.iter().map(|b| format!("{b:02x}")).collect();
            out += &format!("login\t{}\t{}\t{sealed}\n", login.site, field(&login.user));
        }
        for site in &self.never {
            out += &format!("never\t{site}\n");
        }
        out
    }

    /// Rien si le texte n'est pas entièrement compris : le réécrire perdrait des comptes.
    pub fn parse(text: &str) -> Option<Self> {
        let mut vault = Self::default();
        let mut lines = text.lines();
        if lines.next()? != HEADER {
            return None;
        }
        for line in lines {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts[..] {
                ["login", site, user, sealed] => {
                    let byte = |at: usize| u8::from_str_radix(sealed.get(at..at + 2)?, 16).ok();
                    let sealed: Option<Vec<u8>> = (0..sealed.len()).step_by(2).map(byte).collect();
                    vault.put(&origin(site)?, &unfield(user), sealed?);
                }
                ["never", site] => vault.never.push(origin(site)?),
                _ => return None,
            }
        }
        Some(vault)
    }
}

/// Un nom d'utilisateur tient sur une ligne et dans une colonne.
fn field(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out += "\\\\",
            '\t' => out += "\\t",
            '\n' => out += "\\n",
            '\r' => out += "\\r",
            c => out.push(c),
        }
    }
    out
}

fn unfield(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('t') => '\t',
                Some('n') => '\n',
                Some('r') => '\r',
                Some(other) => other,
                None => '\\',
            },
            c => c,
        });
    }
    out
}

/// Origine d'une adresse web : schéma, hôte et port éventuel, en minuscules.
pub fn origin(url: &str) -> Option<String> {
    let url = without_credentials(&url.trim().to_ascii_lowercase());
    if !is_web(&url) {
        return None;
    }
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '\\', '?', '#']).next()?;
    let default = if scheme == "https" { ":443" } else { ":80" };
    // Tous les ports par défaut, même répétés : l'origine d'une origine est elle-même, sans quoi
    // un site enregistré serait refusé à la relecture du fichier.
    let authority = authority.trim_end_matches(default);
    let refused = |c: char| c.is_control() || c.is_whitespace() || "@<>\"'%".contains(c);
    let valid = !host(authority).is_empty() && !authority.contains(refused);
    valid.then(|| format!("{scheme}://{authority}"))
}

/// Hôte et port d'une origine.
pub fn host(site: &str) -> &str {
    site.split_once("://").map_or(site, |(_, host)| host)
}

fn bare(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// Vrai si un compte enregistré pour `saved` peut servir sur `page`. Seul « www. » est ignoré : un
/// sous-domaine peut appartenir à quelqu'un d'autre. Un compte enregistré en HTTPS ne part jamais
/// en clair.
fn serves(saved: &str, page: &str) -> bool {
    bare(host(saved)) == bare(host(page))
        && (page.starts_with("https://") || saved.starts_with("http://"))
}

/// Vrai si un mot de passe envoyé par `page` peut remplacer celui de `saved` : jamais un mot de
/// passe tapé en HTTPS dans un compte en clair, qui le proposerait ensuite sur une page falsifiable.
pub fn renews(saved: &str, page: &str) -> bool {
    serves(saved, page) && (saved.starts_with("https://") || page.starts_with("http://"))
}

/// Mot de passe de 20 caractères en trois blocs, que les sites acceptent : environ 90 bits de
/// hasard, une majuscule et un chiffre au moins.
pub fn strong(random: &[u8; 84]) -> Secret {
    const LETTERS: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
    const ALL: &[u8] = b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut words = random
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
    let mut pick = |from: &[u8]| from[words.next().unwrap_or(0) as usize % from.len()];
    let mut text: Vec<u8> = (0..18).map(|_| pick(ALL)).collect();
    // Dans deux blocs différents, pour ne jamais se recouvrir.
    let places = [0, 1, 2, 3, 4, 5].map(|n: u8| n);
    let (upper, digit) = (pick(&places) as usize, 6 + pick(&places) as usize);
    text[upper] = pick(LETTERS).to_ascii_uppercase();
    text[digit] = b"23456789"[text[digit] as usize % 8];
    let blocks: Vec<&str> = (text.chunks(6))
        .map(|block| std::str::from_utf8(block).unwrap_or_default())
        .collect();
    let out = Secret(blocks.join("-"));
    wipe(&mut text);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_stays_itself() {
        assert_eq!(origin("https://:443:443"), None);
        for url in [
            "https://a.fr:443:443",
            "http://a.fr:80:80/x",
            "https://a.fr:8443",
        ] {
            let once = origin(url).unwrap();
            assert_eq!(origin(&once).as_ref(), Some(&once), "{url}");
        }
    }

    #[test]
    fn a_password_typed_over_https_never_joins_a_clear_account() {
        assert!(!renews("http://a.fr", "https://a.fr"));
        assert!(!renews("https://a.fr", "http://a.fr"));
        assert!(renews("http://a.fr", "http://a.fr"));
        assert!(renews("https://www.a.fr", "https://a.fr"));
    }

    #[test]
    fn a_password_is_offered_on_its_own_site_only() {
        let mut vault = Vault::default();
        vault.put("https://exemple.fr", "a", vec![1]);
        vault.put("http://vieux.fr", "b", vec![2]);
        let found = |url: &str| origin(url).map_or(0, |site| vault.find(&site).len());
        for url in [
            "https://exemple.fr/login?x=1",
            "https://WWW.exemple.fr:443/",
            "http://vieux.fr/",
            "https://vieux.fr/",
        ] {
            assert_eq!(found(url), 1, "{url}");
        }
        for url in [
            "http://exemple.fr/",
            "https://exemple.fr:8443/",
            "https://login.exemple.fr/",
            "https://exemple.fr.pirate.com/",
            "https://exemple.fr@pirate.com/",
            "https://pirate.com/https://exemple.fr",
            "https://xexemple.fr/",
            "about:blank",
            "file:///C:/exemple.fr",
            "aero://passwords/",
        ] {
            assert_eq!(found(url), 0, "{url}");
        }
    }

    #[test]
    fn the_file_keeps_everything_or_is_refused() {
        let mut vault = Vault::default();
        assert_eq!(
            vault.put("https://b.fr", "z\t\\n\n", vec![0, 255]),
            Put::Added
        );
        assert_eq!(vault.put("https://www.a.fr", "", vec![7]), Put::Added);
        assert_eq!(vault.put("https://www.a.fr", "", vec![8]), Put::Changed);
        vault.never.push("https://c.fr".into());
        assert_eq!(vault.logins[0].site, "https://www.a.fr");
        let read = Vault::parse(&vault.serialize()).unwrap();
        let rows = |v: &Vault| -> Vec<_> {
            let row = |l: &Login| (l.site.clone(), l.user.clone(), l.sealed.clone());
            v.logins.iter().map(row).collect()
        };
        assert_eq!((rows(&read), &read.never), (rows(&vault), &vault.never));
        for bad in [
            "",
            "aero-passwords 2\n",
            "aero-passwords 1\nlogin\thttps://a.fr\tu\n",
            "aero-passwords 1\nlogin\thttps://a.fr\tu\t0g\n",
            "aero-passwords 1\nlogin\thttps://a.fr\tu\t0\n",
            "aero-passwords 1\nautre\n",
        ] {
            assert_eq!(Vault::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn generated_passwords_have_the_expected_shape() {
        for seed in 0..=255_u8 {
            let random = std::array::from_fn(|i| {
                seed.wrapping_mul(31)
                    .wrapping_add((i as u8).wrapping_mul(7))
            });
            let secret = strong(&random);
            let text = secret.text();
            assert!(text.len() == 20 && text.matches('-').count() == 2, "{text}");
            assert!(text.contains(|c: char| c.is_ascii_uppercase()));
            assert!(text.contains(|c: char| c.is_ascii_digit()));
        }
        assert_eq!(format!("{:?}", Secret::from("abc".to_string())), "Secret");
    }
}

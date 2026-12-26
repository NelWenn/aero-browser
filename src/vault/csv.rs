//! Mots de passe exportés en CSV par un navigateur ou un gestionnaire : Mots de passe d'Apple,
//! Chrome, Edge, Brave, Firefox, Bitwarden, 1Password, KeePassXC, Dashlane, Proton Pass…
//!
//! Tous nomment leurs colonnes : seuls ces noms comptent, pas l'application d'origine.

use super::{Secret, origin};

/// Au-delà, ce n'est pas un export de mots de passe.
pub const MAX_BYTES: u64 = 20 * 1024 * 1024;

const SITE: &[&str] = &["url", "website", "origin", "hostname", "login_uri"];
const USER: &[&str] = &["username", "user", "login", "account", "login_username"];
const EMAIL: &[&str] = &["email"];
const PASSWORD: &[&str] = &["password", "login_password"];

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub site: String,
    pub user: String,
    pub password: Secret,
}

#[derive(Debug, Default, PartialEq)]
pub struct Export {
    pub entries: Vec<Entry>,
    /// Lignes sans site web ou sans mot de passe : notes, cartes, applications.
    pub skipped: usize,
}

/// Vrai si cet en-tête est celui d'un export de mots de passe.
pub fn recognised(text: &str) -> bool {
    columns(&Rows::new(text).next().unwrap_or_default()).is_some()
}

/// Rien si les colonnes attendues n'y sont pas.
pub fn read(text: &str) -> Option<Export> {
    let mut rows = Rows::new(text);
    let [site, user, email, password] = columns(&rows.next()?)?;
    let mut export = Export::default();
    for mut row in rows {
        if row.iter().all(String::is_empty) {
            continue;
        }
        let mut take = |at: Option<usize>| {
            at.and_then(|at| row.get_mut(at))
                .map(std::mem::take)
                .unwrap_or_default()
        };
        // Effacé avec sa ligne, même quand elle est écartée.
        let password = Secret::from(take(password));
        let user = Some(take(user))
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| take(email));
        // Plusieurs adresses pour un compte : la première qui convient.
        let sites = take(site);
        let found = sites.split([',', '\n', ' ']).find_map(|url| {
            let url = url.trim();
            let bare = !url.contains("://") && url.contains('.');
            origin(&if bare {
                format!("https://{url}")
            } else {
                url.into()
            })
        });
        match found.filter(|_| !password.text().is_empty()) {
            Some(site) => export.entries.push(Entry {
                site,
                user: user.trim().into(),
                password,
            }),
            None => export.skipped += 1,
        }
    }
    Some(export)
}

/// Place du site, du nom, de l'adresse e-mail et du mot de passe.
fn columns(header: &[String]) -> Option<[Option<usize>; 4]> {
    let names: Vec<String> = (header.iter())
        .map(|name| name.trim().to_ascii_lowercase())
        .collect();
    let find = |known: &[&str]| {
        known
            .iter()
            .find_map(|k| names.iter().position(|name| name == k))
    };
    let all = [SITE, USER, EMAIL, PASSWORD].map(find);
    (all[0].is_some() && all[3].is_some()).then_some(all)
}

/// Écrit les comptes dans le format de Chrome, que les autres gestionnaires relisent.
pub fn write<'a>(entries: impl Iterator<Item = (&'a str, &'a str, &'a Secret)>) -> Secret {
    let quote = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
    let mut out = Secret::from("name,url,username,password\r\n".to_string());
    for (site, user, password) in entries {
        let name = super::host(site);
        let secret = Secret::from(quote(password.text()));
        out.0
            .reserve(name.len() + site.len() + user.len() + secret.0.len() + 32);
        for (part, end) in [(quote(name), ','), (quote(site), ','), (quote(user), ',')] {
            out.0.push_str(&part);
            out.0.push(end);
        }
        out.0.push_str(&secret.0);
        out.0.push_str("\r\n");
    }
    out
}

/// Lignes d'un CSV : valeurs entre guillemets, qui peuvent contenir des virgules, des retours à la
/// ligne et des guillemets doublés.
struct Rows<'a> {
    rest: &'a str,
}

impl<'a> Rows<'a> {
    fn new(text: &'a str) -> Self {
        Rows {
            rest: text.trim_start_matches('\u{feff}'),
        }
    }
}

impl Iterator for Rows<'_> {
    type Item = Vec<String>;

    fn next(&mut self) -> Option<Vec<String>> {
        if self.rest.is_empty() {
            return None;
        }
        let (mut row, mut value) = (Vec::new(), String::new());
        loop {
            if let Some(quoted) = self.rest.strip_prefix('"') {
                self.rest = quoted;
                loop {
                    let end = self.rest.find('"').unwrap_or(self.rest.len());
                    value += &self.rest[..end];
                    self.rest = self.rest.get(end + 1..).unwrap_or_default();
                    match self.rest.strip_prefix('"') {
                        Some(rest) => {
                            value.push('"');
                            self.rest = rest;
                        }
                        None => break,
                    }
                }
            }
            let end = self.rest.find([',', '\r', '\n']).unwrap_or(self.rest.len());
            value += &self.rest[..end];
            self.rest = &self.rest[end..];
            row.push(std::mem::take(&mut value));
            match self.rest.strip_prefix(',') {
                Some(rest) => self.rest = rest,
                None => {
                    let rest = self.rest.strip_prefix('\r').unwrap_or(self.rest);
                    self.rest = rest.strip_prefix('\n').unwrap_or(rest);
                    return Some(row);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<(String, String, String)> {
        let row = |e: &Entry| {
            (
                e.site.clone(),
                e.user.clone(),
                e.password.text().to_string(),
            )
        };
        read(text).unwrap().entries.iter().map(row).collect()
    }

    #[test]
    fn every_known_export_is_read_by_its_column_names() {
        for (header, row) in [
            (
                "Title,URL,Username,Password,Notes,OTPAuth",
                "T,https://a.fr/x,moi,s3\",,",
            ),
            (
                "name,url,username,password,note",
                "T,https://a.fr/,moi,s3\",",
            ),
            (
                "\"url\",\"username\",\"password\",\"httpRealm\"",
                "\"https://a.fr\",\"moi\",\"s3\"\"\",\"\"",
            ),
            (
                "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp",
                ",,login,T,,,0,\"https://a.fr,https://b.fr\",moi,s3\",",
            ),
            (
                "type,name,url,autofillUrls,email,username,password,note",
                "login,T,a.fr,,moi,,s3\",",
            ),
            (
                "\u{feff}\"Group\",\"Title\",\"Username\",\"Password\",\"URL\"",
                "g,T,moi,\"s3\"\"\",https://a.fr",
            ),
        ] {
            let text = format!("{header}\r\n{row}\r\n");
            assert_eq!(
                rows(&text),
                [("https://a.fr".into(), "moi".into(), "s3\"".into())],
                "{header}"
            );
        }
    }

    #[test]
    fn odd_rows_are_counted_and_other_files_refused() {
        let text = "url,username,password\nhttps://a.fr,\"x\ny\",\"a,b\n\"\"c\"\n\nandroid://k@app,u,p\nhttps://b.fr,u,\nseul";
        let export = read(text).unwrap();
        assert_eq!((export.entries.len(), export.skipped), (1, 3));
        assert_eq!(export.entries[0].password.text(), "a,b\n\"c");
        for other in ["", "date,amount\n1,2", "password\nx", "\"", "url,password"] {
            assert!(read(other).is_none_or(|e| e.entries.is_empty()), "{other}");
        }
        assert!(recognised("Title,URL,Username,Password\n") && !recognised("a,b"));
    }

    #[test]
    fn an_export_reads_back() {
        let secret = Secret::from("a,\"b\"\r\n=1".to_string());
        let out = write([("https://a.fr", "m\"oi", &secret)].into_iter());
        assert_eq!(
            rows(out.text()),
            [(
                "https://a.fr".into(),
                "m\"oi".into(),
                "a,\"b\"\r\n=1".into()
            )]
        );
    }
}

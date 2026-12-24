//! Noms des fichiers téléchargés : le site les propose, AERO les rend sûrs pour Windows.

/// Au-delà, le chemin complet risque de dépasser les limites de Windows.
const MAX_NAME: usize = 120;

/// Nom de fichier sans dossier ni caractère interdit.
pub fn safe_name(suggested: &str) -> String {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    // Un caractère de contrôle ou qui inverse le sens d'écriture cacherait la vraie extension.
    let clean = |c: char| match c {
        '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
        c if c.is_control() => '_',
        '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => '_',
        c => c,
    };
    let name: String = last.chars().map(clean).collect();
    // Windows retire en silence les points et les espaces de la fin.
    let name = name.trim().trim_end_matches(['.', ' ']);
    if name.is_empty() {
        return "téléchargement".into();
    }
    let (stem, extension) = split(name);
    let device = stem.split('.').next().unwrap_or(stem).to_ascii_uppercase();
    let numbered = |base: &str| {
        let rest = device.strip_prefix(base);
        rest.is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
    };
    let reserved = matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL");
    let prefix = if reserved || numbered("COM") || numbered("LPT") {
        "_"
    } else {
        ""
    };
    let extension: String = extension.chars().take(MAX_NAME / 4).collect();
    let room = MAX_NAME - extension.chars().count();
    let stem: String = stem.chars().take(room).collect();
    format!("{prefix}{stem}{extension}")
}

/// `("photo", ".jpg")` ; un nom qui commence par un point n'a pas d'extension.
fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    }
}

/// Premier nom libre : « photo.jpg », puis « photo (1).jpg »…
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let (stem, extension) = split(name);
    let mut candidate = name.to_string();
    let mut count = 0;
    while taken(&candidate) {
        count += 1;
        candidate = format!("{stem} ({count}){extension}");
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_cannot_choose_the_folder_nor_hide_the_extension() {
        for (given, kept) in [
            ("photo.jpg", "photo.jpg"),
            ("..\\..\\Démarrage\\a.exe", "a.exe"),
            ("../../etc/passwd", "passwd"),
            ("C:\\x\\..", "téléchargement"),
            ("", "téléchargement"),
            ("a<b>:c?.txt. . ", "a_b__c_.txt"),
            ("fac\u{202E}gpj.exe", "fac_gpj.exe"),
            ("con.txt", "_con.txt"),
            ("COM7", "_COM7"),
            ("commun.txt", "commun.txt"),
            (".profil", ".profil"),
        ] {
            assert_eq!(safe_name(given), kept, "{given}");
        }
        let long = safe_name(&format!("{}.pdf", "é".repeat(400)));
        assert!(long.chars().count() == MAX_NAME && long.ends_with(".pdf"));
    }

    #[test]
    fn a_taken_name_gets_the_next_number() {
        let taken = |n: &str| ["a.zip", "a (1).zip"].contains(&n);
        assert_eq!(free_name("a.zip", taken), "a (2).zip");
        assert_eq!(free_name("b.zip", taken), "b.zip");
    }
}

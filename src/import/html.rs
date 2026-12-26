//! Favoris exportés en HTML, le format commun à tous les navigateurs depuis Netscape.

use super::{Haul, inside};

/// Lit un fichier de favoris. Ce n'est pas du HTML bien formé : seules comptent les balises
/// `H3` (dossier), `A` (page) et `DL` (contenu d'un dossier).
pub fn bookmarks(text: &str) -> Haul {
    let mut haul = Haul::default();
    // Dossiers ouverts : celui dont le nom vient d'être lu attend son `<DL>`.
    let (mut open, mut next): (Vec<String>, Option<String>) = (Vec::new(), None);
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        let Some(end) = tag_end(rest) else { break };
        let (tag, after) = (&rest[..end], &rest[end + 1..]);
        rest = after;
        let name = tag.split_ascii_whitespace().next().unwrap_or_default();
        let content = || decode(&after[..after.find('<').unwrap_or(after.len())]);
        match name.to_ascii_lowercase().as_str() {
            "h3" => {
                let bar = attribute(tag, "personal_toolbar_folder").is_some();
                let parent = open.last().map_or("", String::as_str);
                next = Some(if bar {
                    String::new()
                } else {
                    inside(parent, &content())
                });
            }
            // Le premier `<DL>` contient tout le fichier.
            "dl" => open.push(next.take().unwrap_or_default()),
            "/dl" => {
                open.pop();
            }
            "a" => {
                let url = attribute(tag, "href").unwrap_or_default();
                haul.add(open.last().map_or("", String::as_str), &content(), &url);
            }
            _ => {}
        }
    }
    haul
}

/// Fin d'une balise : un `>` dans une valeur entre guillemets n'en est pas une.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quoted = false;
    tag.bytes().position(|b| {
        quoted ^= b == b'"';
        b == b'>' && !quoted
    })
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(at) = rest.find('=') {
        let key = rest[..at]
            .rsplit(|c: char| c.is_ascii_whitespace())
            .next()?;
        let value = rest[at + 1..].strip_prefix('"')?;
        let end = value.find('"')?;
        if key.eq_ignore_ascii_case(name) {
            return Some(decode(&value[..end]));
        }
        rest = &value[end + 1..];
    }
    None
}

/// Texte sans ses entités HTML.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out += &rest[..at];
        rest = &rest[at..];
        let entity = rest
            .find(';')
            .filter(|end| *end <= 10)
            .map(|end| &rest[1..end]);
        let known = entity.and_then(|entity| match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            code => {
                let code = code.strip_prefix('#')?;
                let hex = code.strip_prefix(['x', 'X']);
                let number = hex.map_or_else(|| code.parse(), |hex| u32::from_str_radix(hex, 16));
                char::from_u32(number.ok()?)
            }
        });
        match (known, entity) {
            (Some(c), Some(entity)) => {
                out.push(c);
                rest = &rest[entity.len() + 2..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chrome_export_keeps_its_folders() {
        let haul = bookmarks(
            r#"<!DOCTYPE NETSCAPE-Bookmark-file-1><TITLE>Bookmarks</TITLE><H1>Bookmarks</H1>
<DL><p>
  <DT><H3 ADD_DATE="1" PERSONAL_TOOLBAR_FOLDER="true">Barre de favoris</H3>
  <DL><p>
    <DT><A HREF="https://a.fr/?x=1&amp;y=2" ICON="data:image/png;base64,>">A &lt;b&gt; &#39;c&#39; &amp;nope; &</A>
    <DT><H3>Dev</H3>
    <DL><p><DT><A HREF="https://b.fr/">B</A></DL><p>
  </DL><p>
  <DT><H3>Autres</H3><DL><p><DT><A HREF="javascript:x">non</A><DT><A HREF="https://c.fr/">C</A></DL>
</DL>"#,
        );
        assert_eq!(haul.bar.len(), 1);
        assert_eq!(haul.bar[0].url, "https://a.fr/?x=1&y=2");
        assert_eq!(haul.bar[0].title, "A <b> 'c' &nope; &");
        let filed: Vec<_> = haul
            .filed
            .iter()
            .map(|(f, l)| (f.as_str(), l.title.as_str()))
            .collect();
        assert_eq!(filed, [("Dev", "B"), ("Autres", "C")]);
        assert_eq!(bookmarks("<a href=\"https://x.fr/"), Haul::default());
    }
}

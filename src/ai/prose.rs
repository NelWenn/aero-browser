//! Réponse de l'IA, du Markdown au HTML de nos pages.
//!
//! Le texte vient d'un modèle qui a lu des pages web : rien n'y est cru. Tout est échappé, aucune
//! image ni balise ne passe, et les seuls liens sont ceux des sources trouvées par la recherche.
//! Une réponse en cours d'écriture se lit aussi : ce qui n'est pas refermé l'est à la fin du bloc.

use std::fmt::Write as _;

use super::web::Source;
use crate::navigation::{escape_html, host_of};

pub fn html(text: &str, sources: &[Source]) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let mut out = String::new();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at].trim_start();
        at += 1;
        if line.is_empty() || is_rule(line) {
            continue;
        }
        if let Some(rest) = line.strip_prefix("```") {
            let _language = rest;
            let end = (at..lines.len()).find(|&i| lines[i].trim_start().starts_with("```"));
            let code = lines[at..end.unwrap_or(lines.len())].join("\n");
            let _ = write!(out, "<pre><code>{}</code></pre>", escape_html(&code));
            at = end.map_or(lines.len(), |i| i + 1);
        } else if line.starts_with('#') {
            let title = line.trim_start_matches('#').trim();
            let _ = write!(out, "<h3>{}</h3>", inline(title, sources));
        } else if line.starts_with('|') {
            let end = (at..lines.len()).find(|&i| !lines[i].trim_start().starts_with('|'));
            let rows = &lines[at - 1..end.unwrap_or(lines.len())];
            at = end.unwrap_or(lines.len());
            out += &table(rows, sources);
        } else if let Some((numbered, _)) = item(line) {
            // Une liste d'une autre sorte, au même retrait, en commence une nouvelle.
            let same = |l: &str| item(l.trim_start()).is_some_and(|(n, _)| n == numbered);
            let end = (at..lines.len()).find(|&i| {
                let inside = |l: &str| l.starts_with(' ') || same(l);
                // Une ligne vide entre deux éléments ne coupe pas la liste.
                let next = || lines[i + 1..].iter().find(|l| !l.trim().is_empty());
                match lines[i].trim().is_empty() {
                    true => next().is_none_or(|l| item(l.trim_start()).is_none() || !inside(l)),
                    false => !inside(lines[i]),
                }
            });
            out += &list(&lines[at - 1..end.unwrap_or(lines.len())], sources);
            at = end.unwrap_or(lines.len());
        } else {
            let mut whole = line.trim_start_matches("> ").to_string();
            while at < lines.len() && !starts_block(lines[at].trim_start()) {
                whole += " ";
                whole += lines[at].trim();
                at += 1;
            }
            let _ = write!(out, "<p>{}</p>", inline(&whole, sources));
        }
    }
    out
}

fn is_rule(line: &str) -> bool {
    line.len() > 2
        && ["-", "*", "_"]
            .iter()
            .any(|c| line.replace(*c, "").trim().is_empty())
}

fn starts_block(line: &str) -> bool {
    line.is_empty()
        || line.starts_with(['#', '|'])
        || line.starts_with("```")
        || item(line).is_some()
}

/// Texte d'un élément de liste, et s'il est numéroté.
fn item(line: &str) -> Option<(bool, &str)> {
    if let Some(text) = ["- ", "* ", "• ", "+ "]
        .iter()
        .find_map(|mark| line.strip_prefix(mark))
    {
        return Some((false, text));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let text = line[digits..]
        .strip_prefix(". ")
        .or_else(|| line[digits..].strip_prefix(") "))?;
    (1..=2).contains(&digits).then_some((true, text))
}

/// Une liste et, sous chaque élément, une seconde au plus : les niveaux suivants s'y rangent.
fn list(lines: &[&str], sources: &[Source]) -> String {
    let tag = |numbered| if numbered { "ol" } else { "ul" };
    let depth = |line: &str| line.len() - line.trim_start().len();
    let base = lines.first().map_or(0, |line| depth(line));
    let outer = tag(item(lines[0].trim_start()).is_some_and(|(numbered, _)| numbered));
    let mut out = format!("<{outer}>");
    let mut inner: Option<&str> = None;
    let mut open = false;
    for line in lines.iter().filter(|line| !line.trim().is_empty()) {
        let Some((numbered, text)) = item(line.trim_start()) else {
            // Suite d'un élément, écrite en retrait.
            let _ = write!(out, " {}", inline(line.trim(), sources));
            continue;
        };
        if depth(line) > base + 1 && open {
            if inner.is_none() {
                inner = Some(tag(numbered));
                let _ = write!(out, "<{}>", tag(numbered));
            }
            let _ = write!(out, "<li>{}</li>", inline(text, sources));
            continue;
        }
        if let Some(tag) = inner.take() {
            let _ = write!(out, "</{tag}>");
        }
        if open {
            out += "</li>";
        }
        let _ = write!(out, "<li>{}", inline(text, sources));
        open = true;
    }
    if let Some(tag) = inner {
        let _ = write!(out, "</{tag}>");
    }
    let _ = write!(out, "</li></{outer}>");
    out
}

/// Vide tant que sa deuxième ligne, celle des tirets, n'est pas arrivée.
fn table(rows: &[&str], sources: &[Source]) -> String {
    let dashes = |row: &&str| row.contains('-') && row.chars().all(|c| "|-: ".contains(c));
    if rows.get(1).filter(|row| dashes(row)).is_none() {
        return String::new();
    }
    let line = |row: &str, tag: &str| {
        let row = row.trim().trim_start_matches('|');
        let row = row.strip_suffix('|').unwrap_or(row);
        let cells = row.split('|').map(|cell| {
            let cell = inline(cell.trim(), sources);
            format!("<{tag}>{cell}</{tag}>")
        });
        format!("<tr>{}</tr>", cells.collect::<String>())
    };
    let body: String = rows[2..].iter().map(|row| line(row, "td")).collect();
    // Le cadre défile seul : un tableau large ne pousse pas la page.
    format!(
        "<div class=\"sheet\" tabindex=\"0\"><table><thead>{}</thead><tbody>{body}</tbody></table></div>",
        line(rows[0], "th")
    )
}

fn inline(text: &str, sources: &[Source]) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let (mut bold, mut italic) = (false, false);
    let mut rest = text;
    let mut last = ' ';
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        if let Some(next) = rest.strip_prefix("**") {
            out += if bold { "</strong>" } else { "<strong>" };
            bold = !bold;
            rest = next;
            continue;
        }
        if c == '`' {
            if let Some((code, next)) = after.split_once('`') {
                let _ = write!(out, "<code>{}</code>", escape_html(code));
                (rest, last) = (next, '`');
                continue;
            }
        }
        // Une étoile entre deux espaces est une multiplication, pas une emphase.
        let word = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace());
        if c == '*'
            && if italic {
                word(Some(last))
            } else {
                word(after.chars().next())
            }
        {
            out += if italic { "</em>" } else { "<em>" };
            italic = !italic;
            rest = after;
            continue;
        }
        if c == '[' {
            if let Some((inside, next)) = after.split_once(']') {
                if let Some(chips) = cites(inside, sources) {
                    out.truncate(out.trim_end().len());
                    out += &chips;
                    rest = next;
                    continue;
                }
                // Un lien écrit par le modèle ne garde que son texte.
                if let Some((_, next)) = next.strip_prefix('(').and_then(|n| n.split_once(')')) {
                    out += &escape_html(inside.trim_start_matches('^'));
                    rest = next;
                    continue;
                }
            } else if after
                .chars()
                .all(|c| c.is_ascii_digit() || ", ".contains(c))
            {
                // Renvoi dont la fin n'est pas encore écrite.
                break;
            }
        }
        let next = after.chars().next();
        match c {
            // Le français colle ces signes au mot voisin ; un modèle les écrit après un espace ordinaire.
            ' ' if "«×".contains(last)
                || matches!(next, Some('?' | '!' | ':' | ';' | '»' | '×'))
                || last.is_ascii_digit() && unit(after) =>
            {
                out.push('\u{A0}');
            }
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&#39;",
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
        last = c;
        rest = after;
    }
    if italic {
        out += "</em>";
    }
    if bold {
        out += "</strong>";
    }
    out
}

/// Unités qui ne quittent pas leur nombre en fin de ligne : « 15 W », « 98 % ».
const UNITS: &[&str] = &[
    "%", "€", "$", "°C", "°F", "W", "Wh", "kWh", "V", "A", "mAh", "Hz", "MHz", "GHz", "dB", "nm",
    "mm", "cm", "m", "km", "m²", "km/h", "cd/m²", "g", "kg", "ml", "l", "L", "s", "ms", "min", "h",
    "px", "Ko", "Mo", "Go", "To", "KB", "MB", "GB", "TB",
];

fn unit(after: &str) -> bool {
    let word = after.split(' ').next().unwrap_or_default();
    UNITS.contains(&word.trim_end_matches(['.', ',', ')']))
}

/// Renvois `1` ou `1, 3` : une pastille par source connue. Un numéro inventé disparaît.
fn cites(inside: &str, sources: &[Source]) -> Option<String> {
    let mut out = String::new();
    for number in inside.split(',') {
        let number: usize = number.trim().trim_start_matches('^').parse().ok()?;
        if let Some(source) = number.checked_sub(1).and_then(|i| sources.get(i)) {
            let site = host_of(&source.url);
            let title = if source.title.is_empty() {
                site
            } else {
                &source.title
            };
            let _ = write!(
                out,
                "<a class=\"cite\" href=\"{}\" aria-label=\"{number}, {}\"><span>{number}</span>\
                 <span class=\"card\" aria-hidden=\"true\"><b>{}</b>{}</span></a>",
                escape_html(&source.url),
                escape_html(site),
                escape_html(title),
                escape_html(site),
            );
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources() -> Vec<Source> {
        ["https://a.fr/x", "https://www.b.fr/?q=\"1\""]
            .map(|url| Source {
                title: "Un <titre>".into(),
                url: url.into(),
                text: "x".into(),
            })
            .to_vec()
    }

    #[test]
    fn numbers_keep_their_unit() {
        let out = html("2560 × 1440 à 120 Hz, 98 % et 27 centimètres", &[]);
        assert!(out.contains("2560\u{A0}×\u{A0}1440 à"), "{out}");
        assert!(
            out.contains("120\u{A0}Hz, 98\u{A0}% et 27 centimètres"),
            "{out}"
        );
    }

    #[test]
    fn markdown_becomes_calm_html() {
        let text = "## Écran\nUne dalle **IPS** et 2 * 3 = *six*.\nSuite.\n\n- `a<b`\n  - sous\n- b\n\n1. un\n2. deux\n\n---\n\n```rust\nlet x = \"<\";\n```\n";
        assert_eq!(
            html(text, &[]),
            "<h3>Écran</h3><p>Une dalle <strong>IPS</strong> et 2 * 3 = <em>six</em>. Suite.</p>\
             <ul><li><code>a&lt;b</code><ul><li>sous</li></ul></li><li>b</li></ul>\
             <ol><li>un</li><li>deux</li></ol><pre><code>let x = &quot;&lt;&quot;;</code></pre>"
        );
        let table = html("| A | B |\n|---|---|\n| 1 | **2** |\nfin", &[]);
        assert!(
            table.contains("<th>A</th><th>B</th>") && table.contains("<td><strong>2</strong></td>")
        );
        assert!(table.ends_with("</div><p>fin</p>"));
    }

    #[test]
    fn only_the_sources_can_be_opened() {
        let out = html(
            "Un fait [1][2], un faux [7], [ici](https://pirate.fr) ![x](https://pirate.fr/i.png) <img src=x onerror=1> [note].",
            &sources(),
        );
        assert_eq!(out.matches("href=").count(), 2);
        assert!(out.contains("href=\"https://a.fr/x\"") && out.contains("fait<a class"));
        assert!(!out.contains("pirate") && !out.contains("<img") && !out.contains('7'));
        assert!(out.contains("&quot;1&quot;") && out.contains("Un &lt;titre&gt;"));
        assert!(out.contains("[note]"));
    }

    /// Coupée n'importe où, une réponse reste du HTML refermé, sans rien laisser passer.
    #[test]
    fn a_half_written_answer_is_always_closed() {
        let text = "# T **g\n\nUn **gras *et [1] `code` é\n\n- a\n  1. b\n- c [2]\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n```\nx\n```\nfin <script>";
        for end in (0..=text.len()).filter(|&i| text.is_char_boundary(i)) {
            let out = html(&text[..end], &sources());
            assert!(!out.contains("<script"));
            let mut open: Vec<&str> = Vec::new();
            for tag in out
                .split('<')
                .skip(1)
                .filter_map(|t| t.split_once('>'))
                .map(|(t, _)| t)
            {
                let name = tag.trim_start_matches('/').split(' ').next().unwrap();
                match tag.starts_with('/') {
                    true => assert_eq!(open.pop(), Some(name), "{out}"),
                    false => open.push(name),
                }
            }
            assert!(open.is_empty(), "{out}");
        }
    }
}

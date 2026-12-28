//! `icons.bin` : les icônes des sites que la session nomme, montrées dès l'ouverture.
//!
//! Suite de fiches : longueur de la clé (u8), clé (`navigation::icon_key`), longueur de l'image
//! (u32, petit-boutiste), PNG. Ce n'est qu'un cache, relu comme un fichier étranger : à la première
//! anomalie la lecture s'arrête, et les sites suivants montrent leur initiale.

use std::fs::File;
use std::io::Read;
use std::path::Path;

const MAX_FILE: usize = 1024 * 1024;
const MAX_ICONS: usize = 128;
const MAX_PNG: usize = 20 * 1024;
/// Côté d'une image en pixels. Le décodeur, lui, en accepterait un million.
const MAX_SIDE: u32 = 64;
/// Signature d'un PNG, puis début de son premier bloc, toujours `IHDR` et long de 13 octets.
const HEAD: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR";

/// Contenu du fichier, vide s'il manque. Le surplus d'un fichier trop gros n'est pas lu.
pub fn load(path: &Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Ok(file) = File::open(path) {
        // Une lecture interrompue laisse un début, que `read` sait trier.
        let _ = file.take(MAX_FILE as u64).read_to_end(&mut bytes);
    }
    bytes
}

/// Clés et images d'un fichier, sans rien décoder.
pub fn read(mut bytes: &[u8]) -> Vec<(&str, &[u8])> {
    std::iter::from_fn(|| record(&mut bytes))
        .take(MAX_ICONS)
        .collect()
}

fn record<'a>(rest: &mut &'a [u8]) -> Option<(&'a str, &'a [u8])> {
    let mut take = |len: usize| {
        let (head, tail) = rest.split_at_checked(len)?;
        *rest = tail;
        Some(head)
    };
    let len = take(1)?[0];
    let key = std::str::from_utf8(take(len.into())?).ok()?;
    let len = u32::from_le_bytes(take(4)?.try_into().ok()?);
    let png = take(usize::try_from(len).ok()?)?;
    (!key.is_empty() && sound(png)).then_some((key, png))
}

/// Un PNG qui annonce une petite image.
fn sound(png: &[u8]) -> bool {
    let side = |at: usize| {
        let bytes = png.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes)).filter(|side| (1..=MAX_SIDE).contains(side))
    };
    png.len() <= MAX_PNG && png.starts_with(HEAD) && side(16).is_some() && side(20).is_some()
}

/// Le fichier à écrire. Une icône hors limites est laissée de côté.
pub fn write<'a>(icons: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Vec<u8> {
    let mut out = Vec::new();
    let kept = icons
        .into_iter()
        .filter(|(key, png)| !key.is_empty() && sound(png));
    for (key, png) in kept.take(MAX_ICONS) {
        let Ok(len) = u8::try_from(key.len()) else {
            continue;
        };
        if out.len() + 5 + key.len() + png.len() > MAX_FILE {
            break;
        }
        out.push(len);
        out.extend(key.as_bytes());
        out.extend((png.len() as u32).to_le_bytes());
        out.extend(png);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32, len: usize) -> Vec<u8> {
        let mut out = [HEAD, &width.to_be_bytes(), &height.to_be_bytes()].concat();
        out.resize(len.max(out.len()), 7);
        out
    }

    #[test]
    fn icons_come_back_and_a_cut_file_keeps_its_beginning() {
        let (small, large) = (png(16, 16, 90), png(64, 40, MAX_PNG));
        let icons = [
            ("a.fr", &small[..]),
            ("docs.google.com/document", &large[..]),
        ];
        let bytes = write(icons);
        assert_eq!(read(&bytes), icons);
        let first = 1 + 4 + 4 + small.len();
        for cut in (0..first + 60).chain([bytes.len() - 1]) {
            let found = read(&bytes[..cut]);
            assert_eq!(found, icons[..usize::from(cut >= first)], "{cut}");
        }
    }

    #[test]
    fn a_hostile_file_stops_the_reading() {
        let good = png(16, 16, 60);
        let file = |key: &[u8], len: u32, png: &[u8]| {
            let head = [&[key.len() as u8], key, &len.to_le_bytes()].concat();
            [&write([("a.fr", &good[..])]), &head, png].concat()
        };
        let whole = |key: &[u8], png: &[u8]| file(key, png.len() as u32, png);
        assert_eq!(read(&whole(b"b.fr", &good)).len(), 2);
        for bad in [
            file(b"b.fr", u32::MAX, &good),
            file(b"b.fr", 0, &good),
            whole(b"", &good),
            whole(b"\xff\xfe", &good),
            whole(b"b.fr", &png(0, 16, 60)),
            whole(b"b.fr", &png(16, 65, 60)),
            whole(b"b.fr", &png(1_000_000, 1_000_000, 60)),
            whole(b"b.fr", &png(16, 16, MAX_PNG + 1)),
            whole(b"b.fr", &good[..20]),
            whole(b"b.fr", b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            vec![1; 60],
        ] {
            assert!(read(&bad).len() <= 1, "{:?}", &bad[..bad.len().min(90)]);
        }
        assert_eq!(read(&[255; 40]), []);
    }

    #[test]
    fn what_is_written_stays_within_the_limits() {
        let large = png(64, 64, MAX_PNG);
        let bytes = write(std::iter::repeat_n(("a.fr", &large[..]), 200));
        assert!(bytes.len() <= MAX_FILE && read(&bytes).len() == MAX_FILE / (MAX_PNG + 9));
        let small = png(1, 1, 40);
        let bytes = write(std::iter::repeat_n(("a.fr", &small[..]), 200));
        assert_eq!(read(&bytes).len(), MAX_ICONS);
        let long = "a".repeat(256);
        assert_eq!(
            write([(&long[..], &small[..]), ("a.fr", b"GIF89a"), ("", &small)]),
            [0u8; 0]
        );
    }
}

//! Fichiers d'AERO, rangés à la fin de l'installateur : `[exe][blocs][sommaire][pied]`.
//!
//! Les fichiers se suivent, coupés en blocs compressés par Windows (LZMS) : plusieurs cœurs les
//! ouvrent à la fois. Le pied donne la taille du reste et son empreinte SHA-256.
// Un certificat de signature s'ajouterait après le pied : il faudrait alors le chercher plus haut.

use std::ffi::c_void;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::ptr;
use std::thread;

#[cfg(windows)]
use windows_sys::Win32::Storage::Compression::{
    COMPRESS_ALGORITHM_LZMS, COMPRESS_INFORMATION_CLASS_BLOCK_SIZE, CloseCompressor,
    CloseDecompressor, Compress, CreateCompressor, CreateDecompressor, Decompress,
    SetCompressorInformation,
};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};

#[cfg(windows)]
use crate::update::fetch::sha256;

/// Taille d'un bloc avant compression.
const BLOCK: usize = 16 * 1024 * 1024;
const MAGIC: &[u8; 8] = b"AEROSET1";
/// Deux tailles, l'empreinte en hexadécimal, la marque.
const FOOT: usize = 8 + 8 + 64 + 8;
/// Au-delà, le sommaire n'est pas le nôtre.
const MAX_INDEX: u64 = 1024 * 1024;

/// Table des matières. Une archive fabriquée ailleurs ne doit rien écrire hors du dossier choisi.
#[derive(Debug, Default, PartialEq)]
struct Index {
    /// Chemin relatif et taille, dans l'ordre.
    files: Vec<(PathBuf, u64)>,
    /// Taille compressée et taille réelle.
    blocks: Vec<(u64, u64)>,
}

impl Index {
    fn parse(text: &str) -> Option<Self> {
        let mut index = Self::default();
        for line in text.lines() {
            let mut words = line.splitn(3, ' ');
            let (kind, size, rest) = (words.next()?, words.next()?, words.next()?);
            let size = size.parse().ok()?;
            match kind {
                "file" => index.files.push((relative(rest)?, size)),
                "block" => {
                    let raw = rest.parse().ok().filter(|raw| *raw <= BLOCK as u64)?;
                    index.blocks.push((size, raw));
                }
                _ => return None,
            }
        }
        let files: u64 = index.files.iter().map(|(_, size)| size).sum();
        (files == index.size() && files > 0).then_some(index)
    }

    /// Taille totale, une fois ouvert.
    fn size(&self) -> u64 {
        self.blocks.iter().map(|(_, raw)| raw).sum()
    }
}

/// Chemin qui reste sous le dossier d'installation : des noms simples, séparés par `/`.
fn relative(text: &str) -> Option<PathBuf> {
    let plain = !text.is_empty() && !text.contains(['\\', ':', '\0']);
    let path = Path::new(text);
    let inside = path.components().all(|c| matches!(c, Component::Normal(_)));
    (plain && inside).then(|| path.to_path_buf())
}

/// Installateur ouvert, dont le contenu est intact.
pub struct Pack {
    file: File,
    /// Début des blocs dans le fichier.
    start: u64,
    index: Index,
}

fn bad() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}

/// Lit le pied : début des blocs, taille des blocs, taille du sommaire, empreinte.
fn foot(file: &mut File) -> io::Result<Option<(u64, u64, u64, String)>> {
    let length = file.metadata()?.len();
    let Some(at) = length.checked_sub(FOOT as u64) else {
        return Ok(None);
    };
    file.seek(SeekFrom::Start(at))?;
    let mut foot = [0u8; FOOT];
    file.read_exact(&mut foot)?;
    if foot[FOOT - 8..] != MAGIC[..] {
        return Ok(None);
    }
    let number = |at: usize| u64::from_le_bytes(foot[at..at + 8].try_into().unwrap_or_default());
    let (blocks, index) = (number(0), number(8));
    let start = blocks.checked_add(index).and_then(|n| at.checked_sub(n));
    let start = start.filter(|_| index <= MAX_INDEX).ok_or_else(bad)?;
    let digest = String::from_utf8_lossy(&foot[16..80]).into_owned();
    Ok(Some((start, blocks, index, digest)))
}

/// Taille du programme seul, sans les fichiers qu'il porte.
pub fn stub_size(exe: &Path) -> io::Result<u64> {
    let mut file = File::open(exe)?;
    Ok(match foot(&mut file)? {
        Some((start, ..)) => start,
        None => file.metadata()?.len(),
    })
}

#[cfg(windows)]
impl Pack {
    /// Vérifie l'archive de cet installateur. Rien s'il n'en porte pas.
    pub fn open(exe: &Path) -> io::Result<Option<Self>> {
        let mut file = File::open(exe)?;
        let Some((start, blocks, length, digest)) = foot(&mut file)? else {
            return Ok(None);
        };
        file.seek(SeekFrom::Start(start))?;
        if sha256((&mut file).take(blocks + length)).as_deref() != Some(&digest) {
            return Err(bad());
        }
        file.seek(SeekFrom::Start(start + blocks))?;
        let mut text = String::new();
        (&mut file).take(length).read_to_string(&mut text)?;
        let index = Index::parse(&text).ok_or_else(bad)?;
        let packed: u64 = index.blocks.iter().map(|(packed, _)| packed).sum();
        if packed != blocks {
            return Err(bad());
        }
        Ok(Some(Self { file, start, index }))
    }

    /// Octets à écrire sur le disque.
    pub fn size(&self) -> u64 {
        self.index.size()
    }

    /// Pose tous les fichiers dans `folder`. `each` reçoit la part faite, de 0 à 1.
    pub fn extract(mut self, folder: &Path, each: impl Fn(f32)) -> io::Result<()> {
        let total = self.size().max(1) as f32;
        let mut files = self.index.files.iter();
        let mut current: Option<(File, u64)> = None;
        let mut written = 0u64;
        self.file.seek(SeekFrom::Start(self.start))?;
        // Un bloc par cœur, sans dépasser une centaine de Mo de mémoire.
        // Un cœur reste à l'image.
        let team = thread::available_parallelism().map_or(2, |n| (n.get() - 1).clamp(1, 4));
        for blocks in self.index.blocks.chunks(team) {
            let mut packed = Vec::with_capacity(blocks.len());
            for &(size, raw) in blocks {
                let mut bytes = Vec::new();
                (&mut self.file).take(size).read_to_end(&mut bytes)?;
                packed.push((bytes, raw as usize));
            }
            let opened: Vec<_> = thread::scope(|scope| {
                let jobs: Vec<_> = (packed.iter())
                    .map(|(bytes, raw)| {
                        scope.spawn(|| {
                            // L'image passe avant : la fenêtre s'anime pendant ce temps.
                            #[cfg(windows)]
                            // SAFETY: ne change que ce fil, qui finit avec son bloc.
                            unsafe {
                                SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL)
                            };
                            unpacked(bytes, *raw)
                        })
                    })
                    .collect();
                jobs.into_iter()
                    .map(|job| job.join().unwrap_or_else(|_| Err(bad())))
                    .collect::<io::Result<_>>()
            })?;
            for block in opened {
                let mut rest = &block[..];
                while !rest.is_empty() {
                    let (mut file, left) = match current.take() {
                        Some(open) => open,
                        None => {
                            let (path, size) = files.next().ok_or_else(bad)?;
                            (create(folder, path)?, *size)
                        }
                    };
                    let part = rest.len().min(usize::try_from(left).unwrap_or(usize::MAX));
                    file.write_all(&rest[..part])?;
                    rest = &rest[part..];
                    if left > part as u64 {
                        current = Some((file, left - part as u64));
                    }
                }
                written += block.len() as u64;
                each(written as f32 / total);
            }
        }
        // Un fichier vide en fin de liste ne reçoit aucun octet.
        for (path, _) in files {
            create(folder, path)?;
        }
        Ok(())
    }
}

fn create(folder: &Path, path: &Path) -> io::Result<File> {
    let path = folder.join(path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    File::create(path)
}

/// Fichiers livrés : ni restes de fabrication, ni langues qu'AERO n'emploie pas.
fn shipped(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(at) = folders.pop() {
        for entry in fs::read_dir(folder.join(&at))? {
            let entry = entry?;
            let path = at.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                folders.push(path);
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let unused = name == "archive.json"
                || [".pdb", ".lib", ".cmd", ".txt"]
                    .iter()
                    .any(|end| name.ends_with(end));
            let foreign =
                at.ends_with("locales") && !matches!(&*name, "en-gb.pak" | "en-us.pak" | "fr.pak");
            if !unused && !foreign {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Fabrique un installateur : le programme `stub`, puis les fichiers de `folder`.
#[cfg(windows)]
pub fn build(stub: &Path, folder: &Path, out: &Path) -> io::Result<()> {
    let mut index = String::new();
    let mut raw = Vec::new();
    for path in shipped(folder)? {
        let bytes = fs::read(folder.join(&path))?;
        let name = path.to_string_lossy().replace('\\', "/");
        let _ = writeln!(index, "file {} {name}", bytes.len());
        raw.extend(bytes);
    }
    let blocks: Vec<&[u8]> = raw.chunks(BLOCK).collect();
    let mut packed = Vec::new();
    // La compression LZMS d'un bloc occupe plusieurs centaines de Mo.
    for team in blocks.chunks(4) {
        packed.extend(thread::scope(|scope| {
            let jobs: Vec<_> = (team.iter())
                .map(|block| scope.spawn(|| compressed(block)))
                .collect();
            jobs.into_iter()
                .map(|job| job.join().unwrap_or_else(|_| Err(bad())))
                .collect::<io::Result<Vec<_>>>()
        })?);
    }
    let mut body = Vec::new();
    for (bytes, block) in packed.iter().zip(&blocks) {
        let _ = writeln!(index, "block {} {}", bytes.len(), block.len());
        body.extend(bytes);
    }
    let length = body.len() as u64;
    body.extend(index.as_bytes());
    let digest = sha256(&body[..]).ok_or_else(bad)?;

    let mut out = BufWriter::new(File::create(out)?);
    io::copy(&mut File::open(stub)?.take(stub_size(stub)?), &mut out)?;
    out.write_all(&body)?;
    out.write_all(&length.to_le_bytes())?;
    out.write_all(&(index.len() as u64).to_le_bytes())?;
    out.write_all(digest.as_bytes())?;
    out.write_all(MAGIC)?;
    out.flush()
}

#[cfg(windows)]
fn compressed(raw: &[u8]) -> io::Result<Vec<u8>> {
    let mut handle = ptr::null_mut();
    // SAFETY: poignée créée ici et fermée une fois ; les tailles annoncées sont celles des tampons.
    unsafe {
        if CreateCompressor(COMPRESS_ALGORITHM_LZMS, ptr::null(), &mut handle) == 0 {
            return Err(io::Error::last_os_error());
        }
        // Par défaut, Windows recoupe en morceaux d'un Mo. Un refus ne coûte que de la place.
        let block = BLOCK as u32;
        SetCompressorInformation(
            handle,
            COMPRESS_INFORMATION_CLASS_BLOCK_SIZE,
            (&raw const block).cast(),
            4,
        );
        // Un bloc déjà compressé grossit un peu.
        let mut out = vec![0u8; raw.len() + raw.len() / 8 + 4096];
        let mut size = 0;
        let done = Compress(
            handle,
            raw.as_ptr().cast::<c_void>(),
            raw.len(),
            out.as_mut_ptr().cast(),
            out.len(),
            &mut size,
        );
        let failure = io::Error::last_os_error();
        CloseCompressor(handle);
        out.truncate(size);
        if done == 0 { Err(failure) } else { Ok(out) }
    }
}

#[cfg(windows)]
fn unpacked(packed: &[u8], size: usize) -> io::Result<Vec<u8>> {
    let mut handle = ptr::null_mut();
    // SAFETY: poignée créée ici et fermée une fois ; les tailles annoncées sont celles des tampons.
    unsafe {
        if CreateDecompressor(COMPRESS_ALGORITHM_LZMS, ptr::null(), &mut handle) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut out = vec![0u8; size];
        let mut written = 0;
        let done = Decompress(
            handle,
            packed.as_ptr().cast::<c_void>(),
            packed.len(),
            out.as_mut_ptr().cast(),
            out.len(),
            &mut written,
        );
        let failure = io::Error::last_os_error();
        CloseDecompressor(handle);
        match done != 0 && written == size {
            true => Ok(out),
            false if done == 0 => Err(failure),
            false => Err(bad()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_index_never_leaves_its_folder() {
        let good = "file 3 AERO.exe\nfile 0 empty.bin\nfile 4 locales/en-GB.pak\nblock 5 7\n";
        let index = Index::parse(good).unwrap();
        assert_eq!(index.files.len(), 3);
        assert_eq!(index.files[2].0, Path::new("locales").join("en-GB.pak"));
        assert_eq!(index.size(), 7);
        for path in [
            "../x",
            "/x",
            r"C:\x",
            "C:x",
            r"a\..\x",
            "a/../x",
            r"\\server\x",
            "",
            "a:b",
        ] {
            assert_eq!(
                Index::parse(&format!("file 7 {path}\nblock 5 7\n")),
                None,
                "{path}"
            );
        }
        // Tailles incohérentes, bloc démesuré, ligne inconnue, archive vide.
        for text in [
            "file 8 a\nblock 5 7\n",
            "file 99999999 a\nblock 5 99999999\n",
            "link 7 a\n",
            "",
        ] {
            assert_eq!(Index::parse(text), None, "{text}");
        }
    }

    /// Aller et retour complets, avec la compression de Windows.
    #[cfg(windows)]
    #[test]
    fn a_pack_opens_as_it_was_and_refuses_damage() {
        let root = std::env::temp_dir().join(format!("aero-pack-{}", std::process::id()));
        let (from, to) = (root.join("from"), root.join("to"));
        fs::create_dir_all(from.join("locales")).unwrap();
        // Un peu plus d'un bloc : le fichier est à cheval sur deux.
        let big: Vec<u8> = (0..BLOCK + 70_000).map(|i| (i * i >> 9) as u8).collect();
        fs::write(from.join("big.bin"), &big).unwrap();
        fs::write(from.join("empty.bin"), "").unwrap();
        fs::write(from.join("AERO.pdb"), "symboles").unwrap();
        fs::write(from.join("locales/en-GB.pak"), "bonjour").unwrap();
        fs::write(from.join("locales/de.pak"), "inutile").unwrap();
        let (stub, out) = (root.join("stub.exe"), root.join("setup.exe"));
        fs::write(&stub, "programme").unwrap();
        build(&stub, &from, &out).unwrap();
        assert_eq!(stub_size(&out).unwrap(), 9);
        assert!(Pack::open(&stub).unwrap().is_none());

        let pack = Pack::open(&out).unwrap().unwrap();
        pack.extract(&to, |_| {}).unwrap();
        assert!(fs::read(to.join("big.bin")).unwrap() == big);
        assert_eq!(fs::read(to.join("locales/en-GB.pak")).unwrap(), b"bonjour");
        assert_eq!(fs::read(to.join("empty.bin")).unwrap(), b"");
        assert!(!to.join("AERO.pdb").exists() && !to.join("locales/de.pak").exists());

        let mut bytes = fs::read(&out).unwrap();
        bytes[100] ^= 1;
        fs::write(&out, bytes).unwrap();
        assert!(Pack::open(&out).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}

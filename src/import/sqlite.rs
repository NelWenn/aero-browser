//! Lecture d'une base SQLite avec la bibliothèque fournie par Windows (`winsqlite3.dll`).
//!
//! La base est copiée d'abord : son navigateur peut être ouvert, et AERO n'y écrit jamais.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr;

const OK: c_int = 0;
const ROW: c_int = 100;
const OPEN_READWRITE: c_int = 2;

#[link(name = "winsqlite3.dll", kind = "raw-dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn sqlite3_open_v2(
        file: *const c_char,
        db: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        length: c_int,
        statement: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(statement: *mut c_void) -> c_int;
    fn sqlite3_column_text(statement: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_finalize(statement: *mut c_void) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
}

/// Copie temporaire d'une base, effacée avec elle.
pub struct Copy {
    db: *mut c_void,
    folder: PathBuf,
}

impl Copy {
    pub fn open(source: &Path) -> Option<Self> {
        let folder = std::env::temp_dir().join(format!("aero-{}", crate::pages::nonce()));
        fs::create_dir(&folder).ok()?;
        let mut copy = Copy {
            db: ptr::null_mut(),
            folder,
        };
        let file = copy.folder.join("copy.db");
        fs::copy(source, &file).ok()?;
        // Les dernières écritures attendent dans un journal, à côté de la base.
        let beside = |base: &Path| {
            let mut name = base.as_os_str().to_owned();
            name.push("-wal");
            PathBuf::from(name)
        };
        let _ = fs::copy(beside(source), beside(&file));
        let name = CString::new(file.to_str()?).ok()?;
        // SAFETY: chaîne terminée par zéro ; la base est fermée par `Drop`, même après un échec.
        let opened =
            unsafe { sqlite3_open_v2(name.as_ptr(), &mut copy.db, OPEN_READWRITE, ptr::null()) };
        (opened == OK).then_some(copy)
    }

    /// Lignes de la requête, en texte ; aucune si la base n'a pas cette forme.
    pub fn rows(&self, sql: &str, columns: usize) -> Vec<Vec<String>> {
        let mut rows = Vec::new();
        let Ok(sql) = CString::new(sql) else {
            return rows;
        };
        let mut statement = ptr::null_mut();
        // SAFETY: base ouverte ; l'instruction est libérée avant le retour, et chaque texte est
        // copié avant l'appel suivant.
        unsafe {
            if sqlite3_prepare_v2(self.db, sql.as_ptr(), -1, &mut statement, ptr::null_mut()) == OK
            {
                while sqlite3_step(statement) == ROW {
                    let text = |column: usize| {
                        let text = sqlite3_column_text(statement, column as c_int);
                        if text.is_null() {
                            return String::new();
                        }
                        CStr::from_ptr(text).to_string_lossy().into_owned()
                    };
                    rows.push((0..columns).map(text).collect());
                }
            }
            sqlite3_finalize(statement);
        }
        rows
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        // SAFETY: `sqlite3_close` accepte un pointeur nul.
        unsafe { sqlite3_close(self.db) };
        let _ = fs::remove_dir_all(&self.folder);
    }
}

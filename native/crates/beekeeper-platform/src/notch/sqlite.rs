//! Windows' own SQLite (`winsqlite3.dll`), loaded when it is first asked: read-only queries, with no C to compile.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99)

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::sync::OnceLock;

use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

const OPEN_READONLY: c_int = 1;
const OK: c_int = 0;
const ROW: c_int = 100;
const DONE: c_int = 101;
const BLOB: c_int = 4;
const NULL: c_int = 5;
/// How long a database that another program writes is waited for, in ms.
const BUSY_MS: c_int = 250;

// "system" is what winsqlite3 uses (stdcall on 32-bit Windows).
type Open =
    unsafe extern "system" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int;
type Prepare = unsafe extern "system" fn(
    *mut c_void,
    *const c_char,
    c_int,
    *mut *mut c_void,
    *mut *const c_char,
) -> c_int;
/// `sqlite3_step`, `sqlite3_column_count`, `sqlite3_finalize` and `sqlite3_close`.
type Call = unsafe extern "system" fn(*mut c_void) -> c_int;
type BusyTimeout = unsafe extern "system" fn(*mut c_void, c_int) -> c_int;
/// `sqlite3_column_type` and `sqlite3_column_bytes`.
type Column = unsafe extern "system" fn(*mut c_void, c_int) -> c_int;
type ColumnText = unsafe extern "system" fn(*mut c_void, c_int) -> *const u8;
type ColumnBlob = unsafe extern "system" fn(*mut c_void, c_int) -> *const c_void;

struct Sqlite {
    open: Open,
    busy_timeout: BusyTimeout,
    prepare: Prepare,
    step: Call,
    column_count: Call,
    column_type: Column,
    column_text: ColumnText,
    column_blob: ColumnBlob,
    column_bytes: Column,
    finalize: Call,
    close: Call,
}

/// The rows of `sql` on the database, opened read-only: each column as its bytes (text as UTF-8), None for NULL. None
/// when the database or the query cannot be read.
pub fn query(database: &Path, sql: &str) -> Option<Vec<Vec<Option<Vec<u8>>>>> {
    let sqlite = sqlite()?;
    let path = CString::new(database.to_str()?).ok()?;
    let sql = CString::new(sql).ok()?;
    let mut handle = std::ptr::null_mut();
    // SAFETY: the strings end with a zero and live through the calls; the handle is closed also when opening fails,
    // which may leave one.
    unsafe {
        let opened = (sqlite.open)(path.as_ptr(), &mut handle, OPEN_READONLY, std::ptr::null());
        let rows = (opened == OK).then(|| sqlite.rows(handle, &sql)).flatten();
        (sqlite.close)(handle);
        rows
    }
}

/// The library, loaded once; None where Windows has none.
fn sqlite() -> Option<&'static Sqlite> {
    static SQLITE: OnceLock<Option<Sqlite>> = OnceLock::new();
    SQLITE.get_or_init(load).as_ref()
}

fn load() -> Option<Sqlite> {
    let name: Vec<u16> = "winsqlite3.dll".encode_utf16().chain([0]).collect();
    // From System32 alone: a file of that name next to the program is not taken.
    // SAFETY: the name ends with a zero; the library stays loaded for good.
    let library = unsafe {
        LoadLibraryExW(
            name.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if library.is_null() {
        return None;
    }
    macro_rules! symbol {
        ($name:literal, $kind:ty) => {
            // SAFETY: `$kind` is the type that SQLite declares for this function.
            unsafe {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $kind>(GetProcAddress(
                    library,
                    concat!($name, "\0").as_ptr(),
                )?)
            }
        };
    }
    Some(Sqlite {
        open: symbol!("sqlite3_open_v2", Open),
        busy_timeout: symbol!("sqlite3_busy_timeout", BusyTimeout),
        prepare: symbol!("sqlite3_prepare_v2", Prepare),
        step: symbol!("sqlite3_step", Call),
        column_count: symbol!("sqlite3_column_count", Call),
        column_type: symbol!("sqlite3_column_type", Column),
        column_text: symbol!("sqlite3_column_text", ColumnText),
        column_blob: symbol!("sqlite3_column_blob", ColumnBlob),
        column_bytes: symbol!("sqlite3_column_bytes", Column),
        finalize: symbol!("sqlite3_finalize", Call),
        close: symbol!("sqlite3_close", Call),
    })
}

impl Sqlite {
    /// SAFETY: `handle` is an open database.
    unsafe fn rows(&self, handle: *mut c_void, sql: &CStr) -> Option<Vec<Vec<Option<Vec<u8>>>>> {
        // SAFETY: as the caller says; the statement is finalized before this returns.
        unsafe {
            (self.busy_timeout)(handle, BUSY_MS);
            let mut statement = std::ptr::null_mut();
            let end = std::ptr::null_mut();
            let prepared = (self.prepare)(handle, sql.as_ptr(), -1, &mut statement, end);
            if prepared != OK || statement.is_null() {
                return None;
            }
            let columns = (self.column_count)(statement);
            let mut rows = Vec::new();
            let ended = loop {
                match (self.step)(statement) {
                    ROW => rows.push(
                        (0..columns)
                            .map(|column| self.value(statement, column))
                            .collect(),
                    ),
                    code => break code,
                }
            };
            (self.finalize)(statement);
            (ended == DONE).then_some(rows)
        }
    }

    /// A column's value: a blob's bytes, anything else as its text.
    ///
    /// SAFETY: `statement` is on a row, and `column` is one of its columns.
    unsafe fn value(&self, statement: *mut c_void, column: c_int) -> Option<Vec<u8>> {
        // SAFETY: as the caller says; the value is copied before the next step.
        unsafe {
            let start: *const u8 = match (self.column_type)(statement, column) {
                NULL => return None,
                BLOB => (self.column_blob)(statement, column).cast(),
                _ => (self.column_text)(statement, column),
            };
            // Asked after the value, as SQLite says to.
            let length = usize::try_from((self.column_bytes)(statement, column)).unwrap_or(0);
            if start.is_null() {
                return Some(Vec::new());
            }
            Some(std::slice::from_raw_parts(start, length).to_vec())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_values_and_never_makes_a_database() {
        let folder = std::env::temp_dir().join(format!("bk-sqlite-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // An empty file is an empty database.
        let empty = folder.join("empty.db");
        std::fs::write(&empty, b"").unwrap();
        let rows = query(&empty, "select 1, null, x'00ff', 'é'").unwrap();
        assert_eq!(
            rows,
            [[
                Some(b"1".to_vec()),
                None,
                Some(vec![0, 255]),
                Some("é".into())
            ]]
        );
        let missing = folder.join("missing.db");
        assert_eq!(query(&missing, "select 1"), None);
        assert!(!missing.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}

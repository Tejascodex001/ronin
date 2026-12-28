//! The system SQLite library. One read-only connection, used on the thread that opened it.
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;
use std::ptr::null_mut;

type Handle = *mut c_void;
#[cfg_attr(windows, link(name = "winsqlite3"))]
#[cfg_attr(not(windows), link(name = "sqlite3"))]
extern "C" {
    fn sqlite3_open_v2(path: *const c_char, db: *mut Handle, flags: i32, vfs: *const c_char) -> i32;
    fn sqlite3_close(db: Handle) -> i32;
    fn sqlite3_busy_timeout(db: Handle, ms: i32) -> i32;
    fn sqlite3_prepare_v2(db: Handle, sql: *const c_char, len: i32, stmt: *mut Handle, tail: *mut *const c_char) -> i32;
    fn sqlite3_bind_text(stmt: Handle, i: i32, value: *const c_char, len: i32, free: Option<unsafe extern "C" fn(Handle)>) -> i32;
    fn sqlite3_step(stmt: Handle) -> i32;
    fn sqlite3_column_count(stmt: Handle) -> i32;
    fn sqlite3_column_text(stmt: Handle, col: i32) -> *const c_char;
    fn sqlite3_finalize(stmt: Handle) -> i32;
}
pub struct Db(Handle);
struct Query(Handle);
impl Drop for Db {
    fn drop(&mut self) {
        unsafe {
            sqlite3_close(self.0);
        }
    }
}
impl Drop for Query {
    fn drop(&mut self) {
        unsafe {
            sqlite3_finalize(self.0);
        }
    }
}
impl Db {
    pub fn open(p: &Path) -> Option<Self> {
        let mut url = url::Url::from_file_path(p).ok()?;
        let mut wal = p.as_os_str().to_owned();
        wal.push("-wal");
        if !Path::new(&wal).exists() {
            url.set_query(Some("immutable=1"));
        }
        Self::connect(url.as_str(), 1 | 64)
    }
    #[cfg(test)]
    pub fn memory() -> Self {
        Self::connect(":memory:", 6).unwrap()
    }
    pub(super) fn connect(path: &str, flags: i32) -> Option<Self> {
        let name = CString::new(path).ok()?;
        let mut db = Self(null_mut());
        unsafe {
            if sqlite3_open_v2(name.as_ptr(), &mut db.0, flags, null_mut()) != 0 {
                return None;
            }
            sqlite3_busy_timeout(db.0, 2000);
        }
        Some(db)
    }
    pub fn rows(&self, sql: &str, args: &[&str]) -> Option<Vec<Vec<String>>> {
        let sql = CString::new(sql).ok()?;
        // Bound strings outlive the statement (SQLITE_STATIC).
        let values = args.iter().map(|s| CString::new(*s)).collect::<Result<Vec<_>, _>>().ok()?;
        let mut q = Query(null_mut());
        let mut rows = vec![];
        unsafe {
            if sqlite3_prepare_v2(self.0, sql.as_ptr(), -1, &mut q.0, null_mut()) != 0 || q.0.is_null() {
                return None;
            }
            for (i, v) in values.iter().enumerate() {
                if sqlite3_bind_text(q.0, i as i32 + 1, v.as_ptr(), -1, None) != 0 {
                    return None;
                }
            }
            loop {
                match sqlite3_step(q.0) {
                    101 => return Some(rows),
                    100 => rows.push(
                        (0..sqlite3_column_count(q.0))
                            .map(|i| {
                                let p = sqlite3_column_text(q.0, i);
                                if p.is_null() {
                                    String::new()
                                } else {
                                    CStr::from_ptr(p).to_string_lossy().into_owned()
                                }
                            })
                            .collect(),
                    ),
                    _ => return None,
                }
            }
        }
    }
}

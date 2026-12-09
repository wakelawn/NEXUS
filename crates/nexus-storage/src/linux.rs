use nexus_ipc::invalid;
use nexus_ipc::unix::uid;
use std::env;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fs::{self, DirBuilder, File};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ROWS: usize = 64;
const MAX_DB_BYTES: u64 = 512 * 1024;
const SQLITE_ROW: c_int = 100;
const SQLITE_DONE: c_int = 101;

#[link(name = "libsqlite3.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn sqlite3_open_v2(
        path: *const c_char,
        db: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, milliseconds: c_int) -> c_int;
    fn sqlite3_exec(
        db: *mut c_void,
        sql: *const c_char,
        callback: *const c_void,
        context: *mut c_void,
        err: *mut *mut c_char,
    ) -> c_int;
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        size: c_int,
        stmt: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_finalize(stmt: *mut c_void) -> c_int;
    fn sqlite3_bind_text(
        stmt: *mut c_void,
        index: c_int,
        text: *const c_char,
        size: c_int,
        drop_text: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn sqlite3_bind_int64(stmt: *mut c_void, index: c_int, value: i64) -> c_int;
    fn sqlite3_step(stmt: *mut c_void) -> c_int;
    fn sqlite3_column_text(stmt: *mut c_void, column: c_int) -> *const u8;
    fn sqlite3_column_bytes(stmt: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: *mut c_void, column: c_int) -> i64;
}

#[derive(Clone)]
pub struct Completion {
    pub name: String,
    pub exit: Option<u8>,
    pub elapsed_seconds: u64,
}

pub fn task_name(text: &[u8]) -> io::Result<&str> {
    let name = std::str::from_utf8(text).map_err(|_| invalid("name must be UTF-8"))?;
    if name.is_empty() || name.len() > 80 || name.trim() != name
        || name.chars().any(|character| character.is_control()
            || (character.is_whitespace() && character != ' ')
            || matches!(character, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
    {
        return Err(invalid("task name must be 1–80 bytes of printable text without bidi controls"));
    }
    Ok(name)
}

pub enum History {
    Disk {
        path: PathBuf,
        retention_seconds: i64,
    },
    Memory,
    Disabled,
}

impl History {
    pub fn open() -> io::Result<Self> {
        match env::var("NEXUS_HISTORY").as_deref() {
            Ok("off") => return Ok(Self::Disabled),
            Ok("memory") => return Ok(Self::Memory),
            Ok("disk") | Err(env::VarError::NotPresent) => {}
            _ => return Err(invalid("NEXUS_HISTORY must be disk, memory, or off")),
        }
        let retention_days = match env::var("NEXUS_HISTORY_DAYS") {
            Ok(value) => value
                .parse::<i64>()
                .ok()
                .filter(|days| (1..=365).contains(days))
                .ok_or_else(|| invalid("NEXUS_HISTORY_DAYS must be 1–365"))?,
            Err(env::VarError::NotPresent) => 30,
            Err(_) => return Err(invalid("NEXUS_HISTORY_DAYS must be UTF-8")),
        };
        let path = state_dir()?.join("history.sqlite3");
        match fs::symlink_metadata(&path) {
            Ok(meta) => check_database(&meta)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let file = File::options()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&path)?;
                check_database(&file.metadata()?)?;
            }
            Err(error) => return Err(error),
        }
        let history = Self::Disk {
            path,
            retention_seconds: retention_days * 86400,
        };
        let (db, cutoff) = history
            .database()?
            .ok_or_else(|| invalid("history database unavailable"))?;
        db.execute(
            c"PRAGMA page_size=4096;
            CREATE TABLE IF NOT EXISTS completion (
                id INTEGER PRIMARY KEY,
                finished INTEGER NOT NULL,
                name TEXT NOT NULL,
                exit INTEGER NOT NULL CHECK(exit BETWEEN -1 AND 255),
                elapsed INTEGER NOT NULL CHECK(elapsed >= 0)
            );",
        )?;
        db.prune(cutoff)?;
        Ok(history)
    }

    pub fn append(&self, completion: &Completion) -> io::Result<()> {
        let Some((db, cutoff)) = self.database()? else {
            return Ok(());
        };
        db.execute(c"BEGIN IMMEDIATE")?;
        let name = CString::new(task_name(completion.name.as_bytes())?)
            .map_err(|_| invalid("invalid task name"))?;
        let finished = unix_seconds()?;
        let exit = completion.exit.map_or(-1, i64::from);
        let elapsed = i64::try_from(completion.elapsed_seconds)
            .map_err(|_| invalid("invalid task duration"))?;
        {
            let insert = db.prepare(
                c"INSERT INTO completion(finished, name, exit, elapsed) VALUES (?1, ?2, ?3, ?4)",
            )?;
            // SAFETY: name lives at least as long as insert (SQLITE_STATIC);
            // the prepared statement and each bind index are valid.
            let filled =
                unsafe { sqlite3_bind_text(insert.0.as_ptr(), 2, name.as_ptr(), -1, None) };
            check(filled)?;
            insert.number(1, finished)?;
            insert.number(3, exit)?;
            insert.number(4, elapsed)?;
            insert.done()?;
        }
        db.prune(cutoff)?;
        db.execute(c"COMMIT")
    }

    pub fn list(&self) -> io::Result<Vec<Completion>> {
        let Some((db, cutoff)) = self.database()? else {
            return Ok(Vec::new());
        };
        let query = db.prepare(c"SELECT name, exit, elapsed FROM completion WHERE finished >= ?1 ORDER BY id DESC LIMIT 64")?;
        query.number(1, cutoff)?;
        let mut rows = Vec::new();
        loop {
            // SAFETY: column values are read only after SQLITE_ROW and copied
            // before the statement advances; SQLite owns the text buffer.
            unsafe {
                let statement = query.0.as_ptr();
                match sqlite3_step(statement) {
                    SQLITE_DONE => break,
                    SQLITE_ROW => {
                        let text = sqlite3_column_text(statement, 0);
                        let size = sqlite3_column_bytes(statement, 0);
                        if text.is_null() || !(1..=80).contains(&size) {
                            return Err(invalid("history contains invalid task metadata"));
                        }
                        let name =
                            task_name(std::slice::from_raw_parts(text, size as usize))?.into();
                        let code = sqlite3_column_int64(statement, 1);
                        let exit = if code == -1 {
                            None
                        } else {
                            Some(
                                u8::try_from(code)
                                    .map_err(|_| invalid("invalid stored exit status"))?,
                            )
                        };
                        let elapsed_seconds = u64::try_from(sqlite3_column_int64(statement, 2))
                            .map_err(|_| invalid("invalid stored duration"))?;
                        rows.push(Completion {
                            name,
                            exit,
                            elapsed_seconds,
                        });
                    }
                    code => return check(code).map(|()| rows),
                }
            }
        }
        Ok(rows)
    }

    pub fn clear(&self) -> io::Result<()> {
        if let Some((db, _)) = self.database()? {
            db.execute(c"DELETE FROM completion")?;
        }
        Ok(())
    }

    fn database(&self) -> io::Result<Option<(Database, i64)>> {
        let Self::Disk {
            path,
            retention_seconds,
        } = self
        else {
            return Ok(None);
        };
        check_database(&fs::symlink_metadata(path)?)?;
        let path = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| invalid("invalid database path"))?;
        let db = Database::open(&path)?;
        db.execute(
            c"PRAGMA trusted_schema=OFF; PRAGMA max_page_count=128; PRAGMA secure_delete=ON;",
        )?;
        Ok(Some((
            db,
            unix_seconds()?.saturating_sub(*retention_seconds),
        )))
    }
}

fn unix_seconds() -> io::Result<i64> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?;
    i64::try_from(now.as_secs()).map_err(io::Error::other)
}

fn check_database(meta: &fs::Metadata) -> io::Result<()> {
    if !meta.is_file()
        || meta.uid() != uid()
        || meta.mode() & 0o777 != 0o600
        || meta.len() > MAX_DB_BYTES
    {
        return Err(invalid(
            "history database must be an owned mode-0600 regular file of at most 512 KiB",
        ));
    }
    Ok(())
}

fn state_dir() -> io::Result<PathBuf> {
    let path = if let Some(path) = env::var_os("NEXUS_STATE_DIR") {
        PathBuf::from(path)
    } else if let Some(base) = env::var_os("XDG_STATE_HOME") {
        PathBuf::from(base).join("nexus")
    } else {
        let home = PathBuf::from(env::var_os("HOME").ok_or_else(|| invalid("HOME is unset"))?);
        let local = home.join(".local");
        ensure_dir(&local, false)?;
        let state = local.join("state");
        ensure_dir(&state, false)?;
        state.join("nexus")
    };
    ensure_dir(&path, true)?;
    Ok(path)
}

fn ensure_dir(path: &Path, private: bool) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| invalid("missing state parent directory"))?;
    let base = fs::metadata(parent)?;
    if !path.is_absolute()
        || parent.canonicalize()?.as_path() != parent
        || !base.is_dir()
        || base.uid() != uid()
        || base.mode() & 0o022 != 0
    {
        return Err(invalid(
            "state parent must be an owned, non-shared, symlink-free directory",
        ));
    }
    match DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let meta = fs::symlink_metadata(path)?;
    let unsafe_mode = if private {
        meta.mode() & 0o777 != 0o700
    } else {
        meta.mode() & 0o022 != 0
    };
    if !meta.is_dir() || meta.uid() != uid() || unsafe_mode {
        return Err(invalid("invalid or non-private state directory"));
    }
    Ok(())
}

struct Database(NonNull<c_void>);

impl Database {
    fn open(path: &CStr) -> io::Result<Self> {
        let mut raw = null_mut();
        // SAFETY: path is NUL-terminated and the output pointer is writable.
        // The file was created separately with restrictive permissions.
        let code =
            unsafe { sqlite3_open_v2(path.as_ptr(), &mut raw, 2 | 0x0100_0000, std::ptr::null()) };
        let db = NonNull::new(raw).map(Self);
        check(code)?;
        let db = db.ok_or_else(|| invalid("history database unavailable"))?;
        // SAFETY: db owns this live connection.
        check(unsafe { sqlite3_busy_timeout(db.0.as_ptr(), 250) })?;
        Ok(db)
    }

    fn execute(&self, sql: &CStr) -> io::Result<()> {
        // SAFETY: self owns the live connection and SQL is NUL-terminated.
        check(unsafe {
            sqlite3_exec(
                self.0.as_ptr(),
                sql.as_ptr(),
                std::ptr::null(),
                null_mut(),
                null_mut(),
            )
        })
    }

    fn prepare(&self, sql: &CStr) -> io::Result<Statement<'_>> {
        let mut raw = null_mut();
        // SAFETY: the returned statement borrows the live database.
        check(unsafe {
            sqlite3_prepare_v2(self.0.as_ptr(), sql.as_ptr(), -1, &mut raw, null_mut())
        })?;
        NonNull::new(raw)
            .map(|raw| Statement(raw, self))
            .ok_or_else(|| invalid("history statement unavailable"))
    }

    fn prune(&self, cutoff: i64) -> io::Result<()> {
        let prune = self.prepare(c"DELETE FROM completion WHERE finished < ?1 OR id NOT IN (SELECT id FROM completion ORDER BY id DESC LIMIT ?2)")?;
        prune.number(1, cutoff)?;
        prune.number(2, MAX_ROWS as i64)?;
        prune.done()
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        // SAFETY: all statements borrow the database and have been finalized.
        unsafe { sqlite3_close(self.0.as_ptr()) };
    }
}

struct Statement<'a>(NonNull<c_void>, #[allow(dead_code)] &'a Database);

impl Statement<'_> {
    fn number(&self, index: c_int, value: i64) -> io::Result<()> {
        // SAFETY: self is a live statement; SQLite checks the index.
        check(unsafe { sqlite3_bind_int64(self.0.as_ptr(), index, value) })
    }

    fn done(&self) -> io::Result<()> {
        // SAFETY: self owns the live statement.
        match unsafe { sqlite3_step(self.0.as_ptr()) } {
            SQLITE_DONE => Ok(()),
            code => check(code),
        }
    }
}

impl Drop for Statement<'_> {
    fn drop(&mut self) {
        // SAFETY: statement is finalized exactly once before its database.
        unsafe { sqlite3_finalize(self.0.as_ptr()) };
    }
}

fn check(code: c_int) -> io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!("SQLite history error ({code})")))
    }
}

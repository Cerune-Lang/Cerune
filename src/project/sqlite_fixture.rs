//! Tables supplied by the test author are created anew for each execution.
use cerune_lang::runtime::db::{Limits, Permissions, Value};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SqliteFixture {
    initial: Initial,
    pub permissions: Permissions,
    pub limits: Limits,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tables: Vec<Table>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Initial {
    Empty,
    Tables,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Table {
    name: String,
    columns: Vec<Column>,
    rows: Vec<Vec<Value>>,
    expect_rows: Vec<Vec<Value>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Column {
    name: String,
    #[serde(rename = "type")]
    kind: Kind,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Integer,
    Real,
    Text,
    Blob,
    Any,
}

#[cfg(all(feature = "sqlite", any(unix, windows)))]
impl Kind {
    fn sql(&self) -> &'static str {
        match self {
            Self::Integer => "INTEGER",
            Self::Real => "REAL",
            Self::Text => "TEXT",
            Self::Blob => "BLOB",
            Self::Any => "ANY",
        }
    }
}

fn identifier(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl SqliteFixture {
    pub fn has_tables(&self) -> bool {
        matches!(self.initial, Initial::Tables)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.has_tables() == self.tables.is_empty() || self.tables.len() > 16 {
            return Err(
                "SQLite fixture requires 1–16 tables for initial=tables and none for initial=empty"
                    .into(),
            );
        }
        let mut names = BTreeSet::new();
        for table in &self.tables {
            let name = table.name.to_ascii_lowercase();
            if !identifier(&name) || name.starts_with("sqlite_") || !names.insert(name) {
                return Err("invalid or duplicate SQLite fixture table name".into());
            }
            let mut columns = BTreeSet::new();
            if table.columns.is_empty()
                || table.columns.len() > 32
                || table.rows.len() > 256
                || table.expect_rows.len() > 256
            {
                return Err("SQLite fixture requires 1–32 columns and at most 256 initial or expected rows per table".into());
            }
            for column in &table.columns {
                let name = column.name.to_ascii_lowercase();
                if !identifier(&name)
                    || matches!(name.as_str(), "rowid" | "oid" | "_rowid_")
                    || !columns.insert(name)
                {
                    return Err("invalid or duplicate SQLite fixture column name".into());
                }
            }
            for row in table.rows.iter().chain(&table.expect_rows) {
                if row.len() != table.columns.len()
                    || row.iter().zip(&table.columns).any(|(v, c)| {
                        matches!(v, Value::Real(n) if !n.is_finite())
                            || !matches!(
                                (v, &c.kind),
                                (Value::Null, _)
                                    | (_, Kind::Any)
                                    | (Value::Integer(_), Kind::Integer)
                                    | (Value::Real(_), Kind::Real)
                                    | (Value::Text(_), Kind::Text)
                                    | (Value::Blob(_), Kind::Blob)
                            )
                    })
                {
                    return Err(format!(
                        "invalid SQLite fixture row width or cell type in {}",
                        table.name
                    ));
                }
            }
        }
        if serde_json::to_vec(&self.tables)
            .map_err(|e| e.to_string())?
            .len()
            > 65536
        {
            return Err("SQLite fixture table declarations exceed 64 KiB".into());
        }
        Ok(())
    }

    // Computed from declared rows. Execution records this only after checking every cell.
    pub fn expected_hash(&self) -> Option<String> {
        use sha2::{Digest, Sha256};
        self.has_tables().then(|| {
            let rows: BTreeMap<_, _> = self
                .tables
                .iter()
                .map(|t| (&t.name, &t.expect_rows))
                .collect();
            let bytes = serde_json::to_vec(&rows).expect("validated fixture rows");
            Sha256::digest(bytes)
                .iter()
                .map(|n| format!("{n:02x}"))
                .collect()
        })
    }
}

#[cfg(any(unix, windows))]
pub(super) fn scratch_directory() -> std::io::Result<tempfile::TempDir> {
    let root = std::env::temp_dir();
    // SQLite opens with NOFOLLOW. Resolve the OS temp directory before creating private fixtures.
    #[cfg(unix)]
    let root = root.canonicalize()?;
    let mut temp = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        temp.permissions(std::fs::Permissions::from_mode(0o700));
    }
    temp.prefix("cerune-test-db-").tempdir_in(root)
}

#[cfg(any(unix, windows))]
pub struct Prepared(tempfile::TempDir);

#[cfg(any(unix, windows))]
impl Prepared {
    pub fn config_path(&self) -> std::path::PathBuf {
        self.0.path().join("config.json")
    }
    pub fn database_path(&self) -> std::path::PathBuf {
        self.0.path().join("test.sqlite")
    }
}

#[cfg(any(unix, windows))]
impl SqliteFixture {
    pub fn prepare(&self) -> Result<Prepared, String> {
        self.validate()?;
        let db = Prepared(scratch_directory().map_err(|e| e.to_string())?);
        let path = db.database_path();
        std::fs::File::create_new(&path).map_err(|e| e.to_string())?;
        if self.has_tables() {
            #[cfg(feature = "sqlite")]
            self.seed(&path)
                .map_err(|e| format!("creating SQLite fixture tables: {e}"))?;
            #[cfg(not(feature = "sqlite"))]
            return Err(
                "SQLite table fixtures require a compiler built with SQLite support".into(),
            );
        }
        let settings = serde_json::json!({"schema":"cerune-sqlite-config-v1","path":path,
            "permissions":self.permissions,"limits":self.limits});
        std::fs::write(db.config_path(), settings.to_string()).map_err(|e| e.to_string())?;
        Ok(db)
    }

    pub fn check_rows(&self, db: &Prepared) -> Result<Option<String>, String> {
        if self.has_tables() {
            #[cfg(feature = "sqlite")]
            self.compare(&db.database_path())?;
            #[cfg(not(feature = "sqlite"))]
            {
                let _ = db;
                return Err("checking SQLite fixture rows requires SQLite support".into());
            }
        }
        Ok(self.expected_hash())
    }

    #[cfg(feature = "sqlite")]
    fn seed(&self, path: &std::path::Path) -> rusqlite::Result<()> {
        use rusqlite::{Connection, OpenFlags, params_from_iter};
        let mut conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        let tx = conn.transaction()?;
        for t in &self.tables {
            let definitions = t
                .columns
                .iter()
                .map(|c| format!("[{}] {}", c.name, c.kind.sql()))
                .collect::<Vec<_>>()
                .join(", ");
            tx.execute(
                &format!("CREATE TABLE [{}] ({definitions}) STRICT", t.name),
                [],
            )?;
            let placeholders = vec!["?"; t.columns.len()].join(", ");
            let mut insert =
                tx.prepare(&format!("INSERT INTO [{}] VALUES ({placeholders})", t.name))?;
            for row in &t.rows {
                insert.execute(params_from_iter(row))?;
            }
        }
        tx.commit()
    }

    #[cfg(feature = "sqlite")]
    fn compare(&self, path: &std::path::Path) -> Result<(), String> {
        use rusqlite::{
            Connection, OpenFlags, ToSql, config::DbConfig, limits::Limit, types::ToSqlOutput,
        };
        use std::sync::atomic::{AtomicU32, Ordering};
        let fail = |e: rusqlite::Error| {
            format!(
                "reading SQLite fixture rows failed ({:?})",
                e.sqlite_error_code()
            )
        };
        let mut conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(fail)?;
        conn.busy_timeout(std::time::Duration::ZERO).map_err(fail)?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)
            .map_err(fail)?;
        conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1024 * 1024)
            .map_err(fail)?;
        let work = AtomicU32::new(0);
        conn.progress_handler(
            1000,
            Some(move || work.fetch_add(1, Ordering::Relaxed) >= 1000),
        )
        .map_err(fail)?;
        for t in &self.tables {
            let table_exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_list WHERE schema='main' AND name=?1 AND type='table' AND wr=0 AND strict=1 AND ncol=?2)",
                rusqlite::params![t.name, t.columns.len() as i64], |row| row.get(0)).map_err(fail)?;
            if !table_exists {
                return Err(format!(
                    "SQLite fixture table {} has a different schema",
                    t.name
                ));
            }
            let mut schema = conn
                .prepare(
                    "SELECT name, type, hidden FROM pragma_table_xinfo(?1, 'main') ORDER BY cid",
                )
                .map_err(fail)?;
            let mut actual_columns = schema.query([&t.name]).map_err(fail)?;
            for column in &t.columns {
                let Some(c) = actual_columns.next().map_err(fail)? else {
                    return Err(format!(
                        "missing SQLite fixture column {}.{}",
                        t.name, column.name
                    ));
                };
                if c.get_ref(0).map_err(fail)?.as_str().ok() != Some(column.name.as_str())
                    || c.get_ref(1).map_err(fail)?.as_str().ok() != Some(column.kind.sql())
                    || c.get::<_, i64>(2).map_err(fail)? != 0
                {
                    return Err(format!(
                        "SQLite fixture column {}.{} has a different declaration",
                        t.name, column.name
                    ));
                }
            }
            let columns = t
                .columns
                .iter()
                .map(|c| format!("[{}]", c.name))
                .collect::<Vec<_>>()
                .join(", ");
            let mut select = conn
                .prepare(&format!(
                    "SELECT {columns} FROM [{}] ORDER BY _rowid_ LIMIT ?1",
                    t.name
                ))
                .map_err(fail)?;
            let mut actual = select
                .query([t.expect_rows.len() as i64 + 1])
                .map_err(fail)?;
            for (index, expected) in t.expect_rows.iter().enumerate() {
                let Some(row) = actual.next().map_err(fail)? else {
                    return Err(format!(
                        "SQLite table {} is missing row {}",
                        t.name,
                        index + 1
                    ));
                };
                for (i, cell) in expected.iter().enumerate() {
                    let value = row.get_ref(i).map_err(fail)?;
                    if cell.to_sql().map_err(fail)? != ToSqlOutput::Borrowed(value) {
                        return Err(format!(
                            "SQLite table {} differs at row {}, column {}",
                            t.name,
                            index + 1,
                            t.columns[i].name
                        ));
                    }
                }
            }
            if actual.next().map_err(fail)?.is_some() {
                return Err(format!(
                    "SQLite table {} has an unexpected row {}",
                    t.name,
                    t.expect_rows.len() + 1
                ));
            }
        }
        Ok(())
    }
}

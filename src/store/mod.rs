mod import;
mod query;

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension, config::DbConfig};
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

const SCHEMA: &str = "CREATE VIRTUAL TABLE IF NOT EXISTS chunks USING fts5(
    text, filename, path UNINDEXED, page UNINDEXED,
    line_start UNINDEXED, line_end UNINDEXED,
    tokenize='unicode61 remove_diacritics 2'
)";

#[derive(Clone)]
pub struct Notebook {
    path: PathBuf,
}

impl Notebook {
    pub fn new(path: PathBuf) -> Result<Self> {
        Ok(Self {
            path: std::path::absolute(path)?,
        })
    }

    fn connect(&self, flags: OpenFlags) -> Result<Connection> {
        let connection = Connection::open_with_flags(&self.path, flags)
            .with_context(|| format!("Falha ao abrir o índice {}", self.path.display()))?;
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        Ok(connection)
    }

    fn reader(&self) -> Result<Option<Connection>> {
        if !self.path.try_exists()? {
            return Ok(None);
        }
        let connection = self.connect(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let exists = connection
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'chunks'",
                [],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        Ok(exists.then_some(connection))
    }

    fn writer(&self) -> Result<Connection> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new();
        file.write(true).create_new(true);
        #[cfg(unix)]
        file.mode(0o600);
        match file.open(&self.path) {
            Ok(_) => (),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error.into()),
        }
        self.connect(OpenFlags::SQLITE_OPEN_READ_WRITE)
    }
}

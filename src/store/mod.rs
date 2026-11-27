mod backup;
mod catalog;
mod filters;
mod folders;
mod import;
mod query;
mod scope;
mod semantic;
pub(crate) use semantic::verify_encoder;
mod settings;
mod statistics;
mod storage;

use anyhow::{Context, Result};
pub use backup::{export_notebook, restore_notebook};
pub use catalog::{Catalog, GOAL_LIMIT, NAME_LIMIT, NotebookRecord};
pub use filters::SearchFilter;
pub use folders::FolderSource;
use rusqlite::{Connection, OpenFlags, config::DbConfig};
pub use scope::{NotebookList, SearchScope};
pub use statistics::IndexStatistics;
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::Duration;
pub use storage::storage_usage;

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
    managed: bool,
}

impl Notebook {
    #[cfg(unix)]
    pub(crate) fn is_index(&self) -> Result<bool> {
        let mut uri = url::Url::from_file_path(&self.path)
            .map_err(|_| anyhow::anyhow!("Caminho inválido do índice"))?;
        uri.set_query(Some("immutable=1"));
        let connection = Connection::open_with_flags(
            uri.as_str(),
            OpenFlags::SQLITE_OPEN_READ_ONLY
                | OpenFlags::SQLITE_OPEN_URI
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
        if has_table(&connection, "notebook_metadata")? {
            return Ok(true);
        }
        use rusqlite::OptionalExtension;
        let schema: Option<String> = connection
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name='chunks'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(schema.is_some_and(|schema| {
            let schema = schema.to_ascii_lowercase();
            schema.contains("using fts5")
                && ["filename", "path", "line_start", "line_end"]
                    .iter()
                    .all(|column| schema.contains(column))
        }))
    }

    pub fn new(path: PathBuf) -> Result<Self> {
        Ok(Self {
            path: std::path::absolute(path)?,
            managed: false,
        })
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    fn connect(&self, flags: OpenFlags) -> Result<Connection> {
        let flags = if self.managed {
            flags | OpenFlags::SQLITE_OPEN_NOFOLLOW
        } else {
            flags
        };
        let connection = Connection::open_with_flags(&self.path, flags)
            .with_context(|| format!("Falha ao abrir o índice {}", self.path.display()))?;
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        Ok(connection)
    }

    fn reader(&self) -> Result<Option<Connection>> {
        let Some(connection) = self.read_connection()? else {
            return Ok(None);
        };
        let exists = has_table(&connection, "chunks")?;
        Ok(exists.then_some(connection))
    }

    fn read_connection(&self) -> Result<Option<Connection>> {
        if !self.path.try_exists()? {
            return Ok(None);
        }
        let connection = self.connect(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.execute_batch("BEGIN")?;
        Ok(Some(connection))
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

fn has_table(connection: &Connection, name: &str) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [name],
        |row| row.get(0),
    )?)
}

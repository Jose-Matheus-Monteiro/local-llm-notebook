use super::catalog::begin_index_write;
use super::{Notebook, has_table};
use crate::settings::IndexSettings;
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const INDEX_REVISION: u32 = 1;
const FOLDERS: &str = "CREATE TABLE IF NOT EXISTS folder_sources (
    path TEXT PRIMARY KEY, last_sync_ms INTEGER
)";
const FILES: &str = "CREATE TABLE IF NOT EXISTS indexed_files (
    path TEXT PRIMARY KEY, stamp TEXT, modified_ms INTEGER NOT NULL
)";

pub struct FolderSource {
    pub path: String,
    pub last_sync: Option<String>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct FileStamp {
    length: u64,
    modified: (bool, u64, u32),
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl FileStamp {
    pub(super) fn read(path: &Path) -> Result<Self> {
        let metadata = fs::symlink_metadata(path)?;
        ensure!(
            metadata.is_file(),
            "O documento precisa ser um arquivo regular"
        );
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        let modified = match metadata.modified()?.duration_since(UNIX_EPOCH) {
            Ok(duration) => (true, duration.as_secs(), duration.subsec_nanos()),
            Err(error) => {
                let duration = error.duration();
                (false, duration.as_secs(), duration.subsec_nanos())
            }
        };
        Ok(Self {
            length: metadata.len(),
            modified,
            #[cfg(unix)]
            identity: (
                metadata.dev(),
                metadata.ino(),
                metadata.ctime(),
                metadata.ctime_nsec(),
            ),
        })
    }

    fn modified_ms(&self) -> i64 {
        let (positive, seconds, nanos) = self.modified;
        let millis = i64::try_from(
            seconds
                .saturating_mul(1000)
                .saturating_add(u64::from(nanos / 1_000_000)),
        )
        .unwrap_or(i64::MAX);
        if positive { millis } else { -millis }
    }
}

fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |duration| {
        i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
    })
}

impl Notebook {
    pub fn folders(&self) -> Result<Vec<FolderSource>> {
        let Some(connection) = self.read_connection()? else {
            return Ok(Vec::new());
        };
        if !has_table(&connection, "folder_sources")? {
            return Ok(Vec::new());
        }
        let mut query = connection.prepare("SELECT path, datetime(last_sync_ms / 1000, 'unixepoch', 'localtime') FROM folder_sources ORDER BY path")?;
        Ok(query
            .query_map([], |row| {
                Ok(FolderSource {
                    path: row.get(0)?,
                    last_sync: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_folder(&self, path: &Path) -> Result<()> {
        let path = path.canonicalize()?;
        ensure!(path.is_dir(), "Selecione uma pasta");
        let mut connection = self.writer()?;
        let transaction = begin_index_write(&mut connection)?;
        record_folder(&transaction, &path, false)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn remove_folder(&self, path: &Path) -> Result<()> {
        let path = crate::platform::files::resolve_source(path)?;
        self.unregister_folder(path.to_str().context("Caminho inválido")?)
    }

    pub(crate) fn unregister_folder(&self, registered_path: &str) -> Result<()> {
        let mut connection = self.writer()?;
        let transaction = begin_index_write(&mut connection)?;
        transaction.execute(FOLDERS, [])?;
        transaction.execute(
            "DELETE FROM folder_sources WHERE path = ?",
            [registered_path],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub(super) fn unchanged(
        &self,
        path: &Path,
        current: &FileStamp,
        settings: &str,
    ) -> Result<bool> {
        let Some(connection) = self.reader()? else {
            return Ok(false);
        };
        if !has_table(&connection, "indexed_files")? {
            return Ok(false);
        }
        let source = path.to_str().context("Caminho inválido")?;
        let saved: Option<String> = connection
            .query_row(
                "SELECT stamp FROM indexed_files WHERE path = ?1 AND stamp IS NOT NULL
             AND EXISTS (SELECT 1 FROM chunks WHERE path = ?1)",
                [source],
                |row| row.get(0),
            )
            .optional()?;
        let Some(saved) = saved else {
            return Ok(false);
        };
        let (previous, config): (FileStamp, String) = serde_json::from_str(&saved)?;
        Ok(&previous == current && config == settings)
    }
}

pub(super) fn index_settings_key(settings: &IndexSettings) -> Result<String> {
    let model = settings.resolved_whisper_model().ok().map(|path| {
        let stamp = FileStamp::read(&path).ok();
        (path, stamp)
    });
    Ok(serde_json::to_string(&(INDEX_REVISION, settings, model))?)
}

pub(super) fn save_file(
    transaction: &Transaction<'_>,
    path: &str,
    stamp: Option<&FileStamp>,
    settings: &str,
) -> Result<()> {
    transaction.execute(FILES, [])?;
    let json = stamp
        .map(|stamp| serde_json::to_string(&(stamp, settings)))
        .transpose()?;
    transaction.execute(
        "INSERT OR REPLACE INTO indexed_files VALUES (?, ?, ?)",
        params![
            path,
            json,
            stamp.map_or_else(|| millis(SystemTime::now()), FileStamp::modified_ms)
        ],
    )?;
    Ok(())
}

pub(super) fn forget_file(transaction: &Transaction<'_>, path: &str) -> Result<()> {
    if has_table(transaction, "indexed_files")? {
        transaction.execute("DELETE FROM indexed_files WHERE path = ?", [path])?;
    }
    Ok(())
}

pub(super) fn restore_file(
    transaction: &Transaction<'_>,
    path: &str,
    modified_ms: i64,
) -> Result<()> {
    transaction.execute(FILES, [])?;
    transaction.execute(
        "INSERT OR REPLACE INTO indexed_files VALUES (?, NULL, ?)",
        params![path, modified_ms],
    )?;
    Ok(())
}

pub(super) fn record_folder(
    transaction: &Transaction<'_>,
    path: &Path,
    synced: bool,
) -> Result<()> {
    transaction.execute(FOLDERS, [])?;
    transaction.execute(
        "INSERT INTO folder_sources(path, last_sync_ms) VALUES (?, ?)
         ON CONFLICT(path) DO UPDATE SET last_sync_ms = COALESCE(excluded.last_sync_ms, last_sync_ms)",
        params![path.to_str().context("Caminho inválido")?, synced.then(|| millis(SystemTime::now()))],
    )?;
    Ok(())
}

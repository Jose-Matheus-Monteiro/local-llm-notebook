use super::{Notebook, has_table};
use anyhow::Result;
use rusqlite::OpenFlags;
use std::fs;
use std::io::ErrorKind;

#[derive(Default)]
pub struct IndexStatistics {
    pub documents: u64,
    pub chunks: u64,
    pub page_count: u64,
    pub free_pages: u64,
    pub page_size: u64,
    pub database_bytes: u64,
    pub auxiliary_bytes: u64,
}

impl Notebook {
    pub fn statistics(&self) -> Result<IndexStatistics> {
        let mut stats = IndexStatistics::default();
        match fs::metadata(&self.path) {
            Ok(metadata) => stats.database_bytes = metadata.len(),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(stats),
            Err(error) => return Err(error.into()),
        }
        let connection = self.connect(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.execute_batch("BEGIN")?;
        stats.page_count = connection.pragma_query_value(None, "page_count", |row| row.get(0))?;
        stats.free_pages =
            connection.pragma_query_value(None, "freelist_count", |row| row.get(0))?;
        stats.page_size = connection.pragma_query_value(None, "page_size", |row| row.get(0))?;
        if has_table(&connection, "chunks")? {
            (stats.documents, stats.chunks) = connection.query_row(
                "SELECT count(DISTINCT path), count(*) FROM chunks",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
        }
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut name = self.path.clone().into_os_string();
            name.push(suffix);
            match fs::symlink_metadata(name) {
                Ok(metadata) if metadata.is_file() => stats.auxiliary_bytes += metadata.len(),
                Ok(_) => (),
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                Err(error) => return Err(error.into()),
            }
        }
        Ok(stats)
    }
}

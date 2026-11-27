use super::Notebook;
use super::catalog::{begin_index_write, is_deleted, touch_metadata};
use crate::settings::IndexSettings;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension};

const TABLE: &str = "CREATE TABLE IF NOT EXISTS notebook_index_settings (
    id INTEGER PRIMARY KEY CHECK(id = 1),
    config TEXT NOT NULL
)";

impl Notebook {
    pub fn index_settings(&self) -> Result<IndexSettings> {
        if !self.path.try_exists()? {
            return Ok(IndexSettings::default());
        }
        let connection = self.connect(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let transaction = connection.unchecked_transaction()?;
        ensure!(!is_deleted(&transaction)?, "Este caderno foi excluído.");
        read_settings(&transaction)
    }

    pub fn save_index_settings(
        &self,
        expected: &IndexSettings,
        settings: &IndexSettings,
    ) -> Result<()> {
        settings.validate()?;
        let mut connection = self.writer()?;
        let transaction = begin_index_write(&mut connection)?;
        ensure!(
            &read_settings(&transaction)? == expected,
            "Outro processo alterou as configurações. Volte e abra a tela novamente."
        );
        transaction.execute(TABLE, [])?;
        transaction.execute(
            "INSERT INTO notebook_index_settings VALUES (1, ?)
             ON CONFLICT(id) DO UPDATE SET config = excluded.config",
            [serde_json::to_string(settings)?],
        )?;
        if expected != settings {
            touch_metadata(&transaction)?;
        }
        transaction.commit()?;
        Ok(())
    }
}

pub(super) fn read_settings(connection: &Connection) -> Result<IndexSettings> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'notebook_index_settings')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(IndexSettings::default());
    }
    let json: Option<String> = connection
        .query_row(
            "SELECT config FROM notebook_index_settings WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let settings: IndexSettings = json
        .map(|json| serde_json::from_str(&json))
        .transpose()
        .context("Não foi possível ler as configurações do caderno")?
        .unwrap_or_default();
    settings.validate()?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::{IndexSettings, Notebook};

    #[test]
    fn settings_are_per_notebook_and_reject_stale_saves() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("one.sqlite3");
        let notebook = Notebook::new(path.clone()).unwrap();
        let other = Notebook::new(directory.path().join("two.sqlite3")).unwrap();
        let defaults = IndexSettings::default();
        let edited = IndexSettings {
            chunk_size: 768,
            ..defaults.clone()
        };
        notebook.save_index_settings(&defaults, &edited).unwrap();
        assert_eq!(
            Notebook::new(path).unwrap().index_settings().unwrap(),
            edited
        );
        assert_eq!(other.index_settings().unwrap(), defaults);
        assert!(notebook.save_index_settings(&defaults, &defaults).is_err());
        assert_eq!(notebook.index_settings().unwrap(), edited);
        assert!(notebook.list().unwrap().is_empty());
    }
}

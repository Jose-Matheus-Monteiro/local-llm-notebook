use super::{Notebook, has_table};
use anyhow::{Context, Result, ensure};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const TABLE: &str = "CREATE TABLE IF NOT EXISTS notebook_metadata (
    id INTEGER PRIMARY KEY CHECK(id = 1),
    name TEXT NOT NULL,
    goal TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    modified_ms INTEGER NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0 CHECK(deleted IN (0, 1))
)";
const PREFIX: &str = "caderno-";
const SUFFIX: &str = ".sqlite3";
const ID_LENGTH: usize = 12;
pub const NAME_LIMIT: usize = 80;
pub const GOAL_LIMIT: usize = 500;

#[derive(Clone)]
pub struct NotebookRecord {
    pub notebook: Notebook,
    pub name: String,
    pub goal: String,
    pub created_at: String,
    pub modified_at: String,
}

impl NotebookRecord {
    pub fn id(&self) -> &str {
        self.notebook
            .path
            .file_stem()
            .and_then(|name| name.to_str())
            .filter(|name| name.starts_with(PREFIX))
            .unwrap_or("principal")
    }
}

#[derive(Clone)]
pub struct Catalog {
    primary: Notebook,
    directory: PathBuf,
    pub(super) allowed: Option<BTreeSet<String>>,
}

impl Catalog {
    #[cfg(unix)]
    pub(crate) fn is_notebook_filename(name: &str) -> bool {
        name.strip_prefix(PREFIX)
            .and_then(|name| name.strip_suffix(SUFFIX))
            .is_some_and(valid_id)
    }

    pub fn discover(mut primary: Notebook) -> Result<Self> {
        primary.managed = true;
        let directory = primary
            .path
            .parent()
            .context("Caminho inválido do caderno principal")?
            .join("notebooks");
        Ok(Self {
            primary,
            directory,
            allowed: None,
        })
    }

    pub fn restrict(mut self, ids: Vec<String>) -> Result<Self> {
        if !ids.is_empty() {
            for id in &ids {
                ensure!(
                    id == "principal" || id.strip_prefix(PREFIX).is_some_and(valid_id),
                    "ID de caderno inválido: {id}. Consulte scope list."
                );
            }
            self.allowed = Some(ids.into_iter().collect());
        }
        Ok(self)
    }

    pub fn open(primary: Notebook) -> Result<Self> {
        let catalog = Self::discover(primary)?;
        catalog.primary.initialize("Principal", "")?;
        Ok(catalog)
    }

    pub(super) fn search_scope_path(&self) -> PathBuf {
        self.primary.path.with_file_name("search-scope.json")
    }

    pub fn primary(&self) -> Result<Option<NotebookRecord>> {
        if self.primary.path.try_exists()? {
            let connection = self.primary.connect(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            if has_table(&connection, "notebook_metadata")? {
                return self.primary.record();
            }
        }
        Ok(Some(NotebookRecord {
            notebook: self.primary.clone(),
            name: "Principal".to_owned(),
            goal: String::new(),
            created_at: "—".to_owned(),
            modified_at: "—".to_owned(),
        }))
    }

    pub(super) fn record_by_id(&self, id: &str) -> Result<Option<NotebookRecord>> {
        if id == "principal" {
            return self.primary();
        }
        if !id.strip_prefix(PREFIX).is_some_and(valid_id) {
            return Ok(None);
        }
        let path = self.directory.join(format!("{id}{SUFFIX}"));
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() => Notebook {
                path,
                managed: true,
            }
            .record(),
            Ok(_) => Ok(None),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub fn list(&self) -> Result<Vec<NotebookRecord>> {
        let mut records = self.primary()?.into_iter().collect::<Vec<_>>();
        let entries = match fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(records),
            Err(error) => return Err(error).context("Falha ao listar cadernos"),
        };
        let mut others = Vec::new();
        for entry in entries {
            let entry = entry?;
            let filename = entry.file_name();
            let id = filename
                .to_str()
                .and_then(|name| name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX));
            if id.is_some_and(valid_id) && entry.file_type()?.is_file() {
                let notebook = Notebook {
                    path: entry.path(),
                    managed: true,
                };
                if let Some(record) = notebook.record()? {
                    others.push(record);
                }
            }
        }
        others.sort_by(|a, b| {
            a.name
                .cmp(&b.name)
                .then_with(|| a.notebook.path.cmp(&b.notebook.path))
        });
        records.extend(others);
        Ok(records)
    }

    pub fn create(&self, name: &str, goal: &str) -> Result<NotebookRecord> {
        self.create_with(name, goal, |_| Ok(()))
    }

    pub(super) fn create_with(
        &self,
        name: &str,
        goal: &str,
        populate: impl FnOnce(&Notebook) -> Result<()>,
    ) -> Result<NotebookRecord> {
        validate_profile(name, goal)?;
        fs::create_dir_all(&self.directory)?;
        let file = tempfile::Builder::new()
            .prefix(".stage-caderno-")
            .rand_bytes(ID_LENGTH)
            .suffix(SUFFIX)
            .tempfile_in(&self.directory)?;
        let staging = Notebook {
            path: file.path().to_owned(),
            managed: true,
        };
        let filename = staging
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix(".stage-"))
            .context("Nome temporário inválido")?;
        let destination = self.directory.join(filename);
        staging.initialize(name, goal)?;
        populate(&staging)?;
        let mut record = staging
            .record()?
            .context("Caderno recém-criado indisponível")?;
        file.persist_noclobber(&destination)?;
        record.notebook.path = destination;
        Ok(record)
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == ID_LENGTH && id.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn validate_profile(name: &str, goal: &str) -> Result<()> {
    ensure!(
        !name.trim().is_empty()
            && name.chars().count() <= NAME_LIMIT
            && !name.chars().any(char::is_control),
        "Informe um nome de 1 a {NAME_LIMIT} caracteres."
    );
    ensure!(
        goal.chars().count() <= GOAL_LIMIT && !goal.chars().any(char::is_control),
        "O objetivo pode ter até {GOAL_LIMIT} caracteres."
    );
    Ok(())
}

impl Notebook {
    fn initialize(&self, name: &str, goal: &str) -> Result<()> {
        let metadata = fs::symlink_metadata(&self.path).ok();
        let now = milliseconds(SystemTime::now());
        let previous_modified = metadata
            .as_ref()
            .and_then(|item| item.modified().ok())
            .map_or(now, milliseconds);
        let created = metadata
            .as_ref()
            .and_then(|item| item.created().ok())
            .map_or(previous_modified, milliseconds);
        let mut connection = self.writer()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute(TABLE, [])?;
        transaction.execute(
            "INSERT INTO notebook_metadata (id, name, goal, created_ms, modified_ms)
             VALUES (1, ?1, ?2, ?3, ?4) ON CONFLICT(id) DO NOTHING",
            params![name, goal, created, previous_modified.max(created)],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn record(&self) -> Result<Option<NotebookRecord>> {
        let connection = self.connect(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        if !has_table(&connection, "notebook_metadata")? {
            return Ok(None);
        }
        Ok(connection
            .query_row(
                "SELECT name, goal,
             strftime('%d/%m/%Y %H:%M:%S', created_ms / 1000.0, 'unixepoch', 'localtime'),
             strftime('%d/%m/%Y %H:%M:%S', modified_ms / 1000.0, 'unixepoch', 'localtime')
             FROM notebook_metadata WHERE id = 1 AND deleted = 0",
                [],
                |row| {
                    Ok(NotebookRecord {
                        notebook: self.clone(),
                        name: row.get(0)?,
                        goal: row.get(1)?,
                        created_at: row.get(2)?,
                        modified_at: row.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn edit_profile(&self, previous: &NotebookRecord, name: &str, goal: &str) -> Result<()> {
        validate_profile(name, goal)?;
        ensure!(
            self.managed,
            "Selecione um caderno gerenciado pelo aplicativo."
        );
        let mut connection = self.writer()?;
        let transaction = begin_index_write(&mut connection)?;
        if name != previous.name || goal != previous.goal {
            let updated = transaction.execute(
                "UPDATE notebook_metadata SET name = ?1, goal = ?2
                 WHERE id = 1 AND name = ?3 AND goal = ?4",
                params![name, goal, previous.name, previous.goal],
            )?;
            ensure!(
                updated == 1,
                "Outro processo editou o caderno. Volte à lista e tente novamente."
            );
            touch_metadata(&transaction)?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn delete_notebook(&self) -> Result<()> {
        ensure!(
            self.managed,
            "Selecione um caderno gerenciado pelo aplicativo."
        );
        let mut connection = self.connect(OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let transaction = begin_index_write(&mut connection)?;
        transaction.pragma_update(None, "secure_delete", "ON")?;
        // Keep an empty tombstone so a running CLI or MCP session cannot revive the deleted index.
        let updated = transaction.execute(
            "UPDATE notebook_metadata SET deleted = 1, name = '', goal = '' WHERE id = 1",
            [],
        )?;
        ensure!(updated == 1, "Caderno indisponível.");
        transaction.execute_batch(
            "DROP TABLE IF EXISTS chunks; DROP TABLE IF EXISTS notebook_index_settings; DROP TABLE IF EXISTS folder_sources; DROP TABLE IF EXISTS indexed_files; DROP TABLE IF EXISTS chunk_embeddings;",
        )?;
        transaction.commit()?;
        Ok(())
    }
}

pub(super) fn begin_index_write(connection: &mut Connection) -> Result<Transaction<'_>> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure!(!is_deleted(&transaction)?, "Este caderno foi excluído.");
    Ok(transaction)
}

pub(super) fn is_deleted(connection: &Connection) -> Result<bool> {
    Ok(has_table(connection, "notebook_metadata")?
        && connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM notebook_metadata WHERE id = 1 AND deleted = 1)",
            [],
            |row| row.get(0),
        )?)
}

pub(super) fn touch_metadata(connection: &Connection) -> Result<()> {
    if has_table(connection, "notebook_metadata")? {
        connection.execute(
            "UPDATE notebook_metadata SET modified_ms = max(modified_ms, ?1) WHERE id = 1 AND deleted = 0",
            [milliseconds(SystemTime::now())],
        )?;
    }
    Ok(())
}

fn milliseconds(time: SystemTime) -> i64 {
    i64::try_from(
        time.duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(i64::MAX)
}

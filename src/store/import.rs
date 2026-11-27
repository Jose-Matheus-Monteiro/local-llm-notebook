use super::{Notebook, SCHEMA};
use crate::ingest;
use crate::model::{ImportEntry, ImportOutcome, ImportProgress, ImportUpdate, IndexedStats};
use crate::platform::files::resolve_source;
use anyhow::{Context, Result, ensure};
use rusqlite::{OpenFlags, TransactionBehavior, params};
use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Instant;
use walkdir::{DirEntry, WalkDir};

impl Notebook {
    pub fn import(&self, inputs: &[PathBuf], mut update: impl FnMut(ImportUpdate)) {
        let mut seen = HashSet::new();
        let mut files = Vec::new();
        let mut roots = Vec::new();
        update(ImportUpdate::Progress(ImportProgress::Discovering));
        for input in inputs {
            let path = match fs::canonicalize(input) {
                Ok(path) => path,
                Err(error) => {
                    update(ImportUpdate::Entry(ImportEntry {
                        path: input.display().to_string(),
                        outcome: ImportOutcome::Failed(error.to_string()),
                    }));
                    continue;
                }
            };
            if !path.is_dir() {
                if seen.insert(path.clone()) {
                    files.push(path);
                }
                continue;
            }
            let mut complete = true;
            for entry in WalkDir::new(&path)
                .sort_by_file_name()
                .into_iter()
                .filter_entry(visible)
            {
                match entry {
                    Ok(entry) if entry.file_type().is_file() && ingest::supported(entry.path()) => {
                        let path = entry.into_path();
                        if seen.insert(path.clone()) {
                            files.push(path);
                        }
                    }
                    Ok(_) => (),
                    Err(error) => {
                        complete = false;
                        update(ImportUpdate::Entry(ImportEntry {
                            path: error.path().unwrap_or(&path).display().to_string(),
                            outcome: ImportOutcome::Failed(
                                error
                                    .io_error()
                                    .map_or_else(|| error.to_string(), ToString::to_string),
                            ),
                        }));
                    }
                }
            }
            if complete {
                roots.push(path);
            }
        }
        drop(seen);
        let total = files.len();
        for (completed, path) in files.into_iter().enumerate() {
            update(ImportUpdate::Progress(ImportProgress::Indexing {
                path: path.clone(),
                completed,
                total,
            }));
            let outcome = match self.ingest(&path) {
                Ok(stats) => ImportOutcome::Indexed(stats),
                Err(error) => ImportOutcome::Failed(format!("{error:#}")),
            };
            update(ImportUpdate::Entry(ImportEntry {
                path: path.display().to_string(),
                outcome,
            }));
        }
        if !roots.is_empty() {
            update(ImportUpdate::Progress(ImportProgress::Cleaning { total }));
        }
        for path in roots {
            match self.prune_missing(&path) {
                Ok(removed) => {
                    for path in removed {
                        update(ImportUpdate::Entry(ImportEntry {
                            path,
                            outcome: ImportOutcome::Removed,
                        }));
                    }
                }
                Err(error) => update(ImportUpdate::Entry(ImportEntry {
                    path: path.display().to_string(),
                    outcome: ImportOutcome::Failed(format!("{error:#}")),
                })),
            }
        }
    }

    fn ingest(&self, path: &Path) -> Result<IndexedStats> {
        let started = Instant::now();
        let source = path
            .to_str()
            .context("O caminho do documento precisa estar em UTF-8")?;
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .context("Nome de arquivo inválido")?;
        let extraction = ingest::extract(path)?;
        ensure!(
            extraction
                .sections
                .iter()
                .any(|section| !section.text.trim().is_empty()),
            "Nenhum texto extraível"
        );
        let characters = if extraction.used_placeholder {
            0
        } else {
            extraction
                .sections
                .iter()
                .map(|section| section.text.trim().chars().count())
                .sum()
        };

        let mut connection = self.writer()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let metadata = fs::metadata(path)?;
        ensure!(metadata.is_file(), "O documento mudou durante a indexação");
        transaction.execute(SCHEMA, [])?;
        let replaced = transaction.execute("DELETE FROM chunks WHERE path = ?", [source])? > 0;
        let mut count = 0;
        {
            let mut insert = transaction.prepare("INSERT INTO chunks VALUES (?, ?, ?, ?, ?, ?)")?;
            for section in extraction.sections {
                for chunk in ingest::chunks(&section.text) {
                    // A tabela mantém compatibilidade com índices antigos. Para mídia, o par
                    // de posições guarda milissegundos; os demais formatos guardam linhas.
                    let (start, end) = section
                        .time
                        .unwrap_or((chunk.line_start as u64, chunk.line_end as u64));
                    insert.execute(params![
                        chunk.text,
                        filename,
                        source,
                        section.page,
                        start,
                        end
                    ])?;
                    count += 1;
                }
            }
        }
        ensure!(count > 0, "Nenhum trecho extraível");
        transaction.commit()?;
        Ok(IndexedStats {
            chunks: count,
            source_bytes: metadata.len(),
            characters,
            elapsed: started.elapsed(),
            replaced,
            used_placeholder: extraction.used_placeholder,
            method: extraction.method,
        })
    }

    fn prune_missing(&self, root: &Path) -> Result<Vec<String>> {
        if self.reader()?.is_none() {
            return Ok(Vec::new());
        }
        let mut connection = self.connect(OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            fs::metadata(root)?.is_dir(),
            "A pasta mudou durante a indexação"
        );
        let paths = {
            let mut statement =
                transaction.prepare("SELECT DISTINCT path FROM chunks ORDER BY path")?;
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut removed = Vec::new();
        {
            let mut delete = transaction.prepare("DELETE FROM chunks WHERE path = ?")?;
            for path in paths
                .into_iter()
                .filter(|path| Path::new(path).starts_with(root))
            {
                let missing = match fs::symlink_metadata(&path) {
                    Ok(metadata) => !metadata.is_file(),
                    Err(error)
                        if matches!(
                            error.kind(),
                            ErrorKind::NotFound | ErrorKind::NotADirectory
                        ) =>
                    {
                        true
                    }
                    Err(error) => {
                        return Err(error).with_context(|| format!("Falha ao verificar {path}"));
                    }
                };
                if missing && delete.execute([&path])? > 0 {
                    removed.push(path);
                }
            }
        }
        ensure!(
            fs::metadata(root)?.is_dir(),
            "A pasta mudou durante a indexação"
        );
        transaction.commit()?;
        Ok(removed)
    }

    pub fn remove(&self, path: &Path) -> Result<usize> {
        if self.reader()?.is_none() {
            return Ok(0);
        }
        let path = resolve_source(path)?;
        let source = path
            .to_str()
            .context("O caminho do documento precisa estar em UTF-8")?;
        self.delete_indexed(source)
    }

    pub fn remove_indexed(&self, source: &str) -> Result<usize> {
        if self.reader()?.is_none() {
            return Ok(0);
        }
        self.delete_indexed(source)
    }

    fn delete_indexed(&self, source: &str) -> Result<usize> {
        let connection = self.connect(OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        Ok(connection.execute("DELETE FROM chunks WHERE path = ?", [source])?)
    }
}

fn visible(entry: &DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();
    entry.depth() == 0
        || (!name.starts_with('.')
            && !(entry.file_type().is_dir()
                && matches!(
                    name.as_ref(),
                    "venv" | "node_modules" | "__pycache__" | "target"
                )))
}

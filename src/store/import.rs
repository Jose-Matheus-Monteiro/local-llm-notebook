use super::{Notebook, SCHEMA};
use crate::ingest;
use crate::model::{ImportReport, IndexedDocument};
use crate::platform::files::resolve_source;
use anyhow::{Context, Result, ensure};
use rusqlite::{OpenFlags, TransactionBehavior, params};
use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use walkdir::{DirEntry, WalkDir};

impl Notebook {
    pub fn import(&self, inputs: &[PathBuf]) -> ImportReport {
        let mut report = ImportReport::default();
        let mut seen = HashSet::new();
        for input in inputs {
            let path = match fs::canonicalize(input) {
                Ok(path) => path,
                Err(error) => {
                    report.errors.push(format!("{}: {error}", input.display()));
                    continue;
                }
            };
            if !path.is_dir() {
                self.record_document(&path, &mut seen, &mut report);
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
                        self.record_document(entry.path(), &mut seen, &mut report);
                    }
                    Ok(_) => (),
                    Err(error) => {
                        complete = false;
                        report.errors.push(error.to_string());
                    }
                }
            }
            if complete {
                match self.prune_missing(&path) {
                    Ok(removed) => report.removed += removed,
                    Err(error) => report.errors.push(format!("{}: {error:#}", path.display())),
                }
            }
        }
        report
    }

    fn record_document(&self, path: &Path, seen: &mut HashSet<PathBuf>, report: &mut ImportReport) {
        if !seen.insert(path.to_path_buf()) {
            return;
        }
        match self.ingest(path) {
            Ok(chunks) => report.documents.push(IndexedDocument {
                path: path.display().to_string(),
                chunks,
            }),
            Err(error) => report.errors.push(format!("{}: {error:#}", path.display())),
        }
    }

    fn ingest(&self, path: &Path) -> Result<usize> {
        let source = path
            .to_str()
            .context("O caminho do documento precisa estar em UTF-8")?;
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .context("Nome de arquivo inválido")?;
        let sections = ingest::extract(path)?;
        ensure!(
            sections
                .iter()
                .any(|section| !section.text.trim().is_empty()),
            "Nenhum texto extraível"
        );

        let mut connection = self.writer()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            fs::metadata(path)?.is_file(),
            "O documento mudou durante a indexação"
        );
        transaction.execute(SCHEMA, [])?;
        transaction.execute("DELETE FROM chunks WHERE path = ?", [source])?;
        let mut count = 0;
        {
            let mut insert = transaction.prepare("INSERT INTO chunks VALUES (?, ?, ?, ?, ?, ?)")?;
            for section in sections {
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
        Ok(count)
    }

    fn prune_missing(&self, root: &Path) -> Result<usize> {
        if self.reader()?.is_none() {
            return Ok(0);
        }
        let mut connection = self.connect(OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            fs::metadata(root)?.is_dir(),
            "A pasta mudou durante a indexação"
        );
        let paths = {
            let mut statement = transaction.prepare("SELECT DISTINCT path FROM chunks")?;
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut removed = 0;
        {
            let mut delete = transaction.prepare("DELETE FROM chunks WHERE path = ?")?;
            for path in paths
                .iter()
                .filter(|path| Path::new(path).starts_with(root))
            {
                let missing = match fs::symlink_metadata(path) {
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
                if missing && delete.execute([path])? > 0 {
                    removed += 1;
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

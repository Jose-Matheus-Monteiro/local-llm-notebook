use super::catalog::{begin_index_write, touch_metadata};
use super::{
    Notebook, SCHEMA,
    folders::{FileStamp, forget_file, index_settings_key, record_folder, save_file, unchanged},
    has_table,
};
use crate::ingest;
use crate::model::{
    FileStage, ImportEntry, ImportOutcome, ImportProgress, ImportSource, ImportUpdate,
    IndexedStats, is_web_address,
};
use crate::platform::{cancellation, files::resolve_source};
use crate::settings::IndexSettings;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags, params};
use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Instant;
use walkdir::{DirEntry, WalkDir};

impl Notebook {
    pub fn import(
        &self,
        inputs: &[ImportSource],
        force: bool,
        mut update: impl FnMut(ImportUpdate),
    ) -> Result<()> {
        cancellation::check()?;
        let settings = match self
            .index_settings()
            .and_then(IndexSettings::with_environment)
        {
            Ok(settings) => settings,
            Err(error) => {
                for input in inputs {
                    update(ImportUpdate::Entry(ImportEntry {
                        path: input.label().into_owned(),
                        outcome: ImportOutcome::Failed(format!(
                            "Configurações de indexação · {error:#}"
                        )),
                    }));
                }
                return cancellation::check();
            }
        };
        let settings_key = match index_settings_key(&settings) {
            Ok(key) => key,
            Err(error) => {
                for input in inputs {
                    update(ImportUpdate::Entry(ImportEntry {
                        path: input.label().into_owned(),
                        outcome: ImportOutcome::Failed(error.to_string()),
                    }));
                }
                return cancellation::check();
            }
        };
        let mut explicit = HashSet::new();
        let mut seen = HashSet::new();
        let mut files = Vec::new();
        let mut roots = Vec::new();
        update(ImportUpdate::Progress(ImportProgress::Discovering));
        for input in inputs {
            cancellation::check()?;
            let ImportSource::Local(input) = input else {
                match ingest::web::parse(&input.label()) {
                    Ok(url) => {
                        let source = ImportSource::Web(url.into());
                        if seen.insert(source.clone()) {
                            files.push(source);
                        }
                    }
                    Err(error) => update(ImportUpdate::Entry(ImportEntry {
                        path: input.label().into_owned(),
                        outcome: ImportOutcome::Failed(format!("{error:#}")),
                    })),
                }
                continue;
            };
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
                explicit.insert(path.clone());
                let source = ImportSource::Local(path);
                if seen.insert(source.clone()) {
                    files.push(source);
                }
                continue;
            }
            let mut complete = true;
            for entry in WalkDir::new(&path)
                .sort_by_file_name()
                .into_iter()
                .filter_entry(visible)
            {
                cancellation::check()?;
                match entry {
                    Ok(entry) if entry.file_type().is_file() && ingest::supported(entry.path()) => {
                        let source = ImportSource::Local(entry.into_path());
                        if seen.insert(source.clone()) {
                            files.push(source);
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
        cancellation::check()?;
        if files.is_empty() && roots.is_empty() {
            return Ok(());
        }
        let mut connection = self.writer()?;
        let mut transaction = begin_index_write(&mut connection)?;
        for (completed, path) in files.into_iter().enumerate() {
            cancellation::check()?;
            let mut last_stage = FileStage::Checking;
            let mut progress = |stage| {
                last_stage = stage;
                update(ImportUpdate::Progress(ImportProgress::Indexing {
                    path: path.clone(),
                    stage,
                    completed,
                    total,
                }));
            };
            let incremental =
                matches!(&path, ImportSource::Local(path) if !force && !explicit.contains(path));
            let savepoint = transaction.savepoint()?;
            let outcome = match Self::ingest(
                &savepoint,
                &path,
                &settings,
                &settings_key,
                incremental,
                &mut progress,
            ) {
                Ok(outcome) => {
                    savepoint.commit()?;
                    outcome
                }
                Err(error) => {
                    savepoint.finish()?;
                    cancellation::check()?;
                    ImportOutcome::Failed(format!("{error:#}"))
                }
            };
            update(ImportUpdate::Entry(ImportEntry {
                path: path.label().into_owned(),
                outcome,
            }));
            update(ImportUpdate::Progress(ImportProgress::Indexing {
                path,
                stage: last_stage,
                completed: completed + 1,
                total,
            }));
        }
        cancellation::check()?;
        if !roots.is_empty() {
            update(ImportUpdate::Progress(ImportProgress::Cleaning { total }));
        }
        for path in roots {
            cancellation::check()?;
            let savepoint = transaction.savepoint()?;
            match Self::prune_missing(&savepoint, &path) {
                Ok(removed) => {
                    savepoint.commit()?;
                    for path in removed {
                        update(ImportUpdate::Entry(ImportEntry {
                            path,
                            outcome: ImportOutcome::Removed,
                        }));
                    }
                }
                Err(error) => {
                    savepoint.finish()?;
                    cancellation::check()?;
                    update(ImportUpdate::Entry(ImportEntry {
                        path: path.display().to_string(),
                        outcome: ImportOutcome::Failed(format!("{error:#}")),
                    }));
                }
            }
        }
        cancellation::check()?;
        if total != 0 && crate::hybrid::installed().is_some() {
            update(ImportUpdate::Progress(ImportProgress::Embedding { total }));
            let savepoint = transaction.savepoint()?;
            match super::semantic::build_import_embeddings(&savepoint) {
                Ok(()) => savepoint.commit()?,
                Err(error) => {
                    savepoint.finish()?;
                    cancellation::check()?;
                    update(ImportUpdate::Entry(ImportEntry {
                        path: "Busca híbrida".to_owned(),
                        outcome: ImportOutcome::Failed(format!(
                            "Os trechos continuam disponíveis por palavras-chave. Falha na vetorização · {error:#}"
                        )),
                    }));
                }
            }
        }
        cancellation::begin_commit()?;
        update(ImportUpdate::Progress(ImportProgress::Saving { total }));
        transaction.commit()?;
        Ok(())
    }

    fn ingest(
        transaction: &Connection,
        target: &ImportSource,
        settings: &IndexSettings,
        settings_key: &str,
        incremental: bool,
        progress: &mut dyn FnMut(FileStage),
    ) -> Result<ImportOutcome> {
        let stamp = if let ImportSource::Local(path) = target {
            progress(FileStage::Checking);
            let stamp = FileStamp::read(path)?;
            if incremental && unchanged(transaction, path, &stamp, settings_key)? {
                return Ok(ImportOutcome::Unchanged);
            }
            Some(stamp)
        } else {
            None
        };
        let started = Instant::now();
        let (source, filename, extraction, remote) = match target {
            ImportSource::Local(path) => {
                let source = path
                    .to_str()
                    .context("O caminho do documento precisa estar em UTF-8")?;
                let filename = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .context("Nome de arquivo inválido")?;
                (
                    source,
                    filename.to_owned(),
                    ingest::extract(path, settings, progress)?,
                    None,
                )
            }
            ImportSource::Web(link) => {
                let web = ingest::web::extract(link, settings, progress)?;
                let filename = web.origin.title.clone().unwrap_or_else(|| link.clone());
                (
                    link.as_str(),
                    filename,
                    web.extraction,
                    Some((web.bytes, web.origin)),
                )
            }
        };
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

        progress(FileStage::Writing);
        cancellation::check()?;
        let (source_bytes, web) = if let Some((bytes, origin)) = remote {
            (bytes, Some(Box::new(origin)))
        } else if let ImportSource::Local(path) = target {
            let metadata = fs::metadata(path)?;
            ensure!(
                stamp.as_ref() == Some(&FileStamp::read(path)?),
                "O documento mudou durante a indexação"
            );
            (metadata.len(), None)
        } else {
            unreachable!("o conteúdo de um link tem metadados");
        };
        transaction.execute(SCHEMA, [])?;
        forget_embeddings(transaction, source)?;
        let replaced = transaction.execute("DELETE FROM chunks WHERE path = ?", [source])? > 0;
        let mut count = 0;
        {
            let mut insert = transaction.prepare("INSERT INTO chunks VALUES (?, ?, ?, ?, ?, ?)")?;
            for section in extraction.sections {
                for chunk in
                    ingest::chunks(&section.text, settings.chunk_size, settings.chunk_overlap)
                {
                    cancellation::check()?;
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
        save_file(transaction, source, stamp.as_ref(), settings_key)?;
        touch_metadata(transaction)?;
        Ok(ImportOutcome::Indexed(IndexedStats {
            chunks: count,
            chunk_size: settings.chunk_size,
            chunk_overlap: settings.chunk_overlap,
            source_bytes,
            characters,
            elapsed: started.elapsed(),
            replaced,
            used_placeholder: extraction.used_placeholder,
            web,
            method: extraction.method,
        }))
    }

    fn prune_missing(transaction: &Connection, root: &Path) -> Result<Vec<String>> {
        ensure!(
            fs::metadata(root)?.is_dir(),
            "A pasta mudou durante a indexação"
        );
        let paths = if has_table(transaction, "chunks")? {
            let mut statement =
                transaction.prepare("SELECT DISTINCT path FROM chunks ORDER BY path")?;
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            Vec::new()
        };
        let mut removed = Vec::new();
        if !paths.is_empty() {
            let mut delete = transaction.prepare("DELETE FROM chunks WHERE path = ?")?;
            for path in paths
                .into_iter()
                .filter(|path| !is_web_address(path) && Path::new(path).starts_with(root))
            {
                cancellation::check()?;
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
                if missing {
                    forget_embeddings(transaction, &path)?;
                    if delete.execute([&path])? == 0 {
                        continue;
                    }
                    forget_file(transaction, &path)?;
                    removed.push(path);
                }
            }
        }
        ensure!(
            fs::metadata(root)?.is_dir(),
            "A pasta mudou durante a indexação"
        );
        if !removed.is_empty() {
            touch_metadata(transaction)?;
        }
        record_folder(transaction, root, true)?;
        Ok(removed)
    }

    pub fn remove(&self, source: &ImportSource) -> Result<usize> {
        if self.reader()?.is_none() {
            return Ok(0);
        }
        match source {
            ImportSource::Local(path) => {
                let path = resolve_source(path)?;
                self.delete_indexed(
                    path.to_str()
                        .context("O caminho do documento precisa estar em UTF-8")?,
                )
            }
            ImportSource::Web(url) => self.delete_indexed(ingest::web::parse(url)?.as_str()),
        }
    }

    pub fn remove_indexed(&self, source: &str) -> Result<usize> {
        if self.reader()?.is_none() {
            return Ok(0);
        }
        self.delete_indexed(source)
    }

    fn delete_indexed(&self, source: &str) -> Result<usize> {
        let mut connection = self.connect(OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let transaction = begin_index_write(&mut connection)?;
        forget_embeddings(&transaction, source)?;
        let count = transaction.execute("DELETE FROM chunks WHERE path = ?", [source])?;
        if count > 0 {
            forget_file(&transaction, source)?;
            touch_metadata(&transaction)?;
        }
        transaction.commit()?;
        Ok(count)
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

fn forget_embeddings(transaction: &Connection, path: &str) -> Result<()> {
    if has_table(transaction, "chunk_embeddings")? {
        transaction.execute("DELETE FROM chunk_embeddings WHERE chunk_id IN (SELECT rowid FROM chunks WHERE path = ?)", [path])?;
    }
    Ok(())
}

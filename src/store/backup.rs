use super::catalog::begin_index_write;
use super::folders::restore_file;
use super::settings::read_settings;
use super::{Catalog, NotebookRecord, SCHEMA, has_table};
use crate::model::{Kind, is_web_address};
use crate::platform::files::{open_indexed, source_limit};
use crate::settings::IndexSettings;
use anyhow::{Context, Result, ensure};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const VERSION: u32 = 1;
const MANIFEST_LIMIT: u64 = 8 * 1024 * 1024;
const CHUNKS_LIMIT: u64 = 1024 * 1024 * 1024;
const LINE_LIMIT: u64 = 128 * 1024;
const MEDIA_LIMIT: u64 = 20 * 1024 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    name: String,
    goal: String,
    created_ms: Option<i64>,
    modified_ms: Option<i64>,
    settings: IndexSettings,
    sources: Vec<Source>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Source {
    path: String,
    filename: String,
    modified_ms: Option<i64>,
    included: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Chunk {
    source: usize,
    page: Option<u64>,
    start: Option<u64>,
    end: Option<u64>,
    text: String,
}

pub fn export_notebook(
    record: &NotebookRecord,
    destination: &Path,
    include_files: bool,
) -> Result<()> {
    let parent = output_parent(destination)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    let mut archive = ZipWriter::new(staged.as_file_mut());
    let connection = record
        .notebook
        .read_connection()?
        .context("Índice do caderno indisponível")?;
    let settings = read_settings(&connection)?;
    let has_chunks = has_table(&connection, "chunks")?;
    let mut sources = Vec::new();
    if has_chunks {
        let (date, join) = if has_table(&connection, "indexed_files")? {
            (
                "indexed_files.modified_ms",
                "LEFT JOIN indexed_files ON indexed_files.path = chunks.path",
            )
        } else {
            ("NULL", "")
        };
        let mut statement = connection.prepare(&format!(
            "SELECT chunks.path, MIN(filename), {date} FROM chunks {join} GROUP BY chunks.path ORDER BY chunks.path"
        ))?;
        sources = statement
            .query_map([], |row| {
                let path: String = row.get(0)?;
                let included =
                    include_files && Path::new(&path).is_absolute() && !is_web_address(&path);
                Ok(Source {
                    path,
                    filename: row.get(1)?,
                    modified_ms: row.get(2)?,
                    included,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
    }
    let dates = if has_table(&connection, "notebook_metadata")? {
        connection.query_row(
            "SELECT created_ms, modified_ms FROM notebook_metadata WHERE id=1",
            [],
            |row| Ok((Some(row.get(0)?), Some(row.get(1)?))),
        )?
    } else {
        (None, None)
    };
    let manifest = Manifest {
        version: VERSION,
        name: record.name.clone(),
        goal: record.goal.clone(),
        created_ms: dates.0,
        modified_ms: dates.1,
        settings,
        sources,
    };
    let json = serde_json::to_vec(&manifest)?;
    ensure!(
        json.len() as u64 <= MANIFEST_LIMIT,
        "Manifesto excede o limite"
    );
    archive.start_file("manifest.json", compressed())?;
    archive.write_all(&json)?;
    archive.start_file("chunks.jsonl", compressed())?;
    if has_chunks {
        let ids: HashMap<_, _> = manifest
            .sources
            .iter()
            .enumerate()
            .map(|(id, source)| (source.path.as_str(), id))
            .collect();
        let mut statement = connection
            .prepare("SELECT path,page,line_start,line_end,text FROM chunks ORDER BY rowid")?;
        let mut rows = statement.query([])?;
        let mut bytes = 0_u64;
        while let Some(row) = rows.next()? {
            let path: String = row.get(0)?;
            let chunk = Chunk {
                source: ids[path.as_str()],
                page: row.get(1)?,
                start: row.get(2)?,
                end: row.get(3)?,
                text: row.get(4)?,
            };
            let json = serde_json::to_vec(&chunk)?;
            bytes = bytes.saturating_add(json.len() as u64 + 1);
            ensure!(
                bytes <= CHUNKS_LIMIT && (json.len() as u64) < LINE_LIMIT,
                "Trechos excedem o limite de backup"
            );
            archive.write_all(&json)?;
            archive.write_all(b"\n")?;
        }
    }
    drop(connection);
    let mut total = 0_u64;
    for (id, source) in manifest
        .sources
        .iter()
        .enumerate()
        .filter(|(_, source)| source.included)
    {
        let path = Path::new(&source.path);
        let kind = Kind::from_path(path).context("Formato de arquivo incompatível com backup")?;
        let mut file = open_indexed(path, kind)?;
        let before = super::folders::FileStamp::read(path)?;
        let limit = source_limit(kind).min(MEDIA_LIMIT.saturating_sub(total));
        archive.start_file(
            entry_name(id),
            SimpleFileOptions::default().large_file(true),
        )?;
        let copied = io::copy(&mut (&mut file).take(limit + 1), &mut archive)?;
        ensure!(copied <= limit, "Arquivos excedem o limite de backup");
        ensure!(
            before == super::folders::FileStamp::read(path)?,
            "Um arquivo mudou durante o backup"
        );
        total += copied;
    }
    archive.finish()?;
    staged.as_file().sync_all()?;
    staged.persist_noclobber(destination)?;
    Ok(())
}

pub fn restore_notebook(
    catalog: &Catalog,
    archive: &Path,
    name: Option<&str>,
    files_dir: Option<&Path>,
) -> Result<(NotebookRecord, Option<PathBuf>)> {
    let file = File::open(archive)?;
    ensure!(
        file.metadata()?.len() <= MEDIA_LIMIT + 2 * CHUNKS_LIMIT,
        "Backup grande demais"
    );
    let mut archive = ZipArchive::new(file)?;
    let manifest = {
        let mut entry = archive.by_name("manifest.json")?;
        ensure!(
            entry.is_file() && entry.size() <= MANIFEST_LIMIT,
            "Manifesto inválido"
        );
        let mut json = Vec::new();
        (&mut entry)
            .take(MANIFEST_LIMIT + 1)
            .read_to_end(&mut json)?;
        ensure!(
            json.len() as u64 <= MANIFEST_LIMIT,
            "Manifesto excede o limite"
        );
        serde_json::from_slice::<Manifest>(&json)?
    };
    ensure!(
        manifest.version == VERSION,
        "Formato de backup incompatível"
    );
    manifest.settings.validate()?;
    let files = if manifest.sources.iter().any(|source| source.included) {
        let parent = files_dir
            .context("Informe --files-dir para restaurar as cópias.")?
            .canonicalize()?;
        Some(
            tempfile::Builder::new()
                .prefix("notebook-restored-")
                .tempdir_in(parent)?,
        )
    } else {
        None
    };
    let mut paths = Vec::with_capacity(manifest.sources.len());
    let mut seen = HashSet::new();
    let mut total = 0_u64;
    for (id, source) in manifest.sources.iter().enumerate() {
        ensure!(
            source.path.len() <= 32768 && !source.path.is_empty() && !source.path.contains('\0'),
            "Origem inválida"
        );
        ensure!(
            source.filename.len() <= 32768 && !source.filename.contains('\0'),
            "Nome de arquivo inválido"
        );
        let path = if source.included {
            let parent = files
                .as_ref()
                .context("Diretório de restauração ausente")?
                .path();
            let filename = safe_filename(&source.path)?;
            let kind = Kind::from_path(Path::new(filename)).context("Formato de cópia inválido")?;
            let directory = parent.join(id.to_string());
            fs::create_dir(&directory)?;
            let path = directory.join(filename);
            let mut entry = archive.by_name(&entry_name(id))?;
            let limit = source_limit(kind).min(MEDIA_LIMIT.saturating_sub(total));
            ensure!(
                entry.is_file() && entry.size() <= limit,
                "Cópia inválida ou grande demais"
            );
            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?;
            let copied = io::copy(&mut (&mut entry).take(limit + 1), &mut output)?;
            ensure!(
                copied <= limit && copied == entry.size(),
                "Cópia excede o limite ou está incompleta"
            );
            total += copied;
            path.into_os_string()
                .into_string()
                .map_err(|_| anyhow::anyhow!("Caminho precisa estar em UTF-8"))?
        } else if is_web_address(&source.path) || source.path.starts_with("backup:") {
            source.path.clone()
        } else {
            format!("backup:{}", source.path)
        };
        ensure!(seen.insert(path.clone()), "Origem duplicada no backup");
        paths.push(path);
    }
    let mut chunks = archive.by_name("chunks.jsonl")?;
    ensure!(
        chunks.is_file() && chunks.size() <= CHUNKS_LIMIT,
        "Trechos inválidos ou grandes demais"
    );
    let mut reader = BufReader::new((&mut chunks).take(CHUNKS_LIMIT + 1));
    let record =
        catalog.create_with(name.unwrap_or(&manifest.name), &manifest.goal, |notebook| {
            notebook.save_index_settings(&IndexSettings::default(), &manifest.settings)?;
            let mut connection = notebook.writer()?;
            let transaction = begin_index_write(&mut connection)?;
            transaction.execute(SCHEMA, [])?;
            {
                let mut insert =
                    transaction.prepare("INSERT INTO chunks VALUES (?, ?, ?, ?, ?, ?)")?;
                let mut line = String::new();
                let mut bytes = 0_u64;
                loop {
                    line.clear();
                    let read = (&mut reader).take(LINE_LIMIT).read_line(&mut line)?;
                    if read == 0 {
                        break;
                    }
                    bytes = bytes.saturating_add(read as u64);
                    ensure!(
                        bytes <= CHUNKS_LIMIT && line.ends_with('\n'),
                        "Trecho inválido ou grande demais"
                    );
                    let chunk: Chunk = serde_json::from_str(&line)?;
                    let path = paths
                        .get(chunk.source)
                        .context("Origem de trecho inválida")?;
                    let source = &manifest.sources[chunk.source];
                    ensure!(
                        !chunk.text.is_empty() && chunk.page != Some(0),
                        "Trecho inválido"
                    );
                    insert.execute(params![
                        chunk.text,
                        source.filename,
                        path,
                        chunk.page,
                        chunk.start,
                        chunk.end
                    ])?;
                }
            }
            for (path, source) in paths.iter().zip(&manifest.sources) {
                if let Some(modified_ms) = source.modified_ms {
                    restore_file(&transaction, path, modified_ms)?;
                }
            }
            transaction.execute(
                "UPDATE notebook_metadata SET created_ms=COALESCE(?1, created_ms), modified_ms=COALESCE(?2, modified_ms) WHERE id=1",
                params![manifest.created_ms, manifest.modified_ms],
            )?;
            transaction.commit()?;
            Ok(())
        })?;
    Ok((record, files.map(tempfile::TempDir::keep)))
}

fn output_parent(path: &Path) -> Result<PathBuf> {
    Ok(std::path::absolute(path)?
        .parent()
        .context("Destino inválido")?
        .to_path_buf())
}

fn compressed() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
}

fn entry_name(id: usize) -> String {
    format!("files/{id}")
}

fn safe_filename(path: &str) -> Result<&str> {
    let filename = path
        .rsplit(['/', '\\'])
        .next()
        .context("Nome de arquivo inválido")?;
    ensure!(
        matches!(
            Path::new(filename).components().next(),
            Some(Component::Normal(_))
        ) && !filename.contains(':')
            && filename.len() <= 240,
        "Nome de arquivo inválido"
    );
    Ok(filename)
}

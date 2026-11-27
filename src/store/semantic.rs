use super::catalog::begin_index_write;
use super::folders::FileStamp;
use super::query::{metadata_sql, read_result};
use super::{Notebook, SearchFilter, has_table};
use crate::hybrid::{self, Runtime};
use crate::model::SearchResult;
use crate::platform::{cancellation, environment, files::app_data_dir, process::run_with_input};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

const DIMENSIONS: usize = 384;
const BATCH: usize = 128;
const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS chunk_embeddings (
    chunk_id INTEGER PRIMARY KEY, model TEXT NOT NULL, content TEXT NOT NULL, vector BLOB NOT NULL
)";

const ENCODE: &str = r#"
import json
import os
import sys

os.environ["HF_HUB_OFFLINE"] = "1"
os.environ["TRANSFORMERS_OFFLINE"] = "1"
os.environ["HF_HUB_DISABLE_TELEMETRY"] = "1"
from sentence_transformers import SentenceTransformer
import torch

torch.set_num_threads(min(4, os.cpu_count() or 1))

model = SentenceTransformer(
    sys.argv[1], device="cpu", local_files_only=True, trust_remote_code=False,
    model_kwargs={"use_safetensors": True},
)
vectors = model.encode(json.load(sys.stdin), normalize_embeddings=True, show_progress_bar=False)
json.dump(vectors.tolist(), sys.stdout, allow_nan=False)
"#;

struct Encoder {
    directory: PathBuf,
    python: PathBuf,
    key: String,
}

pub(super) struct SemanticQuery {
    key: String,
    vector: Vec<f32>,
}

impl Encoder {
    fn local() -> Result<Self> {
        let managed = hybrid::installed();
        let model = environment::value("LOCAL_LLM_NOTEBOOK_EMBED_MODEL").map(PathBuf::from);
        let use_managed_python = model.is_none();
        let directory = match (model, &managed) {
            (Some(model), _) => model,
            (None, Some(runtime)) => runtime.model.clone(),
            (None, None) => app_data_dir()?.join("models/multilingual-e5-small"),
        };
        let python = environment::value("LOCAL_LLM_NOTEBOOK_EMBED_PYTHON")
            .map(PathBuf::from)
            .or_else(|| {
                managed
                    .filter(|_| use_managed_python)
                    .map(|runtime| runtime.python)
            })
            .unwrap_or_else(|| "python3".into());
        Self::new(python, directory)
    }

    fn new(python: PathBuf, directory: PathBuf) -> Result<Self> {
        let directory = directory
            .canonicalize()
            .context("Modelo local indisponível. Execute local-llm-notebook setup-hybrid")?;
        let config = FileStamp::read(&directory.join("config.json").canonicalize()?)?;
        let weights = FileStamp::read(&directory.join("model.safetensors").canonicalize()?)?;
        let tokenizer = FileStamp::read(&directory.join("tokenizer.json").canonicalize()?)?;
        let key = serde_json::to_string(&("e5-small-v1", &directory, config, weights, tokenizer))?;
        Ok(Self {
            directory,
            python,
            key,
        })
    }

    fn encode<'a>(
        &self,
        prefix: &str,
        texts: impl IntoIterator<Item = &'a str>,
    ) -> Result<Vec<Vec<f32>>> {
        let inputs: Vec<_> = texts
            .into_iter()
            .map(|text| format!("{prefix}: {text}"))
            .collect();
        let mut input = tempfile::tempfile()?;
        serde_json::to_writer(&mut input, &inputs)?;
        input.flush()?;
        input.seek(SeekFrom::Start(0))?;
        let output = run_with_input(
            Command::new(&self.python)
                .args(["-I", "-B"])
                .arg("-c")
                .arg(ENCODE)
                .arg(&self.directory),
            Some(input),
            Duration::from_secs(300),
            8 * 1024 * 1024,
        )
        .context("Falha ao executar o modelo de busca local")?;
        let mut vectors: Vec<Vec<f32>> = serde_json::from_reader(output)?;
        ensure!(
            vectors.len() == inputs.len(),
            "Quantidade inválida de vetores"
        );
        for vector in &mut vectors {
            ensure!(
                vector.len() == DIMENSIONS && vector.iter().all(|value| value.is_finite()),
                "Vetor inválido"
            );
            let norm = vector
                .iter()
                .map(|value| f64::from(*value).powi(2))
                .sum::<f64>()
                .sqrt();
            ensure!(norm > 0.0, "Vetor vazio");
            for value in vector {
                *value = (f64::from(*value) / norm) as f32;
            }
        }
        Ok(vectors)
    }
}

pub(crate) fn verify_encoder(runtime: &Runtime) -> Result<()> {
    Encoder::new(runtime.python.clone(), runtime.model.clone())?
        .encode("query", ["teste local"])?;
    Ok(())
}

impl SemanticQuery {
    pub(super) fn create(query: &str) -> Result<Self> {
        let encoder = Encoder::local()?;
        let vector = encoder
            .encode("query", [query])?
            .pop()
            .context("Consulta sem vetor")?;
        Ok(Self {
            key: encoder.key,
            vector,
        })
    }
}

pub(super) fn build_import_embeddings(transaction: &Connection) -> Result<()> {
    if !has_table(transaction, "chunks")? {
        return Ok(());
    }
    let encoder = Encoder::local()?;
    encoder.prepare_index(transaction)?;
    let mut last = 0;
    loop {
        cancellation::check()?;
        let chunks = encoder.pending(transaction, last)?;
        let Some((id, _)) = chunks.last() else {
            return Ok(());
        };
        last = *id;
        let vectors = encoder.encode("passage", chunks.iter().map(|(_, text)| text.as_str()))?;
        encoder.save_vectors(transaction, chunks, vectors)?;
    }
}

impl Encoder {
    fn prepare_index(&self, connection: &Connection) -> Result<()> {
        connection.execute(SCHEMA, [])?;
        connection.execute(
            "DELETE FROM chunk_embeddings WHERE model <> ? OR
             NOT EXISTS (SELECT 1 FROM chunks WHERE rowid = chunk_id AND text = content)",
            [&self.key],
        )?;
        Ok(())
    }

    fn pending(&self, connection: &Connection, last: i64) -> Result<Vec<(i64, String)>> {
        let mut statement = connection.prepare(
            "SELECT chunks.rowid, chunks.text FROM chunks
             LEFT JOIN chunk_embeddings ON chunk_id = chunks.rowid
             WHERE chunks.rowid > ? AND (chunk_id IS NULL OR content <> chunks.text OR model <> ?)
             ORDER BY chunks.rowid LIMIT ?",
        )?;
        Ok(statement
            .query_map(params![last, self.key, BATCH], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    fn save_vectors(
        &self,
        connection: &Connection,
        chunks: Vec<(i64, String)>,
        vectors: Vec<Vec<f32>>,
    ) -> Result<usize> {
        let mut count = 0;
        let mut insert = connection.prepare(
            "INSERT OR REPLACE INTO chunk_embeddings
             SELECT rowid, ?1, text, ?2 FROM chunks WHERE rowid = ?3 AND text = ?4",
        )?;
        for ((id, content), vector) in chunks.into_iter().zip(vectors) {
            cancellation::check()?;
            let bytes: Vec<_> = vector.into_iter().flat_map(f32::to_le_bytes).collect();
            count += insert.execute(params![self.key, bytes, id, content])?;
        }
        Ok(count)
    }
}

impl Notebook {
    pub fn build_embeddings(&self) -> Result<usize> {
        if self.reader()?.is_none() {
            return Ok(0);
        }
        let encoder = Encoder::local()?;
        {
            let mut connection = self.writer()?;
            let transaction = begin_index_write(&mut connection)?;
            encoder.prepare_index(&transaction)?;
            transaction.commit()?;
        }
        let mut last = 0;
        let mut count = 0;
        loop {
            let Some(connection) = self.reader()? else {
                break;
            };
            let chunks = encoder.pending(&connection, last)?;
            drop(connection);
            let Some((id, _)) = chunks.last() else {
                break;
            };
            last = *id;
            let vectors =
                encoder.encode("passage", chunks.iter().map(|(_, text)| text.as_str()))?;
            let mut connection = self.writer()?;
            let transaction = begin_index_write(&mut connection)?;
            count += encoder.save_vectors(&transaction, chunks, vectors)?;
            transaction.commit()?;
        }
        Ok(count)
    }

    pub(super) fn semantic_hits(
        &self,
        query: &SemanticQuery,
        limit: usize,
        filter: &SearchFilter,
    ) -> Result<Vec<(i64, SearchResult)>> {
        let Some(connection) = self.reader()? else {
            return Ok(Vec::new());
        };
        if !has_table(&connection, "chunk_embeddings")? {
            return Ok(Vec::new());
        }
        let (metadata, join) = metadata_sql(&connection, filter)?;
        // Retain only the best candidates while scanning the vectors.
        let mut best: Vec<(i64, f32, SearchResult)> = Vec::new();
        let mut statement = connection.prepare(&format!(
            "SELECT chunks.path, page, line_start, line_end, chunks.text, {metadata}, chunks.rowid, vector
             FROM chunk_embeddings JOIN chunks ON chunks.rowid = chunk_id AND chunks.text = content
             {join} WHERE model = ?"
        ))?;
        let mut rows = statement.query([&query.key])?;
        while let Some(row) = rows.next()? {
            let path: String = row.get(0)?;
            if !filter.matches(&path, row.get(5)?) {
                continue;
            }
            let id: i64 = row.get(6)?;
            let vector = row.get_ref(7)?.as_blob()?;
            if vector.len() != DIMENSIONS * 4 {
                continue;
            }
            let score = vector
                .as_chunks::<4>()
                .0
                .iter()
                .zip(&query.vector)
                .map(|(bytes, query)| f32::from_le_bytes(*bytes) * query)
                .sum::<f32>();
            if !score.is_finite() {
                continue;
            }
            let position = best.partition_point(|(other_id, other_score, _)| {
                other_score
                    .total_cmp(&score)
                    .then_with(|| id.cmp(other_id))
                    .is_ge()
            });
            if position < limit {
                best.insert(position, (id, score, read_result(row, path)?));
                best.truncate(limit);
            }
        }
        Ok(best.into_iter().map(|(id, _, hit)| (id, hit)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{DIMENSIONS, Notebook, SCHEMA, SearchFilter, SemanticQuery};
    use rusqlite::params;

    #[test]
    fn hybrid_keeps_lexical_matches_and_retrieves_semantic_only_matches() {
        let folder = tempfile::tempdir().unwrap();
        let notebook = Notebook::new(folder.path().join("index.sqlite3")).unwrap();
        let connection = notebook.writer().unwrap();
        connection.execute(super::super::SCHEMA, []).unwrap();
        connection.execute(SCHEMA, []).unwrap();
        let mut vector = vec![0.0_f32; DIMENSIONS];
        vector[0] = 1.0;
        let bytes: Vec<_> = vector.iter().copied().flat_map(f32::to_le_bytes).collect();
        for (text, path) in [("carro", "veiculos.txt"), ("automóvel", "lexical.txt")] {
            connection
                .execute(
                    "INSERT INTO chunks VALUES (?, ?, ?, NULL, 1, 1)",
                    params![text, path, path],
                )
                .unwrap();
        }
        connection
            .execute(
                "INSERT INTO chunk_embeddings VALUES (1, 'fixture', 'carro', ?)",
                [&bytes],
            )
            .unwrap();
        drop(connection);
        let mut filter = SearchFilter::new(None, None, None).unwrap();
        filter.semantic = Some(SemanticQuery {
            key: "fixture".to_owned(),
            vector,
        });
        let result = notebook.search_filtered("automóvel", 3, &filter).unwrap();
        assert_eq!(result.results.len(), 2);
        assert!(result.results.iter().any(|hit| hit.path == "veiculos.txt"));
        notebook.remove_indexed("veiculos.txt").unwrap();
        let result = notebook.search_filtered("automóvel", 3, &filter).unwrap();
        assert_eq!(result.results.len(), 1);
        assert_eq!(result.results[0].path, "lexical.txt");
    }
}

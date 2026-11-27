use super::{Notebook, SearchFilter, has_table};
use crate::model::{
    IndexedDocument, Kind, MAX_QUERY_LENGTH, MAX_RESULTS, SearchResult, SearchResults,
    is_web_address,
};
use anyhow::{Result, ensure};
use rusqlite::{OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

const STOP_WORDS: &str = "a o as os de do da dos das e em no na nos nas um uma por para com que qual quais como quando onde quem foi é são me sobre the of and in on for to what how is are";

impl Notebook {
    pub fn list(&self) -> Result<Vec<IndexedDocument>> {
        let Some(connection) = self.reader()? else {
            return Ok(Vec::new());
        };
        let mut statement =
            connection.prepare("SELECT path, count(*) FROM chunks GROUP BY path ORDER BY path")?;
        let documents = statement.query_map([], |row| {
            Ok(IndexedDocument {
                path: row.get(0)?,
                chunks: row.get(1)?,
            })
        })?;
        Ok(documents.collect::<rusqlite::Result<_>>()?)
    }

    pub fn contains_document(&self, path: &str) -> Result<bool> {
        let Some(connection) = self.reader()? else {
            return Ok(false);
        };
        let found = connection
            .query_row(
                "SELECT 1 FROM chunks WHERE path = ? LIMIT 1",
                [path],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        Ok(found)
    }

    pub fn search_filtered(
        &self,
        query: &str,
        limit: u32,
        filter: &SearchFilter,
    ) -> Result<SearchResults> {
        let expression = search_expression(query, limit)?;
        let results = self
            .ranked_search(&expression, limit, filter)?
            .into_iter()
            .map(|(_, result)| result)
            .collect();
        Ok(SearchResults { results })
    }

    pub(super) fn ranked_search(
        &self,
        expression: &str,
        limit: u32,
        filter: &SearchFilter,
    ) -> Result<Vec<(f64, SearchResult)>> {
        let Some(query) = &filter.semantic else {
            return Ok(self
                .lexical_hits(expression, limit, filter)?
                .into_iter()
                .map(|(_, score, result)| (score, result))
                .collect());
        };
        let candidates = limit * 4;
        let lexical = self.lexical_hits(expression, candidates, filter)?;
        let semantic = self.semantic_hits(query, candidates as usize, filter)?;
        let mut merged = HashMap::new();
        for hits in [
            lexical.into_iter().map(|(id, _, hit)| (id, hit)).collect(),
            semantic,
        ] {
            for (rank, (id, hit)) in hits.into_iter().enumerate() {
                let entry = merged.entry(id).or_insert((0.0_f64, hit));
                entry.0 -= 1.0 / (60 + rank + 1) as f64;
            }
        }
        let mut ranked: Vec<_> = merged.into_iter().collect();
        ranked.sort_by(|(id_a, (score_a, _)), (id_b, (score_b, _))| {
            score_a.total_cmp(score_b).then_with(|| id_a.cmp(id_b))
        });
        Ok(ranked
            .into_iter()
            .take(limit as usize)
            .map(|(_, hit)| hit)
            .collect())
    }

    fn lexical_hits(
        &self,
        expression: &str,
        limit: u32,
        filter: &SearchFilter,
    ) -> Result<Vec<(i64, f64, SearchResult)>> {
        let mut results = Vec::new();
        if !expression.is_empty()
            && let Some(connection) = self.reader()?
        {
            let (metadata, join) = metadata_sql(&connection, filter)?;
            let mut statement = connection.prepare(&format!(
                "SELECT chunks.path, page, line_start, line_end, text, {metadata}, bm25(chunks, 1.0, 0.3) AS score, chunks.rowid
                 FROM chunks {join} WHERE chunks MATCH ? ORDER BY score, chunks.rowid LIMIT ?"
            ))?;
            let sql_limit = if filter.active() {
                -1
            } else {
                i64::from(limit)
            };
            let mut rows = statement.query(params![expression, sql_limit])?;
            while let Some(row) = rows.next()? {
                let path: String = row.get(0)?;
                if filter.matches(&path, row.get(5)?) {
                    results.push((row.get(7)?, row.get(6)?, read_result(row, path)?));
                    if results.len() == limit as usize {
                        break;
                    }
                }
            }
        }
        Ok(results)
    }
}

pub(super) fn read_result(row: &rusqlite::Row<'_>, path: String) -> rusqlite::Result<SearchResult> {
    let timed =
        !is_web_address(&path) && Kind::from_path(Path::new(&path)).is_some_and(Kind::timed);
    let start = row.get(2)?;
    let end = row.get(3)?;
    let mut result = SearchResult {
        path,
        notebook: None,
        notebook_id: None,
        page: row.get(1)?,
        line_start: (!timed).then_some(start),
        line_end: (!timed).then_some(end),
        start_ms: timed.then_some(start),
        end_ms: timed.then_some(end),
        text: row.get(4)?,
        citation: String::new(),
    };
    result.citation = result.citation_in(crate::platform::appearance::Language::Pt);
    Ok(result)
}

pub(super) fn metadata_sql(
    connection: &rusqlite::Connection,
    filter: &SearchFilter,
) -> Result<(&'static str, &'static str)> {
    if filter.dates_active() && has_table(connection, "indexed_files")? {
        Ok((
            "indexed_files.modified_ms",
            "LEFT JOIN indexed_files ON indexed_files.path = chunks.path",
        ))
    } else {
        Ok(("NULL", ""))
    }
}

pub(super) fn search_expression(query: &str, limit: u32) -> Result<String> {
    ensure!(
        !query.trim().is_empty() && query.chars().count() <= MAX_QUERY_LENGTH,
        "A consulta deve ter de 1 a {MAX_QUERY_LENGTH} caracteres"
    );
    ensure!(
        (1..=MAX_RESULTS).contains(&limit),
        "O limite deve ficar entre 1 e {MAX_RESULTS}"
    );

    let normalized = query.nfc().collect::<String>().to_lowercase();
    let mut seen = HashSet::new();
    let words: Vec<_> = normalized
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty() && seen.insert(*word))
        .collect();
    let terms: Vec<_> = words
        .iter()
        .copied()
        .filter(|word| !STOP_WORDS.split_whitespace().any(|stop| stop == *word))
        .collect();
    let expression = if terms.is_empty() { words } else { terms }
        .into_iter()
        .take(32)
        .map(|term| format!("\"{term}\""))
        .collect::<Vec<_>>()
        .join(" OR ");
    Ok(expression)
}

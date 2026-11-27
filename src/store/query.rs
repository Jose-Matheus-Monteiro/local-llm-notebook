use super::Notebook;
use crate::model::{
    IndexedDocument, Kind, MAX_QUERY_LENGTH, MAX_RESULTS, SearchResult, SearchResults,
    is_web_address,
};
use anyhow::{Result, ensure};
use rusqlite::{OptionalExtension, params};
use std::collections::HashSet;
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

    pub fn search(&self, query: &str, limit: u32) -> Result<SearchResults> {
        let expression = search_expression(query, limit)?;
        let results = self
            .ranked_search(&expression, limit)?
            .into_iter()
            .map(|(_, result)| result)
            .collect();
        Ok(SearchResults { results })
    }

    pub(super) fn ranked_search(
        &self,
        expression: &str,
        limit: u32,
    ) -> Result<Vec<(f64, SearchResult)>> {
        let mut results = Vec::new();
        if !expression.is_empty()
            && let Some(connection) = self.reader()?
        {
            let mut statement = connection.prepare(
                "SELECT path, page, line_start, line_end, text, bm25(chunks, 1.0, 0.3) AS score
                FROM chunks WHERE chunks MATCH ? ORDER BY score, rowid LIMIT ?",
            )?;
            let rows = statement.query_map(params![expression, limit], |row| {
                let path: String = row.get(0)?;
                let timed = !is_web_address(&path)
                    && Kind::from_path(Path::new(&path)).is_some_and(Kind::timed);
                let start = row.get(2)?;
                let end = row.get(3)?;
                Ok((
                    row.get(5)?,
                    SearchResult {
                        path,
                        notebook: None,
                        notebook_id: None,
                        page: row.get(1)?,
                        line_start: (!timed).then_some(start),
                        line_end: (!timed).then_some(end),
                        start_ms: timed.then_some(start),
                        end_ms: timed.then_some(end),
                        text: row.get(4)?,
                    },
                ))
            })?;
            results = rows.collect::<rusqlite::Result<_>>()?;
        }
        Ok(results)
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

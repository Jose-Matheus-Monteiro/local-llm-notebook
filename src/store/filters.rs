use super::semantic::SemanticQuery;
use crate::model::{Kind, is_web_address};
use anyhow::{Result, ensure};
use rusqlite::Connection;
use std::path::Path;

#[derive(Default)]
pub struct SearchFilter {
    format: Option<String>,
    after: Option<i64>,
    before: Option<i64>,
    pub(super) semantic: Option<SemanticQuery>,
}

impl SearchFilter {
    pub fn new(format: Option<&str>, after: Option<&str>, before: Option<&str>) -> Result<Self> {
        if let Some(format) = format {
            ensure!(
                !format.is_empty()
                    && format.len() <= 12
                    && format.bytes().all(|byte| byte.is_ascii_alphanumeric()),
                "Formato inválido"
            );
        }
        let (after, before) = if after.is_some() || before.is_some() {
            let connection = Connection::open_in_memory()?;
            let after = after
                .map(|date| parse_date(&connection, date))
                .transpose()?;
            let before = before
                .map(|date| parse_date(&connection, date))
                .transpose()?;
            ensure!(
                after
                    .zip(before)
                    .is_none_or(|(after, before)| after < before),
                "after deve ser anterior a before"
            );
            (after, before)
        } else {
            (None, None)
        };
        Ok(Self {
            format: format.map(str::to_ascii_lowercase),
            after,
            before,
            semantic: None,
        })
    }

    pub fn with_hybrid(mut self, enabled: Option<bool>, query: &str, limit: u32) -> Result<Self> {
        match enabled {
            Some(true) => {
                super::query::search_expression(query, limit)?;
                self.semantic = Some(SemanticQuery::create(query)?);
            }
            None if crate::hybrid::installed().is_some() => {
                super::query::search_expression(query, limit)?;
                self.semantic = SemanticQuery::create(query).ok();
            }
            _ => {}
        }
        Ok(self)
    }

    pub(super) fn active(&self) -> bool {
        self.format.is_some() || self.dates_active()
    }

    pub(super) fn dates_active(&self) -> bool {
        self.after.is_some() || self.before.is_some()
    }

    pub(super) fn matches(&self, path: &str, modified: Option<i64>) -> bool {
        if self.dates_active()
            && !modified.is_some_and(|value| {
                self.after.is_none_or(|after| value >= after)
                    && self.before.is_none_or(|before| value < before)
            })
        {
            return false;
        }
        let Some(format) = self.format.as_deref() else {
            return true;
        };
        if is_web_address(path) {
            return format == "web";
        }
        let path = Path::new(path);
        match format {
            "text" => Kind::from_path(path) == Some(Kind::Text),
            "image" => Kind::from_path(path) == Some(Kind::Image),
            "audio" => Kind::from_path(path) == Some(Kind::Audio),
            "video" => Kind::from_path(path) == Some(Kind::Video),
            _ => path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case(format)),
        }
    }
}

fn parse_date(connection: &Connection, date: &str) -> Result<i64> {
    ensure!(
        date.len() == 10 && date.as_bytes()[4] == b'-' && date.as_bytes()[7] == b'-',
        "Use datas YYYY-MM-DD"
    );
    let value: Option<i64> = connection.query_row(
        "SELECT CASE WHEN date(?1, '+0 days') = ?1 THEN unixepoch(?1) * 1000 END",
        [date],
        |row| row.get(0),
    )?;
    value.ok_or_else(|| anyhow::anyhow!("Data inválida: {date}"))
}

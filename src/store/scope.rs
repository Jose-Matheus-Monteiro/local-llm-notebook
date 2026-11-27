use super::{Catalog, Notebook, NotebookRecord, SearchFilter, query::search_expression};
use crate::model::SearchResults;
use anyhow::{Context, Result, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(tag = "mode", content = "notebook_id", rename_all = "snake_case")]
pub enum SearchScope {
    #[default]
    All,
    Notebook(String),
}

impl SearchScope {
    pub fn label(&self, records: &[NotebookRecord]) -> String {
        match self {
            Self::All => "Todos os cadernos".to_owned(),
            Self::Notebook(id) => records
                .iter()
                .find(|record| record.id() == id)
                .map(|record| record.name.clone())
                .unwrap_or_else(|| "Caderno indisponível".to_owned()),
        }
    }
}

#[derive(Serialize, JsonSchema)]
pub struct NotebookInfo {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, JsonSchema)]
pub struct NotebookList {
    pub scope: Option<SearchScope>,
    pub notebooks: Vec<NotebookInfo>,
}

impl Catalog {
    pub fn search_scope(&self) -> Result<SearchScope> {
        let file = match File::open(self.search_scope_path()) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(SearchScope::All),
            Err(error) => return Err(error).context("Falha ao ler o escopo de busca"),
        };
        serde_json::from_reader(file.take(1024)).context("Escopo de busca inválido")
    }

    pub fn resolve_scope(&self, selector: &str) -> Result<SearchScope> {
        if selector.eq_ignore_ascii_case("all") || selector.eq_ignore_ascii_case("todos") {
            return Ok(SearchScope::All);
        }
        let records = self.list()?;
        Ok(SearchScope::Notebook(
            find_notebook(&records, selector)?.id().to_owned(),
        ))
    }

    pub fn save_search_scope(&self, scope: &SearchScope) -> Result<()> {
        if let SearchScope::Notebook(id) = scope {
            ensure!(self.record_by_id(id)?.is_some(), "Caderno indisponível");
        }
        let path = self.search_scope_path();
        let directory = path.parent().context("Caminho do escopo inválido")?;
        fs::create_dir_all(directory)?;
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(file.as_file_mut(), scope)?;
        writeln!(file.as_file_mut())?;
        file.as_file().sync_all()?;
        file.persist(path)
            .context("Falha ao salvar o escopo de busca")?;
        Ok(())
    }

    fn scoped_records(&self, scope: &SearchScope) -> Result<Vec<NotebookRecord>> {
        match (scope, &self.allowed) {
            (SearchScope::All, None) => self.list(),
            (SearchScope::All, Some(allowed)) => {
                let mut records = Vec::new();
                for id in allowed {
                    records.extend(self.record_by_id(id)?);
                }
                Ok(records)
            }
            (SearchScope::Notebook(id), allowed) => {
                if allowed.as_ref().is_none_or(|allowed| allowed.contains(id)) {
                    Ok(self.record_by_id(id)?.into_iter().collect())
                } else {
                    Ok(Vec::new())
                }
            }
        }
    }

    pub fn available_notebooks(&self) -> Result<NotebookList> {
        let scope = self.search_scope()?;
        let notebooks = self
            .scoped_records(&scope)?
            .into_iter()
            .map(|record| NotebookInfo {
                id: record.id().to_owned(),
                name: record.name,
            })
            .collect();
        let visible_scope = match &scope {
            SearchScope::Notebook(id)
                if self
                    .allowed
                    .as_ref()
                    .is_some_and(|allowed| !allowed.contains(id)) =>
            {
                None
            }
            _ => Some(scope),
        };
        Ok(NotebookList {
            scope: visible_scope,
            notebooks,
        })
    }

    fn search_records(&self, selector: Option<&str>) -> Result<Vec<NotebookRecord>> {
        let records = self.scoped_records(&self.search_scope()?)?;
        if let Some(selector) = selector {
            Ok(vec![find_notebook(&records, selector)?.clone()])
        } else {
            Ok(records)
        }
    }

    pub fn select_notebook(&self, selector: &str) -> Result<NotebookRecord> {
        Ok(find_notebook(&self.list()?, selector)?.clone())
    }

    #[cfg(test)]
    pub fn search(&self, query: &str, limit: u32, selector: Option<&str>) -> Result<SearchResults> {
        self.search_filtered(query, limit, selector, &SearchFilter::default())
    }

    pub fn search_filtered(
        &self,
        query: &str,
        limit: u32,
        selector: Option<&str>,
        filter: &SearchFilter,
    ) -> Result<SearchResults> {
        let expression = search_expression(query, limit)?;
        let mut matches = Vec::new();
        for record in self.search_records(selector)? {
            let id = record.id().to_owned();
            for (rank, (score, mut result)) in record
                .notebook
                .ranked_search(&expression, limit, filter)?
                .into_iter()
                .enumerate()
            {
                result.notebook = Some(record.name.clone());
                result.notebook_id = Some(id.clone());
                matches.push((rank, score, result));
            }
        }
        // Rank within each caderno first; BM25 uses different corpus statistics in each index.
        matches.sort_by(|(rank_a, score_a, _), (rank_b, score_b, _)| {
            rank_a.cmp(rank_b).then_with(|| score_a.total_cmp(score_b))
        });
        Ok(SearchResults {
            results: matches
                .into_iter()
                .take(limit as usize)
                .map(|(_, _, result)| result)
                .collect(),
        })
    }

    pub fn visual_notebook(&self, path: &str, selector: Option<&str>) -> Result<Notebook> {
        for record in self.search_records(selector)? {
            if record.notebook.contains_document(path)? {
                return Ok(record.notebook);
            }
        }
        anyhow::bail!("Arquivo indisponível no escopo de busca atual")
    }
}

fn find_notebook<'a>(records: &'a [NotebookRecord], selector: &str) -> Result<&'a NotebookRecord> {
    let selector = selector.trim();
    ensure!(
        !selector.is_empty() && selector.chars().count() <= super::NAME_LIMIT,
        "Informe o nome ou o ID de um caderno"
    );
    if let Some(record) = records.iter().find(|record| record.id() == selector) {
        return Ok(record);
    }
    let selector = selector.nfc().collect::<String>().to_lowercase();
    let mut matches = records
        .iter()
        .filter(|record| record.name.nfc().collect::<String>().to_lowercase() == selector);
    let record = matches
        .next()
        .context("Caderno indisponível no escopo consultado. Confira o nome ou ID.")?;
    ensure!(
        matches.next().is_none(),
        "Há mais de um caderno com esse nome. Use o ID."
    );
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::{Catalog, Notebook, SearchScope};
    use crate::model::ImportSource;

    #[test]
    fn launch_allowlist_is_applied_to_discovery_search_and_previews() {
        let root = tempfile::tempdir().unwrap();
        let notebook = Notebook::new(root.path().join("index.sqlite3")).unwrap();
        let catalog = Catalog::open(notebook.clone()).unwrap();
        let private = catalog.create("Privado", "").unwrap();
        let file = root.path().join("private.txt");
        std::fs::write(&file, "conteúdo restrito").unwrap();
        private
            .notebook
            .import(&[ImportSource::Local(file.clone())], false, |_| ())
            .unwrap();
        let limited = Catalog::discover(notebook)
            .unwrap()
            .restrict(vec!["principal".to_owned()])
            .unwrap();
        assert_eq!(
            limited.available_notebooks().unwrap().notebooks[0].id,
            "principal"
        );
        assert!(
            limited
                .search("restrito", 5, None)
                .unwrap()
                .results
                .is_empty()
        );
        assert!(
            limited
                .visual_notebook(file.to_str().unwrap(), Some(private.id()))
                .is_err()
        );
        catalog
            .save_search_scope(&SearchScope::Notebook(private.id().to_owned()))
            .unwrap();
        let hidden_scope = limited.available_notebooks().unwrap();
        assert!(hidden_scope.scope.is_none() && hidden_scope.notebooks.is_empty());
    }

    #[test]
    fn search_scope_is_shared_and_a_deleted_selection_does_not_broaden_it() {
        let temporary = tempfile::tempdir().unwrap();
        let principal = Notebook::new(temporary.path().join("index.sqlite3")).unwrap();
        let catalog = Catalog::open(principal.clone()).unwrap();
        let other = catalog.create("Operações", "").unwrap();
        for (book, name) in [
            (&principal, "principal.txt"),
            (&other.notebook, "operacoes.txt"),
        ] {
            let file = temporary.path().join(name);
            std::fs::write(&file, "Manual de rastreabilidade").unwrap();
            book.import(&[ImportSource::Local(file)], false, |_| ())
                .unwrap();
        }
        let all = catalog.search("rastreabilidade", 5, None).unwrap().results;
        assert_eq!(all.len(), 2);
        assert!(
            all.iter()
                .any(|result| result.notebook_id.as_deref() == Some("principal"))
        );

        let saved = catalog.resolve_scope("OPERAÇÕES").unwrap();
        assert_eq!(saved, SearchScope::Notebook(other.id().to_owned()));
        catalog.save_search_scope(&saved).unwrap();
        let reread = Catalog::discover(principal).unwrap();
        assert_eq!(reread.available_notebooks().unwrap().notebooks.len(), 1);
        assert!(
            reread
                .search("rastreabilidade", 5, Some("principal"))
                .is_err()
        );
        assert!(
            reread
                .visual_notebook(
                    &temporary.path().join("principal.txt").to_string_lossy(),
                    None
                )
                .is_err()
        );
        let selected = reread.search("rastreabilidade", 5, None).unwrap().results;
        assert_eq!(selected[0].notebook_id.as_deref(), Some(other.id()));

        other.notebook.delete_notebook().unwrap();
        assert!(
            reread
                .search("rastreabilidade", 5, None)
                .unwrap()
                .results
                .is_empty()
        );
        reread.save_search_scope(&SearchScope::All).unwrap();
        assert_eq!(
            reread
                .search("rastreabilidade", 5, None)
                .unwrap()
                .results
                .len(),
            1
        );
    }
}

use super::agent_panel::AgentPanel;
use super::catalog::{Action as CatalogAction, CatalogScreen};
use super::import::ImportScreen;
use super::search_scope::ScopeScreen;
use super::settings::SettingsScreen;
use super::sidebar::NotebookSidebar;
use crate::model::{DEFAULT_LIMIT, ImportSource, IndexedDocument, SearchResult, SearchResults};
use crate::platform::files::input_path;
use crate::store::{Catalog, Notebook, NotebookRecord};
use crate::terminal::one_line;
use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum View {
    Library,
    Search,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LibraryFocus {
    Notebooks,
    Documents,
    Agents,
}

pub(super) enum Prompt {
    Search,
    Import,
    Remove(String),
}

struct ActiveNotebook {
    notebook: Notebook,
    name: String,
}

impl From<NotebookRecord> for ActiveNotebook {
    fn from(record: NotebookRecord) -> Self {
        Self {
            notebook: record.notebook,
            name: record.name,
        }
    }
}

pub(super) struct App {
    active: Option<ActiveNotebook>,
    catalog: Option<Catalog>,
    pub(super) notebooks: Option<CatalogScreen>,
    pub(super) sidebar: Option<NotebookSidebar>,
    pub(super) documents: Vec<IndexedDocument>,
    pub(super) results: Vec<SearchResult>,
    pub(super) agent_panel: AgentPanel,
    pub(super) library_focus: LibraryFocus,
    pub(super) view: View,
    pub(super) selected: usize,
    pub(super) scroll: u16,
    pub(super) preview_height: u16,
    pub(super) query: String,
    pub(super) prompt: Option<Prompt>,
    pub(super) input: String,
    pub(super) notice: String,
    pub(super) warning: bool,
    pub(super) import: Option<ImportScreen>,
    pub(super) settings: Option<SettingsScreen>,
    pub(super) scope_screen: Option<ScopeScreen>,
    pub(super) scope_label: String,
}

impl App {
    pub(super) fn new(notebook: Notebook, manage_catalog: bool) -> Result<Self> {
        let (catalog, active) = if manage_catalog {
            let catalog = Catalog::open(notebook)?;
            let active = catalog.primary()?.map(ActiveNotebook::from);
            (Some(catalog), active)
        } else {
            (
                None,
                Some(ActiveNotebook {
                    notebook,
                    name: "Caderno externo".to_owned(),
                }),
            )
        };
        let documents = active
            .as_ref()
            .map(|active| active.notebook.list())
            .transpose()?
            .unwrap_or_default();
        let notebooks = if active.is_none() {
            catalog
                .as_ref()
                .map(|catalog| CatalogScreen::new(catalog, None))
                .transpose()?
        } else {
            None
        };
        let sidebar = catalog.as_ref().map(|_| NotebookSidebar::default());
        let mut app = Self {
            documents,
            active,
            catalog,
            notebooks,
            sidebar,
            results: Vec::new(),
            agent_panel: AgentPanel::default(),
            library_focus: LibraryFocus::Documents,
            view: View::Library,
            selected: 0,
            scroll: 0,
            preview_height: 1,
            query: String::new(),
            prompt: None,
            input: String::new(),
            notice: String::new(),
            warning: false,
            import: None,
            settings: None,
            scope_screen: None,
            scope_label: "Banco selecionado por --db".to_owned(),
        };
        app.refresh_sidebar();
        Ok(app)
    }

    pub(super) fn notebook_name(&self) -> &str {
        self.active
            .as_ref()
            .map_or("", |active| active.name.as_str())
    }

    pub(super) fn notebook_path(&self) -> Option<&Path> {
        self.active.as_ref().map(|active| active.notebook.path())
    }

    pub(super) fn catalog_enabled(&self) -> bool {
        self.catalog.is_some()
    }

    fn clear_notebook_view(&mut self) {
        self.import = None;
        self.documents.clear();
        self.results.clear();
        self.query.clear();
        self.view = View::Library;
        self.library_focus = LibraryFocus::Documents;
        self.selected = 0;
        self.scroll = 0;
        self.notice("", false);
    }

    fn refresh_sidebar(&mut self) {
        let (Some(catalog), Some(sidebar)) = (&self.catalog, &mut self.sidebar) else {
            return;
        };
        match catalog.list() {
            Ok(records) => {
                self.scope_label = match catalog.search_scope() {
                    Ok(scope) => scope.label(&records),
                    Err(_) => "Escopo indisponível".to_owned(),
                };
                if let Some(active) = &mut self.active
                    && let Some(record) = records
                        .iter()
                        .find(|record| record.notebook.path() == active.notebook.path())
                {
                    active.name.clone_from(&record.name);
                }
                let path = self.active.as_ref().map(|active| active.notebook.path());
                sidebar.replace(records, path, self.library_focus == LibraryFocus::Notebooks);
            }
            Err(error) => self.notice(format!("Cadernos · {error:#}"), true),
        }
    }

    fn activate_notebook(&mut self, record: NotebookRecord) -> Result<()> {
        let documents = record.notebook.list()?;
        self.clear_notebook_view();
        self.documents = documents;
        self.active = Some(record.into());
        self.unfocus_sidebar();
        self.refresh_sidebar();
        Ok(())
    }

    fn unfocus_sidebar(&mut self) {
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.unfocus(self.active.as_ref().map(|active| active.notebook.path()));
        }
    }

    fn catalog_key(&mut self, key: KeyEvent) -> bool {
        let (Some(catalog), Some(screen)) = (&self.catalog, &mut self.notebooks) else {
            return false;
        };
        match screen.key(key, catalog, self.active.is_some()) {
            CatalogAction::Stay => (),
            CatalogAction::Quit => return true,
            CatalogAction::Back => {
                self.notebooks = None;
                self.refresh_sidebar();
            }
            CatalogAction::Open(record) => {
                if let Err(error) = self.activate_notebook(record) {
                    if let Some(screen) = &mut self.notebooks {
                        screen.notify(error.to_string(), true);
                    }
                } else {
                    self.notebooks = None;
                }
            }
            CatalogAction::Updated(record) => {
                if let Some(active) = &mut self.active
                    && active.notebook.path() == record.notebook.path()
                {
                    active.name = record.name;
                }
                self.refresh_sidebar();
            }
            CatalogAction::Deleted(path) => {
                if self.notebook_path() == Some(path.as_path()) {
                    self.active = None;
                    self.clear_notebook_view();
                }
                self.refresh_sidebar();
            }
        }
        false
    }

    pub(super) fn notice(&mut self, text: impl Into<String>, warning: bool) {
        self.notice = one_line(&text.into());
        self.warning = warning;
    }

    pub(super) fn paste(&mut self, text: &str) {
        if let Some(notebooks) = &mut self.notebooks {
            notebooks.paste(text);
        } else if let Some(settings) = &mut self.settings {
            settings.paste(text);
        } else if self.prompt.is_some() {
            self.append(text.chars());
        }
    }

    fn append(&mut self, characters: impl Iterator<Item = char>) {
        if matches!(self.prompt, Some(Prompt::Remove(_))) {
            return;
        }
        // Sanitize only the display. A path may legitimately contain Unicode
        // directional marks, and the original name is needed to open it.
        for character in characters.filter(|character| !character.is_control()) {
            if self.input.len() + character.len_utf8() > 16384 {
                break;
            }
            self.input.push(character);
        }
    }

    fn submit(&mut self) {
        let (Some(prompt), Some(active)) = (self.prompt.take(), &self.active) else {
            return;
        };
        let value = std::mem::take(&mut self.input);
        let value = value.trim();
        match prompt {
            Prompt::Remove(path) => self.remove_document(&path),
            _ if value.is_empty() => (),
            Prompt::Search => match self.search(value) {
                Ok(results) => {
                    self.results = results.results;
                    self.query = value.to_owned();
                    self.view = View::Search;
                    self.library_focus = LibraryFocus::Documents;
                    self.unfocus_sidebar();
                    self.selected = 0;
                    self.scroll = 0;
                    if self.import.is_none() {
                        self.notice("", false);
                    }
                }
                Err(error) => self.notice(error.to_string(), true),
            },
            Prompt::Import => {
                let source = ImportSource::from(input_path(PathBuf::from(value)));
                self.import = Some(ImportScreen::start(active.notebook.clone(), source));
                self.notice("", false);
            }
        }
    }

    fn search(&self, query: &str) -> Result<SearchResults> {
        if let Some(catalog) = &self.catalog {
            return catalog.search(query, DEFAULT_LIMIT, None);
        }
        let active = self
            .active
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Selecione um caderno"))?;
        active.notebook.search(query, DEFAULT_LIMIT)
    }

    fn scope_key(&mut self, code: KeyCode) {
        let (Some(screen), Some(catalog)) = (&mut self.scope_screen, &self.catalog) else {
            return;
        };
        match code {
            KeyCode::Esc => self.scope_screen = None,
            KeyCode::Enter => match catalog.save_search_scope(screen.selected()) {
                Ok(()) => {
                    self.scope_screen = None;
                    self.refresh_sidebar();
                    self.notice(format!("Escopo salvo · {}", self.scope_label), false);
                    if !self.query.is_empty() {
                        self.results.clear();
                        match self.search(&self.query) {
                            Ok(results) => self.results = results.results,
                            Err(error) => self.notice(error.to_string(), true),
                        }
                        if self.view == View::Search {
                            self.selected = 0;
                            self.scroll = 0;
                        }
                    }
                }
                Err(error) => screen.error = Some(error.to_string()),
            },
            _ => screen.navigate(code),
        }
    }

    fn remove_document(&mut self, path: &str) {
        let Some(active) = &self.active else { return };
        match active.notebook.remove_indexed(path) {
            Ok(chunks) => match self.refresh_index() {
                Ok(()) if chunks == 0 => self.notice("O documento já saiu do índice.", false),
                Ok(()) => {
                    self.scroll = 0;
                    self.notice(
                        format!("Documento desindexado · {chunks} trecho(s) removido(s)"),
                        false,
                    );
                }
                Err(error) => self.notice(error.to_string(), true),
            },
            Err(error) => self.notice(error.to_string(), true),
        }
    }

    pub(super) fn check_import(&mut self) {
        if !self.import.as_mut().is_some_and(ImportScreen::poll) {
            return;
        }
        if let Err(error) = self.refresh_index() {
            self.notice(error.to_string(), true);
        }
    }

    fn refresh_index(&mut self) -> Result<()> {
        let Some(active) = &self.active else {
            return Ok(());
        };
        self.documents = active.notebook.list()?;
        if !self.query.is_empty() {
            self.results = self.search(&self.query)?.results;
        }
        let count = match self.view {
            View::Library => self.documents.len(),
            View::Search => self.results.len(),
        };
        self.selected = self.selected.min(count.saturating_sub(1));
        self.refresh_sidebar();
        Ok(())
    }

    fn focus_library(&mut self, focus: LibraryFocus) {
        if self.view != View::Library {
            self.view = View::Library;
            self.selected = 0;
            self.scroll = 0;
        }
        if self.library_focus == focus {
            return;
        }
        self.library_focus = focus;
        if focus == LibraryFocus::Notebooks {
            self.refresh_sidebar();
        } else {
            self.unfocus_sidebar();
        }
    }

    fn tab(&mut self, backwards: bool) {
        if self.view == View::Search {
            self.focus_library(LibraryFocus::Documents);
            return;
        }
        let next = match (self.library_focus, backwards, self.sidebar.is_some()) {
            (LibraryFocus::Notebooks, false, _) | (LibraryFocus::Agents, true, _) => {
                LibraryFocus::Documents
            }
            (LibraryFocus::Documents, false, _) | (LibraryFocus::Notebooks, true, _) => {
                LibraryFocus::Agents
            }
            (LibraryFocus::Agents, false, true) | (LibraryFocus::Documents, true, true) => {
                LibraryFocus::Notebooks
            }
            (LibraryFocus::Agents, false, false) => LibraryFocus::Documents,
            (LibraryFocus::Documents, true, false) => LibraryFocus::Agents,
        };
        self.focus_library(next);
    }

    fn pane_key(&mut self, code: KeyCode) -> bool {
        if self.view != View::Library {
            return false;
        }
        if code == KeyCode::Left && self.sidebar.is_some() {
            self.focus_library(LibraryFocus::Notebooks);
            return true;
        }
        if self.library_focus != LibraryFocus::Documents
            && matches!(code, KeyCode::Right | KeyCode::Esc)
        {
            self.focus_library(LibraryFocus::Documents);
            return true;
        }
        match self.library_focus {
            LibraryFocus::Notebooks => self.notebook_key(code),
            LibraryFocus::Agents => self.agent_panel.navigate(code),
            LibraryFocus::Documents => false,
        }
    }

    fn notebook_key(&mut self, code: KeyCode) -> bool {
        let Some(sidebar) = &mut self.sidebar else {
            return false;
        };
        if code != KeyCode::Enter {
            return sidebar.navigate(code);
        }
        if let Some(record) = sidebar.selected() {
            if self
                .active
                .as_ref()
                .is_some_and(|active| active.notebook.path() == record.notebook.path())
            {
                self.focus_library(LibraryFocus::Documents);
            } else if self.import.as_ref().is_some_and(ImportScreen::is_running) {
                self.notice("Aguarde a importação para trocar de caderno.", true);
            } else {
                let outcome = record
                    .notebook
                    .record()
                    .and_then(|record| {
                        record.ok_or_else(|| anyhow::anyhow!("Caderno indisponível."))
                    })
                    .and_then(|record| self.activate_notebook(record));
                if let Err(error) = outcome {
                    self.notice(error.to_string(), true);
                }
            }
        }
        true
    }

    pub(super) fn key(&mut self, key: KeyEvent) -> bool {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return true;
        }
        if self.notebooks.is_some() {
            return self.catalog_key(key);
        }
        if self.scope_screen.is_some() {
            self.scope_key(key.code);
            return false;
        }
        let Some(active) = &self.active else {
            return false;
        };
        if let Some(settings) = &mut self.settings {
            if settings.key(key, &active.notebook, !self.documents.is_empty()) {
                self.settings = None;
                self.refresh_sidebar();
            }
            return false;
        }
        if let Some(import) = &mut self.import
            && import.visible
        {
            if key.code == KeyCode::Esc {
                if import.is_running() {
                    import.visible = false;
                } else {
                    self.import = None;
                }
            } else {
                import.navigate(key.code);
            }
            return false;
        }
        if self.prompt.is_some() {
            match key.code {
                KeyCode::Esc => self.prompt = None,
                KeyCode::Enter => self.submit(),
                KeyCode::Backspace => {
                    self.input.pop();
                }
                KeyCode::Char(character)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    self.append(std::iter::once(character));
                }
                _ => (),
            }
            return false;
        }
        if self.pane_key(key.code) {
            return false;
        }
        let Some(active) = &self.active else {
            return false;
        };
        let count = match self.view {
            View::Library => self.documents.len(),
            View::Search => self.results.len(),
        };
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Tab | KeyCode::BackTab => {
                self.tab(
                    key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT),
                );
            }
            KeyCode::Char('a') => {
                self.focus_library(LibraryFocus::Agents);
                self.agent_panel.refresh();
            }
            KeyCode::Char('c') => {
                match active
                    .notebook
                    .index_settings()
                    .and_then(SettingsScreen::new)
                {
                    Ok(settings) => self.settings = Some(settings),
                    Err(error) => self.notice(error.to_string(), true),
                }
            }
            KeyCode::Char('b') if self.catalog.is_some() => {
                if self.import.as_ref().is_some_and(ImportScreen::is_running) {
                    self.notice("Aguarde a importação para trocar de caderno.", true);
                } else if let Some(catalog) = &self.catalog {
                    match CatalogScreen::new(catalog, self.notebook_path()) {
                        Ok(screen) => self.notebooks = Some(screen),
                        Err(error) => self.notice(error.to_string(), true),
                    }
                }
            }
            KeyCode::Char('/') => {
                self.refresh_sidebar();
                self.prompt = Some(Prompt::Search);
                self.input.clear();
            }
            KeyCode::Char('s') => {
                if let Some(catalog) = &self.catalog {
                    match ScopeScreen::new(catalog) {
                        Ok(screen) => self.scope_screen = Some(screen),
                        Err(error) => self.notice(error.to_string(), true),
                    }
                }
            }
            KeyCode::Char('i') => {
                if self.view == View::Library {
                    self.focus_library(LibraryFocus::Documents);
                }
                if let Some(import) = &mut self.import {
                    import.visible = true;
                } else {
                    self.prompt = Some(Prompt::Import);
                    self.input.clear();
                }
            }
            KeyCode::Char('d') | KeyCode::Delete
                if self.view == View::Library && self.library_focus == LibraryFocus::Documents =>
            {
                if self.import.as_ref().is_some_and(ImportScreen::is_running) {
                    self.notice("Aguarde a importação em andamento para desindexar.", true);
                } else if let Some(document) = self.documents.get(self.selected) {
                    self.prompt = Some(Prompt::Remove(document.path.clone()));
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected = self.selected.saturating_sub(1);
                self.scroll = 0;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(count.saturating_sub(1));
                self.scroll = 0;
            }
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(self.preview_height.max(1)),
            KeyCode::PageDown => {
                self.scroll = self.scroll.saturating_add(self.preview_height.max(1))
            }
            _ => (),
        }
        false
    }
}

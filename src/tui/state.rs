use super::agent_panel::AgentPanel;
use super::catalog::{Action as CatalogAction, CatalogScreen};
use super::database::DatabaseScreen;
use super::file_picker::{FilePicker, Selection};
use super::import::ImportScreen;
use super::search_scope::ScopeScreen;
use super::settings::{Action as SettingsAction, SettingsScreen};
use super::sidebar::NotebookSidebar;
use crate::model::{DEFAULT_LIMIT, ImportSource, IndexedDocument, SearchResult, SearchResults};
use crate::platform::appearance::{ColorTheme, Language};
use crate::platform::files::input_path;
use crate::store::{Catalog, FolderSource, Notebook, NotebookRecord, SearchFilter, SearchScope};
use crate::terminal::one_line;
use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::{Path, PathBuf};
use std::task::Poll;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
    Library,
    Search,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LibraryFocus {
    Notebooks,
    Folders,
    Documents,
    Agents,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuAction {
    Library,
    Search,
    Notebooks,
    Settings,
    Database,
}

#[cfg(test)]
mod tests;

pub(super) enum Prompt {
    Search,
    Import,
    Remove(String),
    UnregisterFolder(String),
}

pub(super) struct App {
    active: Option<Notebook>,
    catalog: Option<Catalog>,
    pub(super) notebooks: Option<CatalogScreen>,
    pub(super) sidebar: Option<NotebookSidebar>,
    pub(super) documents: Vec<IndexedDocument>,
    pub(super) folders: Vec<FolderSource>,
    pub(super) selected_folder: usize,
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
    file_picker: Option<FilePicker>,
    pub(super) settings: Option<SettingsScreen>,
    pub(super) color_theme: ColorTheme,
    pub(super) language: Language,
    pub(super) database: Option<DatabaseScreen>,
    pub(super) database_open: bool,
    pub(super) scope_screen: Option<ScopeScreen>,
    pub(super) scope_label: String,
    pub(super) storage_revision: u64,
}

impl App {
    pub(super) fn new(notebook: Notebook, manage_catalog: bool) -> Result<Self> {
        let (catalog, active) = if manage_catalog {
            let catalog = Catalog::open(notebook)?;
            let active = catalog.primary()?.map(|record| record.notebook);
            (Some(catalog), active)
        } else {
            (None, Some(notebook))
        };
        let documents = active
            .as_ref()
            .map(Notebook::list)
            .transpose()?
            .unwrap_or_default();
        let folders = active
            .as_ref()
            .map(Notebook::folders)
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
            folders,
            selected_folder: 0,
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
            file_picker: None,
            settings: None,
            color_theme: ColorTheme::default(),
            language: Language::default(),
            database: None,
            database_open: false,
            scope_screen: None,
            scope_label: "Banco selecionado por --db".to_owned(),
            storage_revision: 0,
        };
        app.refresh_sidebar();
        Ok(app)
    }

    pub(super) fn notebook_path(&self) -> Option<&Path> {
        self.active.as_ref().map(Notebook::path)
    }

    pub(super) fn catalog_enabled(&self) -> bool {
        self.catalog.is_some()
    }

    pub(super) fn storage_sources(&self) -> (Option<Catalog>, Option<Notebook>) {
        (self.catalog.clone(), self.active.clone())
    }

    fn clear_notebook_view(&mut self) {
        self.storage_revision = self.storage_revision.wrapping_add(1);
        self.database_open = false;
        self.database = None;
        self.import = None;
        self.documents.clear();
        self.folders.clear();
        self.selected_folder = 0;
        self.results.clear();
        self.query.clear();
        self.view = View::Library;
        self.library_focus = LibraryFocus::Documents;
        self.selected = 0;
        self.scroll = 0;
        self.notice("", false);
    }

    pub(super) fn set_language(&mut self, language: Language) {
        self.language = language;
        self.refresh_sidebar();
        if let Some(settings) = &mut self.settings {
            settings.language_saved(language, &self.scope_label);
        }
    }

    fn refresh_sidebar(&mut self) {
        if self.catalog.is_none() {
            self.scope_label = self
                .language
                .text("Banco selecionado por --db", "Database selected with --db")
                .to_owned();
        }
        let language = self.language;
        let (Some(catalog), Some(sidebar)) = (&self.catalog, &mut self.sidebar) else {
            return;
        };
        match catalog.list() {
            Ok(records) => {
                self.scope_label = match catalog.search_scope() {
                    Ok(SearchScope::All) => language
                        .text("Todos os cadernos", "All notebooks")
                        .to_owned(),
                    Ok(SearchScope::Notebook(id)) => records
                        .iter()
                        .find(|record| record.id() == id)
                        .map(|record| record.name.clone())
                        .unwrap_or_else(|| {
                            language
                                .text("Caderno indisponível", "Notebook unavailable")
                                .to_owned()
                        }),
                    Err(_) => language
                        .text("Escopo indisponível", "Scope unavailable")
                        .to_owned(),
                };
                let path = self.active.as_ref().map(Notebook::path);
                sidebar.replace(records, path, self.library_focus == LibraryFocus::Notebooks);
            }
            Err(error) => self.notice(
                localized!(
                    self.language,
                    "Cadernos · {error:#}",
                    "Notebooks · {error:#}"
                ),
                true,
            ),
        }
    }

    fn activate_notebook(&mut self, record: NotebookRecord) -> Result<()> {
        let documents = record.notebook.list()?;
        let folders = record.notebook.folders()?;
        self.clear_notebook_view();
        self.documents = documents;
        self.folders = folders;
        self.active = Some(record.notebook);
        self.unfocus_sidebar();
        self.refresh_sidebar();
        Ok(())
    }

    fn unfocus_sidebar(&mut self) {
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.unfocus(self.active.as_ref().map(Notebook::path));
        }
    }

    fn catalog_key(&mut self, key: KeyEvent) -> bool {
        let (Some(catalog), Some(screen)) = (&self.catalog, &mut self.notebooks) else {
            return false;
        };
        match screen.key(key, catalog, self.active.is_some(), self.language) {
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
            CatalogAction::Updated => self.refresh_sidebar(),
            CatalogAction::Deleted(path) => {
                self.storage_revision = self.storage_revision.wrapping_add(1);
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
        } else if self.prompt.is_some() && !self.file_picker_open() {
            self.append(text.chars());
        }
    }

    fn append(&mut self, characters: impl Iterator<Item = char>) {
        if matches!(
            self.prompt,
            Some(Prompt::Remove(_) | Prompt::UnregisterFolder(_))
        ) {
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
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        let value = std::mem::take(&mut self.input);
        let value = value.trim();
        match prompt {
            Prompt::Remove(path) => self.remove_document(&path),
            Prompt::UnregisterFolder(path) => self.unregister_folder(&path),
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
                self.start_import(source);
            }
        }
    }

    fn start_import(&mut self, source: ImportSource) {
        if let Some(active) = &self.active {
            self.import = Some(ImportScreen::start(active.clone(), source));
            self.prompt = None;
            self.input.clear();
            self.notice("", false);
        }
    }

    pub(super) fn file_picker_open(&self) -> bool {
        self.file_picker.is_some()
    }

    fn open_file_picker(&mut self, selection: Selection) {
        match FilePicker::start(selection, self.language) {
            Ok(picker) => {
                self.file_picker = Some(picker);
                self.notice("", false);
            }
            Err(error) => self.notice(error.to_string(), true),
        }
    }

    pub(super) fn check_file_picker(&mut self) {
        let Some(picker) = &mut self.file_picker else {
            return;
        };
        let result = picker.poll(self.language);
        if matches!(result, Ok(Poll::Pending)) {
            return;
        }
        self.file_picker = None;
        match result {
            Ok(Poll::Ready(Some(path))) => self.start_import(ImportSource::Local(path)),
            Ok(Poll::Ready(None)) => self.picker_cancelled(),
            Err(error) => self.notice(error.to_string(), true),
            Ok(Poll::Pending) => (),
        }
    }

    fn picker_cancelled(&mut self) {
        let message = self.language.text(
            "Seleção cancelada. Digite ou cole o caminho.",
            "Selection canceled. Type or paste the path.",
        );
        self.notice(message, false);
    }

    fn search(&self, query: &str) -> Result<SearchResults> {
        let mut format = None;
        let mut after = None;
        let mut before = None;
        let mut selector = None;
        let mut hybrid = None;
        let words: Vec<_> = query
            .split_whitespace()
            .filter(|word| {
                let Some((key, value)) = word.split_once(':') else {
                    return true;
                };
                if key == "mode" && matches!(value, "hybrid" | "lexical") {
                    hybrid = Some(value == "hybrid");
                    return false;
                }
                let target = match key {
                    "format" => &mut format,
                    "after" => &mut after,
                    "before" => &mut before,
                    "notebook" => &mut selector,
                    _ => return true,
                };
                *target = Some(value);
                false
            })
            .collect();
        let query = words.join(" ");
        let filter =
            SearchFilter::new(format, after, before)?.with_hybrid(hybrid, &query, DEFAULT_LIMIT)?;
        if let Some(catalog) = &self.catalog {
            return catalog.search_filtered(&query, DEFAULT_LIMIT, selector, &filter);
        }
        anyhow::ensure!(selector.is_none(), "Use notebook: sem --db.");
        let active = self.active.as_ref().ok_or_else(|| {
            anyhow::anyhow!(
                self.language
                    .text("Selecione um caderno", "Select a notebook")
            )
        })?;
        active.search_filtered(&query, DEFAULT_LIMIT, &filter)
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
                    self.notice(
                        localized!(
                            self.language,
                            "Escopo salvo · {}",
                            "Search scope saved · {}",
                            self.scope_label
                        ),
                        false,
                    );
                    if let Some(settings) = &mut self.settings {
                        settings.scope_saved(&self.scope_label);
                    }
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

    fn open_scope(&mut self) {
        if let Some(catalog) = &self.catalog {
            match ScopeScreen::new(catalog, self.language) {
                Ok(screen) => self.scope_screen = Some(screen),
                Err(error) => {
                    if let Some(settings) = &mut self.settings {
                        settings.notify(error.to_string(), true);
                    } else {
                        self.notice(error.to_string(), true);
                    }
                }
            }
        }
    }

    fn remove_document(&mut self, path: &str) {
        let Some(active) = &self.active else { return };
        match active.remove_indexed(path) {
            Ok(chunks) => match self.refresh_index() {
                Ok(()) if chunks == 0 => self.notice(
                    self.language.text(
                        "O documento já saiu do índice.",
                        "The document is already out of the index.",
                    ),
                    false,
                ),
                Ok(()) => {
                    self.scroll = 0;
                    self.notice(
                        localized!(
                            self.language,
                            "Documento desindexado · {chunks} trecho(s) removido(s)",
                            "Document removed from index · {chunks} excerpt(s) removed"
                        ),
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

    fn refresh_folders(&mut self) -> Result<()> {
        let Some(active) = &self.active else {
            return Ok(());
        };
        self.folders = active.folders()?;
        self.selected_folder = self
            .selected_folder
            .min(self.folders.len().saturating_sub(1));
        if self.folders.is_empty() && self.library_focus == LibraryFocus::Folders {
            self.focus_library(LibraryFocus::Documents);
        }
        Ok(())
    }

    fn unregister_folder(&mut self, path: &str) {
        let Some(active) = &self.active else { return };
        match active.unregister_folder(path) {
            Ok(()) => match self.refresh_folders() {
                Ok(()) => self.notice(
                    self.language
                        .text("Cadastro da pasta removido.", "Folder unregistered."),
                    false,
                ),
                Err(error) => self.notice(error.to_string(), true),
            },
            Err(error) => self.notice(error.to_string(), true),
        }
    }

    fn refresh_index(&mut self) -> Result<()> {
        self.storage_revision = self.storage_revision.wrapping_add(1);
        let Some(active) = &self.active else {
            return Ok(());
        };
        self.documents = active.list()?;
        self.refresh_folders()?;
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
        use LibraryFocus::{Agents, Documents, Folders, Notebooks};

        let folders_or_documents = if self.folders.is_empty() {
            Documents
        } else {
            Folders
        };
        let first = if self.sidebar.is_some() {
            Notebooks
        } else {
            folders_or_documents
        };
        let first_action = if self.catalog_enabled() {
            MenuAction::Notebooks
        } else {
            MenuAction::Settings
        };
        match (self.active_menu(), backwards) {
            (Some(MenuAction::Notebooks), false) | (Some(MenuAction::Database), true) => {
                return self.open_menu_action(MenuAction::Settings);
            }
            (Some(MenuAction::Settings), true) if self.catalog_enabled() => {
                return self.open_menu_action(MenuAction::Notebooks);
            }
            (Some(MenuAction::Settings), false) => {
                return self.open_menu_action(MenuAction::Database);
            }
            (Some(MenuAction::Database), false) => {
                self.database_open = false;
                self.focus_library(first);
                return;
            }
            (Some(MenuAction::Notebooks | MenuAction::Settings), true) => {
                return self.open_menu_action(MenuAction::Search);
            }
            _ => (),
        }
        let next = match (self.view, self.library_focus, backwards) {
            (View::Search, _, false) => {
                return self.open_menu_action(first_action);
            }
            (View::Search, _, true) | (View::Library, Documents, false) => Agents,
            (View::Library, Notebooks, false) => folders_or_documents,
            (View::Library, Folders, false) | (View::Library, Agents, true) => Documents,
            (View::Library, Documents, true) if folders_or_documents == Folders => Folders,
            (View::Library, Documents | Folders, true) if first == Notebooks => Notebooks,
            (View::Library, Agents, false) => {
                self.focus_search();
                return;
            }
            (View::Library, _, true) => {
                return self.open_menu_action(MenuAction::Database);
            }
        };
        self.focus_library(next);
    }

    fn focus_search(&mut self) {
        if self.view != View::Search {
            self.view = View::Search;
            self.selected = 0;
            self.scroll = 0;
            self.unfocus_sidebar();
        }
    }

    fn open_menu_action(&mut self, action: MenuAction) {
        if self.active_menu() == Some(action) {
            return;
        }
        match action {
            MenuAction::Library | MenuAction::Search => {
                self.settings = None;
                self.notebooks = None;
                self.database_open = false;
                if action == MenuAction::Library {
                    self.focus_library(LibraryFocus::Documents);
                    if let Err(error) = self.refresh_folders() {
                        self.notice(error.to_string(), true);
                    }
                } else {
                    self.focus_search();
                }
            }
            MenuAction::Database => {
                if let Some(screen) = &mut self.database {
                    screen.refresh();
                } else if let Some(active) = &self.active {
                    self.database = Some(DatabaseScreen::new(active.clone()));
                }
                self.settings = None;
                self.notebooks = None;
                self.database_open = self.database.is_some();
            }
            MenuAction::Settings => {
                self.refresh_sidebar();
                let Some(active) = &self.active else {
                    return;
                };
                let scope = self.catalog_enabled().then_some(self.scope_label.as_str());
                match active.index_settings().and_then(|saved| {
                    SettingsScreen::new(saved, scope, self.color_theme, self.language)
                }) {
                    Ok(settings) => {
                        self.notebooks = None;
                        self.database_open = false;
                        self.settings = Some(settings);
                    }
                    Err(error) => self.notice(error.to_string(), true),
                }
            }
            MenuAction::Notebooks => {
                let Some(catalog) = &self.catalog else { return };
                if self.import.as_ref().is_some_and(ImportScreen::is_running) {
                    self.notice(
                        self.language.text(
                            "Aguarde a importação para trocar de caderno.",
                            "Wait for the import to finish before switching notebooks.",
                        ),
                        true,
                    );
                } else {
                    match CatalogScreen::new(catalog, self.notebook_path()) {
                        Ok(screen) => {
                            self.settings = None;
                            self.database_open = false;
                            self.notebooks = Some(screen);
                        }
                        Err(error) => self.notice(error.to_string(), true),
                    }
                }
            }
        }
    }

    pub(super) fn active_menu(&self) -> Option<MenuAction> {
        if self.notebooks.is_some() {
            Some(MenuAction::Notebooks)
        } else if self.settings.is_some() {
            Some(MenuAction::Settings)
        } else if self.database_open {
            Some(MenuAction::Database)
        } else {
            None
        }
    }

    fn menu_key(&mut self, key: KeyEvent) -> bool {
        if self.active.is_none()
            || self.prompt.is_some()
            || self.import.as_ref().is_some_and(|screen| screen.visible)
            || self
                .notebooks
                .as_ref()
                .is_some_and(|screen| !screen.is_idle())
            || self
                .settings
                .as_ref()
                .is_some_and(SettingsScreen::is_editing)
        {
            return false;
        }

        let action = match key.code {
            KeyCode::Char('l') => Some(MenuAction::Library),
            KeyCode::Char('p') => Some(MenuAction::Search),
            KeyCode::Char('m') => Some(MenuAction::Database),
            KeyCode::Char('b') if self.catalog_enabled() => Some(MenuAction::Notebooks),
            KeyCode::Char('c') => Some(MenuAction::Settings),
            KeyCode::Tab | KeyCode::BackTab => None,
            _ => return false,
        };
        if action.is_some() && action == self.active_menu() {
            return true;
        }
        if let Some(settings) = &mut self.settings
            && settings.has_changes()
        {
            settings.notify(
                self.language
                    .text(
                        "Pressione s para salvar ou Esc para descartar.",
                        "Press s to save or Esc to discard.",
                    )
                    .to_owned(),
                true,
            );
        } else if let Some(action) = action {
            self.open_menu_action(action);
        } else {
            self.tab(key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT));
        }
        true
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
            LibraryFocus::Folders => {
                let last = self.folders.len().saturating_sub(1);
                self.selected_folder = match code {
                    KeyCode::Up | KeyCode::Char('k') => self.selected_folder.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => (self.selected_folder + 1).min(last),
                    KeyCode::Home => 0,
                    KeyCode::End => last,
                    _ => return false,
                };
                true
            }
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
                .is_some_and(|active| active.path() == record.notebook.path())
            {
                self.focus_library(LibraryFocus::Documents);
            } else if self.import.as_ref().is_some_and(ImportScreen::is_running) {
                self.notice(
                    self.language.text(
                        "Aguarde a importação para trocar de caderno.",
                        "Wait for the import to finish before switching notebooks.",
                    ),
                    true,
                );
            } else {
                let outcome = record
                    .notebook
                    .record()
                    .and_then(|record| {
                        record.ok_or_else(|| {
                            anyhow::anyhow!(
                                self.language
                                    .text("Caderno indisponível.", "Notebook unavailable.")
                            )
                        })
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
            if let Some(import) = &mut self.import
                && import.is_running()
            {
                import.cancel();
                return false;
            }
            return true;
        }
        if self.scope_screen.is_some() {
            self.scope_key(key.code);
            return false;
        }
        if self.menu_key(key) {
            return false;
        }
        if self.notebooks.is_some() {
            return self.catalog_key(key);
        }
        let Some(active) = &self.active else {
            return false;
        };
        if let Some(settings) = &mut self.settings {
            match settings.key(key, active, !self.documents.is_empty()) {
                SettingsAction::Stay => (),
                SettingsAction::Back => {
                    self.settings = None;
                    self.refresh_sidebar();
                }
                SettingsAction::OpenScope => self.open_scope(),
                SettingsAction::SaveLanguage(language) => match language.save() {
                    Ok(()) => self.set_language(language),
                    Err(error) => settings.notify(format!("{error:#}"), true),
                },
                SettingsAction::SaveTheme(theme) => match theme.save() {
                    Ok(()) => {
                        self.color_theme = theme;
                        settings.theme_saved(theme);
                    }
                    Err(error) => settings.notify(format!("{error:#}"), true),
                },
            }
            return false;
        }
        if self.database_open
            && let Some(screen) = &mut self.database
        {
            if key.code == KeyCode::Esc {
                self.database_open = false;
            } else {
                screen.key(key.code);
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
            } else if key.code == KeyCode::Char('x') && import.is_running() {
                import.cancel();
            } else {
                import.navigate(key.code);
            }
            return false;
        }
        if self.prompt.is_some() {
            if self.file_picker_open() {
                if key.code == KeyCode::Esc {
                    self.file_picker = None;
                    self.picker_cancelled();
                }
                return false;
            }
            match key.code {
                KeyCode::Esc => self.prompt = None,
                KeyCode::F(number @ (2 | 3))
                    if matches!(self.prompt, Some(Prompt::Import))
                        && key.kind != crossterm::event::KeyEventKind::Repeat =>
                {
                    self.open_file_picker(if number == 2 {
                        Selection::File
                    } else {
                        Selection::Folder
                    });
                }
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
        let count = match self.view {
            View::Library => self.documents.len(),
            View::Search => self.results.len(),
        };
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Char('a') => {
                self.focus_library(LibraryFocus::Agents);
                self.agent_panel.refresh();
            }
            KeyCode::Char('/') => {
                self.refresh_sidebar();
                self.prompt = Some(Prompt::Search);
                self.input.clear();
            }
            KeyCode::Char('s') => self.open_scope(),
            KeyCode::Char('x') if self.view == View::Search => {
                if let Some(result) = self.results.get(self.selected) {
                    let citation = result.citation_in(self.language);
                    match super::citation::copy(&citation) {
                        Ok(()) => self.notice(
                            self.language.text(
                                "Citação enviada ao clipboard.",
                                "Citation sent to the clipboard.",
                            ),
                            false,
                        ),
                        Err(error) => self.notice(error.to_string(), true),
                    }
                }
            }
            KeyCode::Char('y') => {
                if let Some(import) = &mut self.import
                    && import.is_running()
                {
                    import.visible = true;
                } else {
                    let Some(active) = &self.active else {
                        return false;
                    };
                    match active.folders() {
                        Ok(folders) if !folders.is_empty() => {
                            let sources = folders
                                .into_iter()
                                .map(|folder| ImportSource::Local(folder.path.into()))
                                .collect();
                            let label = self
                                .language
                                .text("Pastas cadastradas", "Registered folders");
                            self.import = Some(ImportScreen::start_sources(
                                active.clone(),
                                sources,
                                label.to_owned(),
                            ));
                        }
                        Ok(_) => self.notice(
                            self.language
                                .text("Importe uma pasta primeiro.", "Import a folder first."),
                            true,
                        ),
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
                    self.notice("", false);
                }
            }
            KeyCode::Char('d') | KeyCode::Delete
                if self.view == View::Library
                    && matches!(
                        self.library_focus,
                        LibraryFocus::Documents | LibraryFocus::Folders
                    ) =>
            {
                if self.import.as_ref().is_some_and(ImportScreen::is_running) {
                    self.notice(
                        self.language.text(
                            "Aguarde a importação em andamento para remover itens.",
                            "Wait for the import to finish before removing entries.",
                        ),
                        true,
                    );
                } else if self.library_focus == LibraryFocus::Folders {
                    if let Some(folder) = self.folders.get(self.selected_folder) {
                        self.prompt = Some(Prompt::UnregisterFolder(folder.path.clone()));
                    }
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

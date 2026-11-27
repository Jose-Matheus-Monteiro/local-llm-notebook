use crate::model::{DEFAULT_LIMIT, ImportReport, IndexedDocument, SearchResult};
use crate::platform::files::input_path;
use crate::store::Notebook;
use crate::terminal::one_line;
use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum View {
    Library,
    Search,
    Agents,
}

#[derive(Clone, Copy)]
pub(super) enum Prompt {
    Search,
    Import,
}

pub(super) struct App {
    notebook: Notebook,
    pub(super) documents: Vec<IndexedDocument>,
    pub(super) results: Vec<SearchResult>,
    pub(super) agents: Vec<ConnectedAgent>,
    pub(super) agent_error: Option<String>,
    pub(super) view: View,
    pub(super) selected: usize,
    pub(super) scroll: u16,
    pub(super) preview_height: u16,
    pub(super) query: String,
    pub(super) prompt: Option<Prompt>,
    pub(super) input: String,
    pub(super) notice: String,
    pub(super) warning: bool,
    import: Option<Receiver<ImportReport>>,
}

impl App {
    pub(super) fn is_importing(&self) -> bool {
        self.import.is_some()
    }

    pub(super) fn refresh_agents(&mut self) {
        match agents::connected() {
            Ok(agents) => {
                self.selected = self.selected.min(agents.len().saturating_sub(1));
                self.agents = agents;
                self.agent_error = None;
            }
            Err(error) => {
                self.agents.clear();
                self.agent_error = Some(one_line(&error.to_string()));
            }
        }
    }

    pub(super) fn new(notebook: Notebook) -> Result<Self> {
        Ok(Self {
            documents: notebook.list()?,
            notebook,
            results: Vec::new(),
            agents: Vec::new(),
            agent_error: None,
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
        })
    }

    fn notice(&mut self, text: impl Into<String>, warning: bool) {
        self.notice = one_line(&text.into());
        self.warning = warning;
    }

    pub(super) fn append(&mut self, characters: impl Iterator<Item = char>) {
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
        if value.is_empty() {
            return;
        }
        match prompt {
            Prompt::Search => match self.notebook.search(value, DEFAULT_LIMIT) {
                Ok(results) => {
                    self.results = results.results;
                    self.query = value.to_owned();
                    self.view = View::Search;
                    self.selected = 0;
                    self.scroll = 0;
                    if self.import.is_none() {
                        self.notice("", false);
                    }
                }
                Err(error) => self.notice(error.to_string(), true),
            },
            Prompt::Import => {
                let path = input_path(PathBuf::from(value));
                let notebook = self.notebook.clone();
                let (sender, receiver) = mpsc::channel();
                self.import = Some(receiver);
                self.notice(format!("Indexando {}…", path.display()), false);
                std::thread::spawn(move || {
                    let _ = sender.send(notebook.import(&[path]));
                });
            }
        }
    }

    pub(super) fn check_import(&mut self) -> Result<()> {
        let Some(import) = &self.import else {
            return Ok(());
        };
        match import.try_recv() {
            Ok(report) => {
                self.import = None;
                self.documents = self.notebook.list()?;
                if !self.query.is_empty() {
                    self.results = self.notebook.search(&self.query, DEFAULT_LIMIT)?.results;
                }
                self.view = View::Library;
                self.selected = 0;
                self.scroll = 0;
                let mut summary = format!("{} documento(s) indexado(s)", report.documents.len());
                if report.removed > 0 {
                    summary.push_str(&format!(" · {} removido(s) do índice", report.removed));
                }
                if let Some(first) = report.errors.first() {
                    summary.push_str(&format!(" · {} falha(s) · {first}", report.errors.len()));
                }
                self.notice(summary, !report.errors.is_empty());
            }
            Err(TryRecvError::Empty) => (),
            Err(TryRecvError::Disconnected) => {
                self.import = None;
                self.notice("A indexação foi interrompida", true);
            }
        }
        Ok(())
    }

    pub(super) fn key(&mut self, key: KeyEvent) -> bool {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return true;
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
        let count = match self.view {
            View::Library => self.documents.len(),
            View::Search => self.results.len(),
            View::Agents => self.agents.len(),
        };
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Tab => {
                self.view = match self.view {
                    View::Library => View::Search,
                    View::Search => View::Agents,
                    View::Agents => View::Library,
                };
                self.selected = 0;
                self.scroll = 0;
                if self.view == View::Agents {
                    self.refresh_agents();
                }
            }
            KeyCode::Char('a') => {
                self.view = View::Agents;
                self.selected = 0;
                self.scroll = 0;
                self.refresh_agents();
            }
            KeyCode::Char('/') => {
                self.prompt = Some(Prompt::Search);
                self.input.clear();
            }
            KeyCode::Char('i') if self.import.is_none() => {
                self.prompt = Some(Prompt::Import);
                self.input.clear();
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
use crate::agents::{self, ConnectedAgent};

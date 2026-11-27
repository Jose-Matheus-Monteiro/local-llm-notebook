use crate::platform::appearance::Language;
mod view;

pub(super) use view::{draw, notebook_details};

use crate::store::{Catalog, GOAL_LIMIT, NAME_LIMIT, NotebookRecord};
use anyhow::{Context, Result, ensure};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;

pub(super) enum Action {
    Stay,
    Back,
    Quit,
    Open(NotebookRecord),
    Updated,
    Deleted(PathBuf),
}

enum Editor {
    Profile(Profile),
    Delete(NotebookRecord),
}

#[derive(Default)]
struct Profile {
    previous: Option<NotebookRecord>,
    name: String,
    goal: String,
    on_goal: bool,
}

impl Profile {
    fn value_mut(&mut self) -> (&mut String, usize) {
        if self.on_goal {
            (&mut self.goal, GOAL_LIMIT)
        } else {
            (&mut self.name, NAME_LIMIT)
        }
    }
}

pub(super) struct CatalogScreen {
    records: Vec<NotebookRecord>,
    selected: usize,
    editor: Option<Editor>,
    message: String,
    warning: bool,
    scroll: u16,
    detail_height: u16,
}

impl CatalogScreen {
    pub(super) fn is_idle(&self) -> bool {
        self.editor.is_none()
    }

    pub(super) fn new(catalog: &Catalog, active: Option<&std::path::Path>) -> Result<Self> {
        let records = catalog.list()?;
        let selected = records
            .iter()
            .position(|record| Some(record.notebook.path()) == active)
            .unwrap_or_default();
        Ok(Self {
            records,
            selected,
            editor: None,
            message: String::new(),
            warning: false,
            scroll: 0,
            detail_height: 1,
        })
    }

    pub(super) fn paste(&mut self, text: &str) {
        if let Some(Editor::Profile(profile)) = &mut self.editor {
            let (value, limit) = profile.value_mut();
            let room = limit.saturating_sub(value.chars().count());
            value.extend(
                text.chars()
                    .map(|ch| {
                        if matches!(ch, '\r' | '\n' | '\t') {
                            ' '
                        } else {
                            ch
                        }
                    })
                    .filter(|ch| !ch.is_control())
                    .take(room),
            );
        }
    }

    pub(super) fn key(
        &mut self,
        key: KeyEvent,
        catalog: &Catalog,
        has_active: bool,
        language: Language,
    ) -> Action {
        match self.handle(key, catalog, has_active, language) {
            Ok(action) => action,
            Err(error) => {
                self.notify(error.to_string(), true);
                Action::Stay
            }
        }
    }

    fn handle(
        &mut self,
        key: KeyEvent,
        catalog: &Catalog,
        has_active: bool,
        language: Language,
    ) -> Result<Action> {
        if let Some(editor) = &mut self.editor {
            return match editor {
                Editor::Profile(_) => self.edit_profile(key, catalog, language),
                Editor::Delete(record) => {
                    match key.code {
                        KeyCode::Esc => {
                            self.editor = None;
                            self.notify(String::new(), false);
                            Ok(Action::Stay)
                        }
                        KeyCode::Enter if key.kind != crossterm::event::KeyEventKind::Repeat => {
                            let path = record.notebook.path().to_owned();
                            record.notebook.delete_notebook()?;
                            self.editor = None;
                            self.records.remove(self.selected);
                            self.selected = self.selected.min(self.records.len().saturating_sub(1));
                            self.scroll = 0;
                            self.notify(
                            language.text("Caderno excluído. Os arquivos originais foram preservados.", "Notebook deleted. The original files were preserved.").to_owned(),
                            false,
                        );
                            Ok(Action::Deleted(path))
                        }
                        _ => Ok(Action::Stay),
                    }
                }
            };
        }

        let previous = self.selected;
        match key.code {
            KeyCode::Esc if has_active => return Ok(Action::Back),
            KeyCode::Char('q') => return Ok(Action::Quit),
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down => {
                self.selected = (self.selected + 1).min(self.records.len().saturating_sub(1))
            }
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(self.detail_height),
            KeyCode::PageDown => self.scroll = self.scroll.saturating_add(self.detail_height),
            KeyCode::Char('n') => {
                self.editor = Some(Editor::Profile(Profile::default()));
                self.notify(String::new(), false);
            }
            KeyCode::Enter | KeyCode::Char('e') | KeyCode::Char('d') | KeyCode::Delete => {
                if let Some(record) = self.records.get(self.selected) {
                    match key.code {
                        KeyCode::Enter => {
                            return Ok(Action::Open(record.notebook.record()?.context(
                                language.text("Caderno indisponível.", "Notebook unavailable."),
                            )?));
                        }
                        KeyCode::Char('e') => {
                            self.editor = Some(Editor::Profile(Profile {
                                previous: Some(record.clone()),
                                name: record.name.clone(),
                                goal: record.goal.clone(),
                                on_goal: false,
                            }))
                        }
                        _ => self.editor = Some(Editor::Delete(record.clone())),
                    }
                    self.notify(String::new(), false);
                }
            }
            _ => (),
        }
        if self.selected != previous {
            self.scroll = 0;
        }
        Ok(Action::Stay)
    }

    fn edit_profile(
        &mut self,
        key: KeyEvent,
        catalog: &Catalog,
        language: Language,
    ) -> Result<Action> {
        let Some(Editor::Profile(profile)) = &mut self.editor else {
            return Ok(Action::Stay);
        };
        match key.code {
            KeyCode::Esc => {
                self.editor = None;
                self.notify(String::new(), false);
            }
            KeyCode::Tab | KeyCode::BackTab => profile.on_goal = !profile.on_goal,
            KeyCode::Enter => {
                ensure!(
                    !profile.name.trim().is_empty(),
                    language.text("Informe o nome do caderno.", "Enter a notebook name.")
                );
                if !profile.on_goal {
                    profile.on_goal = true;
                    self.notify(String::new(), false);
                } else {
                    let name = profile.name.trim();
                    let goal = profile.goal.trim();
                    if let Some(previous) = &profile.previous {
                        previous.notebook.edit_profile(previous, name, goal)?;
                        let updated = previous.notebook.record()?.context(
                            language.text("Caderno indisponível.", "Notebook unavailable."),
                        )?;
                        self.records[self.selected] = updated;
                        self.editor = None;
                        self.notify(
                            language
                                .text("Dados do caderno atualizados.", "Notebook details updated.")
                                .to_owned(),
                            false,
                        );
                        return Ok(Action::Updated);
                    }
                    let record = catalog.create(name, goal)?;
                    return Ok(Action::Open(record));
                }
            }
            KeyCode::Backspace => {
                profile.value_mut().0.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                profile.value_mut().0.clear()
            }
            KeyCode::Char(ch)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                    && !ch.is_control() =>
            {
                let (value, limit) = profile.value_mut();
                if value.chars().count() < limit {
                    value.push(ch);
                }
            }
            _ => (),
        }
        Ok(Action::Stay)
    }

    pub(super) fn notify(&mut self, message: String, warning: bool) {
        self.message = message;
        self.warning = warning;
    }
}

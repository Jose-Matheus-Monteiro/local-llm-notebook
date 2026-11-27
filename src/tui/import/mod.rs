mod details;
mod view;

pub(super) use view::draw;

use crate::model::ImportSource;
use crate::model::{ImportProgress, ImportReport};
use crate::store::Notebook;
use crate::terminal::indexing::ImportJob;
use crossterm::event::KeyCode;
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

pub(super) struct ImportScreen {
    pub(super) visible: bool,
    source: String,
    job: Option<ImportJob>,
    started: Instant,
    ended_after: Option<Duration>,
    interrupted: bool,
    progress: ImportProgress,
    report: ImportReport,
    selected: usize,
    detail_height: u16,
    detail_scroll: u16,
}

impl ImportScreen {
    pub(super) fn start(notebook: Notebook, source: ImportSource) -> Self {
        let label = source.label().into_owned();
        Self::start_sources(notebook, vec![source], label)
    }

    pub(super) fn start_sources(
        notebook: Notebook,
        paths: Vec<ImportSource>,
        source: String,
    ) -> Self {
        Self {
            visible: true,
            job: Some(ImportJob::start(notebook, paths, false)),
            source,
            started: Instant::now(),
            ended_after: None,
            interrupted: false,
            progress: ImportProgress::default(),
            report: ImportReport::default(),
            selected: 0,
            detail_height: 1,
            detail_scroll: 0,
        }
    }

    pub(super) fn is_running(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn poll(&mut self) -> bool {
        let Some(job) = &self.job else {
            return false;
        };
        let completion = job.finished.try_recv();
        let updates = job.take_updates();
        self.progress = updates.progress;
        for entry in updates.entries {
            self.report.add(entry);
        }
        if completion == Err(TryRecvError::Empty) {
            return false;
        }
        self.interrupted = completion.is_err();
        self.ended_after = Some(self.started.elapsed());
        self.job = None;
        true
    }

    pub(super) fn navigate(&mut self, key: KeyCode) {
        let last = self.report.entries.len().saturating_sub(1);
        let selected = match key {
            KeyCode::Up | KeyCode::Char('k') => self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => (self.selected + 1).min(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::PageUp => {
                self.detail_scroll = self.detail_scroll.saturating_sub(self.detail_height);
                return;
            }
            KeyCode::PageDown => {
                self.detail_scroll = self.detail_scroll.saturating_add(self.detail_height);
                return;
            }
            _ => return,
        };
        if self.selected != selected {
            self.selected = selected;
            self.detail_scroll = 0;
        }
    }
}

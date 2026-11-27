use crate::model::{ImportEntry, ImportProgress, ImportReport, ImportSource, ImportUpdate};
use crate::platform::appearance::Language;
use crate::platform::cancellation::Cancellation;
use crate::store::Notebook;
use anyhow::{Context, Result};
use crossterm::cursor::MoveToColumn;
use crossterm::terminal::{Clear, ClearType, size};
use crossterm::{execute, queue};
use std::io::{self, IsTerminal, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(crate) const REFRESH_INTERVAL: Duration = Duration::from_millis(120);

#[derive(Default)]
pub(crate) struct ImportUpdates {
    pub(crate) progress: ImportProgress,
    pub(crate) entries: Vec<ImportEntry>,
}

pub(crate) struct ImportJob {
    pub(crate) finished: Receiver<Result<()>>,
    updates: Arc<Mutex<ImportUpdates>>,
    cancellation: Cancellation,
}

impl ImportJob {
    pub(crate) fn start(notebook: Notebook, paths: Vec<ImportSource>, force: bool) -> Self {
        let updates = Arc::new(Mutex::new(ImportUpdates::default()));
        let worker_updates = Arc::clone(&updates);
        let (sender, finished) = mpsc::channel();
        let cancellation = Cancellation::default();
        let worker_cancellation = cancellation.clone();
        std::thread::spawn(move || {
            worker_cancellation.activate();
            let outcome = notebook.import(&paths, force, |update| {
                let mut updates = worker_updates.lock().unwrap();
                match update {
                    ImportUpdate::Progress(progress) => updates.progress = progress,
                    ImportUpdate::Entry(entry) => updates.entries.push(entry),
                }
            });
            let _ = sender.send(outcome);
        });
        Self {
            finished,
            updates,
            cancellation,
        }
    }

    pub(crate) fn cancel(&self) {
        self.cancellation.request();
    }

    pub(crate) fn cancelling(&self) -> bool {
        self.cancellation.requested()
    }

    pub(crate) fn take_updates(&self) -> ImportUpdates {
        let mut updates = self.updates.lock().unwrap();
        ImportUpdates {
            progress: updates.progress.clone(),
            entries: std::mem::take(&mut updates.entries),
        }
    }
}

pub(crate) fn run_cli(
    notebook: Notebook,
    paths: Vec<ImportSource>,
    force: bool,
) -> Result<ImportReport> {
    let stderr = io::stderr();
    let mut report = ImportReport::default();
    if !io::stdout().is_terminal()
        || !stderr.is_terminal()
        || std::env::var_os("TERM").is_some_and(|term| term == "dumb")
    {
        notebook.import(&paths, force, |update| {
            if let ImportUpdate::Entry(entry) = update {
                report.add(entry);
            }
        })?;
        return Ok(report);
    }

    let job = ImportJob::start(notebook, paths, force);
    let mut completion = job.finished.recv_timeout(REFRESH_INTERVAL);
    let mut previous = None;
    let mut output = stderr.lock();
    while let Err(RecvTimeoutError::Timeout) = completion {
        let updates = job.take_updates();
        for entry in updates.entries {
            report.add(entry);
        }
        let progress = updates.progress;
        if previous.as_ref() != Some(&progress) {
            let (width, _) = size().unwrap_or((80, 24));
            let line = progress_line(&progress);
            queue!(output, MoveToColumn(0), Clear(ClearType::CurrentLine))?;
            for character in line.chars().take(width.saturating_sub(1) as usize) {
                write!(output, "{character}")?;
            }
            output.flush()?;
            previous = Some(progress);
        }
        completion = job.finished.recv_timeout(REFRESH_INTERVAL);
    }
    if previous.is_some() {
        execute!(output, MoveToColumn(0), Clear(ClearType::CurrentLine))?;
    }
    completion.context("A indexação foi interrompida")??;
    for entry in job.take_updates().entries {
        report.add(entry);
    }
    Ok(report)
}

fn progress_line(progress: &ImportProgress) -> String {
    match *progress {
        ImportProgress::Discovering => "Procurando arquivos...".to_owned(),
        ImportProgress::Indexing {
            ref path,
            stage,
            completed,
            total,
        } => {
            let filled = (completed as u128 * 12 / total as u128) as usize;
            let bar = format!("{}{}", "#".repeat(filled), "-".repeat(12 - filled));
            format!(
                "[{bar}] {completed}/{total} arquivos · {} · {}",
                stage.label(Language::Pt),
                super::file_label(&path.label()),
            )
        }
        ImportProgress::Cleaning { total } => {
            format!("{total}/{total} arquivos · atualizando índice")
        }
        ImportProgress::Embedding { total } => {
            format!("{total}/{total} arquivos · preparando busca híbrida")
        }
        ImportProgress::Saving { total } => {
            format!("{total}/{total} arquivos · salvando importação")
        }
    }
}

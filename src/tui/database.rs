use super::resources::size;
use super::theme::Theme;
use crate::store::{FolderSource, IndexStatistics, Notebook};
use crate::terminal::one_line;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

type Snapshot = anyhow::Result<(IndexStatistics, Vec<FolderSource>)>;

pub(super) struct DatabaseScreen {
    notebook: Notebook,
    pending: Option<Receiver<Snapshot>>,
    snapshot: Option<Snapshot>,
    scroll: u16,
    page_height: u16,
}

impl DatabaseScreen {
    pub(super) fn new(notebook: Notebook) -> Self {
        let mut screen = Self {
            notebook,
            pending: None,
            snapshot: None,
            scroll: 0,
            page_height: 1,
        };
        screen.refresh();
        screen
    }

    pub(super) fn refresh(&mut self) {
        if self.pending.is_some() {
            return;
        }
        let notebook = self.notebook.clone();
        let (sender, receiver) = mpsc::channel();
        match std::thread::Builder::new().spawn(move || {
            let _ = sender.send(
                notebook
                    .statistics()
                    .and_then(|stats| Ok((stats, notebook.folders()?))),
            );
        }) {
            Ok(_) => self.pending = Some(receiver),
            Err(error) => {
                self.snapshot = Some(Err(error.into()));
            }
        }
    }

    pub(super) fn poll(&mut self) {
        let Some(pending) = &self.pending else { return };
        match pending.try_recv() {
            Ok(snapshot) => self.snapshot = Some(snapshot),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.snapshot = Some(Err(anyhow::anyhow!("Falha ao ler as estatísticas.")));
            }
        }
        self.pending = None;
    }

    pub(super) fn refresh_interval(&self) -> Option<Duration> {
        self.pending.as_ref().map(|_| Duration::from_millis(100))
    }

    pub(super) fn key(&mut self, key: crossterm::event::KeyCode) {
        use crossterm::event::KeyCode;
        match key {
            KeyCode::Char('r') => self.refresh(),
            KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Down => self.scroll = self.scroll.saturating_add(1),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(self.page_height),
            KeyCode::PageDown => self.scroll = self.scroll.saturating_add(self.page_height),
            _ => (),
        }
    }

    pub(super) fn draw(&mut self, frame: &mut Frame, area: Rect, theme: &Theme) {
        let [body, footer] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
        let muted = Style::default().fg(theme.muted);
        let block = theme.panel(Span::styled(
            theme.tr(" Índice ativo ", " Active index "),
            theme.bold(theme.mint),
        ));
        let inner = block.inner(body);
        let mut rows = vec![
            Line::from(one_line(&self.notebook.path().to_string_lossy())),
            Line::from(format!("SQLite {}", rusqlite::version())),
            Line::default(),
        ];
        match self.snapshot.as_ref() {
            Some(Ok((index, folders))) => {
                rows.extend([
                    metric(theme.tr("Documentos", "Documents"), index.documents, theme),
                    metric(
                        theme.tr("Trechos de busca", "Search excerpts"),
                        index.chunks,
                        theme,
                    ),
                    metric(
                        theme.tr("Páginas SQLite", "SQLite pages"),
                        localized!(
                            theme.language,
                            "{} · {} livres",
                            "{} · {} free",
                            index.page_count,
                            index.free_pages
                        ),
                        theme,
                    ),
                    metric(
                        theme.tr("Tamanho da página", "Page size"),
                        size(index.page_size),
                        theme,
                    ),
                    metric(
                        theme.tr("Arquivo SQLite", "SQLite file"),
                        size(index.database_bytes),
                        theme,
                    ),
                    metric(
                        theme.tr("Arquivos auxiliares", "Sidecar files"),
                        size(index.auxiliary_bytes),
                        theme,
                    ),
                ]);
                if !folders.is_empty() {
                    rows.push(Line::default());
                    rows.push(Line::styled(
                        theme.tr("Pastas cadastradas", "Registered folders"),
                        theme.bold(theme.purple),
                    ));
                    for folder in folders {
                        let date = folder
                            .last_sync
                            .as_deref()
                            .unwrap_or(theme.tr("Sem sincronização", "Not synced"));
                        rows.push(Line::from(format!("{} · {date}", one_line(&folder.path))));
                    }
                }
            }
            Some(Err(error)) => rows.push(Line::styled(
                one_line(&format!("{error:#}")),
                theme.bold(theme.warning),
            )),
            None => (),
        }
        if self.pending.is_some() {
            rows.push(Line::styled(
                theme.tr("Lendo estatísticas…", "Reading statistics…"),
                muted,
            ));
        }
        let paragraph = Paragraph::new(rows).wrap(Wrap { trim: true });
        self.page_height = inner.height.max(1);
        if inner.width > 0 {
            let last = paragraph
                .line_count(inner.width)
                .saturating_sub(usize::from(inner.height));
            self.scroll = self.scroll.min(u16::try_from(last).unwrap_or(u16::MAX));
        }
        frame.render_widget(paragraph.block(block).scroll((self.scroll, 0)), body);
        frame.render_widget(
            Line::styled(
                theme.tr(
                    "r atualizar   ↑↓ rolar   Esc voltar",
                    "r refresh   ↑↓ scroll   Esc back",
                ),
                muted,
            ),
            footer,
        );
    }
}

fn metric(label: &'static str, value: impl std::fmt::Display, theme: &Theme) -> Line<'static> {
    Line::from(vec![
        Span::styled(label, theme.bold(theme.text)),
        Span::raw(format!(" · {value}")),
    ])
}

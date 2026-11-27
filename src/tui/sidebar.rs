use super::catalog::notebook_info;
use super::theme::Theme;
use crate::store::NotebookRecord;
use crate::terminal::one_line;
use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};
use std::path::Path;

#[derive(Default)]
pub(super) struct NotebookSidebar {
    records: Vec<NotebookRecord>,
    selected: usize,
    scroll: u16,
    detail_height: u16,
}

impl NotebookSidebar {
    pub(super) fn unfocus(&mut self, active: Option<&Path>) {
        self.selected = self
            .records
            .iter()
            .position(|record| Some(record.notebook.path()) == active)
            .unwrap_or_default();
        self.scroll = 0;
    }

    pub(super) fn replace(
        &mut self,
        records: Vec<NotebookRecord>,
        active: Option<&Path>,
        focused: bool,
    ) {
        let path = if focused {
            self.selected()
                .map(|record| record.notebook.path())
                .or(active)
        } else {
            active
        };
        self.selected = records
            .iter()
            .position(|record| Some(record.notebook.path()) == path)
            .or_else(|| {
                records
                    .iter()
                    .position(|record| Some(record.notebook.path()) == active)
            })
            .unwrap_or_default();
        self.records = records;
        self.scroll = 0;
    }

    pub(super) fn selected(&self) -> Option<&NotebookRecord> {
        self.records.get(self.selected)
    }

    pub(super) fn navigate(&mut self, key: KeyCode) -> bool {
        let last = self.records.len().saturating_sub(1);
        let selected = match key {
            KeyCode::Up | KeyCode::Char('k') => self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => (self.selected + 1).min(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::PageUp => {
                self.scroll = self.scroll.saturating_sub(self.detail_height.max(1));
                return true;
            }
            KeyCode::PageDown => {
                self.scroll = self.scroll.saturating_add(self.detail_height.max(1));
                return true;
            }
            _ => return false,
        };
        if selected != self.selected {
            self.selected = selected;
            self.scroll = 0;
        }
        true
    }
}

pub(super) fn draw_sidebar(
    frame: &mut Frame,
    area: Rect,
    sidebar: &mut NotebookSidebar,
    active: Option<&Path>,
    theme: &Theme,
    focused: bool,
) {
    let stacked = focused && area.width < 52;
    let [list, details] = if area.height < 6 || (!stacked && area.width < 52) {
        [area, Rect::default()]
    } else if stacked {
        let list_height = u16::try_from(sidebar.records.len().saturating_add(2))
            .unwrap_or(u16::MAX)
            .clamp(3, (area.height / 2).max(3));
        Layout::vertical([Constraint::Length(list_height), Constraint::Min(3)]).areas(area)
    } else {
        Layout::horizontal([Constraint::Percentage(40), Constraint::Percentage(60)]).areas(area)
    };
    let items = sidebar.records.iter().map(|record| {
        let opened = Some(record.notebook.path()) == active;
        let name = one_line(&record.name);
        let indicator = if opened { "● " } else { "  " };
        let marker = if opened { " · ativo" } else { "" };
        let name_style = if opened {
            theme.bold(theme.mint)
        } else {
            Style::default().fg(theme.text)
        };
        ListItem::new(Line::from(vec![
            Span::styled(indicator, name_style),
            Span::styled(name, name_style),
            Span::styled(marker, name_style),
        ]))
    });
    let color = if focused { theme.purple } else { theme.mint };
    let focus = if focused { "* " } else { "" };
    let title = format!(" {focus}Cadernos · {} ", sidebar.records.len());
    let widget = List::new(items)
        .block(theme.panel(Span::styled(title, theme.bold(color))))
        .highlight_symbol(if focused { "▸ " } else { "" })
        .highlight_style(if focused {
            Style::default().add_modifier(Modifier::REVERSED)
        } else {
            Style::default()
        });
    frame.render_stateful_widget(
        widget,
        list,
        &mut ListState::default().with_selected(Some(sidebar.selected)),
    );
    if details.height == 0 {
        return;
    }
    if let Some(record) = sidebar.selected() {
        let title = if Some(record.notebook.path()) == active {
            " Caderno ativo "
        } else {
            " Caderno em foco "
        };
        let block = theme.panel(Span::styled(title, theme.bold(color)));
        let inner = block.inner(details);
        let content = Paragraph::new(notebook_info(record, theme)).wrap(Wrap { trim: true });
        sidebar.detail_height = inner.height;
        if inner.width > 0 {
            let limit = content
                .line_count(inner.width)
                .saturating_sub(usize::from(inner.height));
            sidebar.scroll = sidebar.scroll.min(u16::try_from(limit).unwrap_or(u16::MAX));
        }
        frame.render_widget(content.block(block).scroll((sidebar.scroll, 0)), details);
    }
}

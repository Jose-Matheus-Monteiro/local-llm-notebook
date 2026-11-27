use super::theme::Theme;
use crate::platform::appearance::Language;
use crate::store::{Catalog, SearchScope};
use crate::terminal::one_line;
use anyhow::Result;
use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};

pub(super) struct ScopeScreen {
    options: Vec<(SearchScope, String)>,
    selected: usize,
    saved: SearchScope,
    pub(super) error: Option<String>,
}

impl ScopeScreen {
    pub(super) fn new(catalog: &Catalog, language: Language) -> Result<Self> {
        let saved = catalog.search_scope()?;
        let mut options = vec![(
            SearchScope::All,
            language
                .text("Todos os cadernos", "All notebooks")
                .to_owned(),
        )];
        options.extend(
            catalog
                .list()?
                .into_iter()
                .map(|record| (SearchScope::Notebook(record.id().to_owned()), record.name)),
        );
        let selected = options
            .iter()
            .position(|(scope, _)| scope == &saved)
            .unwrap_or_default();
        Ok(Self {
            options,
            selected,
            saved,
            error: None,
        })
    }

    pub(super) fn selected(&self) -> &SearchScope {
        &self.options[self.selected].0
    }

    pub(super) fn navigate(&mut self, code: KeyCode) {
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(self.options.len() - 1)
            }
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = self.options.len() - 1,
            _ => (),
        }
    }

    pub(super) fn draw(&self, frame: &mut Frame, area: Rect, theme: &Theme) {
        let [header, hint, list, status, shortcuts] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Length(if area.width >= 96 { 1 } else { 3 }),
            Constraint::Min(0),
            Constraint::Length(2),
            Constraint::Length(1),
        ])
        .areas(area);
        let muted = Style::default().fg(theme.muted);
        frame.render_widget(
            Paragraph::new(vec![
                Line::styled(
                    theme.tr("  ESCOPO DA BUSCA", "  SEARCH SCOPE"),
                    theme.bold(theme.mint),
                ),
                Line::styled(
                    theme.tr(
                        "  Biblioteca, comando search e MCP",
                        "  Library, search command and MCP",
                    ),
                    muted,
                ),
            ])
            .style(Style::default().bg(theme.panel)),
            header,
        );
        frame.render_widget(
            Paragraph::new(theme.tr(
                "Escolha onde buscar. As importações continuam no caderno ativo.",
                "Choose where to search. Imports go into the active notebook.",
            ))
            .style(muted)
            .wrap(Wrap { trim: true }),
            hint,
        );

        let entries = self.options.iter().map(|(scope, name)| {
            let saved = if *scope == self.saved {
                theme.tr(" · salvo", " · saved")
            } else {
                ""
            };
            ListItem::new(Line::from(vec![
                Span::raw(one_line(name)),
                Span::styled(saved, theme.bold(theme.mint)),
            ]))
        });
        let widget = List::new(entries)
            .block(theme.panel(theme.tr(" Escopo ", " Scope ")))
            .highlight_symbol("▸ ")
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
        frame.render_stateful_widget(
            widget,
            list,
            &mut ListState::default().with_selected(Some(self.selected)),
        );
        if let Some(message) = &self.error {
            frame.render_widget(
                Paragraph::new(one_line(message))
                    .style(theme.bold(theme.warning))
                    .wrap(Wrap { trim: true }),
                status,
            );
        } else if !self.options.iter().any(|(scope, _)| scope == &self.saved) {
            frame.render_widget(
                Paragraph::new(theme.tr(
                    "O caderno salvo foi excluído. Escolha um novo escopo.",
                    "The saved notebook was deleted. Choose a new search scope.",
                ))
                .style(theme.bold(theme.warning))
                .wrap(Wrap { trim: true }),
                status,
            );
        }
        frame.render_widget(
            Line::styled(
                theme.tr(
                    "↑↓ escolher   Enter salvar   Esc voltar",
                    "↑↓ select   Enter save   Esc back",
                ),
                muted,
            ),
            shortcuts,
        );
    }
}

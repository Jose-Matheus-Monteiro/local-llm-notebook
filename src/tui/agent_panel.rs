use super::theme::Theme;
use crate::agents::{self, ConnectedAgent};
use crate::terminal::one_line;
use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};

#[derive(Default)]
pub(super) struct AgentPanel {
    agents: Vec<ConnectedAgent>,
    error: Option<String>,
    list: ListState,
    page_size: usize,
}

impl AgentPanel {
    pub(super) fn refresh(&mut self) {
        match agents::connected() {
            Ok(agents) => {
                let previous = self.list.selected().unwrap_or_default();
                let selected = self
                    .agents
                    .get(previous)
                    .and_then(|old| agents.iter().position(|agent| agent.pid == old.pid))
                    .unwrap_or_else(|| previous.min(agents.len().saturating_sub(1)));
                self.list.select((!agents.is_empty()).then_some(selected));
                self.agents = agents;
                self.error = None;
            }
            Err(error) => {
                self.agents.clear();
                self.list.select(None);
                self.error = Some(one_line(&error.to_string()));
            }
        }
    }

    pub(super) fn navigate(&mut self, code: KeyCode) -> bool {
        let current = self.list.selected().unwrap_or_default();
        let last = self.agents.len().saturating_sub(1);
        let selected = match code {
            KeyCode::Up | KeyCode::Char('k') => current.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => (current + 1).min(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::PageUp => current.saturating_sub(self.page_size.max(1)),
            KeyCode::PageDown => current.saturating_add(self.page_size.max(1)).min(last),
            _ => return false,
        };
        self.list
            .select((!self.agents.is_empty()).then_some(selected));
        true
    }

    pub(super) fn draw(&mut self, frame: &mut Frame, area: Rect, theme: &Theme, focused: bool) {
        if area.is_empty() {
            return;
        }
        let focus = if focused { "* " } else { "" };
        let color = if focused { theme.purple } else { theme.mint };
        let title = localized!(
            theme.language,
            " {focus}Agentes MCP · {} ",
            " {focus}MCP agents · {} ",
            self.agents.len()
        );
        let panel = theme.panel(Span::styled(title, theme.bold(color)));
        if self.agents.is_empty() {
            let message = self
                .error
                .as_deref()
                .unwrap_or(theme.tr("Nenhuma sessão MCP ativa.", "No active MCP sessions."));
            frame.render_widget(
                Paragraph::new(message)
                    .block(panel)
                    .wrap(Wrap { trim: true }),
                area,
            );
            return;
        }

        let height = panel.inner(area).height;
        let compact = height < 3;
        self.page_size = usize::from(if compact { height } else { height / 3 });
        let muted = Style::default().fg(theme.muted);
        let rows = self.agents.iter().map(|agent| {
            let name = one_line(&agent.name);
            let version = one_line(&agent.version);
            let version = if version.is_empty() { "—" } else { &version };
            if compact {
                ListItem::new(Line::from(vec![
                    Span::styled(name, theme.bold(theme.purple)),
                    Span::styled(format!(" · {version} · stdio · PID {}", agent.pid), muted),
                ]))
            } else {
                ListItem::new(vec![
                    Line::styled(name, theme.bold(theme.purple)),
                    Line::styled(
                        localized!(theme.language, "Versão · {version}", "Version · {version}"),
                        muted,
                    ),
                    Line::styled(format!("stdio · PID {}", agent.pid), muted),
                ])
            }
        });
        let highlight = if focused {
            Style::default().add_modifier(Modifier::REVERSED)
        } else {
            Style::default()
        };
        let list = List::new(rows)
            .block(panel)
            .highlight_symbol(if focused { "▸ " } else { "" })
            .highlight_style(highlight);
        frame.render_stateful_widget(list, area, &mut self.list);
    }
}

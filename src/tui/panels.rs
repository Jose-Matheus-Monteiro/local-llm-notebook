use super::state::{App, View};
use super::theme::Theme;
use crate::terminal::{file_label, one_line, readable};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
};

pub(super) fn draw_body(
    frame: &mut Frame,
    app: &mut App,
    theme: &Theme,
    index: Rect,
    details: Rect,
) {
    let items: Vec<ListItem> = match app.view {
        View::Library => app
            .documents
            .iter()
            .map(|doc| {
                ListItem::new(Line::from(vec![
                    Span::raw(file_label(&doc.path)),
                    Span::styled(
                        format!("  ·  {}", doc.chunks),
                        Style::default().fg(theme.muted),
                    ),
                ]))
            })
            .collect(),
        View::Search => app
            .results
            .iter()
            .map(|doc| {
                ListItem::new(Line::from(vec![
                    Span::raw(file_label(&doc.path)),
                    Span::styled(
                        format!("  ·  {}", doc.location()),
                        Style::default().fg(theme.muted),
                    ),
                ]))
            })
            .collect(),
        View::Agents => app
            .agents
            .iter()
            .map(|agent| ListItem::new(one_line(&agent.name)))
            .collect(),
    };
    let list_title = match app.view {
        View::Library => " Documentos ",
        View::Search => " Resultados ",
        View::Agents => " Conectados ",
    };
    let block = theme.panel(Span::styled(list_title, theme.bold(theme.mint)));
    if items.is_empty() {
        let message = match app.view {
            View::Library => "Pressione i para indexar um arquivo ou pasta.",
            View::Search if app.query.is_empty() => "Pressione / para buscar.",
            View::Search => "Nenhum trecho encontrado.",
            View::Agents => app
                .agent_error
                .as_deref()
                .unwrap_or("Nenhuma sessão MCP ativa."),
        };
        frame.render_widget(
            Paragraph::new(message)
                .block(block)
                .wrap(Wrap { trim: true }),
            index,
        );
    } else {
        let mut state = ListState::default().with_selected(Some(app.selected));
        let list = List::new(items)
            .block(block)
            .highlight_symbol("▸ ")
            .highlight_style(
                theme
                    .bold(theme.mint)
                    .bg(theme.panel)
                    .add_modifier(Modifier::REVERSED),
            );
        frame.render_stateful_widget(list, index, &mut state);
    }

    let (title, path, content) = match app.view {
        View::Library => app
            .documents
            .get(app.selected)
            .map(|doc| {
                (
                    " Arquivo ",
                    one_line(&doc.path),
                    format!("{} trecho(s) indexado(s)", doc.chunks),
                )
            })
            .unwrap_or((" Arquivo ", String::new(), String::new())),
        View::Search => app
            .results
            .get(app.selected)
            .map(|doc| {
                (
                    " Trecho ",
                    format!("{} · {}", one_line(&doc.path), doc.location()),
                    readable(&doc.text),
                )
            })
            .unwrap_or((" Trecho ", String::new(), String::new())),
        View::Agents => app
            .agents
            .get(app.selected)
            .map(|agent| {
                (
                    " Sessão MCP ",
                    one_line(&agent.name),
                    format!(
                        "Versão do cliente: {}\nTransporte: stdio\nPID do servidor: {}",
                        one_line(&agent.version),
                        agent.pid
                    ),
                )
            })
            .unwrap_or((
                " Sessão MCP ",
                String::new(),
                "Abra um cliente configurado para iniciar o servidor MCP.".into(),
            )),
    };
    let block = theme.panel(Span::styled(title, theme.bold(theme.purple)));
    let inner = block.inner(details);
    let mut preview = vec![
        Line::from(Span::styled(path, theme.bold(theme.purple))),
        Line::default(),
    ];
    preview.extend(content.lines().map(Line::from));
    app.preview_height = inner.height;
    let preview = Paragraph::new(preview).wrap(Wrap { trim: false });
    let lines = preview.line_count(inner.width);
    let last_page = lines.saturating_sub(usize::from(app.preview_height));
    app.scroll = app.scroll.min(u16::try_from(last_page).unwrap_or(u16::MAX));
    frame.render_widget(preview.block(block).scroll((app.scroll, 0)), details);
}

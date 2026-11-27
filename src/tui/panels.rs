use super::state::{App, LibraryFocus, View};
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
                        match &doc.notebook {
                            Some(notebook) => {
                                format!(
                                    "  ·  {} · {}",
                                    one_line(notebook),
                                    doc.location_in(theme.language)
                                )
                            }
                            None => format!("  ·  {}", doc.location_in(theme.language)),
                        },
                        Style::default().fg(theme.muted),
                    ),
                ]))
            })
            .collect(),
    };
    let navigates_list = app.view == View::Search || app.library_focus == LibraryFocus::Documents;
    let list_title = match app.view {
        View::Library if navigates_list => theme.tr(" * Documentos ", " * Documents "),
        View::Library => theme.tr(" Documentos ", " Documents "),
        View::Search => theme.tr(" * Resultados ", " * Results "),
    };
    let color = if navigates_list {
        theme.purple
    } else {
        theme.mint
    };
    let block = theme.panel(Span::styled(list_title, theme.bold(color)));
    if items.is_empty() {
        let message = match app.view {
            View::Library => theme.tr(
                "Pressione i para indexar um arquivo ou pasta.",
                "Press i to index a file or folder.",
            ),
            View::Search if app.query.is_empty() => {
                theme.tr("Pressione / para buscar.", "Press / to search.")
            }
            View::Search => theme.tr("Nenhum trecho encontrado.", "No results found."),
        };
        frame.render_widget(
            Paragraph::new(message)
                .block(block)
                .wrap(Wrap { trim: true }),
            index,
        );
    } else {
        let mut state = ListState::default().with_selected(Some(app.selected));
        let (indicator, highlight) = if !navigates_list {
            ("  ", Style::default().fg(theme.muted))
        } else {
            (
                "▸ ",
                theme
                    .bold(theme.mint)
                    .bg(theme.panel)
                    .add_modifier(Modifier::REVERSED),
            )
        };
        let list = List::new(items)
            .block(block)
            .highlight_symbol(indicator)
            .highlight_style(highlight);
        frame.render_stateful_widget(list, index, &mut state);
    }

    let (title, path, content) = match app.view {
        View::Library => app
            .documents
            .get(app.selected)
            .map(|doc| {
                (
                    theme.tr(" Arquivo ", " File "),
                    one_line(&doc.path),
                    localized!(
                        theme.language,
                        "{} trecho(s) indexado(s)",
                        "{} indexed excerpt(s)",
                        doc.chunks
                    ),
                )
            })
            .unwrap_or((
                theme.tr(" Arquivo ", " File "),
                String::new(),
                String::new(),
            )),
        View::Search => app
            .results
            .get(app.selected)
            .map(|doc| {
                (
                    theme.tr(" Trecho ", " Excerpt "),
                    match &doc.notebook {
                        Some(notebook) => format!(
                            "{} · {} · {}",
                            one_line(notebook),
                            one_line(&doc.path),
                            doc.location_in(theme.language)
                        ),
                        None => format!(
                            "{} · {}",
                            one_line(&doc.path),
                            doc.location_in(theme.language)
                        ),
                    },
                    readable(&doc.text),
                )
            })
            .unwrap_or((
                theme.tr(" Trecho ", " Excerpt "),
                String::new(),
                String::new(),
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

use super::state::{App, LibraryFocus, View};
use super::theme::Theme;
use crate::terminal::{file_label, one_line, readable};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
};

pub(super) fn draw_registered_folders(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    theme: &Theme,
) -> Rect {
    let focused = app.library_focus == LibraryFocus::Folders;
    if area.height < if focused { 3 } else { 6 } {
        return area;
    }
    let available = area.height.saturating_sub(if focused { 2 } else { 5 });
    let limit = usize::from((area.height / 3).clamp(2, 6).min(available));
    let height = app.folders.len().max(1).min(limit) as u16 + 2;
    let [panel, documents] =
        Layout::vertical([Constraint::Length(height), Constraint::Min(0)]).areas(area);
    let marker = if focused { "* " } else { "" };
    let title = localized!(
        theme.language,
        " {marker}Pastas cadastradas · {} ",
        " {marker}Registered folders · {} ",
        app.folders.len()
    );
    let color = if focused { theme.purple } else { theme.mint };
    let block = theme.panel(Span::styled(title, theme.bold(color)));
    let muted = Style::default().fg(theme.muted);
    if app.folders.is_empty() {
        let empty = theme.tr("Nenhuma pasta cadastrada.", "No registered folders.");
        frame.render_widget(
            Paragraph::new(Line::styled(empty, muted)).block(block),
            panel,
        );
        return documents;
    }
    let rows = app.folders.iter().map(|folder| {
        let date = folder
            .last_sync
            .as_deref()
            .unwrap_or(theme.tr("Sem sincronização", "Not synced"));
        ListItem::new(Line::from(vec![
            Span::styled(format!("{date} · "), muted),
            Span::raw(one_line(&folder.path)),
        ]))
    });
    let mut state = ListState::default().with_selected(Some(app.selected_folder));
    let list = List::new(rows)
        .block(block)
        .highlight_symbol(if focused { "▸ " } else { "  " })
        .highlight_style(if focused {
            theme
                .bold(theme.mint)
                .bg(theme.panel)
                .add_modifier(Modifier::REVERSED)
        } else {
            Style::default()
        });
    frame.render_stateful_widget(list, panel, &mut state);
    documents
}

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

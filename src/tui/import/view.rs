use super::ImportScreen;
use super::details;
use crate::model::{ImportOutcome, ImportProgress};
use crate::terminal::{file_label, one_line};
use crate::tui::theme::Theme;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::prelude::Frame;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Gauge, List, ListItem, ListState, Paragraph, Wrap};

pub(in crate::tui) fn draw(
    frame: &mut Frame,
    area: Rect,
    import: &mut ImportScreen,
    theme: &Theme,
) {
    let [header, progress, totals, body, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(3),
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    let muted = Style::default().fg(theme.muted);
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled("  IMPORTAÇÃO", theme.bold(theme.mint)),
            Line::styled(
                format!("  Origem · {}", one_line(&import.source.to_string_lossy())),
                muted,
            ),
        ])
        .style(Style::default().bg(theme.panel)),
        header,
    );

    let [phase, gauge, current] = Layout::vertical([Constraint::Length(1); 3]).areas(progress);
    let elapsed = import
        .ended_after
        .unwrap_or_else(|| import.started.elapsed());
    let seconds = elapsed.as_secs();
    let (mut progress_label, processed, total, filename) = match &import.progress {
        ImportProgress::Discovering => ("Procurando arquivos compatíveis", 0, 0, None),
        ImportProgress::Indexing {
            path,
            completed,
            total,
        } => ("Indexando arquivos", *completed, *total, Some(path)),
        ImportProgress::Cleaning { total } => ("Sincronizando pasta", *total, *total, None),
    };
    let processed = if import.is_running() || import.interrupted {
        processed
    } else {
        progress_label = if import.report.failed == 0 {
            "Indexação concluída"
        } else {
            "Concluída com falhas"
        };
        total
    };
    if import.interrupted {
        progress_label = "Indexação interrompida";
    }
    let accent = if import.interrupted || import.report.failed != 0 {
        theme.warning
    } else {
        theme.mint
    };
    frame.render_widget(
        Line::from(vec![
            Span::styled(format!("  {progress_label}"), theme.bold(accent)),
            Span::styled(format!("  {:02}:{:02}", seconds / 60, seconds % 60), muted),
        ]),
        phase,
    );
    let (ratio, label) = if total == 0 {
        let label = if import.is_running() {
            ""
        } else {
            "Nenhum arquivo processado"
        };
        (0.0, label.to_owned())
    } else {
        (
            processed as f64 / total as f64,
            format!("{processed}/{total} processados"),
        )
    };
    frame.render_widget(
        Gauge::default()
            .gauge_style(Style::default().fg(accent).bg(theme.panel))
            .label(label)
            .ratio(ratio)
            .use_unicode(true),
        gauge,
    );
    if let Some(path) = filename.filter(|_| import.is_running()) {
        frame.render_widget(
            Line::styled(
                format!("  Atual · {}", file_label(&path.to_string_lossy())),
                muted,
            ),
            current,
        );
    }

    let report = &import.report;
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(
                format!("  Indexados {} · Trechos {}", report.indexed, report.chunks),
                theme.bold(theme.text),
            ),
            Line::styled(
                format!("  Falhas {} · Removidos {}", report.failed, report.removed),
                muted,
            ),
        ]),
        totals,
    );

    let [list, details] = if area.width >= 76 {
        Layout::horizontal([Constraint::Percentage(44), Constraint::Percentage(56)]).areas(body)
    } else {
        Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(body)
    };
    draw_files(frame, list, details, import, theme);
    let keys = if area.width >= 72 {
        "  Esc Voltar   ↑↓ Arquivos   PgUp/PgDn Detalhes"
    } else {
        " Esc Voltar   ↑↓ Arquivos"
    };
    frame.render_widget(Line::styled(keys, muted), footer);
}

fn draw_files(
    frame: &mut Frame,
    list: Rect,
    details: Rect,
    import: &mut ImportScreen,
    theme: &Theme,
) {
    let entries = &import.report.entries;
    let list_title = if entries.is_empty() {
        " Arquivos ".to_owned()
    } else {
        format!(" Arquivos · {}/{} ", import.selected + 1, entries.len())
    };
    let list_block = theme.panel(Span::styled(list_title, theme.bold(theme.mint)));
    let details_block = theme.panel(Span::styled(" Detalhes ", theme.bold(theme.purple)));
    if entries.is_empty() {
        let message = if import.is_running() {
            "Aguardando o primeiro resultado."
        } else {
            "Nenhum item para exibir."
        };
        frame.render_widget(
            Paragraph::new(message)
                .block(list_block)
                .wrap(Wrap { trim: true }),
            list,
        );
        frame.render_widget(details_block, details);
        return;
    }

    let capacity = usize::from(list_block.inner(list).height);
    let offset = import.selected.saturating_sub(capacity.saturating_sub(1));
    let items = entries.iter().skip(offset).take(capacity).map(|entry| {
        let (label, accent) = match entry.outcome {
            ImportOutcome::Indexed(_) => ("✓", theme.mint),
            ImportOutcome::Removed => ("−", theme.purple),
            ImportOutcome::Failed(_) => ("×", theme.warning),
        };
        ListItem::new(Line::from(vec![
            Span::styled(format!("{label} "), theme.bold(accent)),
            Span::raw(file_label(&entry.path)),
        ]))
    });
    let mut state = ListState::default().with_selected(Some(import.selected - offset));
    let list_widget = List::new(items)
        .block(list_block)
        .highlight_symbol("▸ ")
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    frame.render_stateful_widget(list_widget, list, &mut state);

    let entry = &entries[import.selected];
    let inner = details_block.inner(details);
    import.detail_height = inner.height.max(1);
    let mut lines = vec![
        Line::styled(one_line(&entry.path), theme.bold(theme.purple)),
        Line::default(),
    ];
    lines.extend(
        details::describe(&entry.outcome)
            .into_iter()
            .map(Line::from),
    );
    let preview = Paragraph::new(lines).wrap(Wrap { trim: false });
    if inner.width > 0 && inner.height > 0 {
        let last_page = preview
            .line_count(inner.width)
            .saturating_sub(usize::from(inner.height));
        import.detail_scroll = import
            .detail_scroll
            .min(u16::try_from(last_page).unwrap_or(u16::MAX));
    }
    frame.render_widget(
        preview
            .block(details_block)
            .scroll((import.detail_scroll, 0)),
        details,
    );
}

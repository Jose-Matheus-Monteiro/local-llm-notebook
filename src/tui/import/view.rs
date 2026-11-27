use super::ImportScreen;
use super::details;
use crate::model::{FileStage, ImportOutcome, ImportProgress};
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
    let gap = u16::from(area.height >= 21);
    let [header, _, progress, _, totals, _, body, _, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(gap),
        Constraint::Length(4),
        Constraint::Length(gap),
        Constraint::Length(2),
        Constraint::Length(gap),
        Constraint::Min(0),
        Constraint::Length(gap),
        Constraint::Length(1),
    ])
    .areas(area);
    let muted = Style::default().fg(theme.muted);
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(theme.tr("  IMPORTAÇÃO", "  IMPORT"), theme.bold(theme.mint)),
            Line::styled(
                localized!(
                    theme.language,
                    "  Origem · {}",
                    "  Source · {}",
                    one_line(&import.source)
                ),
                muted,
            ),
        ])
        .style(Style::default().bg(theme.panel)),
        header,
    );

    let [current, _, phase, gauge] = Layout::vertical([Constraint::Length(1); 4]).areas(progress);
    let elapsed = import
        .ended_after
        .unwrap_or_else(|| import.started.elapsed());
    let seconds = elapsed.as_secs();
    let (mut progress_label, processed, total, filename) = match &import.progress {
        ImportProgress::Discovering => (
            theme
                .tr("Procurando arquivos compatíveis", "Finding supported files")
                .to_owned(),
            0,
            0,
            None,
        ),
        ImportProgress::Indexing {
            path,
            stage,
            completed,
            total,
        } => (stage.label(theme.language), *completed, *total, Some(path)),
        ImportProgress::Cleaning { total } => (
            theme.tr("Sincronizando pasta", "Syncing folder").to_owned(),
            *total,
            *total,
            None,
        ),
        ImportProgress::Embedding { total } => (
            theme
                .tr("Gerando vetores locais", "Generating local embeddings")
                .to_owned(),
            *total,
            *total,
            None,
        ),
        ImportProgress::Saving { total } => (
            theme.tr("Salvando importação", "Saving import").to_owned(),
            *total,
            *total,
            None,
        ),
    };
    let discarded = import.cancelled || import.interrupted || import.error.is_some();
    let processed = if import.is_running() || discarded {
        processed
    } else {
        progress_label = if import.report.failed == 0 {
            theme.tr("Indexação concluída", "Indexing complete")
        } else {
            theme.tr("Concluída com falhas", "Completed with errors")
        }
        .to_owned();
        total
    };
    if import.interrupted {
        progress_label = theme
            .tr("Indexação interrompida", "Indexing interrupted")
            .to_owned();
    }
    if import.error.is_some() {
        progress_label = theme.tr("Falha na importação", "Import failed").to_owned();
    }
    if import.is_cancelling() {
        progress_label = theme
            .tr("Cancelando indexação…", "Cancelling indexing…")
            .to_owned();
    } else if import.cancelled {
        progress_label = theme
            .tr("Indexação cancelada", "Indexing cancelled")
            .to_owned();
    }
    let accent = if discarded || import.is_cancelling() || import.report.failed != 0 {
        theme.warning
    } else {
        theme.mint
    };
    let elapsed_label = format!("{:02}:{:02}", seconds / 60, seconds % 60);
    let ocr_position = if import.is_running() && !import.is_cancelling() {
        match import.progress {
            ImportProgress::Indexing {
                stage: FileStage::PdfOcr { page, total },
                ..
            } => Some((page as u64, total as u64)),
            ImportProgress::Indexing {
                stage: FileStage::VideoOcr { frame, total },
                ..
            } => Some((frame, total)),
            _ => None,
        }
    } else {
        None
    };
    if let Some((current, total)) = ocr_position {
        frame.render_widget(
            Gauge::default()
                .gauge_style(Style::default().fg(theme.purple).bg(theme.panel))
                .label(format!("{progress_label}  ·  {elapsed_label}"))
                .ratio(current.saturating_sub(1) as f64 / total.max(1) as f64)
                .use_unicode(true),
            phase,
        );
    } else {
        frame.render_widget(
            Line::from(vec![
                Span::styled(format!("  {progress_label}"), theme.bold(accent)),
                Span::styled(format!("  {elapsed_label}"), muted),
            ]),
            phase,
        );
    }
    let (ratio, label) = if total == 0 {
        let label = if import.is_running() {
            ""
        } else {
            theme.tr("Nenhum arquivo processado", "No files processed")
        };
        (0.0, label.to_owned())
    } else {
        (
            processed as f64 / total as f64,
            localized!(
                theme.language,
                "{processed}/{total} processados",
                "{processed}/{total} processed"
            ),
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
    if discarded {
        let message = if let Some(error) = &import.error {
            one_line(error)
        } else {
            theme
                .tr(
                    "Alterações descartadas. Importe novamente para aplicá-las.",
                    "Changes discarded. Import again to apply them.",
                )
                .to_owned()
        };
        frame.render_widget(Line::styled(format!("  {message}"), muted), current);
    } else if let Some(path) = filename.filter(|_| import.is_running()) {
        frame.render_widget(
            Line::styled(
                localized!(
                    theme.language,
                    "  Atual · {}",
                    "  Current · {}",
                    file_label(&path.label())
                ),
                muted,
            ),
            current,
        );
    }

    let report = &import.report;
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(
                localized!(
                    theme.language,
                    "  Indexados {} · Trechos {}",
                    "  Indexed {} · Excerpts {}",
                    report.indexed,
                    report.chunks
                ),
                theme.bold(theme.text),
            ),
            Line::styled(
                localized!(
                    theme.language,
                    "  Falhas {} · Removidos {} · Sem mudanças {}",
                    "  Errors {} · Removed {} · Unchanged {}",
                    report.failed,
                    report.removed,
                    report.unchanged
                ),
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
    let keys = if import.is_running() && matches!(import.progress, ImportProgress::Saving { .. }) {
        theme.tr("  Esc Ocultar", "  Esc Hide")
    } else if import.is_running() && area.width >= 72 {
        theme.tr(
            "  x / Ctrl+C Cancelar   Esc Ocultar   ↑↓ Arquivos   PgUp/PgDn Detalhes",
            "  x / Ctrl+C Cancel   Esc Hide   ↑↓ Files   PgUp/PgDn Details",
        )
    } else if import.is_running() {
        theme.tr(" x Cancelar   Esc Ocultar", " x Cancel   Esc Hide")
    } else if area.width >= 72 {
        theme.tr(
            "  Esc Voltar   ↑↓ Arquivos   PgUp/PgDn Detalhes",
            "  Esc Back   ↑↓ Files   PgUp/PgDn Details",
        )
    } else {
        theme.tr(" Esc Voltar   ↑↓ Arquivos", " Esc Back   ↑↓ Files")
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
        theme.tr(" Arquivos ", " Files ").to_owned()
    } else {
        localized!(
            theme.language,
            " Arquivos · {}/{} ",
            " Files · {}/{} ",
            import.selected + 1,
            entries.len()
        )
    };
    let list_block = theme.panel(Span::styled(list_title, theme.bold(theme.mint)));
    let details_block = theme.panel(Span::styled(
        theme.tr(" Detalhes ", " Details "),
        theme.bold(theme.purple),
    ));
    if entries.is_empty() {
        let message = if import.is_running() {
            theme.tr(
                "Aguardando o primeiro resultado.",
                "Waiting for the first result.",
            )
        } else {
            theme.tr("Nenhum item para exibir.", "Nothing to show.")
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
            ImportOutcome::Unchanged => ("=", theme.muted),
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
        details::describe(&entry.outcome, theme.language)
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

use super::{FIELDS, Field, SettingsScreen};
use crate::settings::IndexSettings;
use crate::terminal::one_line;
use crate::tui::theme::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};

pub(in crate::tui) fn draw(
    frame: &mut Frame,
    area: Rect,
    screen: &mut SettingsScreen,
    theme: &Theme,
    has_documents: bool,
) {
    if area.width < 32 || area.height < 16 {
        frame.render_widget(
            Paragraph::new("Amplie o terminal · Esc voltar").wrap(Wrap { trim: true }),
            area,
        );
        return;
    }

    let [header, alert, body, status, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(if area.width >= 68 { 2 } else { 3 }),
        Constraint::Min(3),
        Constraint::Length(2),
        Constraint::Length(if area.width >= 80 { 1 } else { 2 }),
    ])
    .areas(area);
    let muted = Style::default().fg(theme.muted);
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled("  CONFIGURAÇÕES", theme.bold(theme.mint)),
            Line::styled("  Indexação deste caderno", muted),
        ])
        .style(Style::default().bg(theme.panel)),
        header,
    );
    let (warning, color) = if has_documents {
        (
            "O caderno já tem arquivos indexados. Reindexe os arquivos afetados depois de salvar.",
            theme.warning,
        )
    } else {
        (
            "Os ajustes salvos valem para as próximas importações.",
            theme.muted,
        )
    };
    frame.render_widget(
        Paragraph::new(warning)
            .style(theme.bold(color))
            .wrap(Wrap { trim: true }),
        alert,
    );

    let [list, details] = if area.width >= 66 {
        Layout::horizontal([Constraint::Percentage(43), Constraint::Percentage(57)]).areas(body)
    } else {
        Layout::vertical([
            Constraint::Length(body.height.div_ceil(3).clamp(3, 10)),
            Constraint::Min(0),
        ])
        .areas(body)
    };
    draw_fields(frame, list, screen, theme);
    draw_details(frame, details, screen, theme);

    let editing = screen.editing.is_some();
    let dirty = screen.draft != screen.saved;
    let status_text = if !screen.message.is_empty() {
        one_line(&screen.message)
    } else if dirty {
        "Alterações pendentes".to_owned()
    } else {
        String::new()
    };
    frame.render_widget(
        Paragraph::new(status_text)
            .style(Style::default().fg(if screen.has_error {
                theme.warning
            } else {
                theme.muted
            }))
            .wrap(Wrap { trim: true }),
        status,
    );
    let keys = if editing {
        "Enter aplicar   Ctrl+U limpar   Esc cancelar"
    } else if dirty {
        "Esc descartar   ↑↓ navegar   Enter editar   s salvar   PgUp/PgDn ler"
    } else {
        "Esc voltar   ↑↓ navegar   Enter editar   s salvar   PgUp/PgDn ler"
    };
    frame.render_widget(
        Paragraph::new(keys).style(muted).wrap(Wrap { trim: true }),
        footer,
    );
}

fn draw_fields(frame: &mut Frame, area: Rect, screen: &SettingsScreen, theme: &Theme) {
    let items = FIELDS.iter().map(|field| {
        let overridden = field.environment().is_some();
        let value = field.display(if overridden {
            &screen.environment
        } else {
            &screen.draft
        });
        // Long model paths are shown in the details pane.
        let value = match field {
            Field::WhisperModel if value != "Automático" => crate::terminal::file_label(&value),
            _ => one_line(&value),
        };
        let value = if overridden {
            format!("{value} · ambiente")
        } else {
            value
        };
        ListItem::new(Line::from(vec![
            Span::raw(field.label()),
            Span::styled(format!("  {value}"), Style::default().fg(theme.muted)),
        ]))
    });
    let list = List::new(items)
        .block(theme.panel(Span::styled(" Ajustes ", theme.bold(theme.mint))))
        .highlight_symbol("▸ ")
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    frame.render_stateful_widget(
        list,
        area,
        &mut ListState::default().with_selected(Some(screen.selected)),
    );
}

fn draw_details(frame: &mut Frame, area: Rect, screen: &mut SettingsScreen, theme: &Theme) {
    let field = FIELDS[screen.selected];
    let env = field.environment();
    let block = theme.panel(Span::styled(
        format!(" {} ", field.label()),
        theme.bold(theme.purple),
    ));
    let inner = block.inner(area);
    let current = if env.is_some() {
        &screen.environment
    } else {
        &screen.draft
    };
    let mut lines = Vec::new();
    if let Some(input) = &screen.editing {
        let display = one_line(input);
        let keep = display
            .chars()
            .count()
            .saturating_sub(usize::from(inner.width.saturating_sub(3)));
        let visible: String = display.chars().skip(keep).collect();
        lines.push(Line::styled(
            format!("› {visible}▏"),
            theme.bold(theme.mint),
        ));
    } else {
        let value = field.display(current);
        let value = if matches!(field, Field::WhisperModel) {
            crate::terminal::file_label(&value)
        } else {
            one_line(&value)
        };
        lines.push(Line::styled(
            format!("Valor · {value}"),
            theme.bold(theme.mint),
        ));
        if let Some(env) = env {
            lines.push(Line::styled(
                format!("Definido por {env}"),
                theme.bold(theme.warning),
            ));
        }
    }
    lines.push(Line::from(field.description()));
    lines.push(Line::default());
    lines.push(Line::from(format!(
        "Padrão · {}",
        field.display(&IndexSettings::default())
    )));
    if matches!(field, Field::WhisperModel)
        && screen.editing.is_none()
        && let Ok(path) = current.resolved_whisper_model()
    {
        let availability = if path.is_file() {
            ""
        } else {
            " · arquivo ausente"
        };
        lines.push(Line::from(format!(
            "Modelo · {}{availability}",
            one_line(&path.to_string_lossy())
        )));
    }
    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: true });
    screen.detail_height = inner.height.max(1);
    if inner.width > 0 {
        let last = paragraph
            .line_count(inner.width)
            .saturating_sub(usize::from(inner.height));
        screen.detail_scroll = screen
            .detail_scroll
            .min(u16::try_from(last).unwrap_or(u16::MAX));
    }
    frame.render_widget(
        paragraph.block(block).scroll((screen.detail_scroll, 0)),
        area,
    );
}

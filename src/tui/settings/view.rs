use super::{FIELDS, Field, SettingsScreen};
use crate::settings::IndexSettings;
use crate::terminal::one_line;
use crate::tui::theme::Theme;
use crate::tui::view::draw_shortcuts;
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
    if area.width < 32 || area.height < 12 {
        frame.render_widget(
            Paragraph::new("Amplie o terminal · Esc voltar").wrap(Wrap { trim: true }),
            area,
        );
        return;
    }

    let [alert, body, status, footer] = Layout::vertical([
        Constraint::Length(if area.width >= 68 { 2 } else { 3 }),
        Constraint::Min(3),
        Constraint::Length(2),
        Constraint::Length(if area.width >= 80 { 1 } else { 2 }),
    ])
    .areas(area);
    let muted = Style::default().fg(theme.muted);
    let (warning, color) = if screen.theme_selected() {
        (
            "A aparência é compartilhada por todos os cadernos.",
            theme.muted,
        )
    } else if screen.field().is_none() {
        ("Mudar o escopo da busca dispensa reindexação.", theme.muted)
    } else if has_documents {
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
    draw_shortcuts(frame, footer, keys, muted);
}

fn draw_fields(frame: &mut Frame, area: Rect, screen: &SettingsScreen, theme: &Theme) {
    let scope = screen.scope_label.as_ref().map(|label| {
        ListItem::new(Line::from(vec![
            Span::raw("Escopo da busca"),
            Span::styled(
                format!("  {}", one_line(label)),
                Style::default().fg(theme.muted),
            ),
        ]))
    });
    let appearance = ListItem::new(Line::from(vec![
        Span::raw("Tema"),
        Span::styled(
            format!("  {}", screen.color_theme.label()),
            Style::default().fg(theme.muted),
        ),
    ]));
    let fields = FIELDS.iter().map(|field| {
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
    let list = List::new(scope.into_iter().chain([appearance]).chain(fields))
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
    if screen.theme_selected() {
        let block = theme.panel(Span::styled(" Tema ", theme.bold(theme.purple)));
        let lines = vec![
            Line::styled(
                format!("Valor · {}", screen.color_theme.label()),
                theme.bold(theme.mint),
            ),
            Line::from(
                "Pressione Enter para alternar entre Claro e Escuro. A mudança é aplicada e salva na hora.",
            ),
            Line::default(),
            Line::from("Padrão · Escuro"),
        ];
        draw_detail_lines(frame, area, block, lines, screen);
        return;
    }
    let Some(field) = screen.field() else {
        let block = theme.panel(Span::styled(" Escopo da busca ", theme.bold(theme.purple)));
        let lines = vec![
            Line::styled(
                format!(
                    "Valor · {}",
                    one_line(screen.scope_label.as_deref().unwrap_or_default())
                ),
                theme.bold(theme.mint),
            ),
            Line::from(
                "Pressione Enter para escolher todos os cadernos ou um caderno específico. O escopo salvo vale para o painel, o comando search e o MCP.",
            ),
            Line::default(),
            Line::from("Padrão · Todos os cadernos"),
        ];
        draw_detail_lines(frame, area, block, lines, screen);
        return;
    };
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
    draw_detail_lines(frame, area, block, lines, screen);
}

fn draw_detail_lines<'a>(
    frame: &mut Frame,
    area: Rect,
    block: ratatui::widgets::Block<'a>,
    lines: Vec<Line<'a>>,
    screen: &mut SettingsScreen,
) {
    let inner = block.inner(area);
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

use super::import;
use super::panels::draw_body;
use super::state::{App, Prompt, View};
use super::theme::Theme;
use crate::terminal::{file_label, one_line};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

pub(super) fn draw(frame: &mut Frame, app: &mut App, theme: &Theme) {
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::default().fg(theme.text).bg(theme.background)),
        area,
    );
    if let Some(import) = &mut app.import
        && import.visible
    {
        import::draw(frame, area, import, theme);
        return;
    }
    if area.width < 32 || area.height < 12 {
        frame.render_widget(
            Paragraph::new("Amplie o terminal · q para sair").wrap(Wrap { trim: true }),
            area,
        );
        return;
    }
    let [header, tabs, body, status, shortcuts] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(2),
        Constraint::Min(4),
        Constraint::Length(2),
        Constraint::Length(1),
    ])
    .areas(area);
    let header_text = vec![
        Line::from(vec![Span::styled(
            "  ◆  LOCAL NOTEBOOK",
            theme.bold(theme.mint),
        )]),
        Line::from(Span::styled(
            format!("     {} documento(s) no caderno", app.documents.len()),
            Style::default().fg(theme.muted),
        )),
    ];
    frame.render_widget(
        Paragraph::new(header_text).style(Style::default().bg(theme.panel)),
        header,
    );
    let active = theme.bold(theme.purple).add_modifier(Modifier::UNDERLINED);
    let inactive = Style::default().fg(theme.muted);
    let tab_bar = Line::from(vec![
        Span::raw("  "),
        Span::styled(
            "Biblioteca",
            if app.view == View::Library {
                active
            } else {
                inactive
            },
        ),
        Span::raw("   "),
        Span::styled(
            "Busca",
            if app.view == View::Search {
                active
            } else {
                inactive
            },
        ),
        Span::raw("   "),
        Span::styled(
            "Agentes",
            if app.view == View::Agents {
                active
            } else {
                inactive
            },
        ),
    ]);
    frame.render_widget(tab_bar, tabs);

    let [index, details] = if body.width >= 88 {
        Layout::horizontal([Constraint::Percentage(35), Constraint::Percentage(65)]).areas(body)
    } else {
        Layout::vertical([Constraint::Percentage(39), Constraint::Percentage(61)]).areas(body)
    };
    draw_body(frame, app, theme, index, details);

    if let Some(prompt) = &app.prompt {
        let label = match prompt {
            Prompt::Search => " Buscar › ",
            Prompt::Import => " Arquivo ou pasta › ",
            Prompt::Remove(path) => {
                frame.render_widget(
                    Paragraph::new(vec![
                        Line::styled(
                            format!("  Desindexar {}?", file_label(path)),
                            theme.bold(theme.warning),
                        ),
                        Line::styled("  O arquivo original será preservado.", inactive),
                    ]),
                    status,
                );
                frame.render_widget(
                    Line::styled("  Enter desindexar   Esc cancelar", inactive),
                    shortcuts,
                );
                return;
            }
        };
        let input_room = status
            .width
            .saturating_sub(Line::from(label).width() as u16 + 2) as usize;
        let visible = app.input.chars().count().saturating_sub(input_room);
        let input: String = app.input.chars().skip(visible).collect();
        frame.render_widget(
            Line::from(vec![
                Span::styled(label, theme.bold(theme.mint)),
                Span::raw(one_line(&input)),
                Span::styled("▏", theme.bold(theme.mint)),
            ]),
            status,
        );
        frame.render_widget(
            Line::from("  Enter confirmar   Esc cancelar").style(inactive),
            shortcuts,
        );
    } else {
        let notice = if app.warning && !app.notice.is_empty() {
            app.notice.clone()
        } else if let Some(import) = &app.import {
            if import.is_running() {
                "Importação em andamento · i acompanhar".to_owned()
            } else {
                "Relatório de importação disponível · i abrir".to_owned()
            }
        } else if app.notice.is_empty() && app.view == View::Search && !app.query.is_empty() {
            format!(
                "{} trecho(s) para “{}”",
                app.results.len(),
                one_line(&app.query)
            )
        } else {
            app.notice.clone()
        };
        frame.render_widget(
            Paragraph::new(format!("  {notice}"))
                .wrap(Wrap { trim: true })
                .style(Style::default().fg(if app.warning {
                    theme.warning
                } else {
                    theme.muted
                })),
            status,
        );
        let keys = if app.view == View::Library {
            "  i importar   d desindexar   / busca   a agentes   Tab alternar   ↑↓ navegar   q sair"
        } else if area.width >= 90 {
            "  / buscar   i arquivo/pasta   a agentes   Tab alternar   ↑↓ navegar   PgUp/PgDn ler   q sair"
        } else {
            "  / busca  i indexa  a agentes  q sai"
        };
        frame.render_widget(Line::from(keys).style(inactive), shortcuts);
    }
}

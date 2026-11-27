use super::panels::draw_body;
use super::settings;
use super::sidebar::draw_sidebar;
use super::state::{App, LibraryFocus, Prompt, View};
use super::theme::Theme;
use super::{catalog, import};
use crate::terminal::{file_label, one_line};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

pub(super) fn draw(frame: &mut Frame, app: &mut App, theme: &Theme) {
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::default().fg(theme.text).bg(theme.background)),
        area,
    );
    if app.notebooks.is_some() {
        let active = app.notebook_path().map(std::path::Path::to_path_buf);
        if let Some(screen) = &mut app.notebooks {
            catalog::draw(frame, area, screen, active.as_deref(), theme);
        }
        return;
    }
    if let Some(settings) = &mut app.settings {
        settings::draw(frame, area, settings, theme, !app.documents.is_empty());
        return;
    }
    if let Some(scope) = &app.scope_screen {
        scope.draw(frame, area, theme);
        return;
    }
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
    let shortcut_rows = if area.width < 90 && area.height >= 18 {
        2
    } else {
        1
    };
    let [header, tabs, body, status, shortcuts] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(2),
        Constraint::Min(4),
        Constraint::Length(2),
        Constraint::Length(shortcut_rows),
    ])
    .areas(area);
    let header_text = vec![
        Line::from(vec![
            Span::styled(
                concat!("  ◆  ", env!("CARGO_PKG_NAME")),
                theme.bold(theme.mint),
            ),
            Span::styled(
                concat!("  v", env!("CARGO_PKG_VERSION")),
                Style::default().fg(theme.muted),
            ),
        ]),
        Line::from(Span::styled(
            format!(
                "     {} · ativo · {} documento(s)",
                one_line(app.notebook_name()),
                app.documents.len()
            ),
            Style::default().fg(theme.muted),
        )),
        Line::styled(
            format!("     Busca · {}", one_line(&app.scope_label)),
            Style::default().fg(theme.muted),
        ),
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
    ]);
    frame.render_widget(tab_bar, tabs);

    draw_dashboard(frame, body, app, theme);

    if let Some(prompt) = &app.prompt {
        let label = match prompt {
            Prompt::Search => " Buscar › ",
            Prompt::Import => " Arquivo ou pasta / URL › ",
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
        let keys = match (app.view, app.library_focus, app.catalog_enabled()) {
            (View::Search, _, true) => {
                "Tab biblioteca   s escopo   / buscar   ↑↓ navegar   PgUp/PgDn ler"
            }
            (View::Search, _, false) => "Tab biblioteca   / buscar   ↑↓ navegar   PgUp/PgDn ler",
            (View::Library, LibraryFocus::Notebooks, _) => {
                "Tab foco   ↑↓ selecionar   Enter abrir   b notebooks   PgUp/PgDn ler"
            }
            (View::Library, LibraryFocus::Agents, _) => {
                "Tab foco   ↑↓ sessões   PgUp/PgDn rolar   Esc documentos"
            }
            (View::Library, LibraryFocus::Documents, true) => {
                "Tab foco  s escopo  / buscar  i importar  d desindexar  b notebooks  c config  q sair"
            }
            (View::Library, LibraryFocus::Documents, false) => {
                "Tab foco  a agentes  / buscar  i importar  d desindexar  c config  q sair"
            }
        };
        frame.render_widget(
            Paragraph::new(keys)
                .style(inactive)
                .wrap(Wrap { trim: true }),
            shortcuts,
        );
    }
}

fn draw_dashboard(frame: &mut Frame, area: Rect, app: &mut App, theme: &Theme) {
    let mut body = area;
    let mut horizontal_width = 88;
    if app.view == View::Library {
        let focused = app.library_focus == LibraryFocus::Agents;
        let content = if focused && area.height < 8 {
            area
        } else {
            draw_notebook_controls(frame, area, app, theme)
        };
        let [documents, agents] = if content.width >= 96 {
            horizontal_width = 70;
            Layout::horizontal([
                Constraint::Min(0),
                Constraint::Length((content.width / 4).clamp(23, 36)),
            ])
            .areas(content)
        } else {
            let agent_height = if focused {
                let reserved = if content.height >= 7 { 3 } else { 0 };
                content
                    .height
                    .saturating_sub(content.height / 3)
                    .clamp(3, 15)
                    .min(content.height.saturating_sub(reserved))
            } else {
                (content.height / 3)
                    .clamp(3, 8)
                    .min(content.height.saturating_sub(2))
            };
            Layout::vertical([Constraint::Min(0), Constraint::Length(agent_height)]).areas(content)
        };
        app.agent_panel.draw(frame, agents, theme, focused);
        body = documents;
    }
    if body.is_empty() {
        return;
    }
    let [index, details] = if body.width >= horizontal_width {
        Layout::horizontal([Constraint::Percentage(35), Constraint::Percentage(65)]).areas(body)
    } else {
        Layout::vertical([Constraint::Percentage(39), Constraint::Percentage(61)]).areas(body)
    };
    draw_body(frame, app, theme, index, details);
}

fn draw_notebook_controls(frame: &mut Frame, area: Rect, app: &mut App, theme: &Theme) -> Rect {
    let active = app.notebook_path().map(std::path::Path::to_path_buf);
    let Some(sidebar) = &mut app.sidebar else {
        return area;
    };
    let focused = app.library_focus == LibraryFocus::Notebooks;
    let stacked = focused && area.width < 52;
    let height = if stacked {
        (area.height.saturating_sub(4)).clamp(7, 13)
    } else if area.width < 52 {
        (area.height / 3).clamp(3, 5)
    } else {
        (area.height / 3).clamp(7, 9)
    }
    .min(area.height.saturating_sub(3).max(3));
    let [controls, content] =
        Layout::vertical([Constraint::Length(height), Constraint::Min(0)]).areas(area);
    draw_sidebar(frame, controls, sidebar, active.as_deref(), theme, focused);
    content
}

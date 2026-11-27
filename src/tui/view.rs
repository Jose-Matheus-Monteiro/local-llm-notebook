use super::panels::draw_body;
use super::resources::Resources;
use super::settings;
use super::sidebar::draw_sidebar;
use super::state::{App, LibraryFocus, MenuAction, Prompt, View};
use super::theme::Theme;
use super::{catalog, import};
use crate::terminal::{file_label, one_line};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

pub(super) fn draw(frame: &mut Frame, app: &mut App, theme: &Theme, resources: &Resources) {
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
    let shortcut_rows = if area.width < 90 && area.height >= 18 {
        2
    } else {
        1
    };
    let muted = Style::default().fg(theme.muted);
    let header = header(app, theme, resources, area.width);
    let header_height = header
        .line_count(area.width)
        .min(usize::from(area.height - 8));
    let active = theme.bold(theme.purple).add_modifier(Modifier::UNDERLINED);
    let inactive = muted;
    let selected = app.active_menu().unwrap_or(match app.view {
        View::Library => MenuAction::Library,
        View::Search => MenuAction::Search,
    });
    let mut tab_lines = Vec::new();
    let mut line = Line::default();
    for (action, shortcut, label) in [
        (MenuAction::Library, "l", "Biblioteca"),
        (MenuAction::Search, "p", "Busca"),
        (MenuAction::Notebooks, "b", "Notebooks"),
        (MenuAction::Settings, "c", "Configurações"),
        (MenuAction::Database, "m", "Banco de dados"),
    ] {
        if action == MenuAction::Notebooks && !app.catalog_enabled() {
            continue;
        }
        let style = if action == selected { active } else { inactive };
        let entry = Line::from(vec![
            Span::raw("  "),
            Span::styled(shortcut, theme.bold(theme.mint)),
            Span::raw(" "),
            Span::styled(label, style),
        ]);
        if line.width() + entry.width() > usize::from(area.width) && !line.spans.is_empty() {
            tab_lines.push(std::mem::take(&mut line));
        }
        line.spans.extend(entry.spans);
    }
    tab_lines.push(line);
    let [header_area, _, tabs, content] = Layout::vertical([
        Constraint::Length(header_height as u16),
        Constraint::Length(1),
        Constraint::Length(tab_lines.len().max(2) as u16),
        Constraint::Min(0),
    ])
    .areas(area);
    frame.render_widget(header, header_area);
    frame.render_widget(Paragraph::new(tab_lines), tabs);

    if app.database_open
        && let Some(screen) = &mut app.database
    {
        screen.draw(frame, content, theme);
        return;
    }
    if app.notebooks.is_some() {
        let active_path = app.notebook_path().map(std::path::Path::to_path_buf);
        if let Some(screen) = &mut app.notebooks {
            catalog::draw(frame, content, screen, active_path.as_deref(), theme);
        }
        return;
    }
    if let Some(scope) = &app.scope_screen {
        scope.draw(frame, content, theme);
        return;
    }
    if let Some(screen) = &mut app.settings {
        settings::draw(frame, content, screen, theme, !app.documents.is_empty());
        return;
    }
    let [body, status, shortcuts] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(2),
        Constraint::Length(shortcut_rows),
    ])
    .areas(content);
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
                draw_shortcuts(
                    frame,
                    shortcuts,
                    "Enter desindexar   Esc cancelar",
                    inactive,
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
        draw_shortcuts(frame, shortcuts, "Enter confirmar   Esc cancelar", inactive);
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
        let keys = match (app.view, app.library_focus) {
            (View::Search, _) => "Tab próxima aba   / buscar   ↑↓ navegar   PgUp/PgDn ler",
            (View::Library, LibraryFocus::Notebooks) => {
                "Tab foco   ↑↓ selecionar   Enter abrir   PgUp/PgDn ler"
            }
            (View::Library, LibraryFocus::Agents) => {
                "Tab busca   ↑↓ sessões   PgUp/PgDn rolar   Esc documentos"
            }
            (View::Library, LibraryFocus::Documents) => {
                "Tab agentes   / buscar   i importar   d desindexar   q sair"
            }
        };
        draw_shortcuts(frame, shortcuts, keys, inactive);
    }
}

pub(in crate::tui) fn draw_shortcuts(frame: &mut Frame, area: Rect, keys: &str, style: Style) {
    let paragraph = Paragraph::new(keys).style(style).wrap(Wrap { trim: true });
    let height = paragraph
        .line_count(area.width)
        .min(usize::from(area.height)) as u16;
    frame.render_widget(
        paragraph,
        Rect::new(area.x, area.bottom() - height, area.width, height),
    );
}

fn header(app: &App, theme: &Theme, resources: &Resources, width: u16) -> Paragraph<'static> {
    let muted = Style::default().fg(theme.muted);
    let mut line = Line::from(vec![
        Span::styled(
            concat!("  ◆  ", env!("CARGO_PKG_NAME")),
            theme.bold(theme.mint),
        ),
        Span::styled(
            concat!("  v", env!("CARGO_PKG_VERSION")),
            Style::default()
                .fg(theme.text)
                .add_modifier(Modifier::ITALIC),
        ),
    ]);
    let separator = Span::styled("  │  ", muted);
    let mut lines = Vec::new();
    for (label, value) in [
        ("RAM", resources.memory()),
        ("Disco ocupado", resources.disk()),
        ("Busca", one_line(&app.scope_label)),
    ] {
        let field = Line::from(vec![
            Span::styled(label, theme.bold(theme.purple)),
            Span::styled(" · ", muted),
            Span::styled(value, theme.bold(theme.text)),
        ]);
        if line.width() + separator.width() + field.width() <= usize::from(width) {
            line.push_span(separator.clone());
        } else {
            lines.push(std::mem::replace(&mut line, Line::from("  ")));
        }
        line.spans.extend(field.spans);
    }
    lines.push(line);
    Paragraph::new(lines)
        .style(Style::default().bg(theme.panel))
        .wrap(Wrap { trim: false })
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

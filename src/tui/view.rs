use super::panels::{draw_body, draw_registered_folders};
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
            Paragraph::new(theme.tr(
                "Amplie o terminal · q para sair",
                "Enlarge the terminal · q to quit",
            ))
            .wrap(Wrap { trim: true }),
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
        (MenuAction::Library, "l", theme.tr("Biblioteca", "Library")),
        (MenuAction::Search, "p", theme.tr("Busca", "Search")),
        (MenuAction::Notebooks, "b", "Notebooks"),
        (
            MenuAction::Settings,
            "c",
            theme.tr("Configurações", "Settings"),
        ),
        (
            MenuAction::Database,
            "m",
            theme.tr("Banco de dados", "Database"),
        ),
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
            Prompt::Search => theme.tr(" Buscar › ", " Search › "),
            Prompt::Import => theme.tr(" Arquivo ou pasta / URL › ", " File, folder or URL › "),
            Prompt::Remove(path) | Prompt::UnregisterFolder(path) => {
                let (question, effect, keys) = if matches!(prompt, Prompt::UnregisterFolder(_)) {
                    (
                        localized!(
                            theme.language,
                            "  Remover cadastro de {}?",
                            "  Unregister {}?",
                            one_line(path)
                        ),
                        theme.tr(
                            "  O índice e os arquivos ficam. A pasta sai da sincronização.",
                            "  The index and files stay. The folder is removed from sync.",
                        ),
                        theme.tr(
                            "Enter remover cadastro   Esc cancelar",
                            "Enter unregister   Esc cancel",
                        ),
                    )
                } else {
                    (
                        localized!(
                            theme.language,
                            "  Desindexar {}?",
                            "  Remove {} from the index?",
                            file_label(path)
                        ),
                        theme.tr(
                            "  O arquivo original será preservado.",
                            "  The original file will be preserved.",
                        ),
                        theme.tr(
                            "Enter desindexar   Esc cancelar",
                            "Enter remove from index   Esc cancel",
                        ),
                    )
                };
                frame.render_widget(
                    Paragraph::new(vec![
                        Line::styled(question, theme.bold(theme.warning)),
                        Line::styled(effect, inactive),
                    ]),
                    status,
                );
                draw_shortcuts(frame, shortcuts, keys, inactive);
                return;
            }
        };
        let input_room = status
            .width
            .saturating_sub(Line::from(label).width() as u16 + 2) as usize;
        let visible = app.input.chars().count().saturating_sub(input_room);
        let input: String = app.input.chars().skip(visible).collect();
        let input_line = Line::from(vec![
            Span::styled(label, theme.bold(theme.mint)),
            Span::raw(one_line(&input)),
            Span::styled("▏", theme.bold(theme.mint)),
        ]);
        let mut prompt_lines = vec![input_line];
        if matches!(prompt, Prompt::Search) {
            prompt_lines.push(Line::styled(
                "  format:pdf  after:2026-01-01  notebook:principal  mode:lexical",
                inactive,
            ));
        } else if matches!(prompt, Prompt::Import) {
            let (message, style) = if app.file_picker_open() {
                (
                    theme.tr("Seletor gráfico aberto…", "Graphical picker open…"),
                    inactive,
                )
            } else if !app.notice.is_empty() {
                (
                    app.notice.as_str(),
                    if app.warning {
                        theme.bold(theme.warning)
                    } else {
                        inactive
                    },
                )
            } else {
                (
                    theme.tr(
                        "Digite ou cole um caminho ou uma URL.",
                        "Type or paste a path or URL.",
                    ),
                    inactive,
                )
            };
            prompt_lines.push(Line::styled(message, style));
        }
        frame.render_widget(Paragraph::new(prompt_lines), status);
        let keys = if app.file_picker_open() {
            theme.tr("Esc fechar seletor", "Esc close picker")
        } else if matches!(prompt, Prompt::Import) {
            theme.tr(
                "F2 escolher arquivo   F3 escolher pasta   Enter importar   Esc cancelar",
                "F2 choose file   F3 choose folder   Enter import   Esc cancel",
            )
        } else {
            theme.tr(
                "Enter confirmar   Esc cancelar",
                "Enter confirm   Esc cancel",
            )
        };
        draw_shortcuts(frame, shortcuts, keys, inactive);
    } else {
        let notice = if app.warning && !app.notice.is_empty() {
            app.notice.clone()
        } else if let Some(import) = &app.import {
            if import.is_running() {
                theme
                    .tr(
                        "Importação em andamento · i acompanhar",
                        "Import in progress · i to view",
                    )
                    .to_owned()
            } else {
                theme
                    .tr(
                        "Relatório de importação disponível · i abrir",
                        "Import report available · i to open",
                    )
                    .to_owned()
            }
        } else if app.notice.is_empty() && app.view == View::Search && !app.query.is_empty() {
            localized!(
                theme.language,
                "{} trecho(s) para “{}”",
                "{} result(s) for “{}”",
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
            (View::Search, _) => theme.tr(
                "Tab próxima aba   / buscar   x copiar citação   ↑↓ navegar",
                "Tab next tab   / search   x copy citation   ↑↓ navigate",
            ),
            (View::Library, LibraryFocus::Notebooks) => theme.tr(
                "Tab foco   ↑↓ selecionar   Enter abrir   PgUp/PgDn ler",
                "Tab switch focus   ↑↓ select   Enter open   PgUp/PgDn scroll",
            ),
            (View::Library, LibraryFocus::Agents) => theme.tr(
                "Tab busca   ↑↓ sessões   PgUp/PgDn rolar   Esc documentos",
                "Tab search   ↑↓ sessions   PgUp/PgDn scroll   Esc documents",
            ),
            (View::Library, LibraryFocus::Folders) => theme.tr(
                "Tab documentos   ↑↓ pastas   d remover cadastro   y sincronizar",
                "Tab documents   ↑↓ folders   d unregister   y sync folders",
            ),
            (View::Library, LibraryFocus::Documents) if !app.folders.is_empty() => theme.tr(
                "Shift+Tab pastas   Tab agentes   / buscar   i importar   y sincronizar   d desindexar   q sair",
                "Shift+Tab folders   Tab agents   / search   i import   y sync   d remove from index   q quit",
            ),
            (View::Library, LibraryFocus::Documents) => theme.tr(
                "Tab agentes   / buscar   i importar   y sincronizar   d desindexar   q sair",
                "Tab agents   / search   i import   y sync folders   d remove from index   q quit",
            ),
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
        ("RAM", resources.memory(theme.language)),
        (
            theme.tr("Disco ocupado", "Disk usage"),
            resources.disk(theme.language),
        ),
        (theme.tr("Busca", "Search"), one_line(&app.scope_label)),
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
        let folders_focused = app.library_focus == LibraryFocus::Folders;
        let content = if (focused && area.height < 8) || (folders_focused && area.height < 12) {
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
            } else if folders_focused && content.height < 9 {
                content.height.saturating_sub(5).min(3)
            } else {
                (content.height / 3)
                    .clamp(3, 8)
                    .min(content.height.saturating_sub(2))
            };
            Layout::vertical([Constraint::Min(0), Constraint::Length(agent_height)]).areas(content)
        };
        app.agent_panel.draw(frame, agents, theme, focused);
        body = draw_registered_folders(frame, documents, app, theme);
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

use super::{CatalogScreen, Editor, Profile};
use crate::store::{GOAL_LIMIT, NAME_LIMIT, NotebookRecord};
use crate::terminal::one_line;
use crate::tui::theme::Theme;
use crate::tui::view::draw_shortcuts;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};
use std::path::Path;

pub(in crate::tui) fn draw(
    frame: &mut Frame,
    area: Rect,
    screen: &mut CatalogScreen,
    active: Option<&Path>,
    theme: &Theme,
) {
    if area.width < 32 || area.height < 9 {
        frame.render_widget(
            Paragraph::new(theme.tr(
                "Amplie o terminal para ver os cadernos.",
                "Enlarge the terminal to view your notebooks.",
            ))
            .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }
    let [body, status, footer] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(2),
        Constraint::Length(if area.width >= 76 { 1 } else { 2 }),
    ])
    .areas(area);
    let muted = Style::default().fg(theme.muted);
    let keys = match &screen.editor {
        Some(Editor::Profile(profile)) => {
            draw_profile(frame, body, profile, theme);
            if profile.on_goal {
                theme.tr(
                    "Enter salvar   Tab nome   Ctrl+U limpar   Esc cancelar",
                    "Enter save   Tab name   Ctrl+U clear   Esc cancel",
                )
            } else {
                theme.tr(
                    "Enter objetivo   Ctrl+U limpar   Esc cancelar",
                    "Enter purpose   Ctrl+U clear   Esc cancel",
                )
            }
        }
        Some(Editor::Delete(record)) => {
            let text = vec![
                Line::styled(
                    localized!(
                        theme.language,
                        "Excluir {}?",
                        "Delete {}?",
                        one_line(&record.name)
                    ),
                    theme.bold(theme.warning),
                ),
                Line::default(),
                Line::from(theme.tr(
                    "O índice, os trechos e as configurações deste caderno serão removidos.",
                    "This notebook's index, excerpts and settings will be removed.",
                )),
                Line::from(theme.tr(
                    "Os arquivos originais serão preservados.",
                    "The original files will be preserved.",
                )),
            ];
            frame.render_widget(
                Paragraph::new(text)
                    .block(theme.panel(theme.tr(" Confirmar exclusão ", " Confirm deletion ")))
                    .wrap(Wrap { trim: true }),
                body,
            );
            theme.tr("Enter excluir   Esc cancelar", "Enter delete   Esc cancel")
        }
        None => {
            draw_catalog(frame, body, screen, active, theme);
            if active.is_some() {
                theme.tr(
                    "n novo   Enter abrir   e editar   d excluir   Esc voltar   PgUp/PgDn ler",
                    "n new   Enter open   e edit   d delete   Esc back   PgUp/PgDn scroll",
                )
            } else {
                theme.tr(
                    "n novo   Enter abrir   e editar   d excluir   q sair   PgUp/PgDn ler",
                    "n new   Enter open   e edit   d delete   q quit   PgUp/PgDn scroll",
                )
            }
        }
    };
    frame.render_widget(
        Paragraph::new(one_line(&screen.message))
            .style(if screen.warning {
                theme.bold(theme.warning)
            } else {
                muted
            })
            .wrap(Wrap { trim: true }),
        status,
    );
    draw_shortcuts(frame, footer, keys, muted);
}

fn draw_profile(frame: &mut Frame, area: Rect, profile: &Profile, theme: &Theme) {
    let title = if profile.previous.is_some() {
        theme.tr(" Editar caderno ", " Edit notebook ")
    } else {
        theme.tr(" Novo caderno ", " New notebook ")
    };
    let block = theme.panel(Span::styled(title, theme.bold(theme.purple)));
    let field = |label: &str, value: &str, selected: bool, limit: usize| {
        let value = one_line(value);
        let cursor = if selected { "▏" } else { "" };
        let accent = if selected { theme.mint } else { theme.muted };
        let count = value.chars().count();
        let width = usize::from(block.inner(area).width.saturating_sub(2));
        let start = if selected {
            count.saturating_sub(width)
        } else {
            0
        };
        let shown: String = value.chars().skip(start).take(width).collect();
        [
            Line::styled(format!("{label} · {count}/{limit}"), theme.bold(accent)),
            Line::from(format!("{shown}{cursor}")),
        ]
    };
    let mut lines = Vec::new();
    lines.extend(field(
        theme.tr("Nome", "Name"),
        &profile.name,
        !profile.on_goal,
        NAME_LIMIT,
    ));
    lines.push(Line::default());
    lines.extend(field(
        theme.tr("Objetivo (opcional)", "Purpose (optional)"),
        &profile.goal,
        profile.on_goal,
        GOAL_LIMIT,
    ));
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

fn draw_catalog(
    frame: &mut Frame,
    area: Rect,
    screen: &mut CatalogScreen,
    active: Option<&Path>,
    theme: &Theme,
) {
    let [list, details] = if area.width >= 70 {
        Layout::horizontal([Constraint::Percentage(40), Constraint::Percentage(60)]).areas(area)
    } else {
        Layout::vertical([Constraint::Percentage(33), Constraint::Percentage(67)]).areas(area)
    };
    let panel = theme.panel(Span::styled(
        theme.tr(" Cadernos ", " Notebooks "),
        theme.bold(theme.mint),
    ));
    if screen.records.is_empty() {
        frame.render_widget(
            Paragraph::new(theme.tr(
                "Pressione n para criar um caderno.",
                "Press n to create a notebook.",
            ))
            .block(panel)
            .wrap(Wrap { trim: true }),
            list,
        );
        return;
    }
    let items = screen.records.iter().map(|record| {
        let active = if Some(record.notebook.path()) == active {
            theme.tr("  · ativo", "  · active")
        } else {
            ""
        };
        ListItem::new(Line::from(vec![
            Span::raw(one_line(&record.name)),
            Span::styled(active, Style::default().fg(theme.mint)),
        ]))
    });
    let list_widget = List::new(items)
        .block(panel)
        .highlight_symbol("▸ ")
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    frame.render_stateful_widget(
        list_widget,
        list,
        &mut ListState::default().with_selected(Some(screen.selected)),
    );

    let record = &screen.records[screen.selected];
    let block = theme.panel(Span::styled(
        theme.tr(" Detalhes do caderno ", " Notebook details "),
        theme.bold(theme.purple),
    ));
    let inner = block.inner(details);
    let mut lines = vec![Line::styled(
        one_line(&record.name),
        theme.bold(theme.purple),
    )];
    lines.extend(notebook_details(record, theme));
    lines.extend([
        Line::default(),
        Line::styled(
            theme.tr("Banco para --db", "Database path for --db"),
            theme.bold(theme.mint),
        ),
        Line::from(one_line(&record.notebook.path().to_string_lossy())),
    ]);
    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });
    screen.detail_height = inner.height.max(1);
    if inner.width > 0 {
        let last_page = paragraph
            .line_count(inner.width)
            .saturating_sub(usize::from(inner.height));
        screen.scroll = screen
            .scroll
            .min(u16::try_from(last_page).unwrap_or(u16::MAX));
    }
    frame.render_widget(paragraph.block(block).scroll((screen.scroll, 0)), details);
}

pub(in crate::tui) fn notebook_details(
    record: &NotebookRecord,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let goal = if record.goal.is_empty() {
        theme
            .tr("Sem objetivo informado", "No purpose specified")
            .to_owned()
    } else {
        one_line(&record.goal)
    };
    vec![
        Line::from(localized!(
            theme.language,
            "Criado em · {}",
            "Created · {}",
            record.created_at
        )),
        Line::from(localized!(
            theme.language,
            "Modificado em · {}",
            "Updated · {}",
            record.modified_at
        )),
        Line::styled(theme.tr("Objetivo", "Purpose"), theme.bold(theme.mint)),
        Line::from(goal),
    ]
}

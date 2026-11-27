use super::{CatalogScreen, Editor, Profile};
use crate::store::{GOAL_LIMIT, NAME_LIMIT, NotebookRecord};
use crate::terminal::one_line;
use crate::tui::theme::Theme;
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
    if area.width < 32 || area.height < 12 {
        frame.render_widget(
            Paragraph::new("Amplie o terminal para ver os cadernos.").wrap(Wrap { trim: true }),
            area,
        );
        return;
    }
    let [header, body, status, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(2),
        Constraint::Length(if area.width >= 76 { 1 } else { 2 }),
    ])
    .areas(area);
    let muted = Style::default().fg(theme.muted);
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled("  CADERNOS", theme.bold(theme.mint)),
            Line::styled("  Índices locais", muted),
        ])
        .style(Style::default().bg(theme.panel)),
        header,
    );
    let keys = match &screen.editor {
        Some(Editor::Profile(profile)) => {
            draw_profile(frame, body, profile, theme);
            if profile.on_goal {
                "Enter salvar   Tab nome   Ctrl+U limpar   Esc cancelar"
            } else {
                "Enter objetivo   Ctrl+U limpar   Esc cancelar"
            }
        }
        Some(Editor::Delete(record)) => {
            let text = vec![
                Line::styled(
                    format!("Excluir {}?", one_line(&record.name)),
                    theme.bold(theme.warning),
                ),
                Line::default(),
                Line::from(
                    "O índice, os trechos e as configurações deste caderno serão removidos.",
                ),
                Line::from("Os arquivos originais serão preservados."),
            ];
            frame.render_widget(
                Paragraph::new(text)
                    .block(theme.panel(" Confirmar exclusão "))
                    .wrap(Wrap { trim: true }),
                body,
            );
            "Enter excluir   Esc cancelar"
        }
        None => {
            draw_catalog(frame, body, screen, active, theme);
            if active.is_some() {
                "n novo   Enter abrir   e editar   d excluir   Esc voltar   PgUp/PgDn ler"
            } else {
                "n novo   Enter abrir   e editar   d excluir   q sair   PgUp/PgDn ler"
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
    frame.render_widget(
        Paragraph::new(keys).style(muted).wrap(Wrap { trim: true }),
        footer,
    );
}

fn draw_profile(frame: &mut Frame, area: Rect, profile: &Profile, theme: &Theme) {
    let title = if profile.previous.is_some() {
        " Editar caderno "
    } else {
        " Novo caderno "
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
    lines.extend(field("Nome", &profile.name, !profile.on_goal, NAME_LIMIT));
    lines.push(Line::default());
    lines.extend(field(
        "Objetivo (opcional)",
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
    let panel = theme.panel(Span::styled(" Cadernos ", theme.bold(theme.mint)));
    if screen.records.is_empty() {
        frame.render_widget(
            Paragraph::new("Pressione n para criar um caderno.")
                .block(panel)
                .wrap(Wrap { trim: true }),
            list,
        );
        return;
    }
    let items = screen.records.iter().map(|record| {
        let active = if Some(record.notebook.path()) == active {
            "  · ativo"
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
        " Detalhes do caderno ",
        theme.bold(theme.purple),
    ));
    let inner = block.inner(details);
    let mut lines = notebook_info(record, theme);
    lines.extend([
        Line::default(),
        Line::styled("Banco para --db", theme.bold(theme.mint)),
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

pub(in crate::tui) fn notebook_info(record: &NotebookRecord, theme: &Theme) -> Vec<Line<'static>> {
    let goal = if record.goal.is_empty() {
        "Sem objetivo informado".to_owned()
    } else {
        one_line(&record.goal)
    };
    vec![
        Line::styled(one_line(&record.name), theme.bold(theme.purple)),
        Line::from(format!("Criado em · {}", record.created_at)),
        Line::from(format!("Modificado em · {}", record.modified_at)),
        Line::styled("Objetivo", theme.bold(theme.mint)),
        Line::from(goal),
    ]
}

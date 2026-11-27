use super::theme::Theme;
use crate::update::{INSTALLED_VERSION, Release};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

pub(super) enum Decision {
    Stay,
    Skip,
    Install,
    Exit,
}

pub(super) struct UpdatePrompt {
    pub(super) release: Release,
    install: bool,
}

impl UpdatePrompt {
    pub(super) fn new(release: Release) -> Self {
        Self {
            release,
            install: false,
        }
    }

    pub(super) fn key(&mut self, key: KeyEvent) -> Decision {
        let confirm = key.kind != KeyEventKind::Repeat
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match key.code {
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => Decision::Exit,
            KeyCode::Char('s' | 'S' | 'y' | 'Y') if confirm => Decision::Install,
            KeyCode::Esc | KeyCode::Char('n' | 'N') => Decision::Skip,
            KeyCode::Enter if confirm && self.install => Decision::Install,
            KeyCode::Enter if confirm => Decision::Skip,
            KeyCode::Left => {
                self.install = true;
                Decision::Stay
            }
            KeyCode::Right => {
                self.install = false;
                Decision::Stay
            }
            KeyCode::Tab | KeyCode::BackTab => {
                self.install = !self.install;
                Decision::Stay
            }
            _ => Decision::Stay,
        }
    }

    pub(super) fn draw(&self, frame: &mut Frame, theme: &Theme) {
        let area = frame.area();
        let width = area.width.min(52);
        let height = area.height.min(9);
        let card = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        );
        frame.render_widget(Clear, card);
        let panel = theme.panel(Span::styled(
            theme.tr(" Atualização disponível ", " Update available "),
            theme.bold(theme.mint),
        ));
        let option = |label, active| {
            Span::styled(
                label,
                if active {
                    theme.bold(theme.purple).add_modifier(Modifier::REVERSED)
                } else {
                    Style::default().fg(theme.text)
                },
            )
        };
        let lines = vec![
            Line::from(localized!(
                theme.language,
                "Versão instalada · {INSTALLED_VERSION}",
                "Installed version · {INSTALLED_VERSION}"
            )),
            Line::from(localized!(
                theme.language,
                "Versão disponível · {}",
                "Available version · {}",
                self.release.version
            )),
            Line::default(),
            Line::from(theme.tr("Atualizar agora?", "Update now?")),
            Line::from(vec![
                option(theme.tr(" Sim ", " Yes "), self.install),
                Span::raw("   "),
                option(theme.tr(" Não ", " No "), !self.install),
            ]),
            Line::default(),
            Line::styled(
                theme.tr("←/→ ou Tab · Enter confirmar", "←/→ or Tab · Enter confirm"),
                Style::default().fg(theme.muted),
            ),
        ];
        frame.render_widget(
            Paragraph::new(lines)
                .block(panel)
                .style(Style::default().fg(theme.text).bg(theme.panel))
                .alignment(Alignment::Center)
                .wrap(Wrap { trim: true }),
            card,
        );
    }
}

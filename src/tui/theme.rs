use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Borders, Padding};

pub(super) struct Theme {
    pub(super) background: Color,
    pub(super) panel: Color,
    border: Color,
    pub(super) text: Color,
    pub(super) muted: Color,
    pub(super) mint: Color,
    pub(super) purple: Color,
    pub(super) warning: Color,
}

impl Theme {
    pub(super) fn create() -> Self {
        if std::env::var_os("NO_COLOR").is_some()
            || std::env::var_os("TERM").is_some_and(|term| term == "dumb")
        {
            return Self {
                background: Color::Reset,
                panel: Color::Reset,
                border: Color::Reset,
                text: Color::Reset,
                muted: Color::Reset,
                mint: Color::Reset,
                purple: Color::Reset,
                warning: Color::Reset,
            };
        }
        Self {
            background: Color::Rgb(15, 19, 29),
            panel: Color::Rgb(26, 33, 48),
            border: Color::Rgb(65, 78, 101),
            text: Color::Rgb(230, 238, 249),
            muted: Color::Rgb(155, 171, 195),
            mint: Color::Rgb(105, 241, 196),
            purple: Color::Rgb(184, 170, 255),
            warning: Color::Rgb(255, 175, 138),
        }
    }

    pub(super) fn bold(&self, color: Color) -> Style {
        Style::default().fg(color).add_modifier(Modifier::BOLD)
    }

    pub(super) fn panel(&self, title: impl Into<Line<'static>>) -> Block<'static> {
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(self.border))
            .padding(Padding::horizontal(1))
            .title(title)
    }
}

use crate::platform::appearance::{ColorTheme, Language};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Borders, Padding};

pub(super) struct Theme {
    pub(super) language: Language,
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
    pub(super) fn create(preference: ColorTheme, language: Language) -> Self {
        if std::env::var_os("NO_COLOR").is_some()
            || std::env::var_os("TERM").is_some_and(|term| term == "dumb")
        {
            return Self {
                language,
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
        match preference {
            ColorTheme::Dark => Self {
                language,
                background: Color::Rgb(5, 8, 13),
                panel: Color::Rgb(13, 22, 36),
                border: Color::Rgb(76, 103, 142),
                text: Color::Rgb(232, 241, 255),
                muted: Color::Rgb(153, 177, 208),
                mint: Color::Rgb(108, 203, 255),
                purple: Color::Rgb(113, 161, 255),
                warning: Color::Rgb(255, 175, 138),
            },
            ColorTheme::Light => Self {
                language,
                background: Color::Rgb(247, 249, 253),
                panel: Color::Rgb(232, 237, 247),
                border: Color::Rgb(123, 138, 166),
                text: Color::Rgb(28, 40, 63),
                muted: Color::Rgb(73, 88, 113),
                mint: Color::Rgb(5, 102, 82),
                purple: Color::Rgb(83, 56, 161),
                warning: Color::Rgb(151, 66, 28),
            },
        }
    }

    pub(super) fn tr<'a>(&self, portuguese: &'a str, english: &'a str) -> &'a str {
        self.language.text(portuguese, english)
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

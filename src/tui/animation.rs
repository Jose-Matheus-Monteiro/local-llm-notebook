use super::theme::Theme;
use crate::terminal::mascot;
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use std::time::Duration;

pub(super) const OPENING_DURATION: Duration = Duration::from_millis(2400);
pub(super) const OPENING_TICK: Duration = Duration::from_millis(32);

pub(super) fn draw_opening(frame: &mut Frame, theme: &Theme, elapsed: Duration, motion: bool) {
    let area = frame.area();
    frame.render_widget(
        Paragraph::new("").style(Style::default().fg(theme.text).bg(theme.background)),
        area,
    );
    let step = if motion { mascot::frame(elapsed) } else { 0 };
    let portrait = [mascot::LARGE, mascot::MEDIUM, mascot::SMALL]
        .into_iter()
        .find(|portrait| area.width >= portrait.width + 4 && area.height >= portrait.height + 5);
    let (width, height, rows) = if let Some(portrait) = portrait {
        (
            portrait.width,
            portrait.height,
            portrait.lines(step).collect(),
        )
    } else {
        let tracks = mascot::tracks(step);
        (tracks.len() as u16, 1, vec![tracks.to_owned()])
    };
    let labels = if area.height >= 3 { 2 } else { 0 };
    let top = area.y + (area.height.saturating_sub(height + labels)) / 2;

    // Start with the nose at the left edge and finish with the tail off the right edge.
    let x = if motion {
        let travel = u128::from(area.width) + u128::from(width);
        let offset = (travel * elapsed.as_millis() / OPENING_DURATION.as_millis()) as i32;
        offset - i32::from(width)
    } else {
        i32::from(area.width.saturating_sub(width) / 2)
    };
    let skip = x.saturating_neg().max(0) as usize;
    let left = x.max(0) as u16;
    let visible = area
        .width
        .saturating_sub(left)
        .min(width.saturating_sub(skip as u16));
    if visible > 0 {
        let end = skip + usize::from(visible);
        let lines: Vec<_> = rows.iter().map(|row| Line::from(&row[skip..end])).collect();
        frame.render_widget(
            Paragraph::new(lines).style(theme.bold(theme.mint)),
            Rect::new(area.x + left, top, visible, height),
        );
    }
    if labels > 0 {
        frame.render_widget(
            Paragraph::new(env!("CARGO_PKG_NAME"))
                .style(theme.bold(theme.purple))
                .alignment(Alignment::Center),
            Rect::new(area.x, top + height + 1, area.width, 1),
        );
    }
}

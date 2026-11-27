mod animation;
mod import;
mod panels;
mod state;
mod theme;
mod view;

use crate::store::Notebook;
use crate::terminal::indexing::REFRESH_INTERVAL;
use crate::terminal::mascot;
use anyhow::Result;
use crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind};
use crossterm::execute;
use ratatui::DefaultTerminal;
use state::{App, View};
use std::time::{Duration, Instant};
use theme::Theme;
use view::draw;

pub fn run(notebook: Notebook) -> Result<()> {
    let mut app = App::new(notebook)?;
    let mut terminal = ratatui::try_init()?;
    let paste_enabled = execute!(std::io::stdout(), EnableBracketedPaste).is_ok();
    let result = run_loop(&mut terminal, &mut app);
    if paste_enabled {
        let _ = execute!(std::io::stdout(), DisableBracketedPaste);
    }
    let restoration = ratatui::try_restore();
    result?;
    restoration?;
    Ok(())
}

fn run_loop(terminal: &mut DefaultTerminal, app: &mut App) -> Result<()> {
    let theme = Theme::create();
    let motion = mascot::motion_enabled();
    let opening_started = Instant::now();
    let mut next_agent_refresh = Instant::now();
    loop {
        app.check_import();
        let viewing_agents = app.view == View::Agents;
        if viewing_agents && Instant::now() >= next_agent_refresh {
            app.refresh_agents();
            next_agent_refresh = Instant::now() + Duration::from_secs(1);
        }
        let elapsed = opening_started.elapsed();
        let opening_frame = (elapsed < animation::OPENING_DURATION).then_some(elapsed);
        terminal.draw(|frame| {
            if let Some(elapsed) = opening_frame {
                animation::draw_opening(frame, &theme, elapsed, motion);
            } else {
                draw(frame, app, &theme);
            }
        })?;
        let now = Instant::now();
        let wait = [
            opening_frame.map(|elapsed| {
                let remaining = animation::OPENING_DURATION.saturating_sub(elapsed);
                if motion {
                    animation::OPENING_TICK.min(remaining)
                } else {
                    remaining
                }
            }),
            app.import
                .as_ref()
                .is_some_and(import::ImportScreen::is_running)
                .then_some(REFRESH_INTERVAL),
            viewing_agents.then(|| next_agent_refresh.saturating_duration_since(now)),
        ]
        .into_iter()
        .flatten()
        .min();
        if let Some(wait) = wait
            && !event::poll(wait)?
        {
            continue;
        }
        let event = event::read()?;
        if opening_frame.is_some() {
            continue;
        }
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if app.key(key) {
                    return Ok(());
                }
            }
            Event::Paste(text) if app.prompt.is_some() => app.append(text.chars()),
            _ => (),
        }
    }
}

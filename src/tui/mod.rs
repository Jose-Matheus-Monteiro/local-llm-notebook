mod panels;
mod state;
mod theme;
mod view;

use crate::store::Notebook;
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
    let mut next_agent_refresh = Instant::now();
    loop {
        app.check_import()?;
        let viewing_agents = app.view == View::Agents;
        if viewing_agents && Instant::now() >= next_agent_refresh {
            app.refresh_agents();
            next_agent_refresh = Instant::now() + Duration::from_secs(1);
        }
        terminal.draw(|frame| draw(frame, app, &theme))?;
        let wait = if app.is_importing() {
            Some(Duration::from_millis(120))
        } else if viewing_agents {
            Some(next_agent_refresh.saturating_duration_since(Instant::now()))
        } else {
            None
        };
        if let Some(wait) = wait
            && !event::poll(wait)?
        {
            continue;
        }
        match event::read()? {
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

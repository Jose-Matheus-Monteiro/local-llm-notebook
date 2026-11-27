mod panels;
mod state;
mod theme;
mod view;

use crate::store::Notebook;
use anyhow::Result;
use crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind};
use crossterm::execute;
use ratatui::DefaultTerminal;
use state::App;
use std::time::Duration;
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
    loop {
        app.check_import()?;
        terminal.draw(|frame| draw(frame, app, &theme))?;
        if app.is_importing() && !event::poll(Duration::from_millis(120))? {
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

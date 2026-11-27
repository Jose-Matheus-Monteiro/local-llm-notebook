macro_rules! localized {
    ($language:expr, $pt:literal, $en:literal $(, $value:expr)* $(,)?) => {
        match $language {
            crate::platform::appearance::Language::Pt => format!($pt $(, $value)*),
            crate::platform::appearance::Language::En => format!($en $(, $value)*),
        }
    };
}

mod agent_panel;
mod animation;
mod background;
mod catalog;
mod citation;
mod database;
mod file_picker;
mod import;
mod panels;
mod resources;
mod search_scope;
mod settings;
mod sidebar;
mod state;
mod theme;
mod update_prompt;
mod view;

use crate::platform::appearance::{ColorTheme, Language};
use crate::store::Notebook;
use crate::terminal::indexing::REFRESH_INTERVAL;
use crate::terminal::mascot;
use crate::update::{self, Release, StartupCheck};
use anyhow::{Context, Result};
use crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind};
use crossterm::execute;
use ratatui::DefaultTerminal;
use state::{App, View};
use std::time::{Duration, Instant};
use std::{env, path::Path, process::Command, task::Poll};
use theme::Theme;
use update_prompt::{Decision, UpdatePrompt};
use view::draw;

pub fn run(notebook: Notebook, manage_catalog: bool) -> Result<()> {
    let mut app = App::new(notebook, manage_catalog)?;
    if let Ok(language) = Language::load() {
        app.set_language(language);
    }
    match ColorTheme::load() {
        Ok(theme) => app.color_theme = theme,
        Err(error) => app.notice(format!("Aparência · {error:#}"), true),
    }
    let mut opening = true;
    loop {
        let Some(release) = run_panel(&mut app, opening)? else {
            return Ok(());
        };
        match update::install_published(&release) {
            Ok(executable) => return restart_panel(&executable),
            Err(error) => {
                let message = format!(
                    "{} · {error:#}",
                    app.language.text("Falha na atualização", "Update failed")
                );
                if let Some(screen) = &mut app.notebooks {
                    screen.notify(message, true);
                } else {
                    app.notice(message, true);
                }
                opening = false;
            }
        }
    }
}

fn restart_panel(executable: &Path) -> Result<()> {
    let mut command = Command::new(executable);
    command.args(env::args_os().skip(1));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec()).context("Não foi possível reiniciar o painel atualizado")
    }
    #[cfg(not(unix))]
    {
        let status = command
            .status()
            .context("Não foi possível reiniciar o painel atualizado")?;
        anyhow::ensure!(status.success(), "O painel atualizado terminou com erro");
        Ok(())
    }
}

fn run_panel(app: &mut App, opening: bool) -> Result<Option<Release>> {
    let mut terminal = ratatui::try_init()?;
    let mut background = background::TerminalBackground::capture(
        Theme::create(app.color_theme, app.language).background,
    );
    let paste_enabled = execute!(std::io::stdout(), EnableBracketedPaste).is_ok();
    let result = run_loop(&mut terminal, app, opening, &mut background);
    drop(background);
    if paste_enabled {
        let _ = execute!(std::io::stdout(), DisableBracketedPaste);
    }
    let restoration = ratatui::try_restore();
    let release = result?;
    restoration?;
    Ok(release)
}

fn run_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    opening: bool,
    background: &mut background::TerminalBackground,
) -> Result<Option<Release>> {
    let motion = mascot::motion_enabled();
    let opening_started = Instant::now();
    let mut check = opening.then(|| StartupCheck::start().ok()).flatten();
    let mut pending = None;
    let mut update_prompt = None;
    let mut next_agent_refresh = Instant::now();
    let mut resources = resources::Resources::new();
    loop {
        app.check_file_picker();
        app.check_import();
        resources.refresh(app);
        if let Some(database) = &mut app.database {
            database.poll();
        }
        let viewing_agents = app.view == View::Library
            && app.notebooks.is_none()
            && app.settings.is_none()
            && app.scope_screen.is_none()
            && !app.database_open
            && !app.import.as_ref().is_some_and(|screen| screen.visible);
        if viewing_agents && Instant::now() >= next_agent_refresh {
            app.agent_panel.refresh();
            next_agent_refresh = Instant::now() + Duration::from_secs(1);
        }
        let elapsed = opening_started.elapsed();
        let opening_frame = (opening && elapsed < animation::OPENING_DURATION).then_some(elapsed);
        if let Some(probe) = &mut check {
            match probe.poll() {
                Ok(Poll::Pending) => (),
                Ok(Poll::Ready(release)) => {
                    pending = release;
                    check = None;
                }
                Err(_) => check = None,
            }
        }
        if opening_frame.is_none() && pending.is_some() && may_offer_update(app) {
            let size = terminal.size()?;
            if size.width >= 32 && size.height >= 9 {
                update_prompt = pending.take().map(UpdatePrompt::new);
            }
        }
        let theme = Theme::create(app.color_theme, app.language);
        background.apply(theme.background);
        terminal.draw(|frame| {
            if let Some(elapsed) = opening_frame {
                animation::draw_opening(frame, &theme, elapsed, motion);
            } else {
                draw(frame, app, &theme, &resources);
                if let Some(prompt) = &update_prompt {
                    prompt.draw(frame, &theme);
                }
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
            app.file_picker_open().then_some(REFRESH_INTERVAL),
            viewing_agents.then(|| next_agent_refresh.saturating_duration_since(now)),
            check.is_some().then_some(REFRESH_INTERVAL),
            app.database
                .as_ref()
                .filter(|_| app.database_open)
                .and_then(database::DatabaseScreen::refresh_interval),
            Some(resources.wait(now)),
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
                if let Some(prompt) = &mut update_prompt {
                    match prompt.key(key) {
                        Decision::Stay => (),
                        Decision::Skip => update_prompt = None,
                        Decision::Install => {
                            return Ok(update_prompt.take().map(|prompt| prompt.release));
                        }
                        Decision::Exit => return Ok(None),
                    }
                } else if app.key(key) {
                    return Ok(None);
                }
            }
            Event::Paste(text) if update_prompt.is_none() => app.paste(&text),
            _ => (),
        }
    }
}

fn may_offer_update(app: &App) -> bool {
    app.prompt.is_none()
        && app.settings.is_none()
        && app.scope_screen.is_none()
        && app
            .notebooks
            .as_ref()
            .is_none_or(catalog::CatalogScreen::is_idle)
        && !app
            .import
            .as_ref()
            .is_some_and(|screen| screen.visible || screen.is_running())
}

mod agents;
mod cli;
mod hybrid;
mod ingest;
mod mcp;
mod model;
mod platform;
mod settings;
mod store;
mod terminal;
mod tui;
#[cfg(unix)]
mod uninstall;
mod update;
mod visual;

use std::process::ExitCode;
use terminal::one_line;

fn main() -> ExitCode {
    match cli::run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("Erro: {}", one_line(&format!("{error:#}")));
            ExitCode::FAILURE
        }
    }
}

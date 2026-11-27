use crate::model::{DEFAULT_LIMIT, ImportOutcome, ImportSource, MAX_RESULTS};
use crate::platform::files::{default_db, input_path};
use crate::terminal::{file_label, heading, indexing, one_line, readable, styled};
use crate::{
    agents, mcp,
    store::{Catalog, Notebook},
    tui, update,
};
use anyhow::{Result, ensure};
use clap::{CommandFactory, Parser, Subcommand, builder::Styles, builder::styling::AnsiColor};
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about, styles = help_style())]
struct Cli {
    /// Caminho do índice SQLite.
    #[arg(long, global = true, value_name = "ARQUIVO")]
    db: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Desinstala o aplicativo e os dados gerenciados, preservando os arquivos originais.
    #[cfg(unix)]
    Uninstall {
        /// Lista o que seria removido sem fazer alterações.
        #[arg(long)]
        dry_run: bool,
    },
    /// Atualiza para a última versão estável publicada.
    Update {
        /// Verifica se há uma versão mais recente, sem instalar.
        #[arg(long)]
        check: bool,
    },
    /// Abre o painel interativo.
    #[command(visible_alias = "ui")]
    Start,
    /// Mostra as sessões MCP ativas neste usuário.
    Agents {
        /// Emite somente JSON.
        #[arg(long)]
        json: bool,
    },
    /// Consulta ou altera o escopo salvo da busca e do MCP.
    Scope {
        #[command(subcommand)]
        command: ScopeCommand,
    },
    /// Indexa arquivos, pastas recursivamente ou links públicos.
    Ingest {
        #[arg(required = true, value_name = "CAMINHO_OU_URL")]
        paths: Vec<PathBuf>,
    },
    /// Lista os documentos do caderno.
    List,
    /// Remove do índice as referências a um documento ou link.
    Remove {
        #[arg(value_name = "CAMINHO_OU_URL")]
        path: PathBuf,
    },
    /// Busca trechos por palavras-chave.
    Search {
        #[arg(value_name = "TEXTO")]
        query: String,
        /// Número máximo de trechos.
        #[arg(long, short, default_value_t = DEFAULT_LIMIT, value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_RESULTS)))]
        limit: u32,
        /// Emite somente JSON.
        #[arg(long)]
        json: bool,
        /// Restringe esta busca a um caderno permitido pelo escopo atual.
        #[arg(long, value_name = "NOME_OU_ID")]
        notebook: Option<String>,
    },
    /// Executa o MCP via entrada e saída padrão.
    Mcp,
}

#[derive(Subcommand)]
enum ScopeCommand {
    /// Mostra o escopo salvo.
    Show,
    /// Lista os cadernos e seus IDs para escolher um escopo.
    List,
    /// Salva "all" ou o nome/ID de um caderno.
    Set {
        #[arg(value_name = "ALL_OU_CADERNO")]
        target: String,
    },
}

fn help_style() -> Styles {
    Styles::styled()
        .header(AnsiColor::Cyan.on_default().bold())
        .usage(AnsiColor::Cyan.on_default().bold())
        .literal(AnsiColor::Green.on_default())
}

pub fn run() -> Result<bool> {
    let cli = Cli::parse();
    let interactive = io::stdin().is_terminal() && io::stdout().is_terminal();
    if cli.command.is_none() && !interactive {
        Cli::command().print_help()?;
        return Ok(true);
    }
    let command = cli.command.unwrap_or(Command::Start);
    let manage_catalog = cli.db.is_none();
    let notebook = || {
        let db = cli.db.map(input_path).map_or_else(default_db, Ok)?;
        Notebook::new(db)
    };
    match command {
        #[cfg(unix)]
        Command::Uninstall { dry_run } => {
            ensure!(
                manage_catalog,
                "Desinstale sem --db. Bancos externos são preservados."
            );
            crate::uninstall::run(dry_run, interactive)?;
        }
        Command::Update { check } => update::run(check)?,
        Command::Mcp => mcp::run(notebook()?, manage_catalog)?,
        Command::Start => {
            ensure!(interactive, "A interface interativa precisa de um terminal");
            tui::run(notebook()?, manage_catalog)?;
        }
        Command::Agents { json } => {
            let agents = agents::connected()?;
            if json {
                let mut stdout = io::stdout().lock();
                serde_json::to_writer(&mut stdout, &agents)?;
                writeln!(stdout)?;
            } else {
                heading("AGENTES MCP");
                if agents.is_empty() {
                    println!("Nenhuma sessão MCP ativa.");
                }
                for agent in agents {
                    println!(
                        "{}  {}  (PID {})",
                        one_line(&agent.name),
                        one_line(&agent.version),
                        agent.pid
                    );
                }
            }
        }
        Command::Ingest { paths } => {
            heading("INDEXAÇÃO");
            let sources = paths
                .into_iter()
                .map(input_path)
                .map(ImportSource::from)
                .collect();
            let report = indexing::run_cli(notebook()?, sources)?;
            for item in &report.entries {
                if let ImportOutcome::Indexed(ref stats) = item.outcome {
                    println!(
                        "{}  {}  {}",
                        styled("✓", "1;92"),
                        one_line(&item.path),
                        styled(&format!("{} trechos", stats.chunks), "90")
                    );
                }
            }
            for item in &report.entries {
                if let ImportOutcome::Failed(ref error) = item.outcome {
                    eprintln!("×  {}: {}", one_line(&item.path), one_line(error));
                }
            }
            println!(
                "\n{} documento(s) indexado(s) · {} removido(s) do índice · {} falha(s)",
                report.indexed, report.removed, report.failed
            );
            return Ok(report.failed == 0);
        }
        Command::List => {
            let documents = notebook()?.list()?;
            heading("BIBLIOTECA");
            for item in &documents {
                println!(
                    "{}  {}",
                    styled(&format!("{:>4} trechos", item.chunks), "96"),
                    one_line(&item.path)
                );
            }
            if documents.is_empty() {
                println!("Nenhum documento indexado. Use local-llm-notebook ingest CAMINHO.");
            }
        }
        Command::Remove { path } => {
            let count = notebook()?.remove(&ImportSource::from(input_path(path)))?;
            if count == 0 {
                println!("Documento não encontrado no índice.");
            } else {
                println!(
                    "{}  {count} trecho(s) retirado(s) do índice.",
                    styled("✓", "1;92")
                );
            }
        }
        Command::Scope { command } => {
            ensure!(
                manage_catalog,
                "O escopo do catálogo é configurado sem --db."
            );
            let catalog = Catalog::discover(notebook()?)?;
            match command {
                ScopeCommand::Show => println!(
                    "{}",
                    one_line(&catalog.search_scope()?.label(&catalog.list()?))
                ),
                ScopeCommand::List => {
                    for record in catalog.list()? {
                        println!("{}  {}", record.id(), one_line(&record.name));
                    }
                }
                ScopeCommand::Set { target } => {
                    let scope = catalog.resolve_scope(target.trim())?;
                    catalog.save_search_scope(&scope)?;
                    println!(
                        "Escopo salvo · {}",
                        one_line(&scope.label(&catalog.list()?))
                    );
                }
            }
        }
        Command::Search {
            query,
            limit,
            json,
            notebook: selector,
        } => {
            let results = if manage_catalog {
                Catalog::discover(notebook()?)?.search(&query, limit, selector.as_deref())?
            } else {
                ensure!(selector.is_none(), "Use --notebook sem --db.");
                notebook()?.search(&query, limit)?
            };
            if json {
                let mut stdout = io::stdout().lock();
                serde_json::to_writer(&mut stdout, &results)?;
                writeln!(stdout)?;
                return Ok(true);
            }
            heading("BUSCA");
            for (index, result) in results.results.iter().enumerate() {
                let title = format!("{:02}  {}", index + 1, file_label(&result.path));
                println!(
                    "{}  {}",
                    styled(&title, "1;96"),
                    styled(&result.location(), "90")
                );
                if let Some(notebook) = &result.notebook {
                    println!("    {} · {}", one_line(notebook), one_line(&result.path));
                } else {
                    println!("    {}", one_line(&result.path));
                }
                for line in readable(&result.text).lines() {
                    println!("    {line}");
                }
                println!();
            }
            if results.results.is_empty() {
                println!("Nenhum trecho encontrado.");
            }
        }
    }
    Ok(true)
}

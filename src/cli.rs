use crate::model::{DEFAULT_LIMIT, ImportOutcome, ImportReport, ImportSource, MAX_RESULTS};
use crate::platform::files::{default_db, input_path};
use crate::terminal::{file_label, heading, indexing, one_line, readable, styled};
use crate::{
    agents, mcp,
    store::{Catalog, Notebook, SearchFilter, export_notebook, restore_notebook},
    tui, update,
};
use anyhow::{Context, Result, ensure};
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
    /// Cadastra e sincroniza pastas de um caderno.
    Folder {
        #[arg(long)]
        notebook: Option<String>,
        #[command(subcommand)]
        action: FolderCommand,
    },
    /// Indexa arquivos, pastas recursivamente ou links públicos.
    Ingest {
        #[arg(required = true, value_name = "CAMINHO_OU_URL")]
        paths: Vec<PathBuf>,
        /// Reprocessa também os arquivos inalterados da pasta.
        #[arg(long)]
        force: bool,
    },
    /// Lista os documentos do caderno.
    List,
    /// Remove do índice as referências a um documento ou link.
    Remove {
        #[arg(value_name = "CAMINHO_OU_URL")]
        path: PathBuf,
    },
    /// Exporta um caderno para um ZIP portátil.
    Backup {
        path: PathBuf,
        #[arg(long)]
        notebook: Option<String>,
        #[arg(long)]
        include_files: bool,
    },
    /// Restaura um ZIP como um novo caderno.
    Restore {
        path: PathBuf,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        files_dir: Option<PathBuf>,
    },
    /// Instala o modelo local e prepara os cadernos existentes para a busca híbrida.
    SetupHybrid,
    /// Cria vetores locais pendentes para a busca híbrida.
    Embed {
        /// Nome ou ID de caderno.
        #[arg(long)]
        notebook: Option<String>,
    },
    /// Busca trechos por palavras-chave ou com o modelo local.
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
        /// Formato ou categoria (pdf, docx, text, image, audio, video, web).
        #[arg(long)]
        format: Option<String>,
        /// Data mínima inclusiva (YYYY-MM-DD, UTC).
        #[arg(long)]
        after: Option<String>,
        /// Data máxima exclusiva (YYYY-MM-DD, UTC).
        #[arg(long)]
        before: Option<String>,
        /// Imprime somente as referências.
        #[arg(long, conflicts_with = "json")]
        cite: bool,
        /// Combina BM25 e vetores de um modelo local.
        #[arg(long)]
        hybrid: bool,
        /// Usa somente a busca por palavras-chave.
        #[arg(long, conflicts_with = "hybrid")]
        lexical: bool,
    },
    /// Executa o MCP via entrada e saída padrão.
    Mcp {
        /// Autoriza um ID de caderno neste cliente MCP. Repita para outros IDs.
        #[arg(long, value_name = "ID")]
        allow_notebook: Vec<String>,
    },
}

#[derive(Subcommand)]
enum FolderCommand {
    Add {
        path: PathBuf,
    },
    Remove {
        path: PathBuf,
    },
    List,
    Sync {
        #[arg(long)]
        force: bool,
    },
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
        Command::Mcp { allow_notebook } => mcp::run(notebook()?, manage_catalog, allow_notebook)?,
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
        Command::Folder {
            notebook: selector,
            action,
        } => {
            let mut index = notebook()?;
            if let Some(selector) = selector {
                ensure!(manage_catalog, "Use --notebook sem --db.");
                index = Catalog::discover(index)?
                    .select_notebook(&selector)?
                    .notebook;
            }
            match action {
                FolderCommand::Add { path } => index.add_folder(&input_path(path))?,
                FolderCommand::Remove { path } => index.remove_folder(&input_path(path))?,
                FolderCommand::List => {
                    for folder in index.folders()? {
                        println!(
                            "{} · {}",
                            one_line(&folder.path),
                            folder
                                .last_sync
                                .as_deref()
                                .unwrap_or("Ainda não sincronizada")
                        );
                    }
                }
                FolderCommand::Sync { force } => {
                    let sources: Vec<_> = index
                        .folders()?
                        .into_iter()
                        .map(|folder| ImportSource::Local(folder.path.into()))
                        .collect();
                    ensure!(!sources.is_empty(), "Cadastre uma pasta com folder add.");
                    return Ok(print_import(indexing::run_cli(index, sources, force)?));
                }
            }
        }
        Command::Ingest { paths, force } => {
            heading("INDEXAÇÃO");
            let sources = paths
                .into_iter()
                .map(input_path)
                .map(ImportSource::from)
                .collect();
            return Ok(print_import(indexing::run_cli(
                notebook()?,
                sources,
                force,
            )?));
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
        Command::Backup {
            path,
            notebook: selector,
            include_files,
        } => {
            ensure!(
                manage_catalog,
                "Use backup sem --db e selecione o caderno por --notebook."
            );
            let record = Catalog::discover(notebook()?)?
                .select_notebook(selector.as_deref().unwrap_or("principal"))?;
            export_notebook(&record, &input_path(path), include_files)?;
            println!("Backup criado.");
        }
        Command::Restore {
            path,
            name,
            files_dir,
        } => {
            ensure!(manage_catalog, "Use restore sem --db.");
            let catalog = Catalog::open(notebook()?)?;
            let files_dir = files_dir.map(input_path);
            let (record, files) = restore_notebook(
                &catalog,
                &input_path(path),
                name.as_deref(),
                files_dir.as_deref(),
            )?;
            println!("{} · {}", record.id(), one_line(&record.name));
            if let Some(files) = files {
                println!("Cópias em {}", one_line(&files.to_string_lossy()));
            }
            if crate::hybrid::installed().is_some()
                && let Err(error) = record.notebook.build_embeddings()
            {
                eprintln!(
                    "O caderno foi restaurado. Falha na vetorização · {}. Para tentar novamente, execute setup-hybrid.",
                    one_line(&format!("{error:#}"))
                );
            }
        }
        Command::SetupHybrid => {
            crate::hybrid::install()?;
            let index = notebook()?;
            let mut count = 0;
            if manage_catalog {
                for record in Catalog::discover(index)?.list()? {
                    count += record.notebook.build_embeddings().with_context(|| {
                        format!("Falha ao preparar o caderno {}", one_line(&record.name))
                    })?;
                }
            } else {
                count = index.build_embeddings()?;
            }
            println!("Busca híbrida pronta. {count} vetor(es) criado(s).");
        }
        Command::Embed { notebook: selector } => {
            let mut index = notebook()?;
            if let Some(selector) = selector {
                ensure!(manage_catalog, "Use --notebook sem --db.");
                index = Catalog::discover(index)?
                    .select_notebook(&selector)?
                    .notebook;
            }
            println!("{} vetor(es) criado(s).", index.build_embeddings()?);
        }
        Command::Search {
            query,
            limit,
            json,
            notebook: selector,
            format,
            after,
            before,
            cite,
            hybrid,
            lexical,
        } => {
            let mode = if lexical {
                Some(false)
            } else {
                hybrid.then_some(true)
            };
            let filter = SearchFilter::new(format.as_deref(), after.as_deref(), before.as_deref())?
                .with_hybrid(mode, &query, limit)?;
            let results = if manage_catalog {
                Catalog::discover(notebook()?)?.search_filtered(
                    &query,
                    limit,
                    selector.as_deref(),
                    &filter,
                )?
            } else {
                ensure!(selector.is_none(), "Use --notebook sem --db.");
                notebook()?.search_filtered(&query, limit, &filter)?
            };
            if json {
                let mut stdout = io::stdout().lock();
                serde_json::to_writer(&mut stdout, &results)?;
                writeln!(stdout)?;
                return Ok(true);
            }
            if cite {
                for result in results.results {
                    println!("{}", one_line(&result.citation));
                }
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

fn print_import(report: ImportReport) -> bool {
    for item in &report.entries {
        match &item.outcome {
            ImportOutcome::Indexed(stats) => println!(
                "{}  {}  {}",
                styled("✓", "1;92"),
                one_line(&item.path),
                styled(&format!("{} trechos", stats.chunks), "90")
            ),
            ImportOutcome::Failed(error) => {
                eprintln!("×  {}: {}", one_line(&item.path), one_line(error))
            }
            _ => (),
        }
    }
    println!(
        "\n{} documento(s) indexado(s) · {} sem alterações · {} removido(s) do índice · {} falha(s)",
        report.indexed, report.unchanged, report.removed, report.failed
    );
    report.failed == 0
}

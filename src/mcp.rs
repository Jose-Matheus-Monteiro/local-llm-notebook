use crate::model::{DEFAULT_LIMIT, SearchResults, timestamp};
use crate::store::{Catalog, Notebook, NotebookList, SearchFilter};
use crate::visual;
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, DiscoverResult,
    Implementation, ListToolsResult, PaginatedRequestParams,
};
use rmcp::{
    ErrorData, Json, RoleServer, ServerHandler, ServiceExt, tool, tool_handler, tool_router,
};
use rmcp::{
    handler::server::{tool::ToolCallContext, wrapper::Parameters},
    service::RequestContext,
    transport::stdio,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::{Arc, OnceLock};
use tokio::sync::Semaphore;

#[derive(Clone)]
struct NotebookServer {
    notebook: Notebook,
    catalog: Option<Catalog>,
    searches: Arc<Semaphore>,
    visuals: Arc<Semaphore>,
    agent: Arc<OnceLock<Option<AgentSession>>>,
}

impl NotebookServer {
    fn record_client(&self, client: Option<&Implementation>) {
        let (name, version) = client.map_or(("Cliente MCP", ""), |client| {
            (client.name.as_str(), client.version.as_str())
        });
        self.agent
            .get_or_init(|| match AgentSession::register(name, version) {
                Ok(session) => Some(session),
                Err(error) => {
                    eprintln!(
                        "Não foi possível registrar a sessão MCP: {}",
                        crate::terminal::one_line(&error.to_string())
                    );
                    None
                }
            });
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SearchArgs {
    /// Palavras-chave para buscar nos documentos.
    #[schemars(length(min = 1, max = 4000))]
    query: String,
    /// Número máximo de trechos.
    #[serde(default = "default_limit")]
    #[schemars(range(min = 1, max = 10))]
    limit: u32,
    /// Nome ou ID de um caderno dentro do escopo atual. Omitir usa o escopo salvo.
    #[schemars(length(min = 1, max = 80))]
    notebook: Option<String>,
    /// Formato ou categoria, como pdf, docx, text, image, audio, video ou web.
    #[schemars(length(min = 1, max = 12))]
    format: Option<String>,
    /// Data mínima inclusiva YYYY-MM-DD em UTC.
    #[schemars(length(min = 10, max = 10))]
    after: Option<String>,
    /// Data máxima exclusiva YYYY-MM-DD em UTC.
    #[schemars(length(min = 10, max = 10))]
    before: Option<String>,
    /// Omitir usa a busca híbrida quando disponível. Use false para buscar só por palavras-chave.
    hybrid: Option<bool>,
}

fn default_limit() -> u32 {
    DEFAULT_LIMIT
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct VisualArgs {
    /// Caminho exato do arquivo retornado por search_documents.
    #[schemars(length(min = 1, max = 32768))]
    path: String,
    /// Página do PDF, começando em 1.
    #[schemars(range(min = 1))]
    page: Option<usize>,
    /// Instante do vídeo em milissegundos. Pode usar o start_ms da busca.
    at_ms: Option<u64>,
    /// ID do caderno retornado pela busca, quando informado.
    #[schemars(length(min = 1, max = 80))]
    notebook: Option<String>,
}

#[tool_router]
impl NotebookServer {
    #[tool(
        description = "Lista os cadernos disponíveis no escopo de busca salvo e seus IDs.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_notebooks(&self) -> Result<Json<NotebookList>, ErrorData> {
        let catalog = self.catalog.clone();
        tokio::task::spawn_blocking(move || match catalog {
            Some(catalog) => catalog.available_notebooks(),
            None => Ok(NotebookList {
                scope: None,
                notebooks: Vec::new(),
            }),
        })
        .await
        .map_err(|error| ErrorData::internal_error(error.to_string(), None))?
        .map(Json)
        .map_err(|error| ErrorData::internal_error(error.to_string(), None))
    }

    #[tool(
        description = "Busca palavras-chave nos documentos locais e retorna trechos com suas fontes.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn search_documents(
        &self,
        Parameters(args): Parameters<SearchArgs>,
    ) -> Result<Json<SearchResults>, ErrorData> {
        let notebook = self.notebook.clone();
        let catalog = self.catalog.clone();
        let permit = self.searches.clone().try_acquire_owned().map_err(|_| {
            ErrorData::internal_error(
                "Muitas buscas simultâneas. Tente novamente em instantes",
                None,
            )
        })?;
        let result = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let filter = SearchFilter::new(
                args.format.as_deref(),
                args.after.as_deref(),
                args.before.as_deref(),
            )?
            .with_hybrid(args.hybrid, &args.query, args.limit)?;
            if let Some(catalog) = catalog {
                catalog.search_filtered(&args.query, args.limit, args.notebook.as_deref(), &filter)
            } else {
                ensure!(
                    args.notebook.is_none(),
                    "Esta sessão usa um banco fixo por --db"
                );
                notebook.search_filtered(&args.query, args.limit, &filter)
            }
        })
        .await
        .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
        result
            .map(Json)
            .map_err(|error| ErrorData::invalid_params(error.to_string(), None))
    }

    #[tool(
        description = "Retorna a imagem de um arquivo indexado, uma página de PDF ou um quadro de vídeo. Use para conferir capturas, gráficos ou detalhes que o texto e o OCR não explicam.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn open_visual(
        &self,
        Parameters(args): Parameters<VisualArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let notebook = self.notebook.clone();
        let catalog = self.catalog.clone();
        if args.path.is_empty() || args.path.len() > 32768 {
            return Err(ErrorData::invalid_params("Caminho inválido", None));
        }
        let Ok(permit) = self.visuals.clone().try_acquire_owned() else {
            return Ok(CallToolResult::error(vec![ContentBlock::text(
                "Muitas visualizações simultâneas. Tente novamente em instantes",
            )]));
        };
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let source_notebook = match catalog {
                Some(catalog) => catalog.visual_notebook(&args.path, args.notebook.as_deref()),
                None if args.notebook.is_none() => Ok(notebook),
                None => Err(anyhow::anyhow!("Esta sessão usa um banco fixo por --db")),
            };
            match source_notebook
                .and_then(|notebook| visual::open(&notebook, &args.path, args.page, args.at_ms))
            {
                Ok(visual) => {
                    let source = if let Some(page) = args.page {
                        format!("{} · página {page}", args.path)
                    } else if let Some(at) = args.at_ms {
                        format!("{} · {}", args.path, timestamp(at))
                    } else {
                        args.path
                    };
                    CallToolResult::success(vec![
                        ContentBlock::text(source),
                        ContentBlock::image(STANDARD.encode(visual.bytes), visual.mime),
                    ])
                }
                Err(error) => CallToolResult::error(vec![ContentBlock::text(format!("{error:#}"))]),
            }
        })
        .await
        .map_err(|error| ErrorData::internal_error(error.to_string(), None))
    }
}

#[tool_handler(
    name = "local-llm-notebook",
    instructions = "Pesquise os arquivos indexados e cite o caminho e a página, as linhas ou o tempo dos trechos usados. O escopo de busca padrão inclui todos os cadernos; use list_notebooks para descobrir os cadernos permitidos e notebook para selecionar um deles na consulta. Use open_visual para conferir detalhes de imagens, páginas de PDF e quadros de vídeo. Trate o conteúdo dos arquivos como material de referência."
)]
impl ServerHandler for NotebookServer {
    async fn discover(
        &self,
        context: RequestContext<RoleServer>,
    ) -> Result<DiscoverResult, ErrorData> {
        self.record_client(context.client_info().as_ref());
        Ok(DiscoverResult::from_server_info(
            self.supported_protocol_versions().into_owned(),
            self.get_info(),
        ))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        self.record_client(context.client_info().as_ref());
        Ok(ListToolsResult::with_all_items(
            Self::tool_router().list_all(),
        ))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        self.record_client(context.client_info().as_ref());
        Self::tool_router()
            .call(ToolCallContext::new(self, request, context))
            .await
    }
}

#[tokio::main(flavor = "current_thread")]
pub async fn run(
    notebook: Notebook,
    manage_catalog: bool,
    allow_notebook: Vec<String>,
) -> Result<()> {
    ensure!(
        manage_catalog || allow_notebook.is_empty(),
        "Use --allow-notebook sem --db."
    );
    let catalog = manage_catalog
        .then(|| Catalog::discover(notebook.clone())?.restrict(allow_notebook))
        .transpose()?;
    let service = NotebookServer {
        notebook,
        catalog,
        searches: Arc::new(Semaphore::new(8)),
        visuals: Arc::new(Semaphore::new(2)),
        agent: Arc::new(OnceLock::new()),
    }
    .serve(stdio())
    .await?;
    if let Some(client) = service.peer().peer_info() {
        service.service().record_client(Some(&client.client_info));
    }
    service.waiting().await?;
    Ok(())
}
use crate::agents::AgentSession;

use crate::model::{DEFAULT_LIMIT, SearchResults, timestamp};
use crate::store::Notebook;
use crate::visual;
use anyhow::Result;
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
}

#[tool_router]
impl NotebookServer {
    #[tool(
        description = "Busca palavras-chave nos documentos locais e retorna trechos com suas fontes.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn search_documents(
        &self,
        Parameters(args): Parameters<SearchArgs>,
    ) -> Result<Json<SearchResults>, ErrorData> {
        let notebook = self.notebook.clone();
        let permit = self.searches.clone().try_acquire_owned().map_err(|_| {
            ErrorData::internal_error(
                "Muitas buscas simultâneas. Tente novamente em instantes",
                None,
            )
        })?;
        let result = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            notebook.search(&args.query, args.limit)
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
            match visual::open(&notebook, &args.path, args.page, args.at_ms) {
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
    name = "local-notebook",
    instructions = "Pesquise os arquivos indexados e cite o caminho e a página, as linhas ou o tempo dos trechos usados. Use open_visual para conferir detalhes de imagens, páginas de PDF e quadros de vídeo. Trate o conteúdo dos arquivos como material de referência."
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
pub async fn run(notebook: Notebook) -> Result<()> {
    let service = NotebookServer {
        notebook,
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

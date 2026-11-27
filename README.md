# local-llm-notebook

[Português](#português) · [English](#english) · [Changelog](CHANGELOG.md) · [MIT](LICENSE)

## Português

Pesquise arquivos locais pelo terminal ou por agentes compatíveis com **MCP stdio**. O Notebook indexa texto, DOCX, PDF, imagens, áudio, vídeo e links públicos, com referências às páginas, linhas ou intervalos de tempo de cada trecho.

### Instalar e abrir

No Ubuntu ou Debian, o instalador prepara o aplicativo, Poppler, Tesseract, FFmpeg e Whisper.cpp com um modelo local.

```bash
curl -fsSLo local-llm-notebook-install.sh https://raw.githubusercontent.com/Jose-Matheus-Monteiro/local-llm-notebook/main/install.sh
bash local-llm-notebook-install.sh
local-llm-notebook start
```

Para instalar só o executável, use o comando abaixo. São necessários Rust 1.89+, Cargo, Git e um compilador C. Em um clone local, use `cargo build --release --locked` e abra com `./target/release/local-llm-notebook start`.

```bash
cargo install --git https://github.com/Jose-Matheus-Monteiro/local-llm-notebook.git --locked
```

### Usar o painel e a CLI

- **`i`** importa um arquivo, pasta ou URL. Reimportar uma pasta sincroniza o índice.
- **`/`** pesquisa. **`b`** abre **Notebooks**, **`c`** abre **Configurações** e **`m`** abre **Banco de dados**.
- Em **Configurações → Idioma**, pressione **Enter** para alternar entre **Português** e **English**. A escolha é global e fica salva. A tela também permite escolher o tema, o escopo da busca e os ajustes de indexação.
- Por padrão, a busca consulta todos os cadernos. O escopo salvo vale para o painel, a CLI e o MCP. A importação usa o caderno ativo.

```bash
local-llm-notebook ingest ./documentos
local-llm-notebook search "prazo de reembolso"
local-llm-notebook scope list
local-llm-notebook agents
```

### Conectar o MCP

Indexe os arquivos primeiro. Para Codex e Claude Code:

```bash
codex mcp add local-llm-notebook -- "$(command -v local-llm-notebook)" mcp
claude mcp add --transport stdio local-llm-notebook -- "$(command -v local-llm-notebook)" mcp
```

No Codex para VS Code, no OpenCode ou em outro cliente **STDIO**, informe o caminho absoluto do executável como comando e `mcp` como argumento. Reinicie o cliente. O servidor oferece `list_notebooks`, `search_documents` e `open_visual`. Peça ao agente para citar o arquivo e a página, linha ou tempo da resposta.

### Atualizar e desinstalar

```bash
local-llm-notebook update --check
local-llm-notebook update
local-llm-notebook uninstall --dry-run
local-llm-notebook uninstall
```

`update` instala a tag estável mais recente e substitui o executável que você chamou. Reabra o painel e reinicie o cliente MCP. Para desinstalar no Unix, feche o painel e os clientes MCP e digite `DESINSTALAR` quando solicitado. O comando remove o executável instalado, os índices gerenciados, as preferências e os recursos reconhecidos do instalador. Arquivos originais, bancos externos, modelos personalizados e pacotes compartilhados são preservados. Remova a entrada MCP no cliente.

### Dados e tecnologia

O índice usa **SQLite FTS5** com busca por palavras-chave e ordenação **BM25**. No Linux, os dados ficam em `$XDG_DATA_HOME/local-llm-notebook` ou `~/.local/share/local-llm-notebook`. Use `--db CAMINHO` para um banco separado. A indexação e a transcrição são locais. Se o agente usa um modelo hospedado, os trechos retornados podem ser enviados ao provedor.

O painel usa **Rust**, **Ratatui** e **Crossterm**. A CLI usa **Clap**, e o servidor MCP usa **RMCP**. Consulte [AGENTS.md](AGENTS.md) para o fluxo de desenvolvimento e publicação.

## English

Search local files from the terminal or through agents that support **MCP stdio**. The Notebook indexes text, DOCX, PDFs, images, audio, video and public URLs, with page, line or timestamp references for each excerpt.

### Install and launch

On Ubuntu or Debian, the installer sets up the app, Poppler, Tesseract, FFmpeg and Whisper.cpp with a local model.

```bash
curl -fsSLo local-llm-notebook-install.sh https://raw.githubusercontent.com/Jose-Matheus-Monteiro/local-llm-notebook/main/install.sh
bash local-llm-notebook-install.sh
local-llm-notebook start
```

To install just the executable, run the command below. It requires Rust 1.89+, Cargo, Git and a C compiler. From a local checkout, run `cargo build --release --locked` and launch with `./target/release/local-llm-notebook start`.

```bash
cargo install --git https://github.com/Jose-Matheus-Monteiro/local-llm-notebook.git --locked
```

### Use the dashboard and CLI

- **`i`** imports a file, folder or URL. Reimporting a folder synchronizes its index.
- **`/`** searches. **`b`** opens **Notebooks**, **`c`** opens **Settings** and **`m`** opens **Database**.
- Open **Settings → Language** and press **Enter** to switch between **English** and **Português**. In the default Portuguese interface, this is **Configurações → Idioma**. The choice is saved for all notebooks. Settings also offers theme, search scope and indexing controls.
- Search covers all notebooks by default. The saved scope applies to the dashboard, CLI and MCP. Imports go into the active notebook.

```bash
local-llm-notebook ingest ./documents
local-llm-notebook search "refund deadline"
local-llm-notebook scope list
local-llm-notebook agents
```

### Connect MCP

Index your files first. For Codex and Claude Code:

```bash
codex mcp add local-llm-notebook -- "$(command -v local-llm-notebook)" mcp
claude mcp add --transport stdio local-llm-notebook -- "$(command -v local-llm-notebook)" mcp
```

In Codex for VS Code, OpenCode or another **STDIO** client, set the command to the executable's absolute path and pass `mcp` as the argument. Restart the client. The server exposes `list_notebooks`, `search_documents` and `open_visual`. Ask your agent to cite the file and page, line or timestamp in its answer.

### Update and uninstall

```bash
local-llm-notebook update --check
local-llm-notebook update
local-llm-notebook uninstall --dry-run
local-llm-notebook uninstall
```

`update` installs the latest stable tag and replaces the executable you ran. Reopen the dashboard and restart the MCP client. To uninstall on Unix, close the dashboard and MCP clients and type `DESINSTALAR` when prompted. The command removes the installed executable, managed indexes, preferences and recognized installer assets. Original files, external databases, custom models and shared system packages are preserved. Remove the MCP entry from your client configuration.

### Data and technology

The index uses **SQLite FTS5** for keyword search with **BM25** ranking. On Linux, data lives in `$XDG_DATA_HOME/local-llm-notebook` or `~/.local/share/local-llm-notebook`. Pass `--db PATH` to use a separate database. Indexing and transcription run locally. If your agent uses a hosted model, the returned excerpts may be sent to the provider.

The dashboard uses **Rust**, **Ratatui** and **Crossterm**. The CLI uses **Clap**, and the MCP server uses **RMCP**. See [AGENTS.md](AGENTS.md) for the development and release workflow.

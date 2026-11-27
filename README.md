# local-llm-notebook

[Português](#português) · [English](#english) · [Changelog](CHANGELOG.md) · [MIT](LICENSE)

## Português

Pesquise arquivos locais pelo terminal ou por agentes compatíveis com **MCP stdio**. O Notebook indexa texto, DOCX, PDF, imagens, áudio, vídeo e links públicos, com referências às páginas, linhas ou intervalos de tempo de cada trecho.

### Instalar e abrir

No Ubuntu ou Debian, o instalador prepara o aplicativo, a busca híbrida local, Poppler, Tesseract, FFmpeg e Whisper.cpp.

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

- **`i`** abre a importação. Digite ou cole um caminho ou URL e pressione **Enter**, ou use **F2** para escolher um arquivo e **F3** para escolher uma pasta na janela gráfica. Reimportar uma pasta sincroniza o índice.
- **`/`** pesquisa. **`b`** abre **Notebooks**, **`c`** abre **Configurações** e **`m`** abre **Banco de dados**.
- Em **Configurações → Idioma**, pressione **Enter** para alternar entre **Português** e **English**. A escolha é global e fica salva. A tela também permite escolher o tema, o escopo da busca e os ajustes de indexação.
- Por padrão, a busca consulta todos os cadernos. O escopo salvo vale para o painel, a CLI e o MCP. A importação usa o caderno ativo.

```bash
local-llm-notebook ingest ./documentos
local-llm-notebook search "prazo de reembolso"
local-llm-notebook scope list
local-llm-notebook agents
```

### Sincronizar, filtrar e copiar citações

O seletor gráfico usa **Zenity** no Linux. Se o comando faltar no Ubuntu ou Debian, instale com `sudo apt install zenity`. Em sessões sem interface gráfica, use o campo de caminho ou URL.

```bash
local-llm-notebook folder add ./documentos
local-llm-notebook folder sync
local-llm-notebook folder list
local-llm-notebook search "prazo de reembolso" --format pdf --after 2026-01-01 --cite
```

Importar uma pasta também a cadastra. Pressione **`y`** no painel para sincronizar as pastas do caderno ativo.

Durante a importação, a barra conta os arquivos processados e o painel mostra a etapa atual, como extração, OCR, transcrição ou geração de vetores. Durante o OCR de PDFs ou vídeos, a barra de cima mostra a página ou o quadro em processamento, e a de baixo mostra o total de arquivos. Pressione **x** ou **Ctrl+C** no painel para cancelar toda a operação. O índice volta ao estado anterior e você precisa executar a importação ou sincronização novamente. O relatório separa arquivos atualizados, inalterados, removidos e falhas.

A **Biblioteca** mostra as pastas cadastradas acima dos documentos, com a última sincronização. Em **Documentos**, pressione **Shift+Tab** para focar o painel de pastas. Use **↑/↓** para navegar pela lista, que rola junto com a seleção. **Home** e **End** vão à primeira e à última pasta. Pressione **d** e confirme com **Enter** para cancelar o cadastro da pasta selecionada. A pasta sai da sincronização e os arquivos originais e trechos indexados ficam preservados. Use `--force` para reprocessar a pasta toda. `folder remove ./documentos` cancela o cadastro e mantém os trechos existentes.

Na busca do painel, use `prazo de reembolso format:pdf after:2026-01-01 notebook:principal`. **`x`** copia a citação em terminais compatíveis com OSC 52 ou quando `wl-copy`, `xclip` ou `xsel` estiver disponível no Linux. `--cite` imprime as referências na CLI. `after` é inclusivo e `before` é exclusivo em UTC. A data corresponde à modificação do arquivo ou à importação da URL. Reimporte entradas antigas para preencher essa informação.

### Conectar o MCP

Indexe os arquivos primeiro. Para Codex e Claude Code:

```bash
codex mcp add local-llm-notebook -- "$(command -v local-llm-notebook)" mcp
claude mcp add --transport stdio local-llm-notebook -- "$(command -v local-llm-notebook)" mcp
```

No Codex para VS Code, no OpenCode ou em outro cliente **STDIO**, informe o caminho absoluto do executável como comando e `mcp` como argumento. Reinicie o cliente. O servidor oferece `list_notebooks`, `search_documents` e `open_visual`. Peça ao agente para citar o arquivo e a página, linha ou tempo da resposta.

Use argumentos diferentes por cliente para limitar o acesso. Por exemplo, configure um cliente com `mcp --allow-notebook principal`. Repita `--allow-notebook ID` para autorizar outros cadernos. `scope list` mostra os IDs. O servidor aplica a interseção com o escopo salvo a listagem, busca e prévias. Configure pelo comando de lançamento do cliente.

### Busca híbrida local

O instalador baixa o modelo multilíngue [multilingual-e5-small](https://huggingface.co/intfloat/multilingual-e5-small) e prepara um ambiente Python isolado com PyTorch para CPU. A primeira instalação exige internet. O ambiente e o modelo ocupam cerca de 2 GiB no Linux x86-64. Depois, importar ou sincronizar arquivos gera os vetores pendentes. A CLI, o painel e o MCP combinam automaticamente palavras-chave e similaridade semântica. A busca roda offline e inclui por palavras-chave os trechos que ainda aguardam vetorização.

Para migrar da versão 0.6.0, atualize o executável e prepare os cadernos existentes uma vez.

```bash
local-llm-notebook update && local-llm-notebook setup-hybrid
```

Se você já atualizou pelo painel ou compilou apenas o executável, execute somente `local-llm-notebook setup-hybrid`. No Ubuntu e no Debian, essa etapa usa `python3-venv` e `curl`.

Use `--no-hybrid` no instalador para pular o download inicial. Para buscar somente por palavras-chave em uma instalação com o modelo, use `--lexical` na CLI, `mode:lexical` no painel ou `hybrid: false` no MCP.

### Backup e restauração

```bash
local-llm-notebook backup caderno.zip --notebook principal
local-llm-notebook restore caderno.zip --name "Caderno restaurado"
local-llm-notebook backup caderno-com-fontes.zip --include-files
local-llm-notebook restore caderno-com-fontes.zip --files-dir ./copias
```

Crie `./copias` antes de restaurar com arquivos. A restauração cria outro caderno e mantém os originais. Um backup sem cópias conserva os trechos e as referências, com prefixo `backup:` nos caminhos locais. A prévia visual fica disponível para as cópias restauradas. Cadastre novamente as pastas que quiser sincronizar na nova máquina. Com a busca híbrida instalada, a restauração recria os vetores no destino.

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

On Ubuntu or Debian, the installer sets up the app, local hybrid search, Poppler, Tesseract, FFmpeg and Whisper.cpp.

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

- **`i`** opens import. Type or paste a path or URL and press **Enter**, or use **F2** to pick a file and **F3** to pick a folder in a graphical dialog. Reimporting a folder synchronizes its index.
- **`/`** searches. **`b`** opens **Notebooks**, **`c`** opens **Settings** and **`m`** opens **Database**.
- Open **Settings → Language** and press **Enter** to switch between **English** and **Português**. In the default Portuguese interface, this is **Configurações → Idioma**. The choice is saved for all notebooks. Settings also offers theme, search scope and indexing controls.
- Search covers all notebooks by default. The saved scope applies to the dashboard, CLI and MCP. Imports go into the active notebook.

```bash
local-llm-notebook ingest ./documents
local-llm-notebook search "refund deadline"
local-llm-notebook scope list
local-llm-notebook agents
```

### Sync, filter and copy citations

The graphical picker uses **Zenity** on Linux. If the command is missing on Ubuntu or Debian, install it with `sudo apt install zenity`. In sessions without a graphical desktop, use the path or URL field.

```bash
local-llm-notebook folder add ./documents
local-llm-notebook folder sync
local-llm-notebook folder list
local-llm-notebook search "refund deadline" --format pdf --after 2026-01-01 --cite
```

Importing a folder also registers it. Press **`y`** in the dashboard to sync the active notebook's registered folders.

While importing, the progress bar counts processed files and the dashboard shows the current step, such as extraction, OCR, transcription or embedding. During PDF or video OCR, the top bar shows the current page or frame and the bottom bar shows overall file progress. Press **x** or **Ctrl+C** in the dashboard to cancel the entire operation. The index returns to its previous state and you need to run the import or sync again. The report distinguishes updated, unchanged, removed and failed files.

**Library** shows registered folders and their last sync above the document list. From **Documents**, press **Shift+Tab** to focus the folders panel. Use **↑/↓** to browse. The list scrolls with the selection. **Home** and **End** jump to the first and last folder. Press **d** and confirm with **Enter** to unregister the selected folder. The folder is removed from sync and the original files and indexed excerpts are preserved. Use `--force` to process the whole folder again. `folder remove ./documents` unregisters it and preserves existing excerpts.

In the dashboard, search for `refund deadline format:pdf after:2026-01-01 notebook:principal`. **`x`** copies the citation when the terminal supports OSC 52 or when `wl-copy`, `xclip` or `xsel` is available on Linux. `--cite` prints citations in the CLI. `after` is inclusive and `before` is exclusive in UTC. Dates refer to file modification or URL import. Reimport older entries to populate this information.

### Connect MCP

Index your files first. For Codex and Claude Code:

```bash
codex mcp add local-llm-notebook -- "$(command -v local-llm-notebook)" mcp
claude mcp add --transport stdio local-llm-notebook -- "$(command -v local-llm-notebook)" mcp
```

In Codex for VS Code, OpenCode or another **STDIO** client, set the command to the executable's absolute path and pass `mcp` as the argument. Restart the client. The server exposes `list_notebooks`, `search_documents` and `open_visual`. Ask your agent to cite the file and page, line or timestamp in its answer.

To restrict access, give each client its own launch arguments. For example, configure one client with `mcp --allow-notebook principal`. Repeat `--allow-notebook ID` for more notebooks. Run `scope list` for the IDs. Listing, search and previews use the intersection with the saved scope.

### Local hybrid search

The installer downloads the [multilingual-e5-small](https://huggingface.co/intfloat/multilingual-e5-small) embedding model and sets up an isolated Python environment with CPU PyTorch. The initial install needs internet access. The environment and model use about 2 GiB on x86-64 Linux. Importing or syncing files then generates pending vectors. The CLI, dashboard and MCP automatically combine keyword matches and semantic similarity. Search runs offline and includes excerpts awaiting vectorization through keyword matches.

To migrate from version 0.6.0, update the executable and prepare your existing notebooks once.

```bash
local-llm-notebook update && local-llm-notebook setup-hybrid
```

If you already updated through the dashboard or built only the executable, run `local-llm-notebook setup-hybrid` on its own. On Ubuntu and Debian, this step uses `python3-venv` and `curl`.

Pass `--no-hybrid` to the installer to skip the initial download. To run a keyword-only search with the model installed, use `--lexical` in the CLI, `mode:lexical` in the dashboard or `hybrid: false` in MCP.

### Backup and restore

```bash
local-llm-notebook backup notebook.zip --notebook principal
local-llm-notebook restore notebook.zip --name "Restored notebook"
local-llm-notebook backup notebook-with-sources.zip --include-files
local-llm-notebook restore notebook-with-sources.zip --files-dir ./copies
```

Create `./copies` before restoring a backup with files. Restoring creates a separate notebook and preserves originals. A backup without file copies retains text and citations, with `backup:` on local paths. Visual previews are available for restored copies. Register folders again on the destination machine to resume syncing. With hybrid search installed, restore rebuilds the vectors on the destination.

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

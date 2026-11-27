# Local Notebook

Caderno local de documentos para o terminal. Indexe seus arquivos, explore os trechos encontrados e disponibilize a busca para agentes compatíveis com MCP via `stdio`.

## Instalação

Use o Rust estável com Cargo. Para compilar a partir do código, tenha também um compilador C disponível para o SQLite embutido (`build-essential` no Ubuntu).

```bash
# No diretório do projeto
cargo install --path . --locked
local-notebook --version
```

Depois que o repositório estiver público, será possível instalar diretamente pelo Git. Troque a URL pelo endereço do repositório.

```bash
cargo install --git https://github.com/USUARIO/REPOSITORIO.git --locked
```

Para preparar um executável para distribuição, use `cargo build --release --locked`. No Linux, o binário fica em `target/release/local-notebook`. O comando abaixo instala um binário já compilado no diretório do usuário. `~/.local/bin` precisa estar no `PATH` para rodá-lo pelo nome.

```bash
install -Dm755 ./target/release/local-notebook ~/.local/bin/local-notebook
```

Para habilitar a leitura de PDFs, o OCR e a preparação de áudio e vídeo, instale as ferramentas locais. No Ubuntu:

```bash
sudo apt install poppler-utils tesseract-ocr tesseract-ocr-por tesseract-ocr-eng ffmpeg
```

### Transcrição de áudio e vídeo

Use o [Whisper.cpp](https://github.com/ggml-org/whisper.cpp) e um modelo multilíngue. Depois de obter o código do Whisper.cpp, execute na pasta dele:

```bash
cmake -B build -DCMAKE_BUILD_TYPE=Release -DWHISPER_BUILD_SERVER=OFF
cmake --build build --target whisper-cli --parallel
sh models/download-ggml-model.sh base

export LOCAL_NOTEBOOK_WHISPER_BIN="$PWD/build/bin/whisper-cli"
export LOCAL_NOTEBOOK_WHISPER_MODEL="$PWD/models/ggml-base.bin"
```

O notebook procura `whisper-cli` no `PATH` e, no Linux, busca o modelo `ggml-base.bin` em `~/.local/share/local-notebook/models/`, respeitando `XDG_DATA_HOME`. As variáveis acima permitem usar outras localizações. Configure `LOCAL_NOTEBOOK_ASR_LANG=pt` para fixar português. O padrão é detectar o idioma. O download do modelo é feito uma vez e a transcrição roda localmente.

## Interface de terminal

```bash
local-notebook
```

O painel mostra a biblioteca, os resultados e a prévia do trecho com a fonte. Pressione `i`, digite o caminho de um arquivo ou pasta e confirme com `Enter`. Use `/` para buscar, `Tab` para alternar entre biblioteca e busca, `↑` e `↓` para navegar, `PgUp` e `PgDn` para rolar a prévia e `q` para sair.

Para atualizar uma pasta, indexe o mesmo caminho de novo pelo painel ou pelo comando `ingest`. O notebook percorre as subpastas, adiciona arquivos novos, atualiza os existentes e retira do índice os arquivos que sumiram daquela pasta. Se a extração de um arquivo falhar, os trechos anteriores dele continuam disponíveis e a falha aparece no resumo.

Os comandos avulsos também funcionam em scripts:

```bash
local-notebook ingest ./meus-documentos
local-notebook list
local-notebook search "prazo de reembolso" --limit 3
local-notebook search "prazo de reembolso" --json
local-notebook remove ./meus-documentos/arquivo-antigo.pdf
```

O índice fica no diretório local de dados do usuário. No Linux, o padrão é `$XDG_DATA_HOME/local-notebook/index.sqlite3` ou `~/.local/share/local-notebook/index.sqlite3` quando `XDG_DATA_HOME` não está definido. Use `--db caminho.sqlite3` para escolher outro caderno. Para consultar um índice da versão Python, aponte `--db` para o caminho absoluto do arquivo `.notebook/index.sqlite3` já existente.

A busca por palavras-chave usa SQLite FTS5 e ignora acentos. A ingestão aceita:

| Formato | Conteúdo indexado | Referência |
|---|---|---|
| PDF | Texto selecionável e OCR de páginas escaneadas ou com imagens | Página |
| DOCX | Texto do corpo do documento | Parágrafos |
| TXT, Markdown, RST, CSV, TSV, LOG | Texto UTF-8 | Linhas |
| PNG, JPEG, WebP, TIFF, BMP | Texto reconhecido por OCR | Arquivo e linhas do OCR |
| WAV, MP3, M4A, AAC, FLAC, OGG, Opus, WMA, AIFF | Transcrição da primeira faixa de áudio | Tempo no arquivo |
| MP4, M4V, MOV, MKV, WebM, AVI, MPEG, WMV, M2TS | Transcrição da primeira faixa de áudio e, com Tesseract, OCR de quadros amostrados | Tempo no vídeo |

Documentos e imagens aceitam até 32 MiB. Áudio e vídeo aceitam até 2 GiB e 4 horas. O OCR usa `por+eng` por padrão. Ajuste com `LOCAL_NOTEBOOK_OCR_LANG`. Em PDFs, `LOCAL_NOTEBOOK_PDF_OCR=auto` (padrão) aplica OCR a páginas vazias ou com imagens se Tesseract estiver disponível. Use `all` para processar todas as páginas ou `off` para usar apenas o texto selecionável. O OCR de vídeo usa até 36 quadros, espaçados em pelo menos 30 segundos. O reconhecimento de fala e de texto pode variar com a qualidade do material.

A leitura recursiva ignora arquivos ocultos, links simbólicos e diretórios de dependências ou compilação. Reindexar um arquivo substitui seus trechos após uma extração bem-sucedida. `remove` retira os trechos do índice e preserva o arquivo original.

## MCP no Codex e no Claude Code

O agente inicia `local-notebook mcp` como subprocesso e consulta o índice por entrada e saída padrão, sem abrir portas. A ferramenta `search_documents` recebe `query` e um `limit` opcional de 1 a 10. O agente usa o modelo configurado nele para responder. Se o cliente usa um modelo hospedado, ele pode enviar os trechos consultados ao provedor.

Os resultados de áudio e vídeo incluem `start_ms` e `end_ms`. Para analisar a fonte visual, use `open_visual` com o `path` recebido da busca. Em PDFs, envie também `page`. Em vídeos, envie `at_ms`, por exemplo o `start_ms` retornado na busca. Para imagens, basta o caminho. O cliente precisa aceitar imagens retornadas por ferramentas MCP para encaminhá-las a um modelo com visão.

```bash
NOTEBOOK_BIN="$(command -v local-notebook)"

codex mcp add local-notebook -- "$NOTEBOOK_BIN" mcp
claude mcp add --transport stdio local-notebook -- "$NOTEBOOK_BIN" mcp
```

Execute o comando do Claude Code no projeto em que deseja usar a ferramenta. Para escolher outro índice, acrescente `--db /caminho/indice.sqlite3` aos argumentos do executável. [MCP no Codex](https://developers.openai.com/codex/mcp) · [MCP no Claude Code](https://code.claude.com/docs/en/mcp)

Na sessão do agente, experimente pedir “Use `search_documents` para encontrar o procedimento de reembolso e citar os arquivos consultados.”

## Estrutura do projeto

- `src/cli.rs`, `src/tui/` e `src/mcp.rs` são as três interfaces. O painel separa estado, desenho e tema.
- `src/ingest/` reúne os extratores por formato, a divisão em trechos e os adaptadores de OCR e transcrição.
- `src/store/` mantém o índice SQLite e separa a atualização de pastas das consultas.
- `src/model.rs` contém os tipos usados entre essas camadas. `src/visual.rs` verifica a autorização pelo índice antes de abrir uma fonte visual.
- `src/platform/` concentra o acesso aos arquivos e a execução das ferramentas externas, com limites de tempo e saída e uma lista curta de variáveis de ambiente permitidas.

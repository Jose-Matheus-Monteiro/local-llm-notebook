<div align="center">

# Local Notebook

**Pesquise seus arquivos no terminal e use os trechos como contexto para a sua IA.**

![Rust](https://img.shields.io/badge/Rust-2024-dc6642?style=flat-square&logo=rust&logoColor=white)
![SQLite FTS5](https://img.shields.io/badge/SQLite-FTS5-167eaa?style=flat-square&logo=sqlite&logoColor=white)
![MCP stdio](https://img.shields.io/badge/MCP-stdio-23a47d?style=flat-square)
[![Licença MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-a196ff?style=flat-square)](LICENSE)

[Instalação](#instalação) · [Como usar](#como-usar) · [Conectar um agente](#conectar-um-agente) · [Banco de dados](#banco-de-dados) · [Changelog](CHANGELOG.md)

</div>

![Painel do Local Notebook mostrando uma busca por reembolso, a lista de resultados e a prévia da fonte](docs/terminal.png)

O **Local Notebook** cria um índice pesquisável de documentos, imagens, áudio e vídeo. A busca devolve o trecho e sua localização, como uma página de PDF ou o tempo de uma fala em vídeo. Use o painel para explorar o acervo ou conecte agentes como Codex, Claude Code e OpenCode por **MCP via `stdio`**.

## Instalação

### Instalação completa no Ubuntu e Debian

Na raiz do repositório clonado, rode o comando abaixo.

```bash
bash ./install.sh
```

O instalador prepara Rust e Cargo quando necessário, instala Poppler, Tesseract com português e inglês e FFmpeg, e prepara Whisper.cpp com o modelo multilíngue `tiny`. Ele pede `sudo` para os pacotes do APT quando precisar. O executável fica em `~/.local/bin` e os componentes de transcrição ficam no diretório local de dados. O instalador adiciona o diretório do executável ao `PATH` para novas sessões Bash e Zsh. Use `--no-path` para gerenciar o seu `PATH` manualmente.

Depois de instalar, abra um novo terminal em qualquer pasta e execute o comando abaixo.

```bash
local-notebook start
```

### Instalação manual com Cargo

Tenha **Rust estável 1.89 ou mais recente**, **Cargo**, **Git** e um **compilador C** para compilar o SQLite embutido. No Ubuntu, o pacote `build-essential` fornece o compilador. O projeto foi validado no Linux.

```bash
cargo install --git https://github.com/Jose-Matheus-Monteiro/local-llm-notebook.git --locked
local-notebook --version
```

Se já tiver clonado o projeto, instale a partir da raiz com `cargo install --path . --locked`. O Cargo normalmente instala o comando em `~/.cargo/bin`. Inclua essa pasta no `PATH` se o terminal não encontrar `local-notebook`.

<details>
<summary>Compilar e executar direto do repositório</summary>

```bash
cargo build --release --locked
./target/release/local-notebook start
```

No Linux, você também pode copiar esse binário para `~/.local/bin` com `install -Dm755 ./target/release/local-notebook ~/.local/bin/local-notebook`.

</details>

### Requisitos por formato

TXT, Markdown, RST, CSV, TSV, LOG e DOCX funcionam com o binário instalado. Adicione os componentes abaixo conforme o material que você vai indexar.

| Para trabalhar com | Instale |
| --- | --- |
| PDF com texto selecionável e prévia da página | **Poppler** (`pdftotext`, `pdfimages` e `pdftoppm`) |
| Imagens e PDFs escaneados ou com capturas de tela | **Tesseract** e os modelos dos idiomas desejados |
| Áudio e vídeo, incluindo transcrição | **FFmpeg** (`ffmpeg` e `ffprobe`), **Whisper.cpp** e um modelo Whisper |
| Quadros de vídeo | **FFmpeg** para abrir quadros e **Tesseract** para pesquisar o texto deles |

No Ubuntu, para instalar Poppler, Tesseract com português e inglês e FFmpeg, use o comando abaixo.

```bash
sudo apt install poppler-utils tesseract-ocr tesseract-ocr-por tesseract-ocr-eng ffmpeg
```

<details>
<summary>Configurar a transcrição local com Whisper.cpp</summary>

Com Git, CMake e um compilador C/C++, compile o `whisper-cli` e baixe o modelo multilíngue `base` uma vez.

```bash
git clone https://github.com/ggml-org/whisper.cpp.git
cd whisper.cpp
cmake -B build -DCMAKE_BUILD_TYPE=Release -DWHISPER_BUILD_SERVER=OFF
cmake --build build --target whisper-cli --parallel
sh models/download-ggml-model.sh base

export LOCAL_NOTEBOOK_WHISPER_BIN="$PWD/build/bin/whisper-cli"
export LOCAL_NOTEBOOK_WHISPER_MODEL="$PWD/models/ggml-base.bin"
```

Essas variáveis valem no terminal atual. Por padrão, o notebook procura `whisper-cli` no diretório de dados da aplicação e depois no `PATH`. Na subpasta `models/`, ele prefere `ggml-base.bin` e usa `ggml-tiny.bin` quando o base não está disponível. `LOCAL_NOTEBOOK_ASR_LANG=pt` fixa português. O padrão é detectar o idioma. A transcrição roda localmente. [Documentação do Whisper.cpp](https://github.com/ggml-org/whisper.cpp)

</details>

## Como usar

```bash
local-notebook ingest ./meus-documentos
local-notebook search "prazo de reembolso"
local-notebook start
```

O último comando abre o painel. Pressione **`i`** para informar um arquivo ou uma pasta, **`/`** para buscar e **`a`** para ver os agentes conectados. Use **`Tab`** para alternar entre as telas, **`↑` / `↓`** para navegar, **`PgUp` / `PgDn`** para rolar a prévia e **`q`** para sair.

O rato mascote, desenhado com pontos, corre da esquerda para a direita durante os 2,4 segundos da abertura. Os atalhos ficam disponíveis quando a abertura termina. Use `LOCAL_NOTEBOOK_NO_ANIMATION=1 local-notebook start` para ver a abertura com o mascote parado.

Ao confirmar um caminho de importação, o painel abre uma tela com a barra de progresso, o arquivo atual e os totais de arquivos indexados, trechos, falhas e remoções. Selecione um item com **`↑` / `↓`** para ver o caminho e o resultado. O relatório permanece aberto ao terminar. Pressione **`Esc`** para voltar. Se voltar durante a importação, ela continua em segundo plano e **`i`** reabre o relatório. No terminal, `ingest` exibe o resumo direto quando termina antes da primeira atualização de progresso.

Os detalhes do arquivo mostram tamanho, duração do processamento, quantidade de texto extraído e a ferramenta usada. Conforme o formato, mostram também páginas de PDF, atividade de OCR, quadros de vídeo ou o modelo e o idioma da transcrição. Use **`PgUp` / `PgDn`** para rolar. Para desindexar, selecione o documento na **Biblioteca**, pressione **`d`** ou **Delete** e confirme com **Enter**. O arquivo original é preservado e volta ao índice se você importar o arquivo ou a pasta dele novamente.

**Para atualizar uma pasta, execute `ingest` no mesmo caminho novamente.** A leitura é recursiva. Arquivos novos entram no índice, os existentes são atualizados e os removidos da pasta saem do índice. Se a extração de um arquivo falhar, sua versão anterior continua pesquisável.

| Comando | Uso |
| --- | --- |
| `local-notebook list` | Lista os arquivos indexados |
| `local-notebook agents` | Mostra as sessões ativas do MCP; use `--json` para scripts |
| `local-notebook search "termo" --limit 3` | Retorna até três trechos com fontes |
| `local-notebook search "termo" --json` | Emite resultados JSON para scripts |
| `local-notebook remove ./documento.pdf` | Retira o arquivo do índice e preserva o original |
| `local-notebook --db ./projeto.sqlite3 ingest ./docs` | Indexa em um caderno separado |
| `local-notebook --help` | Mostra os comandos e opções |

### O que pode ser pesquisado

| Arquivos | O que a busca retorna |
| --- | --- |
| TXT, Markdown, RST, CSV, TSV e LOG em UTF-8 | Texto e número das linhas |
| DOCX | Texto do corpo e número dos parágrafos |
| PDF | Texto selecionável ou reconhecido por OCR e número da página |
| PNG, JPEG, WebP, TIFF e BMP | Texto reconhecido por OCR |
| WAV, MP3, M4A, AAC, FLAC, OGG, Opus, WMA e AIFF | Fala transcrita e tempo no arquivo |
| MP4, M4V, MOV, MKV, WebM, AVI, MPEG, WMV e M2TS | Fala transcrita e, com OCR, texto de quadros amostrados, com tempo no vídeo |

Documentos e imagens aceitam até **32 MiB**. Áudio e vídeo aceitam até **2 GiB** e **4 horas**. A transcrição usa a primeira faixa de áudio. O OCR de vídeo usa até **36 quadros**, espaçados em pelo menos **30 segundos**.

O OCR usa português e inglês. Altere com `LOCAL_NOTEBOOK_OCR_LANG`. `LOCAL_NOTEBOOK_PDF_OCR=auto` aplica OCR a páginas vazias ou com imagens quando o Tesseract está disponível. Use `all` em todas as páginas ou `off` para aproveitar apenas o texto selecionável. Reindexe os arquivos depois de habilitar OCR ou transcrição para incluir o conteúdo reconhecido.

### Ajustes de indexação local

| Variável | Efeito |
| --- | --- |
| `LOCAL_NOTEBOOK_PDF_OCR` | `auto` por padrão, `all` para analisar todas as páginas ou `off` para usar só o texto nativo do PDF |
| `LOCAL_NOTEBOOK_OCR_LANG` | Idiomas instalados do Tesseract, como `por`, `eng` ou `por+eng` |
| `LOCAL_NOTEBOOK_ASR_LANG` | `auto` por padrão ou um idioma fixo da fala, como `pt` |
| `LOCAL_NOTEBOOK_WHISPER_MODEL` | Caminho para o modelo local usado na transcrição de áudio e vídeo |

O índice e a busca usam SQLite FTS5 com BM25, sem serviços pagos. Os trechos têm até 1.000 caracteres e sobreposição de 120, definidos no código. O modelo Whisper atua na transcrição. Para aplicar ajustes, inicie o painel com as variáveis desejadas e reindexe o material.

## Conectar um agente

Indexe seus arquivos primeiro. O agente inicia `local-notebook mcp` como subprocesso e conversa por entrada e saída padrão, sem abrir uma porta de rede. O agente usa o modelo que você configurar nele para interpretar os resultados.

### Codex

```bash
codex mcp add local-notebook -- "$(command -v local-notebook)" mcp
codex mcp list
```

Abra uma nova sessão do Codex e use `/mcp` no terminal para conferir a conexão. Se você usa apenas a extensão do VS Code, adicione um servidor **STDIO** nas configurações de MCP da extensão. Informe o caminho absoluto do binário como comando e `mcp` como argumento, depois reinicie a extensão. [Documentação do Codex](https://developers.openai.com/codex/mcp)

### Claude Code

No terminal, na pasta do projeto em que você quer usar a ferramenta, execute os comandos abaixo.

```bash
claude mcp add --transport stdio local-notebook -- "$(command -v local-notebook)" mcp
claude mcp list
```

Para disponibilizar o servidor em outros projetos da sua conta, acrescente `--scope user` antes de `local-notebook` no comando de configuração. [Documentação do Claude Code](https://code.claude.com/docs/en/mcp)

### OpenCode v2

```bash
opencode mcp add local-notebook -- "$(command -v local-notebook)" mcp
opencode mcp list
```

Selecione no OpenCode um modelo com suporte a chamadas de ferramentas. Isso também permite usar um modelo local configurado no cliente. [Documentação do OpenCode](https://opencode.ai/docs/mcp-servers/)

### Ver os agentes conectados

Com o cliente aberto, rode `local-notebook agents` em outro terminal ou pressione **`a`** no painel. A lista mostra as sessões MCP ativas neste usuário com o nome e a versão informados pelo cliente. As sessões somem quando a conexão termina. O instalador prepara o notebook; registre cada agente que quiser usar com os comandos acima.

### Testar a integração

> Segundo os meus documentos do Local Notebook, qual é o prazo de reembolso? Cite o arquivo e a página ou linha que sustenta a resposta.

O servidor expõe duas ferramentas.

| Ferramenta | Entrada e resultado |
| --- | --- |
| `search_documents` | Recebe `query` e um `limit` opcional de 1 a 10. Retorna texto, caminho e página, linhas ou `start_ms` / `end_ms` |
| `open_visual` | Recebe o `path` retornado pela busca e, para PDF, `page`, ou para vídeo, `at_ms`. Retorna a imagem se a fonte estiver no índice |

Para outro cliente MCP, use o caminho absoluto do executável como comando e `mcp` como argumento. Para consultar um caderno específico, passe `--db /caminho/indice.sqlite3 mcp` como argumentos. A análise visual depende de o cliente aceitar imagens de ferramentas MCP e disponibilizá-las a um modelo com visão.

## Banco de dados

O índice é um arquivo **SQLite embutido**, sem serviço separado. No Linux, o banco fica em `$XDG_DATA_HOME/local-notebook/index.sqlite3` ou, quando a variável está ausente, em `~/.local/share/local-notebook/index.sqlite3`. Use `--db` para escolher outro. Um índice da versão Python pode ser aberto apontando `--db` para o arquivo `.notebook/index.sqlite3` existente.

A tabela virtual `chunks` usa **FTS5** para indexar trechos e nomes de arquivo. A busca é por palavras-chave, ignora acentos e ordena os resultados com **BM25**. Cada trecho carrega o caminho e a página, linhas ou intervalo de tempo correspondente. Os arquivos originais ficam nos seus caminhos, de onde o agente pode pedir uma prévia visual. [Documentação do SQLite FTS5](https://sqlite.org/fts5.html)

A extração e a indexação ocorrem localmente. Se o agente usa um modelo hospedado, os trechos e imagens retornados pela ferramenta podem ser enviados ao provedor do modelo.

## Tecnologias e arquitetura

```mermaid
flowchart LR
    A["Arquivos locais"] --> B["Extração de texto, OCR e transcrição"]
    B --> C[("SQLite FTS5")]
    C --> D["Busca no terminal"]
    C --> E["Busca via MCP stdio"]
    E --> F["Codex, Claude Code ou OpenCode"]
```

| Camada | Tecnologia |
| --- | --- |
| Linguagem e distribuição | **Rust** e **Cargo** |
| Interface | **Clap** para comandos, **Ratatui** e **Crossterm** para o painel |
| Integração com agentes | **RMCP** e **Tokio**, com transporte **MCP stdio** |
| Persistência e busca | **SQLite**, **FTS5** e **rusqlite** |
| Extração e mídia | **Poppler**, **Tesseract**, **FFmpeg** e **Whisper.cpp** |

O código fica em `src/cli.rs`, `src/tui/` e `src/mcp.rs` para as interfaces, `src/ingest/` para extração, `src/store/` para o índice e `src/platform/` para acesso a arquivos e execução de ferramentas externas. `src/visual.rs` limita a prévia a caminhos do índice.

## Desenvolvimento

Use `develop` para preparar mudanças. `main` contém a versão estável. Valide as alterações antes de enviá-las.

```bash
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

O [AGENTS.md](AGENTS.md) descreve o fluxo de publicação. O [CHANGELOG.md](CHANGELOG.md) registra as mudanças por versão. O projeto é distribuído sob a [licença MIT](LICENSE).

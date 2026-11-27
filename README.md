<div align="center">

# local-llm-notebook

**Pesquise seus arquivos no terminal e use os trechos como contexto para a sua IA.**

![Rust](https://img.shields.io/badge/Rust-2024-dc6642?style=flat-square&logo=rust&logoColor=white)
![SQLite FTS5](https://img.shields.io/badge/SQLite-FTS5-167eaa?style=flat-square&logo=sqlite&logoColor=white)
![MCP stdio](https://img.shields.io/badge/MCP-stdio-23a47d?style=flat-square)
[![Licença MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-a196ff?style=flat-square)](LICENSE)

[Instalação](#instalação) · [Como usar](#como-usar) · [Conectar um agente](#conectar-um-agente) · [Banco de dados](#banco-de-dados) · [Changelog](CHANGELOG.md)

</div>

![Painel do local-llm-notebook mostrando uma busca por reembolso, a lista de resultados e a prévia da fonte](docs/terminal.png)

O **local-llm-notebook** cria um índice pesquisável de documentos, imagens, áudio, vídeo e links públicos. A busca devolve o trecho e sua fonte, como uma página de PDF, o tempo de uma fala ou o endereço de uma página web. Use o painel para explorar o acervo ou conecte agentes como Codex, Claude Code e OpenCode por **MCP via `stdio`**.

## Instalação

### Instalação completa no Ubuntu e Debian

Para instalar sem clonar o repositório, baixe e execute o instalador.

```bash
curl -fsSLo local-llm-notebook-install.sh https://raw.githubusercontent.com/Jose-Matheus-Monteiro/local-llm-notebook/main/install.sh
bash local-llm-notebook-install.sh
```

Se já tiver o repositório clonado, rode o instalador na raiz do projeto.

```bash
bash ./install.sh
```

O instalador prepara Rust e Cargo quando necessário, instala Poppler, Tesseract com português e inglês e FFmpeg, e prepara Whisper.cpp com o modelo multilíngue `tiny`. Ele pede `sudo` para os pacotes do APT quando precisar. O executável fica em `~/.local/bin` e os componentes de transcrição ficam no diretório local de dados. O instalador adiciona o diretório do executável ao `PATH` para novas sessões Bash e Zsh. Use `--no-path` para gerenciar o seu `PATH` manualmente.

Depois de instalar, abra um novo terminal em qualquer pasta e execute o comando abaixo.

```bash
local-llm-notebook start
```

Ao atualizar uma instalação anterior, execute o instalador a partir do repositório e aponte o cliente MCP para o novo executável. Os cadernos existentes são aproveitados automaticamente. As variáveis com o prefixo anterior continuam aceitas, com prioridade para `LOCAL_LLM_NOTEBOOK_*`.

### Instalação manual com Cargo

Tenha **Rust estável 1.89 ou mais recente**, **Cargo**, **Git** e um **compilador C** para compilar o SQLite embutido. No Ubuntu, o pacote `build-essential` fornece o compilador. O projeto foi validado no Linux.

```bash
cargo install --git https://github.com/Jose-Matheus-Monteiro/local-llm-notebook.git --locked
local-llm-notebook --version
```

Se já tiver clonado o projeto, instale a partir da raiz com `cargo install --path . --locked`. O Cargo normalmente instala o comando em `~/.cargo/bin`. Inclua essa pasta no `PATH` se o terminal não encontrar `local-llm-notebook`.

<details>
<summary>Compilar e executar direto do repositório</summary>

```bash
cargo build --release --locked
./target/release/local-llm-notebook start
```

No Linux, você também pode copiar esse binário para `~/.local/bin` com `install -Dm755 ./target/release/local-llm-notebook ~/.local/bin/local-llm-notebook`.

</details>

### Desinstalar

Feche o painel e os clientes MCP. Para revisar os caminhos e depois confirmar a desinstalação:

```bash
local-llm-notebook uninstall --dry-run
local-llm-notebook uninstall
```

Digite `DESINSTALAR` quando o comando pedir confirmação. Ele remove o executável instalado, os bancos SQLite gerenciados, as preferências de busca e aparência, os registros locais de sessão, o Whisper e o modelo reconhecidos da instalação, além do bloco de PATH que o instalador adicionou. Bancos indicados por `--db` fora da pasta gerenciada, documentos originais, modelos personalizados e pacotes compartilhados do sistema são preservados. Remova a entrada do MCP na configuração do cliente que você usou.

## Atualizar o aplicativo

O painel mostra a versão instalada no cabeçalho e verifica novas versões ao abrir. Se encontrar uma publicação mais recente, exibe **Sim** e **Não**. **Não** vem selecionado. Escolha **Sim** para instalar e reabrir o painel com a nova versão. Se a verificação falhar, o painel abre normalmente e a busca local continua disponível.

Para atualizar pelo terminal, use o comando abaixo.

```bash
local-llm-notebook update
```

O comando consulta as tags estáveis `vX.Y.Z` no GitHub. Quando há uma versão mais recente, o Cargo baixa o código e compila com as dependências travadas daquela versão. O executável atual só é substituído depois da compilação e da conferência da versão. Use `local-llm-notebook update --check` para consultar sem instalar.

O atualizador usa Git, Cargo e o compilador preparados pela instalação. Os índices, as configurações, os modelos e os pacotes do sistema permanecem na instalação existente. Reabra o painel e reinicie o cliente MCP para carregar a nova versão. Se a sua versão ainda não tiver o comando `update`, execute o instalador uma vez para recebê-lo.

### Requisitos por formato

TXT, Markdown, RST, CSV, TSV, LOG e DOCX funcionam com o binário instalado. Adicione os componentes abaixo conforme o material que você vai indexar.

| Para trabalhar com | Instale |
| --- | --- |
| Links públicos | **curl** e certificados CA do sistema |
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

export LOCAL_LLM_NOTEBOOK_WHISPER_BIN="$PWD/build/bin/whisper-cli"
export LOCAL_LLM_NOTEBOOK_WHISPER_MODEL="$PWD/models/ggml-base.bin"
```

Essas variáveis valem no terminal atual. Por padrão, o notebook procura `whisper-cli` no diretório de dados da aplicação e depois no `PATH`. Na subpasta `models/`, ele prefere `ggml-base.bin` e usa `ggml-tiny.bin` quando o base não está disponível. `LOCAL_LLM_NOTEBOOK_ASR_LANG=pt` fixa português. O padrão é detectar o idioma. A transcrição roda localmente. [Documentação do Whisper.cpp](https://github.com/ggml-org/whisper.cpp)

</details>

## Como usar

```bash
local-llm-notebook ingest ./meus-documentos
local-llm-notebook search "prazo de reembolso"
local-llm-notebook start
```

O último comando abre o painel. Pressione **`i`** para informar um arquivo ou uma pasta, **`/`** para buscar e **`a`** para focar os agentes conectados. **Tab** percorre **Caderno**, **Documentos** e **Agentes MCP** na Biblioteca, passa por **Busca**, **Notebooks**, **Configurações** e **Banco de dados**, e volta à Biblioteca. As abas abrem ao navegar com **Tab**. Use **`l`** para **Biblioteca**, **`p`** para **Busca**, **`b`** para **Notebooks**, **`c`** para **Configurações** e **`m`** para **Banco de dados**. Na Busca, **`/`** abre o campo da consulta. **Shift+Tab** percorre o mesmo ciclo no sentido inverso. O título com **`*`** indica qual painel recebe as setas. Use **PgUp/PgDn** para rolar os detalhes, a prévia ou a lista de sessões e **`q`** para sair.

A aba **Banco de dados** mostra o índice ativo, a quantidade de documentos e trechos, as páginas do SQLite e os tamanhos do banco e dos arquivos auxiliares. Use **`r`** para atualizar as estatísticas e **↑/↓** ou **PgUp/PgDn** para rolar.

O indicador **Disco ocupado** soma o executável em uso, a pasta de dados do aplicativo com os índices e modelos, modelos configurados fora dela e os arquivos locais indexados. Um mesmo arquivo indexado em dois cadernos entra uma vez. Importações por URL ocupam espaço nos índices. Com `--db`, a medição usa as fontes do banco indicado e os arquivos do aplicativo. Dependências compartilhadas do sistema e arquivos de desenvolvimento ficam fora do total. No Unix, a medição usa os blocos alocados para os arquivos.

No Linux, a RAM exibida é a memória residente do próprio painel. Servidores MCP e ferramentas de OCR e transcrição executam em processos separados.

O rato mascote, desenhado com pontos, corre da esquerda para a direita durante os 2,4 segundos da abertura. Os atalhos ficam disponíveis quando a abertura termina. Use `LOCAL_LLM_NOTEBOOK_NO_ANIMATION=1 local-llm-notebook start` para ver a abertura com o mascote parado.

### Gerenciar cadernos

No topo da **Biblioteca** ficam a lista de cadernos, o indicador **ativo** e os detalhes do caderno em foco. Pressione **←** para focar a lista, use **↑/↓** para conferir outro caderno e pressione **Enter** para abri-lo. **→** ou **Esc** volta aos documentos do caderno atual. Use **PgUp/PgDn** para rolar objetivos mais longos.

Abra o painel com `local-llm-notebook start` e use **`b notebooks`** para abrir **Cadernos**. Use **`n`** para criar, **Enter** para abrir, **`e`** para editar nome e objetivo e **`d`** para excluir. Na edição, Enter passa do nome para o objetivo e salva ao confirmar o objetivo. Use **Esc** para voltar ou cancelar.

Cada caderno tem seu próprio índice e configurações. Na lista, os detalhes mostram a data de criação, a última modificação, o objetivo e o caminho do banco. A data de modificação acompanha alterações de nome, objetivo ou configurações, bem como documentos indexados ou desindexados. O índice já existente aparece como **Principal**, com datas iniciais obtidas do arquivo do SQLite quando disponíveis.

Ao confirmar a exclusão, o caderno sai da lista e todos os seus trechos e configurações são removidos. Os arquivos originais são preservados. Um marcador local impede que uma sessão com o caminho antigo volte a gravar nesse índice.

O caderno marcado como **ativo** recebe as importações do painel. Os comandos `ingest`, `list` e `remove` usam o **Principal** por padrão. Para apontar diretamente a outro banco, copie o caminho em **Banco para --db**. O painel aberto com `--db` também trabalha diretamente com esse banco. Para gerenciar o catálogo, abra o painel sem `--db`.

### Escopo da busca

Por padrão, a busca do painel, da CLI e do MCP consulta **Todos os cadernos**. No painel, pressione **`c`** para abrir **Configurações**, selecione **Escopo da busca** e pressione **Enter**. Escolha **Todos os cadernos** ou um caderno específico e pressione **Enter** para salvar. O atalho **`s`** na Biblioteca ou na Busca também abre esse seletor. O escopo aparece no cabeçalho e vale para as próximas consultas, inclusive em uma sessão MCP já em execução. A busca informa o caderno de origem de cada trecho.

```bash
local-llm-notebook scope show
local-llm-notebook scope list
local-llm-notebook scope set "ROIT"
local-llm-notebook scope set all
local-llm-notebook search "rastreabilidade" --notebook "ROIT"
```

Use o ID de `scope list` quando houver nomes repetidos. `--notebook` limita uma consulta aos cadernos permitidos pelo escopo salvo. Se o caderno selecionado for excluído, escolha um novo escopo para voltar a receber resultados. Com `--db`, a busca usa o banco indicado. A troca de escopo aproveita os índices existentes.

Ao confirmar um caminho de importação, o painel abre uma tela com a barra de progresso, o arquivo atual e os totais de arquivos indexados, trechos, falhas e remoções. Selecione um item com **`↑` / `↓`** para ver o caminho e o resultado. O relatório permanece aberto ao terminar. Pressione **`Esc`** para voltar. Se voltar durante a importação, ela continua em segundo plano e **`i`** reabre o relatório. No terminal, `ingest` exibe o resumo direto quando termina antes da primeira atualização de progresso.

Os detalhes do arquivo mostram tamanho, duração do processamento, quantidade de texto extraído e a ferramenta usada. Conforme o formato, mostram também páginas de PDF, atividade de OCR, quadros de vídeo ou o modelo e o idioma da transcrição. Use **`PgUp` / `PgDn`** para rolar. Para desindexar, selecione o documento na **Biblioteca**, pressione **`d`** ou **Delete** e confirme com **Enter**. O arquivo original é preservado e volta ao índice se você importar o arquivo ou a pasta dele novamente.

**Para atualizar uma pasta, execute `ingest` no mesmo caminho novamente.** A leitura é recursiva. Arquivos novos entram no índice, os existentes são atualizados e os removidos da pasta saem do índice. Se a extração de um arquivo falhar, sua versão anterior continua pesquisável.

### Importar links públicos

No painel, pressione **`i`**, cole a URL HTTP ou HTTPS e pressione **Enter**. Também é possível importar pela CLI.

```bash
local-llm-notebook ingest "https://example.org/"
local-llm-notebook search "example"
local-llm-notebook remove "https://example.org/"
```

São aceitas páginas HTML, links de texto simples e links diretos para PDF, com até **8 MiB** por resposta. O notebook faz uma requisição ao endereço público com `curl`. Em HTML, extrai o conteúdo principal quando presente e ignora elementos como scripts, navegação e rodapé. Páginas que exigem login ou carregam o texto somente via JavaScript precisam ser exportadas antes da importação.

A URL informada identifica a fonte no índice e é retornada também pelo MCP. Reimportar o mesmo endereço atualiza os trechos. Se o download ou a extração falhar, a versão anterior fica disponível. Depois de importar, a busca usa os trechos locais. O notebook consulta o link informado e seus redirecionamentos, sem percorrer os links da página.

| Comando | Uso |
| --- | --- |
| `local-llm-notebook list` | Lista os arquivos indexados |
| `local-llm-notebook agents` | Mostra as sessões ativas do MCP; use `--json` para scripts |
| `local-llm-notebook search "termo" --limit 3` | Retorna até três trechos com fontes |
| `local-llm-notebook search "termo" --json` | Emite resultados JSON para scripts |
| `local-llm-notebook remove ./documento.pdf` | Retira o arquivo do índice e preserva o original |
| `local-llm-notebook --db ./projeto.sqlite3 ingest ./docs` | Indexa em um caderno separado |
| `local-llm-notebook --help` | Mostra os comandos e opções |

### O que pode ser pesquisado

| Arquivos | O que a busca retorna |
| --- | --- |
| TXT, Markdown, RST, CSV, TSV e LOG em UTF-8 | Texto e número das linhas |
| DOCX | Texto do corpo e número dos parágrafos |
| PDF | Texto selecionável ou reconhecido por OCR e número da página |
| PNG, JPEG, WebP, TIFF e BMP | Texto reconhecido por OCR |
| WAV, MP3, M4A, AAC, FLAC, OGG, Opus, WMA e AIFF | Fala transcrita e tempo no arquivo |
| MP4, M4V, MOV, MKV, WebM, AVI, MPEG, WMV e M2TS | Fala transcrita e, com OCR, texto de quadros amostrados, com tempo no vídeo |

Documentos e imagens aceitam até **32 MiB**. Áudio e vídeo aceitam até **2 GiB** e **4 horas**. A transcrição usa a primeira faixa de áudio. O OCR de vídeo usa até **36 quadros**, com intervalo mínimo padrão de **30 segundos**.

### Ajustes de indexação local

Em **Configurações → Tema**, pressione **Enter** para alternar entre **Claro** e **Escuro**. A escolha vale para todos os cadernos e é salva na hora. O padrão é **Escuro**. Com `NO_COLOR` ou `TERM=dumb`, o painel usa as cores do terminal.

Pressione **`c`** no painel para abrir **Configurações**. Use **↑/↓** para selecionar um ajuste e **PgUp/PgDn** para rolar a explicação. Nos ajustes de indexação, pressione **Enter** para editar ou alternar, **`s`** para salvar e **Esc** para voltar. Durante a edição, **Ctrl+U** limpa o campo. As preferências de indexação ficam no SQLite do caderno e valem também para `ingest` com o mesmo banco. Use `--db` para manter ajustes diferentes em cadernos separados.

| Ajuste | Padrão | Efeito e arquivos a reindexar |
| --- | --- | --- |
| OCR de PDF | `auto` | Analisa páginas vazias ou com imagens quando o Tesseract está disponível. `all` analisa todas as páginas. `off` usa só o texto nativo. Reindexe os PDFs afetados. |
| Idiomas do OCR | `por+eng` | Escolhe os idiomas instalados no Tesseract. Reindexe imagens, PDFs e vídeos em que o OCR for usado. |
| Idioma da fala | `auto` | Detecta o idioma ou aceita um código como `pt`. Reindexe áudios e vídeos com fala. |
| Modelo Whisper | Automático | Escolhe um arquivo GGML local. Campo vazio procura `base` e depois `tiny` no diretório de dados. Reindexe áudios e vídeos com fala. |
| Tamanho dos trechos | 1.000 caracteres | Aceita 256 a 4.000. Trechos menores dão retornos mais focados, e maiores carregam mais contexto. Reindexe os arquivos para aplicar. |
| Sobreposição | 120 caracteres | Repete parte de um trecho no seguinte. Aceita zero ou um valor menor que a metade do tamanho do trecho. Valores maiores podem aumentar o índice. Reindexe os arquivos para aplicar. |
| OCR de vídeo | Ligado | Lê o texto visível em quadros. A transcrição de fala continua disponível ao desligar. Reindexe os vídeos. |
| Intervalo de vídeo | 30 segundos | Define o intervalo mínimo de 5 a 300 segundos. Em vídeos longos, a amostragem pode espaçar mais os quadros para respeitar o limite de 36. Reindexe os vídeos com OCR. |

**Salvar não modifica os trechos existentes.** Reimporte o arquivo ou a pasta para aplicar os ajustes ao conteúdo já indexado. Se a extração falhar, os trechos antigos desse arquivo continuam pesquisáveis. Tudo roda localmente com SQLite FTS5 e BM25, e o Whisper atua na transcrição.

As variáveis `LOCAL_LLM_NOTEBOOK_PDF_OCR`, `LOCAL_LLM_NOTEBOOK_OCR_LANG`, `LOCAL_LLM_NOTEBOOK_ASR_LANG` e `LOCAL_LLM_NOTEBOOK_WHISPER_MODEL` têm prioridade sobre as preferências salvas. A tela identifica esses valores como definidos pelo ambiente. Para editar um deles no caderno, abra o painel sem a variável correspondente.

## Conectar um agente

Indexe seus arquivos primeiro. O agente inicia `local-llm-notebook mcp` como subprocesso e conversa por entrada e saída padrão, sem abrir uma porta de rede. O agente usa o modelo que você configurar nele para interpretar os resultados.

### Codex

```bash
codex mcp add local-llm-notebook -- "$(command -v local-llm-notebook)" mcp
codex mcp list
```

Abra uma nova sessão do Codex e use `/mcp` no terminal para conferir a conexão. Se você usa apenas a extensão do VS Code, adicione um servidor **STDIO** nas configurações de MCP da extensão. Informe o caminho absoluto do binário como comando e `mcp` como argumento, depois reinicie a extensão. [Documentação do Codex](https://developers.openai.com/codex/mcp)

### Claude Code

No terminal, na pasta do projeto em que você quer usar a ferramenta, execute os comandos abaixo.

```bash
claude mcp add --transport stdio local-llm-notebook -- "$(command -v local-llm-notebook)" mcp
claude mcp list
```

Para disponibilizar o servidor em outros projetos da sua conta, acrescente `--scope user` antes de `local-llm-notebook` no comando de configuração. [Documentação do Claude Code](https://code.claude.com/docs/en/mcp)

### OpenCode v2

```bash
opencode mcp add local-llm-notebook -- "$(command -v local-llm-notebook)" mcp
opencode mcp list
```

Selecione no OpenCode um modelo com suporte a chamadas de ferramentas. Isso também permite usar um modelo local configurado no cliente. [Documentação do OpenCode](https://opencode.ai/docs/mcp-servers/)

### Ver os agentes conectados

A **Biblioteca** atualiza o painel **Agentes MCP** conforme as sessões deste usuário entram e saem. O painel mostra o nome e a versão informados pelo cliente, o transporte e o PID do servidor. Em terminais estreitos, a seção fica abaixo dos documentos. Use **Tab** ou **`a`** para focar a coluna, **↑/↓** para selecionar outra sessão e **Esc** para voltar aos documentos. A lista acompanha a seleção quando houver mais sessões do que espaço visível. Para consultar fora do painel, rode `local-llm-notebook agents`.

### Testar a integração

> Segundo os meus documentos do local-llm-notebook, qual é o prazo de reembolso? Cite o arquivo e a página ou linha que sustenta a resposta.

O servidor expõe estas ferramentas.

| Ferramenta | Entrada e resultado |
| --- | --- |
| `list_notebooks` | Lista os cadernos disponíveis no escopo salvo e seus IDs |
| `search_documents` | Recebe `query`, `limit` de 1 a 10 e um `notebook` opcional. Retorna texto, caderno, caminho e página, linhas ou `start_ms` / `end_ms` |
| `open_visual` | Recebe o `path` retornado pela busca e, para PDF, `page`, ou para vídeo, `at_ms`. Pode receber o ID do caderno em `notebook` e exige que a fonte esteja no escopo atual |

Para outro cliente MCP, use o caminho absoluto do executável como comando e `mcp` como argumento. Esse modo usa o escopo salvo. Para fixar a sessão em um banco, passe `--db /caminho/indice.sqlite3 mcp`. A análise visual depende de o cliente aceitar imagens de ferramentas MCP e disponibilizá-las a um modelo com visão.

## Banco de dados

O índice é um arquivo **SQLite embutido**, sem serviço separado. Em uma instalação nova no Linux, o banco fica em `$XDG_DATA_HOME/local-llm-notebook/index.sqlite3` ou, quando a variável está ausente, em `~/.local/share/local-llm-notebook/index.sqlite3`. Se existir apenas a pasta de dados da instalação anterior, o aplicativo continua a usá-la, incluindo os cadernos, as preferências e os modelos de transcrição. Use `--db` para escolher outro banco. Um índice da versão Python pode ser aberto apontando `--db` para o arquivo `.notebook/index.sqlite3` existente.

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

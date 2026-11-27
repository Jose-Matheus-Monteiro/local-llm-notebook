# Changelog

Mudanças do local-llm-notebook que afetam quem usa, instala ou mantém o projeto. As versões seguem o formato `MAJOR.MINOR.PATCH`.

## Não lançado

## 0.9.1 — 2026-11-27

### Alterado

- O painel de importação deixa uma linha em branco entre o arquivo atual e o progresso.
- O OCR de PDFs e vídeos tem uma barra própria, em outro tom, logo acima da barra geral.
- O fluxo de trabalho exige revisar a documentação e atualizar o changelog junto com cada entrega.

## 0.9.0 — 2026-11-27

### Alterado

- A importação mostra a etapa e o nome do arquivo em andamento no painel e no terminal interativo, com contadores de páginas, janelas de áudio e quadros de vídeo quando disponíveis.
- O painel de importação separa visualmente o progresso, o resumo e a lista de arquivos. Pressione **x** ou **Ctrl+C** para cancelar toda a operação. As alterações no índice, no cadastro de pastas e nos vetores são descartadas.

## 0.8.0 — 2026-11-27

### Adicionado

- A Biblioteca mostra as pastas cadastradas do caderno ativo e a última sincronização em um painel acima dos documentos.
- O painel de pastas permite navegar pela lista completa e cancelar o cadastro de uma pasta, mantendo os documentos já indexados.

## 0.7.0 — 2026-11-27

### Adicionado

- O campo de importação aberto com **i** oferece um seletor gráfico no Linux para arquivo (**F2**) ou pasta (**F3**). Caminhos e URLs também podem ser digitados ou colados.
- `setup-hybrid` prepara o modelo local e os cadernos existentes em uma única etapa.

### Alterado

- O instalador configura a busca híbrida por padrão. Novas importações, sincronizações e restaurações geram vetores automaticamente, e o painel, a CLI e o MCP passam a usar a busca híbrida quando o modelo está disponível.
- A desinstalação inclui os arquivos do ambiente e do modelo criados pelo instalador.

## 0.6.0 — 2026-11-27

### Adicionado

- Cadastro e sincronização incremental de pastas por caderno, com data do último processamento.
- Filtros de caderno, formato e data, e citações que podem ser copiadas no painel ou impressas na CLI.
- Busca híbrida opcional com BM25 e vetores de um modelo multilíngue local.
- Backup e restauração portátil de cadernos em ZIP, com inclusão opcional de cópias dos arquivos locais.

### Segurança

- A lista de cadernos liberados por processo MCP limita a listagem, a busca e as prévias junto ao escopo salvo.

## 0.5.0 — 2026-11-27

### Adicionado

- Opção **Idioma** em Configurações para usar o painel em português ou inglês, com aplicação imediata e preferência salva.

### Alterado

- README resumido, com instruções de instalação, uso, MCP, atualização e desinstalação em português e inglês.

## 0.4.0 — 2026-11-27

### Adicionado

- Temas **Claro** e **Escuro** em **Configurações**, com aplicação imediata e preferência salva para todas as sessões do painel.
- Comando `uninstall` com prévia `--dry-run` para remover o executável, os índices gerenciados e os recursos instalados pelo aplicativo, preservando os arquivos originais.
- Aba **Banco de dados** com contagem de documentos e trechos, páginas SQLite e tamanho do índice e dos arquivos auxiliares. A leitura do índice roda em segundo plano.
- O cabeçalho mostra a RAM residente do painel no Linux e o espaço ocupado pelo aplicativo, pelos índices e pelos arquivos locais indexados.
- Atalhos **l** para **Biblioteca**, **p** para **Busca** e **m** para **Banco de dados**, indicados no menu superior.

### Alterado

- O tema **Escuro** usa fundo quase preto, painéis em azul-marinho e destaques em azul.
- Configurações ganhou a opção **Escopo da busca** para escolher todos os cadernos ou um caderno específico. Os painéis de cadernos na Biblioteca agora se chamam **Caderno** e **Detalhes**.
- O painel **Detalhes** da Biblioteca mostra as datas e o objetivo do caderno. O nome aparece na lista **Caderno**.
- O cabeçalho do painel destaca a versão e o escopo da busca na mesma linha quando há espaço. O caderno ativo fica indicado na Biblioteca.
- Uma linha em branco separa o cabeçalho das abas **Biblioteca** e **Busca**.
- **Notebooks** e **Configurações** abrem diretamente como abas do menu superior. O cabeçalho permanece visível, e os atalhos **b** e **c** aparecem no próprio menu.

### Corrigido

- No GNOME Terminal, a margem da janela acompanha o fundo do painel quando o terminal informa a cor original, que é restaurada ao sair.
- Os atalhos do rodapé ficam na última linha útil do terminal.
- **Tab** e **Shift+Tab** percorrem os painéis da Biblioteca e a aba **Busca** em um único ciclo.

## 0.3.0 — 2026-11-27

### Adicionado

- Verificação de versão em segundo plano na abertura do painel, com a versão instalada no cabeçalho e confirmação para atualizar e reabrir.
- Comando `update` para baixar e compilar a última versão estável publicada sem clonar o repositório manualmente. Use `update --check` para consultar sem instalar.
- Busca em todos os cadernos por padrão, com escopo configurável pelo painel ou por `local-llm-notebook scope`. O MCP informa o caderno de origem e permite limitar uma consulta a um caderno disponível no escopo.
- Importação de páginas HTML, texto simples e PDFs via links públicos no painel e na CLI. A busca e o MCP devolvem a URL como fonte, e reimportar o mesmo endereço atualiza os trechos.
- Tela **Cadernos** para criar, abrir, renomear, editar o objetivo e excluir cadernos. Cada caderno tem índice próprio e mostra as datas de criação e modificação.
- Tela **Configurações** por caderno com ajustes de OCR, transcrição, divisão de trechos e amostragem de vídeo. A tela explica os efeitos de cada opção e orienta a reindexar os arquivos afetados.

### Alterado

- Nome padronizado como `local-llm-notebook` no executável, no painel, no instalador e no MCP. Cadernos e variáveis de instalações anteriores continuam acessíveis.
- O rodapé da Biblioteca identifica o atalho do gerenciador de cadernos como `b notebooks`.
- A Biblioteca reúne a lista e os detalhes dos cadernos no topo, com destaque para o ativo e troca pelo teclado. **Tab** e **Shift+Tab** alternam o foco entre os painéis, e um asterisco identifica o painel que recebe as setas. A coluna **Agentes MCP** acompanha e permite navegar pelas sessões ativas.
- O painel e o comando `ingest` aplicam as preferências salvas no índice. As variáveis de ambiente existentes continuam tendo prioridade, e o relatório mostra os valores usados na importação.

### Removido

- Aba separada **Agentes**. As sessões são consultadas na coluna da Biblioteca ou no comando `local-llm-notebook agents`.

### Segurança

- O importador restringe links e redirecionamentos a HTTP e HTTPS públicos e limita o tamanho das respostas.

## 0.2.0 — 2026-11-27

### Adicionado

- Rato mascote desenhado com pontos. Ele alterna o apoio das patas enquanto atravessa a tela nos 2,4 segundos da abertura. Os atalhos ficam disponíveis quando a abertura termina. Use `LOCAL_LLM_NOTEBOOK_NO_ANIMATION=1` para manter o mascote parado.
- Tela de importação com barra de progresso, arquivo atual, totais e detalhes por arquivo indexado, removido ou com falha. O relatório permanece aberto até você pressionar `Esc` para voltar.
- Relatório com tamanho, tempo, texto extraído e dados de extração por formato, incluindo páginas de PDF, OCR e modelo de transcrição local.
- Ação **Desindexar** na Biblioteca com confirmação. A ação remove os trechos pesquisáveis do documento e preserva o arquivo original.
- Instalador de um comando para Linux com APT, com dependências de PDF, OCR e mídia, Whisper.cpp e modelo multilíngue local.
- Comando `local-llm-notebook start` para abrir o painel de qualquer pasta após a instalação.
- Comando `local-llm-notebook agents` e tela **Agentes** para acompanhar as sessões MCP ativas.

### Segurança

- Sessões MCP usam arquivos locais privados e bloqueios do sistema. A listagem ignora registros que sobraram após o encerramento de um processo.
- O instalador verifica a soma SHA-256 do Whisper.cpp e do modelo baixado.

## 0.1.0 — 2026-11-27

Primeira versão pública do código-fonte.

### Adicionado

- CLI em Rust e painel interativo para indexar arquivos e pastas, navegar na biblioteca e visualizar trechos.
- Busca local por palavras-chave com SQLite FTS5, ordenação BM25 e referências de página, linhas ou tempo.
- Atualização de pastas com inclusão de novos documentos, substituição dos trechos atualizados e retirada de arquivos ausentes do índice.
- OCR para imagens e PDFs, transcrição local de áudio e vídeo e busca por texto em quadros de vídeo amostrados.
- Servidor MCP via `stdio` com `search_documents` e `open_visual` para a busca e a prévia visual de arquivos indexados.
- Guia de instalação e uso, requisitos por formato, conexão com agentes e notas sobre o banco de dados.

### Alterado

- O binário em Rust substitui o protótipo em Python e mantém a leitura do índice anterior.
- Interfaces, extração, armazenamento e acesso ao sistema estão separados em módulos.

### Segurança

- A prévia do MCP exige um caminho presente no índice. Em Unix, a abertura rejeita links simbólicos em cada componente do caminho.
- Ferramentas externas recebem um conjunto limitado de variáveis de ambiente. A execução limita o tempo e o volume de saída.
- O SQLite usa configurações defensivas e o MCP limita a concorrência de buscas e prévias.

# Changelog

Mudanças do Local Notebook que afetam quem usa, instala ou mantém o projeto. As versões seguem o formato `MAJOR.MINOR.PATCH`.

## Não lançado

## 0.2.0 — 2026-11-27

### Adicionado

- Rato mascote desenhado com pontos. Ele alterna o apoio das patas enquanto atravessa a tela nos 2,4 segundos da abertura. Os atalhos ficam disponíveis quando a abertura termina. Use `LOCAL_NOTEBOOK_NO_ANIMATION=1` para manter o mascote parado.
- Tela de importação com barra de progresso, arquivo atual, totais e detalhes por arquivo indexado, removido ou com falha. O relatório permanece aberto até você pressionar `Esc` para voltar.
- Relatório com tamanho, tempo, texto extraído e dados de extração por formato, incluindo páginas de PDF, OCR e modelo de transcrição local.
- Ação **Desindexar** na Biblioteca com confirmação. A ação remove os trechos pesquisáveis do documento e preserva o arquivo original.
- Instalador de um comando para Linux com APT, com dependências de PDF, OCR e mídia, Whisper.cpp e modelo multilíngue local.
- Comando `local-notebook start` para abrir o painel de qualquer pasta após a instalação.
- Comando `local-notebook agents` e tela **Agentes** para acompanhar as sessões MCP ativas.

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

# Fluxo de trabalho

Este projeto usa duas branches permanentes. `develop` recebe as mudanças do dia a dia. `main` guarda o código pronto para release. Comece cada mudança conferindo `git status --short --branch` e preserve alterações locais de outras pessoas.

## Documentação e changelog obrigatórios

Em toda entrega, revise o README e a documentação afetada. Atualize-os no mesmo commit sempre que mudar o uso, os atalhos, as configurações, os requisitos, a instalação, a atualização, o MCP ou o fluxo de manutenção do projeto. Mantenha as seções em português e inglês do README alinhadas. Antes de concluir ou publicar, confira se os comandos e descrições correspondem ao comportamento entregue.

Atualize `CHANGELOG.md` na mesma entrega de toda mudança do projeto. Registre em **Não lançado** o que mudou para quem usa, instala ou mantém o local-llm-notebook. Agrupe as entradas em **Adicionado**, **Alterado**, **Corrigido**, **Removido** ou **Segurança**, conforme o caso. Na release, mova as entradas para uma seção com a versão e a data e mantenha uma seção **Não lançado** para as próximas mudanças.

## Validação antes de promover uma versão

1. Em `develop`, valide a formatação, a análise estática, os testes e a compilação de release.

   ```bash
   cargo fmt --all --check
   cargo clippy --locked --all-targets -- -D warnings
   cargo test --locked
   cargo build --release --locked
   ```

2. Confira a versão com `./target/release/local-llm-notebook --version`. Se a mudança afetar a CLI, o painel ou o MCP, teste o fluxo afetado. Use arquivos de exemplo e um índice temporário.
3. Ao preparar uma nova versão, alinhe a versão em `Cargo.toml`, `Cargo.lock` e nos metadados do MCP. Confira o `CHANGELOG.md` e registre no README as mudanças que afetam instalação ou uso.

## Release e deploy

1. Promova `develop` para `main` apenas quando o usuário pedir a release. Com a árvore limpa, use `git switch main` e `git merge --ff-only develop`. Se as branches tiverem divergido, resolva a integração em `develop` e valide novamente.
2. Gere o binário a partir de `main` com `cargo build --release --locked` e confirme a versão do executável. Crie uma tag anotada `vX.Y.Z` correspondente à versão do pacote.
3. Quando a publicação estiver autorizada, confira o repositório de destino e envie `main`, `develop` e a tag. Se houver uma release no GitHub, associe os binários testados à tag e identifique a plataforma e a arquitetura de cada arquivo.
4. Volte a `develop` após a release. Use a última tag publicada como referência para diagnosticar ou reverter uma publicação.

Mantenha credenciais, configurações pessoais, documentos indexados, bancos locais, modelos baixados e artefatos de compilação fora dos commits. Uma compilação local pode ser feita como parte da validação. Push, publicação e mudanças de visibilidade dependem de autorização do usuário.

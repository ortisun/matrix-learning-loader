# Regras do projeto

Estas regras valem para todo o repositório.

## Conventional Commits

- Escreva cada commit no formato `tipo(escopo)!: descrição`. O escopo e o `!` são opcionais. Use uma descrição curta que identifique a mudança.
- Use `feat` para funcionalidade, `fix` para correção e, conforme o objetivo, `docs`, `test`, `refactor`, `perf`, `build`, `ci`, `style`, `revert` ou `chore`.
- Para uma mudança incompatível, use `!` no cabeçalho ou o rodapé `BREAKING CHANGE: descrição do impacto`. Explique como migrar no corpo do commit ou nas notas da release.
- Exemplos: `feat(catalog): adiciona filtro por idioma`, `fix(web): preserva a sessão`, `feat(api)!: remove o campo legado`.
- Em cada clone, execute `git config --local core.hooksPath .githooks` para ativar a validação. Commits de merge podem usar a mensagem gerada pelo Git.

## Gitflow

| Trabalho | Criar a partir de | Integrar via pull request em |
| --- | --- | --- |
| Desenvolvimento em `feature/<nome>` | `develop` | `develop` |
| Estabilização em `release/X.Y.Z` | `develop` | `main` |
| Correção urgente em `hotfix/X.Y.Z` | `main` | `main` |

- Mantenha `main` como histórico de produção e `develop` como branch de integração. Atualize a branch de origem antes de iniciar trabalho.
- Restrinja a estabilização a correções, testes e preparação da versão. Use merge commit para concluir a release ou o hotfix em `main` e preservar a ancestralidade.
- Depois de cada release ou hotfix, abra um PR de `main` para `develop`. Se houver uma release em estabilização, integre o hotfix também nela.

## Releases e Semantic Versioning

- Use versões estáveis `MAJOR.MINOR.PATCH` e tags anotadas `vX.Y.Z`. A tag identifica a versão da plataforma.
- Escolha o maior impacto desde a última release. Mudança incompatível exige MAJOR, funcionalidade compatível exige MINOR e correção compatível exige PATCH. Zere os componentes inferiores ao incrementar MAJOR ou MINOR.
- Na branch de release ou hotfix, confira o número em relação às tags existentes, prepare as notas com o impacto para o usuário e execute `cargo test --workspace --locked`.
- Após integrar em `main`, crie a tag no SHA exato do merge aprovado. Por exemplo, para a versão 0.1.0, use `git tag -a v0.1.0 <sha-do-merge> -m "Release 0.1.0"` e `git push origin v0.1.0`. Preserve tags publicadas.
- O workflow de release verifica a tag e sua presença no histórico de `main` e publica a GitHub Release com notas geradas a partir dos PRs. Inclua impactos e instruções de migração nas notas ao preparar a publicação.

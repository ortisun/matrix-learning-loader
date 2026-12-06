# Plano de entrega · PDFs e NotebookLM no Matrix

**Meta do piloto.** Uma pessoa adiciona um PDF ao Matrix, escolhe o caderno Google e acompanha o envio. Um autor usa esse mesmo original e uma síntese do NotebookLM para criar uma aula ou melhorar uma seção. Um revisor consegue verificar a origem de cada adição antes que ela apareça para alunos. [Especificação e critérios A1–A10](../docs/discovery/notebooklm.md) · [ADR proposta](../docs/adr/0030-notebooklm-authoring.md) · [Backlog executável](todo.md)

## Ordem de implementação

| Entrega | Resultado demonstrável | Dependência e decisão de passagem |
|---|---|---|
| 0. Provas pequenas | Em conta de teste autorizada, enviar um PDF sintético, obter o identificador da fonte e vê-la ativa. Localmente, extrair páginas confiáveis de um PDF textual e identificar uma digitalização. | Registrar versão da API, escopos reais, metadados retornados, tempo e falhas. Medir WAL, memória e restauração. Fixar limites de arquivo, lote e retenção antes do piloto. |
| 1. PDF no caderno pessoal | Upload privado em lote, download do original, rejeição por item e seleção de página/trecho. Funciona com a integração desligada. | Original imutável, quota local concorrente, isolamento e hash verificados. Extração pode avançar em paralelo com OAuth após estabilizar a identidade da revisão. |
| 2. PDF no caderno Google | Conectar, escolher/criar destino, confirmar os arquivos e ver o resultado por item. Reabrir a página recupera o estado. | Exige 0 e os bytes de 1. Demonstrar revogação, falha parcial e perda da resposta a um POST antes de habilitar para outras pessoas. |
| 3. Da pesquisa à primeira aula | No Studio, selecionar excertos locais e uma síntese, montar proposta ou usar modelo habilitado, guardar rascunho, revisar e publicar pelo fluxo existente. | Pode avançar em paralelo com 2 usando a importação manual. Seleção remota acrescenta metadados quando o conector estiver disponível. |
| 4. Enriquecer uma revisão | Comparar sugestões e texto-base, aceitar uma adição, descartar outra e conferir a nova edição com suas fontes. | Usa a evidência e o salvamento editorial de 3. As primeiras alterações podem ser manuais, com a geração desativada. Verificar conflito com edição concorrente e a elegibilidade do revisor. |
| 5. Aulas e trilhas para estudo | Enviar aula aprovada ou conjunto ordenado de edições da trilha. Reusar seletor, worker e recibos das transferências. | Pode avançar após 2. Validar exportação de markup, limites por conta e visibilidade dos itens no momento do despacho. |
| 6. Piloto ponta a ponta | Um autor, um revisor e um aluno executam as duas jornadas com um material autorizado. Registrar sucesso, latência por etapa, falhas e lacunas pedagógicas. | Ligar por capacidade/tenant após passar A1–A10 e restaurar o banco em ambiente isolado. Desligar novos despachos e geração de propostas se a prévia ou a qualidade falhar. Manter acesso local e revisão manual. |

**Caminho crítico.** O primeiro marco de valor é “PDF disponível nos dois cadernos”. O segundo é “aula enriquecida aprovada com página verificável”. Falha na prova do Google adia a transferência externa e preserva a entrega local de autoria. Falha na avaliação do modelo adia somente a sugestão automática. Não há estimativa de calendário até medir processamento, restauração e liberação do OAuth para o público pretendido.

## Contratos para dividir a implementação

| Operação proposta | Entrada vinculada à sessão | Resultado e invariantes |
|---|---|---|
| Guardar documento | Arquivo, nome, ID de operação | Revisão privada identificada por UUID e hash. Repetição alterada retorna conflito. |
| Autorizar transferência | Seleção de revisões/edições, destino selecionado e ID de operação | Recibo de lote com itens independentes. Tenant, conta e autorizações derivados no servidor. |
| Consultar transferência | ID do lote sob a associação proprietária | Estado local, último resultado remoto, próxima ação por item. Recurso de outro titular resulta em ausência. |
| Preparar proposta editorial | Objetivo, idioma, trechos, uso permitido, edição-base opcional e provedor autorizado quando aplicável | Proposta privada editável, com excertos rastreáveis e pendências. Resultado insuficiente permite completar manualmente. |
| Confirmar rascunho | Seleção final, prova de origem e digest da prévia | Edição e manifesto editorial atômicos. Reenvio idêntico é estável. Conflito preserva a proposta. |
| Aprovar edição | Edição exata, digest da aula e evidência apresentada, justificativa | A decisão editorial existente se aplica à versão exibida. Catálogo mantém a regra de visibilidade. |

**Mapeamento de código.** Workspace e integrações seguem as rotas e o escopo de sessão do [caderno](../apps/server/src/notebook.rs). Regras puras ficam em módulos de capacidade em [learning-domain](../crates/learning/src). As telas SSR entram em [learning-web](../apps/web/src). A geração e a avaliação partem do [worker existente](../workers/generation/src) com política nova para material privado. Um adaptador com egress para Google pode rodar em processo de worker com privilégio próprio. SQLx e migrações implementam as operações autorizadas. As novas telas de autoria reaproveitam o [Studio](../apps/server/src/authoring.rs) e a [revisão](../apps/server/src/editorial.rs).

## Verificação por risco

- **Regras e qualidade.** Usar unitários Rust para elegibilidade, limite do lote, hash/versão, montagem do manifesto, trechos por página, conflitos e diff. Avaliar com exemplos revisados em pt-BR e en-US: evidência relevante, síntese contraditória, material redundante, tabela danificada e ausência de suporte. Para o piloto, cada afirmação nova aceita deve ter suporte verificável e nenhum caso de insuficiência pode chegar como pronto para aprovação. Registrar correções do revisor e taxa de sugestões aproveitadas como medidas de qualidade.
- **Contratos.** No PostgreSQL, testar RLS, chaves compostas, quota simultânea, replay, transações e leases com duas conexões reais. No adaptador, usar serviço de teste com upload, polling, revogação, saturação, caderno cheio, conexão interrompida após aceitar bytes e conta trocada. A CI usa dados sintéticos. O ensaio com conta pessoal e o início do consentimento são verificações separadas.
- **Jornada e recuperação.** Estender os testes de [autoria](../tests/browser/authoring.mjs) e [rascunhos](../tests/browser/generated-lesson-drafts.mjs) quando houver risco novo. No [drill de restauração](../infrastructure/postgres/verify-app.sh), comparar bytes/hash do PDF, citações, rascunho e estado da fila. Revalidar revogações/exclusões posteriores ao backup antes de reabrir o acesso. Testar com o Google indisponível.
- **Comandos para a implementação.** Rodar `cargo +1.98.0 fmt --all -- --check`, `cargo +1.98.0 clippy --workspace --all-targets --locked -- -D warnings`, `cargo +1.98.0 test --workspace --locked` e `cargo +1.98.0 build --workspace --locked`. Para mudanças em UI hidratada, usar `cargo +1.98.0 build -p learning-web --target wasm32-unknown-unknown --release --features hydrate --locked`. Rodar os cenários SQL e de navegador nos ambientes descritos nos [harnesses web](../infrastructure/web/README.md) e [PostgreSQL](../infrastructure/postgres/README.md).

## Decisões para o piloto

Propor retenção de staging incompleto de 24 horas e original válido até exclusão pelo titular. A operação define quota por titular e tenant após o ensaio de capacidade. O responsável editorial escolhe um objetivo, dois excertos e um guia autorizado para o teste. Conferir a classificação dos escopos e as exigências de verificação do OAuth no Console do projeto destinado à distribuição. Custos de armazenamento, backup, processamento e modelo pertencem ao Matrix. O Google informa uso gratuito da API durante a prévia e quotas por plano. Revalidar o contrato na abertura do piloto. [Quotas oficiais](https://developers.google.com/notebook/docs/rate-limits) · [Publicação do cliente OAuth](https://developers.google.com/identity/protocols/oauth2/production-readiness/policy-compliance)

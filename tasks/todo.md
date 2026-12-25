# Backlog · PDFs, NotebookLM e autoria editorial

Cada item entrega um comportamento verificável. Os caminhos indicam as áreas de trabalho, incluindo testes novos quando os atuais não cobrem o risco. [Plano](plan.md) · [Critérios A1–A10](../docs/discovery/notebooklm.md)

| Feito | Item e dependências | Área principal | Evidência de conclusão |
|---|---|---|---|
| [ ] | T01. Validar upload, listagem paginada e polling com conta pessoal de teste autorizada | Adaptador Google, fixture PDF sintética | Arquivo abre no caderno escolhido. Registrar escopos, formato do recibo e limites que afetaram o ensaio. |
| [ ] | T02. Medir ingestão, extração e restauração local | Workspace, extrator, infraestrutura PostgreSQL | Comparar hashes e páginas em documento textual, digitalização e tabela. Registrar teto de bytes, páginas, tempo, memória, WAL e política de rejeição. |
| [ ] | T03. Guardar e abrir revisão privada de um PDF após T02 | Workspace, migração, rotas e tela do caderno | Bytes idênticos no download. Upload parcial expira. Dois usuários do mesmo tenant só veem os próprios arquivos. Quota concorrente se mantém. |
| [ ] | T04. Selecionar excerto com localização após T03 | Extração, executor isolado e UI do caderno | Abrir página correta e conferir excerto após reiniciar. Digitalização sem texto oferece transcrição identificada. |
| [ ] | T05. Conectar e desconectar conta após T01 | Identidade delegada, rotas OAuth, seletor de destino | Callback repetido ou de outra sessão falha. Reconexão em conta diferente invalida seleção anterior. Token fica fora do navegador e dos logs. |
| [ ] | T06. Confirmar lote por arquivo após T03/T05 | Caso de exportação, recibos, tela de upload | Dois pedidos concorrentes idênticos compartilham efeito local. Erro em um PDF não desfaz o outro nem o original. |
| [ ] | T07. Enviar e reconciliar após T06 | Worker, adaptador Google e teste de contrato | Fonte ativa encerra item. Simular 401, 429 e timeout depois da aceitação. Reinício ou lease vencido não repete POST ambíguo. |
| [ ] | T08. Importar síntese e associar originais após T04 | Content Studio e seleção de evidência | Trecho colado ou PDF exportado registra origem e direito de uso. Autor controla o material que revisores recebem. |
| [ ] | T09. Selecionar fontes de caderno existente após T05/T08 | Seletor de fontes e captura de origem | Vincular original local por recibo. URL elegível tem captura datada. Material inacessível pede original. Título idêntico não associa documentos. |
| [ ] | T10a. Disponibilizar referência bibliográfica de PDF autorizado após T08 | Conteúdo, prévia e rota da ficha | Só os metadados aceitos pelo autor entram na ficha. Link real acessível com aula aprovada e programa listado. Testar acesso direto antes da publicação, depois da retirada e com outra identidade. |
| [ ] | T10. Salvar aula nova e prova editorial após T08/T10a | Content, funções de autoria/revisão, manifesto por edição | Edição e proveniência gravadas juntas. Sem autoaprovação. Referência privada não aparece na aula. Verificar UI e caminho alternativo pelo banco/CLI. |
| [ ] | T11. Sugerir blocos fundamentados após T08 | Geração, avaliação e prévia | Política específica e consentimento para estes trechos. Trechos sem suporte geram pendência. Proposta manual permanece utilizável. |
| [ ] | T12. Enriquecer edição selecionada após T10 | Revisão de conteúdo, diff, Content Studio | Com geração desligada, aceitar uma de duas alterações manuais. Com T11 habilitada, repetir com sugestões do modelo. Comparar evidência, tratar base desatualizada e publicar só após aprovação. |
| [ ] | T13. Exportar aula aprovada após T07 | Renderização para exportação e página de aula | Prévia em Markdown conserva sentido de tabela, blocos, legenda e referência. Nomeia locale/revisão. Exportação que retorna como fonte mantém ancestralidade. |
| [ ] | T14. Exportar aulas de uma trilha após T13 | Seleção da trilha e lote de exportação | Manifesto fixa aulas elegíveis por objetivo, versão e idioma. Capacidade insuficiente pede outro destino ou seleção menor. Retoma somente itens pendentes. |
| [ ] | T15. Aplicar exclusão e recuperação após T07/T10 | Workspace, recibos e drill de PITR | Cancelar despachos, retirar dados privados e verificar prova editorial autorizada. Restaurar isoladamente e revalidar efeitos posteriores antes de liberar integrações. |
| [ ] | T16. Habilitar piloto e avaliar após T09/T12/T14/T15 | Operação, autores, revisor e aluno | Executar A1–A10 com autoria manual. Para habilitar geração, exigir também T11 e avaliação com revisor independente. Testar desligamento isolado de upload externo e geração. |

**Marcos de demonstração.** T07 mostra PDF no Matrix e no caderno Google. T12 mostra criação e enriquecimento com prova editorial. T16 reúne as jornadas e estabelece se a operação pode ser ampliada.

## Estudo pessoal e prática recorrente

- [x] T1 · Em Trilhas, criar e reabrir um objetivo privado. Testar outro aluno em PostgreSQL e no navegador.
- [x] T2 · A partir de T1, importar ou associar notas, localizar evidência, criar cartões e praticar. Testar fonte ausente, revisão desatualizada e a fila de revisão.
- [x] T3 · Priorizar atividade relacionada ao erro no plano. Testar orçamento, escopo e progresso.
- [x] T4 · Publicar no ambiente de desenvolvimento os exercícios de Linux vinculados ao LFCS. Verificar execução e avaliação em ambiente descartável.
- [x] T5 · Refazer simulados de treino preservando tentativas anteriores. Testar repetição, acesso e histórico no PostgreSQL.
- [x] T6 · Integrar T1–T5. Conferir migrações, permissões, navegador, formatação, Clippy e testes Rust.

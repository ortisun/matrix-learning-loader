# PDFs, NotebookLM e autoria de aulas no Matrix

**Especificação proposta · 6 de dezembro de 2026.** Para quem estuda, o resultado é enviar um PDF uma vez e encontrá-lo no caderno Google escolhido. Para quem ensina, o resultado é uma aula nova ou uma melhoria em uma seção existente, com evidência suficiente para outro editor aprová-la. [Plano de entrega](../../tasks/plan.md) · [Decisão de arquitetura proposta](../adr/0030-notebooklm-authoring.md)

## Experiência de quem estuda

1. Em **Meu caderno → Adicionar PDFs**, a pessoa escolhe um ou mais arquivos. O Matrix mostra nome, tamanho e situação de cada um. A opção **Enviar também ao NotebookLM** identifica a conta, o caderno de destino e os arquivos. Um destino sugerido continua sujeito à confirmação do lote. Também é possível selecionar PDFs já guardados.
2. No primeiro envio, a pessoa conecta uma conta Google pessoal, escolhe um caderno próprio ou cria um. Cada PDF válido fica disponível no Matrix mesmo que a conta precise de reconexão ou o Google recuse o arquivo. A tela distingue **Salvo no Matrix**, **Na fila**, **Processando no Google**, **Disponível no caderno**, **Ação necessária** e **Falhou**, com a próxima ação por item.
3. Uma aula publicada ganha a ação **Enviar ao NotebookLM**. O conteúdo enviado identifica título, idioma, revisão, referências públicas e data. Figuras locais têm descrição e legenda e atividades interativas têm descrição textual. A prévia mostra o que será levado ao caderno.
4. Em **Trilhas**, o aluno pode selecionar um conjunto de aulas. A prévia fixa programa, versão curricular, idioma e edições publicadas elegíveis. Cada aula vira uma fonte e o progresso aparece por item. Datas de prova, notas, respostas de avaliações e métricas de estudo são privadas e ficam fora desse conjunto. A pessoa pode retomar os itens pendentes.

O caderno do Matrix já aceita Markdown, texto e CSV como notas. A entrada de PDF preservará os bytes originais e a paginação como documento privado. A seleção de trilha usa o vínculo já existente entre aluno, programa e currículo. [Caderno atual](../architecture/notebook.md) · [Trilhas](../architecture/tracks.md)

## Experiência de quem cria aulas

No **Content Studio**, um gestor de catálogo escolhe o programa, a versão curricular, o objetivo e o idioma. Seleciona os materiais próprios que quer usar e vê exatamente o que compartilhará com a revisão editorial.

| Material selecionado | Evidência que o Studio apresenta |
|---|---|
| PDF originalmente enviado ao Matrix | Revisão local, título, página física em base 1, trecho e identificação da versão do arquivo. A página impressa pode aparecer como rótulo adicional. |
| Fonte já conhecida no caderno Google | A pessoa escolhe o caderno e a fonte. O Matrix associa a cópia local pelo recibo do envio. Nomes de arquivo coincidentes são insuficientes. |
| Fonte externa com URL de origem | O Studio oferece a captura permitida do original, registra data e versão e mostra o excerto capturado. Se a origem estiver indisponível ou exigir acesso, a pessoa pode fornecer o original ou um trecho autorizado. |
| PDF ou texto que só existe no caderno Google | A lista da API ajuda a identificar o material. Para usar seu conteúdo, a pessoa fornece o original ou uma seleção de texto. A interface informa qual material ainda falta. |
| Guia, relatório ou resposta criada no NotebookLM | A pessoa exporta para Google Docs ou salva a resposta como nota, depois cola o texto selecionado ou fornece um PDF exportado. O Studio identifica a síntese e permite associar cada afirmação à fonte que a sustenta. A primeira entrega dispensa acesso ao Drive. |

A API pessoal expõe metadados e a URL de origem quando aplicável. Consulta ao conteúdo do caderno e geração programática de artefatos constam no roadmap. Guias, notas e relatórios podem ser exportados pela interface do Google. [Fontes da API](https://developers.google.com/notebook/docs/sources) · [Roadmap](https://developers.google.com/notebook/docs/roadmap) · [Relatórios](https://support.google.com/gemininotebook/answer/16206563) · [Notas](https://support.google.com/gemininotebook/answer/16262519)

### Criar uma aula

Antes de escrever, o autor confere as aulas que já cobrem o objetivo e identifica o que falta ensinar. O autor escolhe quais trechos podem ir ao modelo configurado. O Studio informa o provedor e permite composição manual. A sugestão inclui título, objetivo observável, explicação, exemplo de aplicação e atividade com resposta justificada. O autor edita a proposta e confere os trechos usados. Se as fontes forem insuficientes ou divergirem, o Studio identifica a lacuna e permite trocar ou complementar o material. O autor confirma o compartilhamento dos trechos necessários com a revisão. A edição resultante entra na fila editorial existente.

### Enriquecer uma aula

O autor parte de uma edição e seleciona uma seção e um propósito, como esclarecer uma distinção ou acrescentar uma questão comentada. O Studio exibe lado a lado o texto vigente, a alteração sugerida e a evidência. O autor pode aceitar, editar ou descartar cada sugestão. O salvamento inclui apenas as mudanças escolhidas, em nova revisão com a edição de origem registrada. Uma revisão concorrente exige comparar de novo antes de salvar. A publicação passa pela aprovação independente da edição exata.

**Exemplo de aceite.** Uma aula pt-BR sobre responsabilidade compartilhada já explica o conceito. O autor seleciona duas passagens de um PDF autorizado e uma nota do NotebookLM que sugere comparar EC2 e S3. A proposta acrescenta uma tabela sobre quem atualiza o sistema operacional e um exercício que pede ao aluno para aplicar essa distinção. O revisor consegue conferir cada linha na página indicada e examinar a justificativa da resposta. Se a síntese atribuir ao cliente uma operação que o PDF não sustenta, a afirmação fica pendente de correção. Se o autor selecionar só a tabela, apenas ela entra na nova edição.

O formato segue o renderer e os validadores existentes. O manuscrito mantém as referências HTTPS públicas obrigatórias. A prova editorial privada é um anexo restrito. Para uma aula baseada só em PDF próprio, o autor pode aprovar uma ficha bibliográfica com título, edição, autoria e páginas divulgáveis. O Matrix fornece uma página HTTPS real para essa ficha, com a mesma visibilidade da aula aprovada e sem expor o arquivo privado. O revisor vê uma prévia antes da publicação. Se o autor preferir manter a bibliografia privada, pode fornecer outra referência apropriada ou manter o material como proposta. Exercícios no corpo são atividades de leitura. A criação de itens de prova ou decks classificados exigiria seus próprios fluxos de aprovação. [Formato das aulas](../content-authoring/lesson-markup.md) · [Contrato de importação](../content-authoring/import.md) · [Revisão editorial](../architecture/content-studio.md)

## Critérios de aceite

| ID | Cenário que precisa passar |
|---|---|
| A1 | Com dois PDFs válidos e um inválido, o aluno identifica o motivo da falha e os dois documentos válidos reaparecem após reiniciar. Nenhum envio sai para o Google antes da confirmação. |
| A2 | Com um PDF e uma conta elegível, a operação chega a disponível apenas quando a fonte remota está ativa. O PDF abre no caderno escolhido. Uma nova submissão idêntica reutiliza o recibo conhecido. |
| A3 | Se o Google aceitar um envio e a resposta se perder, o usuário vê a situação incerta. Reiniciar o worker ou repetir a solicitação local não cria outra fonte automaticamente. |
| A4 | Uma trilha com duas aulas elegíveis e outra indisponível mostra o conjunto efetivo antes do envio. Falha em uma fonte permite continuar as demais. Uma nova revisão só sai por nova seleção. |
| A5 | A seleção de fontes remotas distingue original identificado, URL recuperável e arquivo a fornecer. Título ou síntese isolada não recebe o selo de evidência do original. |
| A6 | Com dois excertos primários e um guia, o editor cria um rascunho ligado ao objetivo e o revisor verifica o material que sustentou cada adição factual. Trecho sem suporte ou documento sem texto utilizável tem ação de recuperação. Uma aula baseada só em PDF autorizado pode ser publicada com ficha bibliográfica e sem disponibilizar o PDF privado. |
| A7 | O revisor vê o diff e a evidência da revisão enriquecida. Uma sugestão descartada fica fora da edição. Conflito de revisão conserva o trabalho do autor. Alunos veem a nova edição após aprovação em programa listado. |
| A8 | Outra pessoa ou tenant não lê PDF, token, recibo nem proposta privada por identificador. Revogação impede novos despachos. O revisor vê apenas os trechos que o autor compartilhou para aquele trabalho. Quando a interpretação depende de OCR, gráfico ou tabela, o autor também pode autorizar um recorte visual delimitado da página. Se faltar esse contexto, a passagem fica pendente. |
| A9 | Desconexão, exclusão local, cópia externa e retenção do registro editorial têm efeitos explícitos. Uma restauração recupera o material local e concilia operações incertas antes de retomar envios. |
| A10 | Autor e revisor distintos percorrem o fluxo completo em pt-BR. A interface também oferece en-US e mantém o idioma do conteúdo separado do idioma dos controles. PDFs, excertos e títulos continuam privados nos logs. |

**Recorte para o piloto.** Contas pessoais, cadernos próprios, PDFs com camada de texto, evidência selecionada e revisão humana. PDFs digitalizados podem ser guardados e enviados. Quando faltar texto verificável, o autor pode fornecer transcrição identificada e conferir visualmente a página. OCR automático, sincronização contínua de resultados do chat e edição empresarial são expansões a avaliar depois do piloto.

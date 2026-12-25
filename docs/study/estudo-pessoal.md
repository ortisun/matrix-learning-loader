# Do primeiro documento à revisão

## Estudar um assunto próprio

1. Em **Trilhas**, escolha **Qualquer assunto**. Dê um nome à trilha e descreva o que você quer conseguir fazer. Uma meta possível é explicar como funciona uma fila de mensagens.
2. Importe um arquivo ou vincule uma nota do caderno. Para experimentar, salve o exemplo abaixo em `filas.md`.
3. Em **Pergunte às suas fontes**, use **Pesquisar em** para escolher uma nota ou todas, caso tenha mais de uma fonte. Escreva “Para que serve a confirmação de processamento?” e use **Buscar resposta**.
4. Leia o trecho e confira a nota pelo link da citação. Você pode ajustar a pergunta antes de escolher **Salvar trecho como resposta**.
5. Abra **Revisar cartões**. Tente explicar o conceito de memória antes de revelar o trecho. A avaliação da sua resposta define o próximo intervalo de revisão.

```markdown
# Filas de mensagens

A confirmação de processamento informa à fila que o consumidor terminou o trabalho e a mensagem pode ser removida.

Se o consumidor falhar antes de confirmar, a fila poderá entregar a mensagem novamente.
```

A busca compara os termos da pergunta com o texto das notas. Se a resposta não aparecer, experimente palavras do documento. O link mostra a versão e o intervalo de caracteres. Se a nota mudar antes de você salvar o cartão, faça a pergunta de novo. Os cartões que já foram salvos mantêm a resposta original.

Você pode usar texto UTF-8, Markdown, CSV de gráfico ou PDF com texto. Para PDF, o servidor precisa ter o programa `pdftotext`. Imagens digitalizadas precisam passar por reconhecimento de texto antes da importação. Cada trilha aceita até 20 fontes. O limite é de 64 KiB de texto por arquivo e 2 MiB de entrada para PDF. Arquivar uma trilha preserva suas notas e revisões.

## Preparar uma certificação

Escolha **Certificação técnica** em Trilhas, selecione o programa e informe a data da prova, se souber. Em **Hoje**, ajuste o tempo disponível e a energia. O plano considera cartões pendentes, erros e pré-requisitos ao sugerir atividades. O simulado só começa quando você o inicia na página da prova.

Para praticar Linux, abra **Simulados** e escolha **LFCS · Investigar falhas do serviço**. Use o terminal para examinar `/input/events.log`. Grave os resultados solicitados em `/work`. Depois da entrega, confira os pontos de cada critério. Uma nova tentativa de treino abre um ambiente limpo. O histórico permite comparar os resultados.

Os [exercícios LFCS](../../content/programs/linux-foundation/lfcs/README.md) usam Alpine sem privilégios e cobrem análise de logs, configuração e backup. Para praticar Kubernetes, consulte a [trilha de certificações cloud native](golden-kubestronaut.md). Os exercícios são material de estudo independente. As provas em modo estrito mantêm o limite de uma tentativa.

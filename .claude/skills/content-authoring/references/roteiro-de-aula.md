# Como explicar uma fila a quem nunca viu uma

Trecho de referência para autores. Observe como o mesmo pedido atravessa os fundamentos, o diagrama, o exercício e o resumo. O bloco abaixo usa a marcação do corpo de uma aula do Matrix.

````text
Uma loja quer aceitar seu pedido mesmo quando a impressora de etiquetas está ocupada. Uma fila de mensagens é o lugar onde um programa pode deixar um pedido de trabalho para outro programa buscar depois. Vamos acompanhar uma etiqueta e descobrir o que fazer se a impressão parar no meio.

> [!OBJECTIVES]
> - Identificar quem envia, quem guarda e quem busca o pedido de impressão.
> - Explicar por que um pedido já recebido pode voltar a aparecer.

## Roteiro da aula

Primeiro, vamos separar o pedido de impressão da etiqueta que sai da máquina. Depois, vamos seguir o pedido por uma fila do Amazon Simple Queue Service (SQS), o serviço de filas da AWS. Por fim, você vai prever o que acontece quando o programa da impressora para.

## Fundamentos para acompanhar o pedido

Ao confirmar a compra 184, o programa da loja escreve uma instrução curta com o número da compra e o trabalho a fazer. Essa instrução é a mensagem. O programa que a envia recebe o nome de produtor. A fila guarda a mensagem até que outro programa possa trabalhar nela. Neste caso, o programa da impressora busca a mensagem e tenta imprimir a etiqueta. Ele é o consumidor. Os dois programas podem trabalhar em momentos diferentes.

## O que acontece entre buscar e excluir

O que a fila deve fazer com a mensagem enquanto a impressora trabalha? Siga a compra 184 pelo diagrama. Cada linha descreve uma ação diferente.

```flow
O caminho do pedido de etiqueta
Enviar | O programa da loja envia à fila a instrução para imprimir a etiqueta da compra 184.
Receber | O programa da impressora busca a instrução. Ela continua guardada na fila.
Trabalhar | Enquanto a impressora trabalha, a fila normalmente oculta a mensagem de outras buscas por um prazo.
Excluir | Depois de confirmar a impressão, o consumidor pede à fila que exclua a mensagem.
```

O prazo que começa no recebimento chama-se tempo limite de visibilidade. Suponha que ele seja de 30 segundos. O programa busca a mensagem às 10h00min00s e para cinco segundos depois, antes de imprimir. Como ninguém pediu a exclusão, a mensagem pode voltar a ser recebida a partir das 10h00min30s. Isso dá a outro consumidor a oportunidade de terminar o trabalho.

Na figura da AWS, acompanhe a mensagem A no segundo e no terceiro quadros. Ela continua na fila quando o consumidor a recebe. A exclusão aparece em uma etapa posterior. [AWS, guia do Amazon SQS, figura da seção Ciclo de vida de mensagens](https://docs.aws.amazon.com/pt_br/AWSSimpleQueueService/latest/SQSDeveloperGuide/welcome.html#sqs-message-lifecycle)

## Verifique seu entendimento

Agora a impressora conclui a etiqueta aos 12 segundos, mas o programa para antes de pedir a exclusão. A fila pode oferecer a mensagem de novo? Que registro seria útil consultar antes de imprimir outra etiqueta?

Pode. A fila conhece o pedido de exclusão que recebe. A etiqueta ter saído da impressora é um fato do lado de fora da fila. Um registro confiável de impressão concluída para a compra 184 ajudaria a decidir se uma nova tentativa produziria uma segunda etiqueta.

## Resumo

O programa da loja é o produtor. Ele envia uma mensagem sobre a compra 184 e pode seguir atendendo enquanto a fila guarda o trabalho. O consumidor busca a mensagem e imprime a etiqueta. Receber inicia um prazo de visibilidade. Excluir informa à fila que o consumidor terminou de usar aquela mensagem. Se a impressão parar entre essas etapas, o pedido pode reaparecer. Para decidir se deve imprimir outra vez, confira o que aconteceu com a etiqueta da compra.
````

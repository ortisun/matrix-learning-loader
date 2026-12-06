# AWS para segurança, dados e machine learning

**Escolha a trilha pelo trabalho que você quer aprender a entregar.** Para operar uma plataforma de investimentos, o engenheiro de dados precisa explicar de onde veio um saldo e como reconciliá-lo. O engenheiro de ML precisa demonstrar que a previsão usa apenas informações disponíveis naquele instante. Quem responde pela segurança precisa provar quem teve acesso aos dados e como revogar esse acesso sem interromper o fechamento. Você pode usar o mesmo caso para praticar os três papéis e avaliar cada competência separadamente.

## Qual prova estudar

Situação consultada em **6 de dezembro de 2026**. Os guias de cada trilha trazem os domínios, pesos, objetivos e exercícios. A coluna de situação distingue o curso em português da língua em que a AWS oferece a prova.

| Objetivo | Prova e situação | Onde estudar |
| --- | --- | --- |
| Desenhar controles, investigar alertas e proteger dados na AWS | **SCS-C03**, Security – Specialty. A AWS anuncia o encerramento da oferta da prova em português do Brasil após 31/12/2026. | [Segurança](aws-security-specialty.md) · [Oferta e idiomas](https://aws.amazon.com/certification/certified-security-specialty/) |
| Construir e operar pipelines confiáveis | **DEA-C01**, Data Engineer – Associate. As antigas especialidades de Big Data, Data Analytics e Database entram no roteiro histórico de dados. | [Engenharia de dados](aws-dados.md) · [Big Data, Analytics e Database Specialty](aws-dados-historico.md) · [Oferta da AWS](https://aws.amazon.com/certification/certified-data-engineer-associate/) |
| Preparar, avaliar, implantar e acompanhar soluções de ML | **MLA-C02**, Machine Learning Engineer – Associate, em beta em inglês. O MLA-C01 continua em japonês, coreano e chinês simplificado até a disponibilidade geral da nova versão. O anúncio da AWS cita 14/01/2027 como previsão. A página de inscrição ainda apresenta a data geral como pendente. | [Machine learning e transição de versões](aws-machine-learning.md) · [Anúncio da transição](https://aws.amazon.com/blogs/training-and-certification/september-2026-new-offerings/) · [Inscrição](https://aws.amazon.com/certification/certified-machine-learning-engineer-associate/) |
| Aprofundar a antiga especialidade de ML | **MLS-C01**, Machine Learning – Specialty. O último dia de prova foi 31/03/2026. O roteiro preserva engenharia de dados, análise exploratória, modelagem e operação para estudo profissional. | [Percurso de ML](aws-machine-learning.md) · [Página da especialidade](https://aws.amazon.com/certification/certified-machine-learning-specialty/) |

Para começar do zero, abra o programa Cloud Practitioner no Matrix. Tente explicar uma conta AWS, uma Região, uma zona de disponibilidade, uma função IAM e os principais componentes de uma fatura. Se você já consegue justificar a escolha entre serviço gerenciado e operação própria para uma carga simples, avance diretamente ao primeiro caso da especialidade escolhida. Para quem trabalha especificamente com aplicações generativas, a AWS também oferece uma certificação profissional própria. [Material de fundamentos AWS](../../content/programs/aws/cloud-practitioner) · [Generative AI Developer – Professional](https://aws.amazon.com/certification/certified-generative-ai-developer-professional/)

## Do fundamento à decisão profissional

A ordem abaixo serve a quem quer integrar as três áreas. Use as entregas para decidir quando avançar. No Matrix, selecione o programa pelo nome da certificação, leia a aula do objetivo e tente o exercício antes de consultar a explicação.

| Etapa | O que estudar | Entrega que permite avançar |
| --- | --- | --- |
| 1. Entender o número financeiro | Em CB, diferencie juros, inflação e retorno real. Em CG1, reconcilie movimentos de caixa e separe resultado contábil de geração de caixa. | Uma memória de cálculo com moeda, unidade, data de corte, sinal e premissas. Outra pessoa deve conseguir reconstruir o resultado. [CNPI/APIMEC](cnpi-apimec.md) |
| 2. Produzir dados reproduzíveis | Na trilha DEA, separe momento do evento e momento de chegada. Estude chaves, particionamento, evolução de esquema, reprocessamento e permissões de leitura. | Um lote repetido conserva o mesmo total. Um lançamento tardio entra na revisão correta. Você consegue apontar qual registro justificou a diferença. [Roteiro de dados](aws-dados.md) |
| 3. Avaliar uma previsão | Na trilha de ML, compare uma linha de base simples com o modelo candidato, divida os dados pelo tempo e examine o custo dos erros por segmento. | Um relatório mostra o que era conhecido na data da decisão, em quais casos o modelo piorou e qual indicador justificaria reverter a versão. [Roteiro de ML](aws-machine-learning.md) |
| 4. Operar a carga | Em CKAD, configure recursos e execução de um Job. Em CKA, acompanhe DNS e seleção de endpoints. Em CKS, revise os acessos da identidade da carga. | Um registro de execução mostra o lote processado, a condição de falha e a correção. Explique a fronteira entre a identidade do Pod e as permissões concedidas pelo IAM da AWS. [Golden Kubestronaut](golden-kubestronaut.md) · [Identidades no Amazon EKS](https://docs.aws.amazon.com/eks/latest/best-practices/identity-and-access-management.html) |
| 5. Defender e operar o serviço | Na trilha SCS, conecte identidade, criptografia, trilhas de auditoria, contenção e recuperação. Documente quem responde pelo incidente e como verificar o retorno à operação. | Uma matriz liga cada identidade à ação permitida, ao recurso e à evidência de auditoria. Um segundo leitor deve conseguir identificar a identidade que faz a conciliação e a que publica o relatório. [Roteiro de segurança](aws-security-specialty.md) |
| 6. Justificar o custo | Compare custo por lote concluído, por registro válido e por previsão útil. Registre as hipóteses de retenção, armazenamento, consultas e capacidade ociosa. | Uma nota técnica explica quando a arquitetura precisa mudar e o impacto sobre custo, prazo de fechamento e qualidade. [Otimização de custos no AWS Well-Architected](https://docs.aws.amazon.com/wellarchitected/latest/framework/cost-optimization.html) |

### Dois testes de decisão

**Custo por resultado.** Um pipeline fictício custa R$ 1.200 para produzir 60 fechamentos válidos. Outro custa R$ 900, mas só 36 fechamentos passam pela conciliação dentro do prazo. Os custos unitários são R$ 20 e R$ 25. A segunda opção precisaria entregar 45 fechamentos válidos para igualar o custo unitário da primeira. Registre também quantos fechamentos atrasaram e o que acontece com o consumidor quando o dado chega tarde.

**Acesso em duas camadas.** Um Job lista ConfigMaps no namespace e recebe uma negativa ao ler um objeto no S3. O primeiro resultado confirma uma autorização da API Kubernetes. Para investigar o segundo, identifique a identidade AWS usada pelo processo, a ação solicitada, o recurso e as políticas aplicáveis. Se a operação exigir descriptografia com uma chave gerenciada pelo cliente, examine também a autorização para usar essa chave. Escreva qual evidência permitiria distinguir uma falha de identidade, uma negativa do serviço e uma falha de conectividade. [Boas práticas de IAM no EKS](https://docs.aws.amazon.com/eks/latest/best-practices/identity-and-access-management.html) · [Controles de acesso do S3](https://docs.aws.amazon.com/AmazonS3/latest/userguide/access-control-overview.html)

## Prática e evidência de domínio

Comece pelo caso de portfólio com dados financeiros fictícios. Ele roda localmente, permite repetir a verificação e dispensa uma conta AWS. Guarde o resultado, a correção de uma falha e uma justificativa de suas escolhas. Para praticar no cluster, use também os manifestos de Job, recursos e controles de acesso do caminho Kubernetes. [Caso de portfólio](pratica/aws-dados-financeiros/README.md) · [Job e CronJob](../../content/programs/cncf/ckad/labs/ckad-job-and-cronjob.json) · [Uso de Secrets](../../content/programs/cncf/cks/labs/cks-read-one-secret.json)

Uma revisão entre colegas pode usar quatro perguntas. Cada uma exige uma evidência diferente.

1. **Dados:** outra pessoa reproduz o saldo a partir do lote, explica as duplicatas e identifica o instante a que o resultado se refere?
2. **Modelo:** o relatório compara uma linha de base, explica o erro mais custoso e demonstra que o teste usa apenas informação disponível na data de previsão?
3. **Operação e segurança:** o registro permite identificar a carga, o recurso acessado, o resultado esperado e como restaurar o serviço?
4. **Análise financeira:** o parecer separa fatos, hipóteses e sensibilidade e permite recalcular a conclusão quando muda uma premissa?

### Questões de concursos para praticar os fundamentos

As três seleções **Fundamentos em provas públicas da FGV** usam questões reais de concursos brasileiros. Cada item abre o caderno da banca e corrige a resposta com o gabarito definitivo. Em machine learning, por exemplo, a questão 42 da SEFAZ-AM trata da separação dos dados de treino e avaliação. Depois de responder, explique o que mudaria se as observações fossem retornos diários e a previsão tivesse de usar apenas o passado.

| Programa no Matrix | Seleção histórica em português |
| --- | --- |
| AWS Certified Security – Specialty | [Identidade federada, evidência de detecção, autenticidade e recuperação](../../content/programs/aws/security-specialty/blueprints/provas-publicas-pt-BR.json) |
| AWS Certified Data Engineer – Associate | [Fluxos de dados, consistência, modelagem e restrições de integridade](../../content/programs/aws/data-engineer-associate/blueprints/provas-publicas-pt-BR.json) |
| AWS Certified Machine Learning Engineer – Associate | [Preparação dos dados, escolha do modelo e avaliação](../../content/programs/aws/machine-learning-engineer-associate/blueprints/provas-publicas-pt-BR.json) |

Os simulados de cada certificação contêm casos autorais do Matrix. A AWS publica suas próprias questões de prática nas páginas de preparação indicadas acima. Para continuar o treino com cadernos históricos de finanças ou de Kubernetes, consulte os respectivos guias. [CNPI](cnpi-apimec.md) · [Golden Kubestronaut](golden-kubestronaut.md)

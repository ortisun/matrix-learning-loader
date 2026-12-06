# AWS Machine Learning: MLA-C02 ativo e legado MLS-C01

Este roteiro prepara para trabalho real de engenharia de machine learning na AWS e para o **AWS Certified Machine Learning Engineer – Associate (MLA-C02)**. Ele não reproduz questões da AWS: as aulas, revisões e o simulado deste repositório são autorais. Confirme sempre agenda, preço, idiomas e políticas na [página oficial da certificação](https://aws.amazon.com/certification/certified-machine-learning-engineer-associate/) antes de marcar a prova.

## Estado da prova em 6 de dezembro de 2026

O MLA-C02 está em **beta, somente em inglês**, desde 29 de setembro de 2026. O [anúncio da AWS de setembro de 2026](https://aws.amazon.com/blogs/training-and-certification/september-2026-new-offerings/) prevê disponibilidade geral (GA) e os demais idiomas em **14 de janeiro de 2027**. Essa data é uma previsão do anúncio: a página de inscrição ainda mostra **TBD** para a abertura e a entrega GA, portanto não é garantia. Durante o beta, japonês, coreano e chinês simplificado continuam no MLA-C01 até a GA. Português não aparece entre os idiomas oficiais dessa prova; o material pt-BR deste repositório é apoio de estudo, não uma indicação de prova localizada.

No beta anunciado: 85 questões, 170 minutos, USD 75 e aplicação pela Pearson VUE. O [guia MLA-C02 vigente](https://docs.aws.amazon.com/aws-certification/latest/machine-learning-engineer-associate-02/) descreve a forma regular com 50 itens pontuados, 15 não pontuados, escala 100–1.000 e mínimo 720, mas ressalva que a designação pass/fail ali descrita não se aplica ao beta. Não use o resultado do simulado autoral como previsão de aprovação no beta ou na prova GA.

### O que mudou do MLA-C01 para o MLA-C02

O [comparativo oficial](https://docs.aws.amazon.com/aws-certification/latest/machine-learning-engineer-associate-02/mla-02-comparison.html) mantém a estrutura em quatro domínios, mas incorpora modelos fundacionais, RAG, agentes, observabilidade de GenAI, avaliação humana, segurança responsável e custos por tokens/embeddings. Os pesos mudaram de 28/26/22/24 no MLA-C01 para 28/24/24/24 no MLA-C02. Isso é uma atualização da mesma certificação Associate; não confunda com a antiga Specialty MLS-C01.

## Matriz oficial MLA-C02

| Domínio | Peso pontuado | Task statements | Resultado profissional esperado |
| --- | ---: | --- | --- |
| 1. Data Preparation for ML and AI | 28% | 1.1 coletar/armazenar; 1.2 transformar e criar features; 1.3 validar qualidade e tratar viés | Entregar dados rastreáveis, adequados ao acesso, ao treino e à recuperação |
| 2. ML Model and Foundation Model Development | 24% | 2.1 escolher abordagem; 2.2 treinar/customizar; 2.3 avaliar | Justificar modelo, custo, latência e métrica com experimento reproduzível |
| 3. Deployment and Orchestration of ML and AI Workflows | 24% | 3.1 gerenciar implantação; 3.2 provisionar recursos; 3.3 automatizar MLOps/CI/CD | Promover versões com testes, rollback e infraestrutura repetível |
| 4. Operating, Monitoring, and Securing ML and AI Solutions | 24% | 4.1 monitorar inferência; 4.2 otimizar custo/desempenho; 4.3 proteger workloads | Operar SLOs, drift, custos e controles de segurança como um único sistema |

O candidato-alvo oficial tem pelo menos um ano com SageMaker AI, Bedrock e serviços AWS de ML, além de um ano em função relacionada. A prova não espera que esse profissional desenhe sozinho toda a estratégia empresarial nem aprofunde vários domínios especializados ao mesmo tempo.

## Percurso MLA-C02: 12 unidades estudáveis

Cada unidade abaixo corresponde a um task statement importado como objetivo do pacote. As listas condensam as 107 skills do guia; use-as como checklist, não como substituto da documentação.

### Domínio 1 — dados (28%)

#### 1.1 Coletar e armazenar dados

Estude extração de S3, EBS, EFS, RDS, DynamoDB e OpenSearch; escolha de storage por custo, latência, estrutura e compliance; capacidade e escalabilidade; Kinesis, Flink e Kafka; Parquet/ORC versus JSON/CSV; joins com Glue/Spark; bancos vetoriais com OpenSearch, RDS/pgvector ou S3; texto, imagem e áudio; e ingestão no SageMaker Feature Store.

**Caso:** telemetria chega em JSON a 20 mil eventos/s, mas analistas consultam por dia e modelo. Retenha o bruto em S3, transforme streams quando a decisão precisa ser imediata e compacte a camada analítica em Parquet particionado. Não escolha EFS só porque “é compartilhado”: o padrão de acesso e a durabilidade governam a decisão.

**Teste de transferência:** desenhe duas rotas para 5 TB/dia — uma para treino semanal, outra para detecção em segundos — e indique formato, particionamento, backpressure, criptografia e como reprocessar um lote defeituoso.

#### 1.2 Transformar, criar features e pré-processar

Pratique Glue, DataBrew, EMR/Spark e Data Wrangler; registro online/offline de features; transformações de stream; escala, padronização, split, binning, log e normalização; embeddings de texto/imagem; tokenização e augmentation; chunking e metadados para RAG; mascaramento/anônimização; e preparação para fine-tuning, pre-training contínuo e distillation.

**Exemplo numérico:** para `x={10,20,30}`, z-score usa `(x−20)/10`, produzindo `{-1,0,1}`. Ajuste média/desvio apenas no treino; calcular com o conjunto completo vaza informação. Em RAG, compare chunks de 300 e 800 tokens medindo recall@k, latência e custo total, não apenas “respostas parecem melhores”.

**Teste de transferência:** dado um PDF com tabelas e PII, proponha parser, chunking, metadados, redaction e avaliação de recuperação; explique o que muda se a consulta exigir citações por seção.

#### 1.3 Validar qualidade e tratar viés

Cubra regras em Glue Data Quality/DataBrew; rotulagem; fontes de viés e mitigação por split, shuffle e augmentation; métricas em dados numéricos e multimodais; desbalanceamento; integridade de pares prompt–resposta e content safety; outliers, imputação e deduplicação.

**Diagnóstico:** acurácia de 96% em fraude com prevalência de 1% pode ser inferior ao classificador que sempre prevê “não fraude”. Calcule precision, recall, matriz de confusão e desempenho por segmento. Deduplicar depois do split também importa: cópias entre treino e teste inflam a métrica.

**Exercício:** crie contrato com taxa máxima de nulos, domínio de categorias, freshness e drift; defina quarentena versus imputação e descreva quando reamostragem prejudica calibração.

### Domínio 2 — modelos e FMs (24%)

#### 2.1 Escolher a abordagem de modelagem

Compare FMs do Bedrock por tarefa, qualidade e restrições; estratégias de fine-tuning; ML tradicional, GenAI, algoritmos e templates; serviço gerenciado versus solução customizada; padrões RAG; trade-offs de desempenho/treino/custo e qualidade/latência/custo; e serviços prontos como Textract, Rekognition, Comprehend e Transcribe.

**Fluxo de decisão:** comece pelo resultado mensurável. Extração padronizada de formulário favorece Textract; previsão tabular auditável favorece gradient boosting; resposta sobre documentos mutáveis favorece RAG antes de fine-tuning. Fine-tuning altera comportamento; RAG injeta conhecimento recuperável. Eles resolvem problemas diferentes e podem coexistir.

**Exercício:** para suporte jurídico com dados privados e atualização diária, compare prompt-only, RAG e fine-tuning usando sete critérios: atualização, proveniência, privacidade, qualidade, latência, custo e operação.

#### 2.2 Treinar, ajustar e customizar

Pratique algoritmos built-in e bibliotecas em SageMaker AI; script mode; Automatic Model Tuning; early stopping e treino distribuído; over/underfitting e catastrophic forgetting; ensembles; epochs/steps/batch size; prompt engineering/fine-tuning; e otimização de retrieval e embeddings.

**Exemplo numérico:** treino loss 0,08 e validação loss subindo de 0,21 para 0,34 indica overfitting. Mais epochs pioram. Use early stopping, regularização ou dados; não escolha o checkpoint final por hábito. Batch maior pode elevar throughput, mas muda memória e dinâmica de otimização.

**Teste de transferência:** construa um plano de HPO que declare espaço de busca, métrica, orçamento, parada, seed, artefatos e critério de promoção. Explique por que testar no conjunto final a cada tentativa invalida a estimativa.

#### 2.3 Analisar e avaliar sistemas ML/AI

Cubra MLflow no SageMaker, avaliações e Prompt Management no Bedrock; baseline e drift; shadow variants; explicabilidade; convergência; avaliação tradicional e GenAI; human-in-the-loop; BLEU, ROUGE, BERTScore e similaridade semântica; bias/content quality/LLM-as-a-judge; e precisão de retrieval em RAG.

**Exemplo numérico:** com TP=80, FP=20 e FN=40, precision=0,80, recall=0,667 e F1≈0,727. Se falso negativo custa dez vezes mais, maximizar acurácia não representa o negócio. Para RAG, se 8 de 10 consultas têm documento relevante no top-5, recall@5=0,8; ainda é preciso medir groundedness da resposta.

**Exercício:** monte uma avaliação em duas etapas: retrieval (recall@k/MRR) e generation (correção, citação, segurança), com avaliador humano cego em amostra. Defina como auditar um LLM-as-a-judge contra humanos.

### Domínio 3 — implantação e orquestração (24%)

#### 3.1 Gerenciar infraestrutura de implantação

Estude compute e targets; orquestradores e multi-model/multi-container; inferência real-time versus batch; opções de FM; importação de modelos externos em SageMaker/Bedrock; agentes, ferramentas e protocolos; hosting/alocação de FM; e retrieval/reranking em RAG.

**Caso:** 30 modelos pequenos por cliente com tráfego esporádico podem compartilhar endpoint multi-model; um modelo pesado com p99 rigoroso pode exigir endpoint dedicado e capacidade provisionada. Batch Transform serve milhões de registros sem resposta síncrona. A escolha nasce de SLO, tamanho, concorrência e isolamento.

**Exercício:** escolha target para (a) scoring noturno de 50 milhões de linhas, (b) API p95<150 ms, (c) chatbot com ferramentas. Inclua falha segura e rollback.

#### 3.2 Provisionar e configurar recursos

Pratique on-demand versus provisionado; automação entre stacks; containers; endpoints SageMaker em VPC; SDK/CLI/Boto3; métrica de autoscaling; Bedrock Knowledge Bases, índice vetorial e retrieval; pipelines de recuperação; estado de agentes; escala GPU; e infraestrutura agentic.

**Decisão:** escalar apenas por CPU falha quando o gargalo é concorrência/invocations por instância ou fila. Defina target tracking na métrica causal, limites e cooldown. Em VPC, planeje subnets, security groups, endpoints privados, DNS e egress; “colocar na VPC” sem caminhos de dados pode quebrar a implantação.

**Teste de transferência:** escreva um runbook para endpoint privado que não baixa artefatos do S3. Liste rota, endpoint, policy, IAM, KMS e logs a verificar antes de aumentar permissões.

#### 3.3 Automatizar orquestração e CI/CD

Cubra canary/blue-green e rollback; CodeBuild, CodeCommit, CodeDeploy, CodePipeline e CodeConnections; jobs de treino/inferência; testes de código, dados, modelo, prompt e integração; retraining; Model Registry/MLflow; Prompt Management; versionamento de agentes e FMs; e refresh de RAG/knowledge base.

**Mecanismo:** uma pipeline confiável promove um conjunto imutável: código, imagem, dados/manifesto, hiperparâmetros, modelo, prompt e configuração. Gates verificam schema, métrica, segurança e regressão antes de produção. Monitoramento pós-deploy dispara rollback, não retreino cego.

**Exercício:** desenhe uma promoção dev→staging→prod para RAG. Inclua teste de chunking, golden queries, prompt versionado, índice blue/green, aprovação e rollback coordenado entre modelo, prompt e knowledge base.

### Domínio 4 — operação, custo e segurança (24%)

#### 4.1 Monitorar inferência e desempenho

Estude CloudWatch GenAI observability, Bedrock Model Evaluation e pipelines de drift; anomalias de processamento/inferência; mudança de distribuição; A/B testing; falhas de coordenação, stream truncado e ferramentas de agentes; e monitoramento específico de FMs.

**Diagnóstico em camadas:** primeiro saúde do serviço (erros, p95/p99, throttling), depois qualidade de dados/features, qualidade de modelo e finalmente resultado de negócio. Drift de entrada não prova queda de qualidade; é sinal para comparar com labels atrasados e métricas de outcome.

**Exercício:** taxa de erro fica estável, mas conversão cai 12%. Formule hipóteses, instrumentação e ordem de investigação sem atribuir causalidade ao primeiro gráfico.

#### 4.2 Otimizar custo e desempenho

Cubra famílias de instância; CloudWatch, AgentCore Observability e X-Ray; dashboards; capacidade, confiabilidade e performance; budgets/quotas; opções de compra; custo de FM em produção; consumo de agentes; otimização de inferência e tokens; custo de embeddings e armazenamento vetorial.

**Exemplo numérico:** uma chamada com 1.500 tokens de entrada e 500 de saída custa `1.500×preço_in + 500×preço_out`. Multiplique por taxa, retries e chamadas de ferramenta. Reduzir prompt em 20% não reduz necessariamente custo total se piorar retrieval e provocar nova chamada.

**Teste de transferência:** compare endpoint sempre ligado com serverless/on-demand para tráfego irregular. Calcule custo mensal, cold start, p99, quota, disponibilidade e custo de erro; escolha com base no SLO, não no menor preço unitário.

#### 4.3 Proteger workloads e endpoints

Pratique varredura de código/imagem com CodeGuru/Inspector; menor privilégio para artefatos; papéis/policies; CloudTrail/Config e logs; troubleshooting; VPC/subnet/security group; riscos específicos de ML/AI; API keys do Bedrock versus credenciais IAM; Guardrails, PII e responsible AI.

**Modelo de ameaça:** dados e prompts podem conter instruções hostis; modelo pode tentar ferramenta indevida; artefato ou imagem pode ser adulterado; logs podem vazar conteúdo. Use validação, isolamento, IAM por ação/recurso, KMS, provenance, allowlist de ferramentas, Guardrails e auditoria. Guardrail não substitui autorização.

**Exercício:** escreva policy mínima para um runtime que invoca um único modelo e consulta uma knowledge base, sem treinar nem administrar recursos. Descreva como investigar `AccessDenied` usando identidade efetiva, policy, resource policy, SCP, KMS e CloudTrail.

## Rotina recomendada para MLA-C02

1. Faça um diagnóstico autoral sem consultar material e registre por task statement, não apenas a nota total.
2. Estude um domínio por vez e implemente um artefato pequeno: pipeline de dados, experimento, endpoint/pipeline e painel/runbook.
3. Resolva as questões autorais explicando por que cada distrator falha. Refaça somente depois de revisar o mecanismo.
4. Execute o blueprint bilíngue como revisão cronometrada de 50 minutos. Ele replica os pesos 28/24/24/24 com 25 itens e usa a cadência de dois minutos por item anunciada para o beta, mas não replica a dificuldade nem a psicometria da AWS.
5. Na última revisão, percorra as 12 task statements e prove cada uma com uma decisão, uma métrica e uma falha que você saberia diagnosticar.

## Percurso histórico próprio: MLS-C01 Specialty

O **AWS Certified Machine Learning – Specialty (MLS-C01)** foi aposentado em **31 de março de 2026**. A [página oficial histórica](https://aws.amazon.com/certification/certified-machine-learning-specialty/) informa que credenciais obtidas continuam ativas por três anos desde a obtenção. Era uma certificação Specialty para profissionais de AI/ML/data science com dois ou mais anos em workloads AWS; não é antecessora de título nem equivalente ao Associate MLA-C02.

O [guia oficial MLS-C01](https://docs.aws.amazon.com/aws-certification/latest/machine-learning-specialty-01/) tinha 65 questões (50 pontuadas e 15 não pontuadas), 180 minutos, escala 100–1.000 e mínimo 750. Seus quatro domínios e pesos eram:

| Domínio legado | Peso | Objetivos históricos |
| --- | ---: | --- |
| 1. Data Engineering | 20% | 1.1 repositórios; 1.2 ingestão; 1.3 transformação |
| 2. Exploratory Data Analysis | 24% | 2.1 saneamento/preparo; 2.2 feature engineering; 2.3 análise/visualização |
| 3. Modeling | 36% | 3.1 enquadrar problema; 3.2 selecionar modelo; 3.3 treinar; 3.4 otimizar hiperparâmetros; 3.5 avaliar |
| 4. ML Implementation and Operations | 20% | 4.1 desempenho/HA/escala/resiliência; 4.2 serviços/features; 4.3 segurança; 4.4 implantar/operar |

### Trilha de estudo MLS-C01, além dos percentuais

**1 — Data Engineering.** Caso: dados de transações chegam em lote, CDC e stream; desenhe repositório com retenção e replay. Diagnóstico: pequenos arquivos em excesso, skew de partição e schema drift causam lentidão ou perda. Exercício aplicado: compare Kinesis, Glue/EMR e S3 por latência, escala e reprocessamento; produza uma transformação idempotente e um teste de contrato.

**2 — Exploratory Data Analysis.** Caso: 8% de nulos concentram-se em uma região e o label tem 1:50. Diagnóstico: imputação global e split aleatório escondem a mudança temporal. Exercício aplicado: gere perfis por tempo/segmento, selecione imputação, codificação e scaling dentro da pipeline, e demonstre que estatísticas do teste não vazam no treino.

**3 — Modeling.** Caso: risco de churn com custo assimétrico e ação limitada a 5% dos clientes. Diagnóstico: AUC pode melhorar enquanto precision@5% piora. Exercício aplicado: enquadre a decisão, crie baseline, compare algoritmo interpretável e ensemble, faça HPO com validação temporal e selecione threshold pela utilidade esperada. Teste de transferência: com TP=45, FP=15, FN=30, calcule precision=0,75, recall=0,60 e F1≈0,667; diga qual erro otimizar se perder um cliente custa quatro vezes o contato indevido.

**4 — Implementation and Operations.** Caso: endpoint crítico sofre picos 10× e o feature pipeline muda sem versionamento. Diagnóstico: autoscaling mascara regressão de latência, mas não incompatibilidade de schema. Exercício aplicado: registre modelo e manifesto, faça canary, monitore latência/erro/drift/outcome, teste rollback e aplique IAM/KMS/VPC. Teste de transferência: explique como distinguir throttling, saturação, drift e falha de dependência a partir de métricas e traces antes de retreinar.

### Como aproveitar o legado sem alegar equivalência

- Reuse Data Engineering e EDA para o Domínio 1 do MLA-C02, acrescentando embeddings, multimodalidade, RAG e integridade de dados de IA.
- Reuse Modeling para o Domínio 2, acrescentando seleção/customização de FMs, avaliação de GenAI, human evaluation e retrieval.
- Distribua Implementation and Operations entre os Domínios 3 e 4, acrescentando agentes, knowledge bases, versionamento de prompt, observabilidade e custo por tokens.
- Não converta uma aprovação ou nota MLS-C01 em “equivalência” MLA-C02: públicos-alvo, níveis, códigos, blueprint e mínimos são diferentes.

## Fontes oficiais

- [Guia vigente MLA-C02](https://docs.aws.amazon.com/aws-certification/latest/machine-learning-engineer-associate-02/)
- [Comparação oficial MLA-C01 × MLA-C02](https://docs.aws.amazon.com/aws-certification/latest/machine-learning-engineer-associate-02/mla-02-comparison.html)
- [Anúncio da transição e beta, setembro de 2026](https://aws.amazon.com/blogs/training-and-certification/september-2026-new-offerings/)
- [Política geral de beta exams](https://aws.amazon.com/certification/policies/before-testing/)
- [Página da certificação Machine Learning Engineer – Associate](https://aws.amazon.com/certification/certified-machine-learning-engineer-associate/)
- [Página histórica Machine Learning – Specialty](https://aws.amazon.com/certification/certified-machine-learning-specialty/)
- [Guia oficial histórico MLS-C01](https://docs.aws.amazon.com/aws-certification/latest/machine-learning-specialty-01/)

Consulta e verificação deste roteiro: 6 de dezembro de 2026. A data de consulta não é data de publicação das fontes.

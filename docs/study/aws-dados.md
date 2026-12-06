# Trilha AWS de dados: DEA-C01 e certificações históricas

> Verificado em **6 de dezembro de 2026**. A certificação ativa estudada aqui é a **AWS Certified Data Engineer – Associate (DEA-C01)**. DAS-C01, DBS-C01 e BDS-C00 são referências históricas, não opções de agendamento.

## Decisão rápida

Escolha o DEA-C01 se você implementa pipelines, integra fontes, transforma e modela dados, opera cargas analíticas e aplica segurança e governança na AWS. A AWS descreve o candidato ideal como alguém com 2–3 anos em engenharia ou arquitetura de dados e 1–2 anos de prática em serviços AWS. Não há pré-requisito formal publicado, mas a prova não é uma introdução à nuvem.

No retrato de 6/12/2026, a prova tem 65 questões de múltipla escolha ou múltiplas respostas, 130 minutos, preço-base de USD 150 e oferta em inglês, japonês, coreano e chinês simplificado. O guia informa 50 questões pontuadas, 15 não pontuadas, escala de 100 a 1.000 e nota mínima 720; a pontuação é compensatória, sem nota de corte por domínio.

Fontes: [página oficial da certificação](https://aws.amazon.com/certification/certified-data-engineer-associate/) e [guia oficial DEA-C01](https://docs.aws.amazon.com/aws-certification/latest/data-engineer-associate-01/).

## Currículo vigente: guia 1.2

O pacote fixa a versão **1.2**, publicada em **26/11/2026**. A revisão 1.2 apenas atualizou serviços fora de escopo. A revisão 1.1, publicada em 12/12/2025, reorganizou conhecimentos e skills e acrescentou temas que notas antigas podem omitir, entre eles processamento com LLMs, tabelas abertas como Apache Iceberg, índices vetoriais HNSW/IVF, vetorização e Amazon SageMaker Catalog. Reconfira o PDF ao marcar a prova: a AWS publica revisões antes de elas incidirem no exame.

| Domínio | Peso | Task statements estudáveis |
|---|---:|---|
| 1. Data Ingestion and Transformation | 34% | 1.1 Perform data ingestion; 1.2 Transform and process data; 1.3 Orchestrate data pipelines; 1.4 Apply programming concepts |
| 2. Data Store Management | 26% | 2.1 Choose a data store; 2.2 Understand data cataloging systems; 2.3 Manage the lifecycle of data; 2.4 Design data models and schema evolution |
| 3. Data Operations and Support | 22% | 3.1 Automate data processing by using AWS services; 3.2 Analyze data by using AWS services; 3.3 Maintain and monitor data pipelines; 3.4 Ensure data quality |
| 4. Data Security and Governance | 18% | 4.1 Apply authentication mechanisms; 4.2 Apply authorization mechanisms; 4.3 Ensure data encryption and masking; 4.4 Prepare logs for audit; 4.5 Understand data privacy and governance |

Os nomes acima seguem o guia, em inglês, para que o estudante consiga conferir a rastreabilidade. O pacote `content/programs/aws/data-engineer-associate/` oferece uma aula e uma questão em `pt-BR` e `en-US` para cada task statement.

## Roteiro de estudo por evidência

### 1. Construa uma esteira pequena, mas completa

Use um caso único — por exemplo, pedidos de varejo — e faça-o atravessar quatro fronteiras:

1. Eventos entram por Kinesis ou MSK e lotes pousam no S3. Documente retenção, replay, checkpoint, throttling e idempotência.
2. Glue ou EMR transforma os dados em Parquet particionado. Meça shuffle, skew, arquivos pequenos, bytes lidos e custo.
3. Step Functions, MWAA ou Glue workflows coordena dependências, tentativas e quarentena. O serviço escolhido deve corresponder à semântica do fluxo, não à familiaridade da equipe.
4. Athena ou Redshift atende consumidores. Publique catálogo, qualidade, linhagem, atualidade e regra de acesso.

### 2. Estude armazenamento por padrão de acesso

Compare S3/lakehouse, Redshift, RDS, DynamoDB, Kinesis/MSK e memória a partir de latência, forma da consulta, consistência, concorrência, evolução de esquema e custo. Inclua Iceberg, HNSW e IVF porque são skills vigentes. Pratique também `COPY`/`UNLOAD`, ciclo de vida S3, versões, TTL do DynamoDB, schema conversion, partições, compressão e linhagem.

### 3. Opere a carga como produto

Separe métricas, logs de aplicação e trilha de API. CloudWatch responde pelo comportamento operacional; CloudTrail responde por atividade de API; CloudTrail Lake, Athena, Logs Insights ou OpenSearch consultam evidências conforme volume e latência. Defina SLO, alerta acionável, dono, runbook, qualidade, quarentena e reconciliação. Simule atraso, duplicata, partição quente, destino lento e schema incompatível.

### 4. Feche segurança e governança de ponta a ponta

Use identidades federadas e papéis temporários, privilégio mínimo, Secrets Manager quando houver segredo, Lake Formation para permissões governadas, KMS e TLS para criptografia, mascaramento onde o consumidor não deve ver PII, Macie para descoberta de dados sensíveis, AWS Config para mudanças e controles regionais que incluam backups e réplicas. Diferencie autenticação de autorização e acesso de rede de permissão de dados.

## Projetos para carreira

- **Pipeline confiável:** evento → transformação → tabela curada, com replay, idempotência, DLQ/quarentena e teste de recuperação.
- **Lakehouse evolutivo:** S3 + catálogo + Iceberg, mudança de esquema retrocompatível, partições e consulta Athena com medição de bytes.
- **Operação observável:** painel de atraso, falhas, qualidade e custo, mais um incidente reproduzido e um runbook curto.
- **Compartilhamento governado:** descoberta de PII, classificação, Lake Formation, KMS entre contas e evidência do CloudTrail.

Em entrevista, explique restrições e alternativas: “escolhi Glue em vez de Lambda porque o shuffle e a duração excedem o perfil de função”; “usei Step Functions porque precisava de estado explícito e compensação”; “saltei uma chave quente e reconciliei agregações”. Isso demonstra engenharia, não memorização.

## Como usar o pacote Matrix

1. Faça as 17 questões como diagnóstico inicial.
2. Estude a aula do objetivo errado e execute o exercício aplicado até cumprir o critério de sucesso.
3. Refaça o diagnóstico misturado. O blueprint tem uma questão por objetivo; ele deliberadamente não simula a distribuição de 65 itens.
4. Para prontidão final, use o conjunto e o pretest oficiais no AWS Skill Builder e confira novamente guia, preço e idiomas.

## Certificações aposentadas e relação com o DEA

Para estudar Big Data, Data Analytics ou Database Specialty em profundidade, o roteiro histórico traz os domínios de cada edição, desafios de projeto e respostas comentadas. [Percurso das três especialidades](aws-dados-historico.md)

| Exame histórico | Situação e data | Relação cuidadosa com a trilha atual |
|---|---|---|
| AWS Certified Big Data – Specialty (BDS-C00) | A AWS prorrogou a aposentadoria até **1/7/2020**. O DAS-C01 ficou disponível em 13/4/2020 e a AWS declarou que ele substituía o BDS-C00. | Material BDS é útil como história de analytics, mas nomes de serviços e escopo são antigos. Não o use como currículo atual do DEA. |
| AWS Certified Data Analytics – Specialty (DAS-C01) | Aposentada em **9/4/2024**; o último dia de prova foi 8/4/2024. | A AWS apresentou o DEA como alinhado ao cargo de engenheiro de dados e menos profundo/complexo que o DAS. Há sobreposição em ingestão, transformação, armazenamento, operação e segurança, mas não equivalência de nível ou cobertura. |
| AWS Certified Database – Specialty (DBS-C01) | Aposentada em **30/4/2024**; o último dia de prova foi 29/4/2024. | O DEA contém escolha de data store, migração, locks, modelagem e ciclo de vida, porém não é sucessor oficial nem substituto integral da profundidade de banco do DBS. Complete com documentação específica do mecanismo quando a carreira exigir DBA/arquitetura de bancos. |
| AWS Certified Data Engineer – Associate (DEA-C01) | Disponível desde **12/3/2024** e ativa em 6/12/2026. | É o currículo atual desta trilha para o papel de data engineer. Use o guia vigente, não uma fusão dos três exames aposentados. |

Credenciais aposentadas já obtidas continuam válidas pelo período aplicável da credencial; aposentadoria do exame não transforma automaticamente uma certificação anterior em DEA. Fontes oficiais: [lançamentos e aposentadorias de 2024](https://aws.amazon.com/blogs/training-and-certification/aws-certification-retirements-and-launches/), [comparação do DEA com o DAS](https://aws.amazon.com/blogs/training-and-certification/registration-open-for-aws-certified-data-engineer-associate-beta-exam/), [transição BDS-C00 para DAS-C01](https://aws.amazon.com/blogs/training-and-certification/support-for-aws-certification-candidates/) e [histórico do nome Data Analytics](https://aws.amazon.com/blogs/big-data/highlight-the-breadth-of-your-data-and-analytics-technical-expertise-with-new-aws-certification-beta/).

## Limitações e atualização

- O pacote cobre todos os 17 task statements; as skills são tratadas dentro da aula do objetivo, não cadastradas como 120 objetivos separados.
- As 17 questões `*-decision` e os exercícios das aulas são autorais, sem promessa de frequência de um serviço. Coleções adicionais de resolução guiada podem citar provas públicas de outras instituições e devem manter sua proveniência explícita.
- Os exercícios aplicados têm critérios verificáveis, mas não provisionam recursos nem geram custos automaticamente.
- A AWS pode alterar escopo, preço, idioma e nomes curtos de serviços. Verifique o guia e a página oficial na semana do agendamento.

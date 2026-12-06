# Roteiro prático dos exames AWS de dados aposentados

Este roteiro recupera três recortes históricos úteis para quem quer aprofundar dados na AWS: **Data Analytics – Specialty (DAS-C01)**, **Database – Specialty (DBS-C01)** e **Big Data – Specialty (BDS-C00)**. Eles não estão disponíveis para novas provas. Use-os como mapas de competências e casos de arquitetura, não como planos de certificação atuais.

As porcentagens abaixo vêm dos guias oficiais preservados pela AWS. Serviços, nomes e escopo refletem a época de cada guia; para cobertura vigente, prevalece o [guia atual do AWS Certified Data Engineer – Associate (DEA-C01)](https://docs.aws.amazon.com/aws-certification/latest/data-engineer-associate-01.html).

## Linha do tempo verificada

| Exame histórico | Situação documentada pela AWS |
| --- | --- |
| **BDS-C00 · AWS Certified Big Data – Specialty** | O [guia oficial v1.4](https://d1.awsstatic.com/training-and-certification/docs-bigdata-spec/AWS-Certified-Big-Data-Specialty_Exam-Guide.pdf) registra o código BDS-C00. A AWS prorrogou sua aposentadoria para **1º de julho de 2020** e informou que o DAS-C01, disponível desde **13 de abril de 2020**, o substituía. [Comunicado oficial de 13 de abril de 2020](https://aws.amazon.com/blogs/training-and-certification/support-for-aws-certification-candidates/) |
| **DAS-C01 · AWS Certified Data Analytics – Specialty** | Aposentado em **9 de abril de 2024**; o último dia indicado para realizar a prova foi 8 de abril. [Oferta e data de aposentadoria](https://aws.amazon.com/blogs/training-and-certification/feb-2024-new-offerings/) · [Comunicado de aposentadorias](https://aws.amazon.com/blogs/training-and-certification/aws-certification-retirements-and-launches/) |
| **DBS-C01 · AWS Certified Database – Specialty** | Aposentado em **30 de abril de 2024**; o último dia indicado para realizar a prova foi 29 de abril. [Oferta e data de aposentadoria](https://aws.amazon.com/blogs/training-and-certification/feb-2024-new-offerings/) · [Comunicado de aposentadorias](https://aws.amazon.com/blogs/training-and-certification/aws-certification-retirements-and-launches/) |

A mudança de BDS para DAS foi mais que uma troca de rótulo: a AWS descreveu o DAS-C01 como uma versão atualizada e mais ampla do exame que havia sido lançado em 2017 como Big Data – Specialty. [Anúncio do beta do DAS-C01](https://aws.amazon.com/blogs/big-data/highlight-the-breadth-of-your-data-and-analytics-technical-expertise-with-new-aws-certification-beta/) · [Lançamento da nova versão](https://aws.amazon.com/blogs/big-data/expertise-validation-in-aws-data-analytics-with-aws-certification/)

## Como usar este material

Para cada prova, faça três passagens:

1. **Reconstrua a decisão:** identifique volume, velocidade, variedade, consistência, latência, recuperação, acesso e custo antes de citar um serviço.
2. **Produza evidência:** diagrama, tabela de decisão, consulta, plano de migração, teste de falha ou política verificável.
3. **Atualize o desenho:** marque o que continua no DEA-C01, o que exige estudo especializado e o que era apenas nomenclatura da época.

O objetivo não é memorizar catálogos antigos. É conseguir explicar por que uma solução ingere, armazena, transforma, serve, monitora e protege dados sob requisitos mensuráveis.

## DAS-C01 · Data Analytics – Specialty

O [guia oficial DAS-C01 v1.1](https://d1.awsstatic.com/training-and-certification/docs-data-analytics-specialty/AWS-Certified-Data-Analytics-Specialty_Exam-Guide.pdf) organiza a prova assim:

| Domínio histórico | Peso |
| --- | ---: |
| Coleta | 18% |
| Armazenamento e gerenciamento de dados | 22% |
| Processamento | 24% |
| Análise e visualização | 18% |
| Segurança | 18% |

### Técnicas que o mapa ainda ensina

- **Coleta:** escolher batch ou streaming a partir de frequência, volume, origem, ordenação, formato, compressão, latência, persistência e tolerância a perda; prever falhas, retry, backpressure e replay.
- **Armazenamento e gestão:** derivar layout, partições, formato, esquema, catálogo, metadados, ciclo de vida e método de acesso a partir das consultas e da retenção.
- **Processamento:** comparar ETL/ELT, execução serverless ou em cluster, transformação incremental, paralelismo, checkpoints, idempotência, automação e recuperação.
- **Análise e visualização:** separar mecanismo de consulta, warehouse, busca e painel; escolher atualização, concorrência, latência e nível de agregação coerentes com o consumidor.
- **Segurança:** aplicar autenticação, autorização, criptografia, segregação, auditoria, governança e acesso por linha, coluna ou conjunto de dados quando necessário.

O artigo oficial [“10 study areas for the AWS Certified Data Analytics – Specialty exam”](https://aws.amazon.com/blogs/training-and-certification/10-study-areas-for-the-aws-certified-data-analytics-specialty-exam/) preserva o contexto de serviços da época, incluindo S3, Kinesis, MSK, Glue, EMR, Athena, Redshift, Lake Formation e QuickSight. Use a documentação atual de cada serviço antes de implementar.

### Exercício DAS-C01

Uma plataforma fictícia recebe eventos JSON continuamente e arquivos CSV noturnos. O negócio exige: perda máxima de 30 segundos no fluxo, replay por sete dias, consulta SQL de dados crus em até 15 minutos, painel diário, retenção de sete anos, exclusão por solicitação e acesso da equipe A somente ao seu domínio.

**Entrega:** uma tabela com as colunas `etapa`, `requisito`, `decisão`, `falha prevista`, `evidência` e `custo dominante`. Cubra coleta, zona crua, catálogo, transformação, consulta, painel e segurança. Inclua um teste de replay e um teste de acesso negado.

**Resposta de referência:** fluxo durável com retenção suficiente para replay; arquivos e eventos aterrissam em uma zona crua imutável no S3; catálogo e esquema distinguem dado cru de dado curado; transformação idempotente produz formato colunar e partições alinhadas às consultas; Athena atende exploração no lake e Redshift só entra se concorrência/modelagem de warehouse justificarem; o painel lê agregados, não o fluxo cru; Lake Formation/IAM limitam domínio, KMS protege dados e logs registram decisões. Uma solicitação de exclusão precisa alcançar cópias derivadas e evidenciar o resultado.

**Critério de conclusão:** cada requisito deve apontar para uma decisão e um teste. A solução reprova se disser apenas “use um data lake”, se não explicar replay/idempotência, se misturar dado cru e curado sem linhagem ou se conceder acesso ao bucket inteiro para resolver um problema de uma equipe.

### O que estudar hoje

O DEA-C01 absorve grande parte de coleta, transformação, armazenamento, catálogo, operação e segurança. A relação é direta com **Ingestão e transformação (34%)**, **Gerenciamento de data stores (26%)**, **Operações e suporte (22%)** e **Segurança e governança (18%)** do [guia atual DEA-C01](https://docs.aws.amazon.com/aws-certification/latest/data-engineer-associate-01.html). Atualize especialmente orquestração, qualidade de dados, observabilidade, replay, schema evolution, IaC e CI/CD. Visualização detalhada e desenho analítico profundo já não são o centro do exame ativo; estude-os conforme a função profissional.

## DBS-C01 · Database – Specialty

O [guia oficial DBS-C01 v2.2](https://d1.awsstatic.com/training-and-certification/docs-database-specialty/AWS-Certified-Database-Specialty_Exam-Guide.pdf) registra cinco domínios:

| Domínio histórico | Peso |
| --- | ---: |
| Projeto de banco específico para o workload | 26% |
| Implantação e migração | 20% |
| Gerenciamento e operações | 18% |
| Monitoramento e troubleshooting | 18% |
| Segurança de banco de dados | 18% |

O próprio guia declara ETL, pipelines de dados e arquitetura de data lake fora do papel-alvo. Essa fronteira é importante: DBS-C01 aprofundava o motor e o ciclo operacional do banco; DAS-C01 e DEA-C01 olham o fluxo de dados mais amplo.

### Técnicas que o mapa ainda ensina

- **Escolha do motor:** distinguir ACID e BASE e relacionar acesso relacional, chave-valor, documento, memória, grafo, série temporal e ledger ao workload, não à preferência da equipe.
- **Disponibilidade e recuperação:** separar Multi-AZ, réplica de leitura, backup, point-in-time recovery e estratégia multirregional; provar RPO e RTO com restauração.
- **Desempenho e custo:** medir antes de alterar; avaliar índice, partição, shard, cache, capacidade, armazenamento, conexão, plano de consulta e escalabilidade de leitura/escrita.
- **Migração:** definir homogênea ou heterogênea, conversão de esquema, carga inicial, CDC, validação, cutover e rollback. O guia cita AWS DMS, AWS SCT e ferramentas nativas.
- **Operação e segurança:** automatizar manutenção e backup, observar saturação e consultas, restringir rede e identidade, rotacionar segredos, cifrar transporte/repouso e auditar ações.

### Exercício DBS-C01

Uma corretora fictícia mantém ordens em PostgreSQL local. Ela exige transações ACID, RPO de cinco minutos, RTO de uma hora, leitura de relatórios sem prejudicar a escrita e migração com no máximo dez minutos de indisponibilidade. Sessões web expiram em 30 minutos e não precisam de joins. Auditoria deve identificar quem consultou dados sensíveis.

**Entrega:** uma matriz `componente → motor → consistência → HA/DR → escala → segurança → teste`. Acrescente uma sequência de migração com preparação, carga inicial, CDC, validação, cutover e rollback.

**Resposta de referência:** ordens permanecem em banco relacional compatível, com Multi-AZ para disponibilidade e réplica de leitura para descarregar relatórios; backup/PITR e ensaio de restauração demonstram RPO/RTO. Sessões cabem em chave-valor com TTL, sem forçar o modelo relacional. A migração usa avaliação e conversão de esquema quando necessárias, carga inicial mais CDC, reconciliação de contagens/valores, parada curta, promoção e caminho de retorno. IAM, segredo rotacionado, TLS, KMS, rede privada e logs de auditoria têm responsáveis distintos.

**Critério de conclusão:** justifique por padrão de acesso e requisito. Multi-AZ não pode ser apresentado como escala de leitura, réplica não pode substituir backup e “DMS” sozinho não é plano de migração. Inclua ao menos uma consulta ou soma de controle que compare origem e destino e um teste cronometrado de restauração.

### O que estudar hoje

O DEA-C01 mantém escolha de data store, modelagem, catálogo, ciclo de vida, ingestão por DMS, operação e segurança, mas não substitui a profundidade de uma especialidade de bancos. Use o [domínio atual de gerenciamento de data stores](https://docs.aws.amazon.com/aws-certification/latest/data-engineer-associate-01/data-engineer-associate-01-domain2.html) para o recorte do exame ativo e continue praticando documentação atual de RDS/Aurora, DynamoDB, ElastiCache, Neptune, DocumentDB e serviços especializados conforme o trabalho exigir. Preserve os exercícios de restore, failover, plano de consulta e migração; descarte a memorização de limites históricos.

## BDS-C00 · Big Data – Specialty

O [guia oficial BDS-C00 v1.4](https://d1.awsstatic.com/training-and-certification/docs-bigdata-spec/AWS-Certified-Big-Data-Specialty_Exam-Guide.pdf) comprova o código e estes pesos:

| Domínio histórico | Peso |
| --- | ---: |
| Coleta | 17% |
| Armazenamento | 17% |
| Processamento | 17% |
| Análise | 17% |
| Visualização | 12% |
| Segurança de dados | 20% |

### Técnicas que o mapa ainda ensina

- Desenhar o caminho completo do dado e explicitar ordenação, durabilidade, formato, metadados e integridade em cada fronteira.
- Escolher armazenamento por acesso e estrutura; separar retenção barata, processamento distribuído, consulta interativa e serving.
- Dimensionar particionamento e paralelismo, reconhecer skew, arquivos pequenos, gargalo de shuffle e custo de varredura.
- Relacionar análise e visualização ao consumidor, à atualização e à governança, sem usar o painel como camada de correção dos dados.
- Tratar segurança como domínio transversal: criptografia, identidade, integridade, governança e requisitos regulatórios somavam o maior peso individual.

### Exercício BDS-C00

Uma empresa fictícia recebe 500 GB diários de telemetria compactada. Cientistas consultam dois anos de histórico; operações precisa detectar anomalias em cinco minutos; diretoria recebe agregados semanais. Um reenvio pode repetir um lote inteiro, e cada unidade de negócio só pode ler o próprio prefixo.

**Entrega:** desenhe seis caixas, uma por domínio histórico, e anote em cada seta formato, chave de idempotência, retenção, latência e identidade. Faça uma conta simples de bytes varridos comparando CSV integral com formato colunar particionado.

**Resposta de referência:** coleta durável conserva uma chave de evento/lote e suporta replay; S3 mantém zona crua e histórico; processamento distribuído ou gerenciado deduplica e gera dados colunares particionados; o caminho de cinco minutos usa processamento contínuo separado do batch histórico; mecanismo SQL/warehouse atende exploração e agregação; QuickSight ou outra camada de BI consome conjuntos curados; acesso é federado e limitado por unidade, com KMS e auditoria. A economia vem de ler apenas colunas/partições necessárias, não de comprimir sem considerar a consulta.

**Critério de conclusão:** o diagrama deve explicar o lote repetido, o SLA de cinco minutos e o isolamento por unidade. Reprova se um único job semanal tentar cumprir detecção em cinco minutos, se a deduplicação depender da hora de chegada ou se o painel acessar toda a zona crua.

### O que estudar hoje

BDS-C00 é útil como checklist do ciclo analítico, mas DAS-C01 já o substituiu em 2020 e ambos estão aposentados. Leve ao DEA-C01 os fundamentos de ingestão batch/stream, replay, formatos, partições, transformação, automação, operação, qualidade, custo e segurança. Atualize nomes e recursos pelo [guia atual e sua lista de serviços em escopo](https://docs.aws.amazon.com/aws-certification/latest/data-engineer-associate-01/dea-01-in-scope-services.html). Visualização e exploração analítica continuam úteis para carreira, porém não devem deslocar a prática de implementação e operação cobrada hoje.

## Relação real com o DEA-C01

A AWS descreve o DEA-C01 como certificação alinhada ao papel de engenheiro de dados, com foco em ingestão, transformação, armazenamento, gerenciamento, monitoramento, troubleshooting, custo, desempenho, qualidade e segurança. O anúncio do beta também contrasta essa orientação de função com a abrangência da especialidade DAS-C01. [Anúncio oficial do DEA-C01 e aposentadoria do DAS-C01](https://aws.amazon.com/blogs/training-and-certification/registration-open-for-aws-certified-data-engineer-associate-beta-exam/) · [Guia DEA-C01](https://docs.aws.amazon.com/aws-certification/latest/data-engineer-associate-01.html)

| Competência histórica | No DEA-C01 atual | Complemento fora do núcleo |
| --- | --- | --- |
| Coleta batch/stream, formatos, replay e transformação | Direta: domínio 1 | Estudo avançado de engines específicas |
| Escolha de store, catálogo, esquema e ciclo de vida | Direta: domínio 2 | Administração profunda de cada banco |
| Automação, observabilidade, troubleshooting, qualidade, custo e desempenho | Direta: domínio 3 | Operação especializada de warehouse/streaming em escala extrema |
| IAM, autorização, criptografia, privacidade, governança e auditoria | Direta: domínio 4 | Requisitos jurídicos e controles próprios da organização |
| Visualização e storytelling analítico | Secundária ao papel atual | BI, semântica e experiência do consumidor |
| HA/DR, tuning e migração profunda de bancos | Parcial, conforme pipeline/store | Continuidade de negócios e engenharia de banco especializada |

### Projeto integrador curto

Escolha um único conjunto fictício e produza quatro artefatos:

1. contrato de ingestão com chave idempotente, replay e quarentena;
2. tabela de escolha de store com acesso, consistência, retenção e custo;
3. execução observável com teste de qualidade, alarme e runbook de recuperação;
4. matriz de acesso, criptografia, linhagem e auditoria.

**Resposta/critério:** cada artefato deve citar um requisito, uma decisão e uma evidência executável. Para representar a herança DAS/BDS, inclua uma consulta e um consumidor; para representar DBS, inclua restore ou migração validada; para representar DEA, automatize o caminho, teste reprocessamento e mostre como diagnosticar uma falha. O projeto está completo quando outra pessoa consegue repetir o processamento, conferir a mesma saída e negar um acesso que deveria falhar.

## Fontes oficiais preservadas

- [Guia DAS-C01 v1.1](https://d1.awsstatic.com/training-and-certification/docs-data-analytics-specialty/AWS-Certified-Data-Analytics-Specialty_Exam-Guide.pdf)
- [Guia DBS-C01 v2.2](https://d1.awsstatic.com/training-and-certification/docs-database-specialty/AWS-Certified-Database-Specialty_Exam-Guide.pdf)
- [Guia BDS-C00 v1.4](https://d1.awsstatic.com/training-and-certification/docs-bigdata-spec/AWS-Certified-Big-Data-Specialty_Exam-Guide.pdf)
- [Amostras oficiais DAS-C01](https://d1.awsstatic.com/training-and-certification/docs-data-analytics-specialty/AWS-Certified-Data-Analytics-Specialty_Sample-Questions.pdf)
- [Amostras oficiais BDS-C00](https://d1.awsstatic.com/training-and-certification/docs-bigdata-spec/AWS-Certified-Big-Data-Specialty_Sample-Questions.pdf)
- [Guia vivo DEA-C01](https://docs.aws.amazon.com/aws-certification/latest/data-engineer-associate-01.html)

Esses PDFs históricos são evidência do escopo das versões indicadas, não promessa de que nomes, limites ou recomendações de serviço continuem atuais. Valide qualquer implementação na documentação vigente da AWS.

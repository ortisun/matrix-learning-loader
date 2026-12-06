# Caso prático offline: dados e risco de uma carteira fictícia

Este caso produz uma peça de portfólio executável: um pipeline local ingere lotes de negócios fictícios, elimina uma reentrega, respeita um corte temporal, aplica um escopo mínimo de acesso, reconcilia caixa e posições, calcula exposição e NAV, treina um modelo linear com divisão temporal e registra linhagem por SHA-256.

A execução usa Python e sua biblioteca padrão sobre arquivos locais. O manifesto de Pod é avaliado estaticamente como JSON. O resultado demonstra desenho, implementação e verificação reproduzíveis no computador do aluno, sem representar uma implantação em nuvem ou em cluster.

## História do caso

A fictícia Aurora Pesquisa recebe negócios de uma mesa brasileira. O arquivo `lote-002-retry.csv` é uma reentrega integral de um evento já processado. Outro lote contém um negócio de uma mesa fora do escopo permitido e um negócio posterior ao horário de corte. O fechamento só é confiável se o pipeline:

1. tornar a ingestão idempotente sem contar a reentrega;
2. impedir lookahead no fechamento e no ciclo de ML;
3. separar rejeições operacionais em uma quarentena auditável;
4. reconciliar o efeito financeiro de compras, vendas e taxas;
5. demonstrar que a exposição está dentro do limite;
6. registrar origem e hash dos dados;
7. descrever um Pod com privilégio e recursos mínimos.

```text
lotes CSV ──> deduplicação ──> corte e escopo ──> negócios aceitos
                    │                 │                   │
                    └────────────> quarentena             ├─> caixa, posições, NAV e limite
                                                         └─> evidência de linhagem

preços fictícios ──> retornos por data ──> split temporal ──> modelo + métrica
manifesto JSON ────────────────────────────────────────────> verificação defensiva do Pod
```

## O que está fixado

| Entrada | Decisão observável |
| --- | --- |
| `config.json` | Corte em `2026-01-06T18:00:00Z`, caixa inicial de R$ 100.000, limite bruto de R$ 15.000 e escopo `mesa-renda-variavel`/`RV-BR` |
| `data/lotes/*.csv` | Sete linhas: quatro aceitas, uma duplicata, uma fora do escopo e uma posterior ao corte |
| `data/market_prices.csv` | Nove datas e dois símbolos totalmente fictícios, suficientes para treino e teste temporal |
| `exercise/pod.json` | Manifesto inicial propositalmente incompleto, que deve falhar no critério defensivo |

Os símbolos `FIC1` e `FIC2`, valores, mesas e eventos são inventados. Não correspondem a ativos, pessoas ou operações reais.

## Seu exercício

Faça a primeira tentativa sem abrir `solution/`.

1. Copie `exercise/portfolio_pipeline.py` e `exercise/pod.json` para uma pasta de trabalho.
2. Implemente a interface:

   ```bash
   python3 portfolio_pipeline.py \
     --input ./data \
     --config ./config.json \
     --output ./output
   ```

3. Gere estes artefatos: `summary.json`, `accepted_trades.csv`, `quarantine.csv`, `features.csv`, `model.json`, `model_metrics.json` e `lineage.json`.
4. Use `event_id` como chave idempotente. Registre a segunda ocorrência em quarentena; não a some ao caixa.
5. Não aceite um negócio após o corte nem fora de `allowed_sources`/`allowed_desks`. Não coloque credenciais em código, JSON, argumentos ou variáveis do Pod.
6. Calcule caixa, posições, valor de mercado, exposição bruta, NAV e P&L. Faça a avaliação pelos preços da data fixada, sem buscar cotações externas.
7. Para cada símbolo, use o retorno do dia como única feature e o retorno do dia seguinte como alvo. Uma linha de treino só pode ter `target_date <= model_cutoff_date`; as demais são teste.
8. Complete o Pod com requests/limits de CPU e memória, `runAsNonRoot`, seccomp `RuntimeDefault`, filesystem somente leitura, elevação de privilégio desabilitada, capabilities removidas e token de ServiceAccount não montado.

Execute sua entrega:

```bash
cd docs/study/pratica/aws-dados-financeiros
python3 verify.py \
  --submission /caminho/para/portfolio_pipeline.py \
  --pod /caminho/para/pod.json
```

O verificador cria uma pasta temporária, executa a submissão com as entradas fixas e a remove ao final. A aprovação exige `APROVADO: 7/7 critérios`.

O escopo do verificador é intencionalmente local e determinístico. Ele relê as fixtures para recomputar as 14 linhas de features, o split 8/6, os coeficientes, cada previsão, o RMSE, os tamanhos e os hashes SHA-256. Portanto, contagens declaradas, hashes apenas bem formatados ou métricas finitas sem correspondência com as entradas não são aceitos.

## Solução de referência

Depois da tentativa independente:

```bash
cd docs/study/pratica/aws-dados-financeiros
python3 verify.py \
  --submission solution/portfolio_pipeline.py \
  --pod solution/pod.json
```

Resultado financeiro esperado para conferir sua lógica:

| Medida | Valor |
| --- | ---: |
| Caixa final | R$ 90.054,00 |
| Posição FIC1 | 80 unidades |
| Posição FIC2 | 40 unidades |
| Exposição bruta | R$ 10.400,00 |
| NAV | R$ 100.454,00 |
| P&L contra o caixa inicial | R$ 454,00 |
| Linhas de treino/teste | 8 / 6 |

Os números permitem reconciliar o resultado, mas não substituem os arquivos de evidência. O revisor deve conseguir localizar a duplicata, a violação de escopo, o evento futuro, a data usada por cada feature e o hash de cada entrada.

## Critérios observados

| Critério | Evidência produzida |
| --- | --- |
| Contrato de saída | Sete arquivos com nomes e formatos estáveis |
| Idempotência, autorização e corte | IDs aceitos e razões `duplicate_event`, `unauthorized_scope` e `after_cutoff` |
| Reconciliação financeira | Caixa, posições e NAV fecham com os negócios aceitos e suas taxas |
| Limite de risco | Exposição bruta de R$ 10.400 abaixo de R$ 15.000 |
| ML sem lookahead | `feature_date < target_date`; treino termina no corte e teste começa depois dele |
| Linhagem | Caminho, tamanho e SHA-256 de cada entrada fixa |
| Pod defensivo | Recursos explícitos, usuário não root, seccomp, filesystem somente leitura, sem elevação, sem capabilities e sem token automático |

## Como o caso se conecta à carreira

O caso usa padrões transferíveis, sem simular que um serviço gerenciado foi executado:

- **Engenharia de dados AWS:** os arquivos representam objetos imutáveis; esquema, partição lógica, reprocessamento idempotente, quarentena e linhagem são decisões que precedem um desenho com Amazon S3, AWS Glue, Athena ou Redshift. Em uma entrevista, explique primeiro o contrato e só depois escolha serviços.
- **Ciclo de ML:** o corte temporal, o artefato de modelo, a métrica de teste e a reprodução por hashes exercitam fundamentos anteriores a pipelines como SageMaker. A demonstração importante é provar que o alvo futuro não entrou na feature nem no treino.
- **Segurança defensiva:** a allowlist local representa a regra de negócio de privilégio mínimo; o Pod não recebe credenciais AWS e o verificador rejeita nomes comuns de variáveis de credencial. Em nuvem, a identidade e a política seriam desenhadas separadamente, com permissões mínimas e credenciais temporárias.
- **Kubernetes:** requests/limits tornam a expectativa de recursos explícita; SecurityContext, seccomp e remoção de token/capabilities reduzem a superfície do workload. O arquivo demonstra intenção, não que um cluster aceitou ou executou o Pod.
- **Análise financeira e CNPI:** a reconciliação liga negócios a caixa, posições, valor de mercado, exposição, NAV e P&L. O limite de exposição é um controle observável; o modelo estatístico fictício não é tese, suitability ou recomendação.

## Perguntas para defender o portfólio

1. Por que a chave idempotente é `event_id`, e o que mudaria se duas fontes pudessem reutilizá-la?
2. Qual evidência prova que o retry não alterou caixa nem posição?
3. Por que o split usa a data do alvo, e onde ocorreria lookahead se o corte fosse aplicado apenas à feature?
4. Que diferença existe entre exposição bruta, valor líquido e risco de mercado?
5. Quais controles pertencem à regra financeira, ao pipeline, ao sistema operacional e ao orquestrador?
6. Se o volume crescesse, que contrato permaneceria igual ao trocar arquivos locais por armazenamento e processamento gerenciados?

Respostas esperadas: a chave precisa ser única no domínio ou composta com a origem; a quarentena, os IDs aceitos e a reconciliação demonstram a não duplicação; o alvo pertence ao futuro e deve definir a fronteira de treino; exposição bruta soma valores absolutos e não mede sozinha volatilidade ou perda; cada camada deve ter um controle com dono e evidência; esquema, idempotência, corte, reconciliação, linhagem e critérios de aceitação não dependem do provedor.

## Testes do próprio caso

```bash
python3 -m unittest discover -s tests -v
```

Os testes usam somente diretórios temporários. Para tornar este projeto uma peça de portfólio pessoal, acrescente um diagrama seu, uma decisão arquitetural curta e uma captura do `7/7`; não publique credenciais nem apresente a execução local como implantação em AWS ou Kubernetes.

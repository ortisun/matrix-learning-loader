# Roteiro de aprofundamento por leitura — CKAD v1.37

Este roteiro organiza uma trilha bilíngue de leitura, prática e transferência para os cinco domínios do CKAD v1.37. Ele não substitui o currículo oficial nem transforma capítulos de livros em objetivos de prova. A fonte normativa do escopo continua sendo o [CKAD Curriculum v1.37 fixado no pacote](https://github.com/cncf/curriculum/blob/f5ab45e0ed85cb38a23252a71eb05891e513da66/CKAD_Curriculum_v1.37.pdf); a documentação oficial do Kubernetes define campos e comportamento da versão. Os livros servem como leitura independente para aprofundar mecanismos, alternativas e decisões profissionais.

Cada família abaixo tem edições `en-US` e `pt-BR` com o mesmo identificador, estrutura, caso, diagrama, comandos, critérios observáveis, exercício de transferência e solução comentada. Leia na ordem indicada. Execute os comandos apenas em um cluster descartável ou namespace de estudo; nenhuma atividade pede exploração, evasão ou teste de penetração.

## Como usar a trilha

1. Leia a aula de pré-requisito indicada e explique, sem consultar, a decisão que ela sustenta.
2. Abra o capítulo suplementar no sumário da editora. Leia o capítulo ou as seções apontadas; não copie texto ou exemplos.
3. Estude a nova aula bilíngue na língua principal e use a outra edição para revisar terminologia.
4. Execute o passo a passo. Não avance apenas porque o comando terminou: registre os critérios observáveis pedidos.
5. Resolva o exercício de transferência antes de abrir a solução comentada.
6. Feche o ciclo explicando o resumo em voz própria e removendo os namespaces de estudo.

## 1. Design e build de aplicações — 20%

### Sequência de aprendizagem

1. **Modelo declarativo e propriedade.** Leia `lessons/kubernetes-objects-and-controllers.en-US.json` para aprender spec, status, reconciliação e `ownerReferences`. Em português, recupere o mecanismo no caso `lessons/caso-design-2.pt-BR.json`.
2. **Escolha pelo tipo de trabalho.** Estude `lessons/workload-intent-and-controller-choice.en-US.json` ou `.pt-BR.json`. A aula acompanha API contínua, Job único e CronJob, e exige evidência por propriedade, condições e contagem de conclusões.
3. **Leitura independente.** Em *Kubernetes Patterns, 2nd Edition* (Bilgin Ibryam e Roland Huß, O'Reilly, 2023, ISBN digital 9781098131678), leia o Capítulo 7, “Batch Job”, e o Capítulo 8, “Periodic Job”. Compare *Kubernetes: Up & Running, 3rd Edition* (Burns, Beda, Hightower e Evenson, O'Reilly, 2022, ISBN digital 9781098110192), Capítulo 12, “Jobs”, em especial “Job Patterns”, “Work Queues” e “CronJobs”. O [sumário da editora de Kubernetes Patterns](https://www.oreilly.com/library/view/kubernetes-patterns-2nd/9781098131678/) e o [sumário de Kubernetes: Up & Running](https://www.oreilly.com/library/view/kubernetes-up-and/9781098110192/) verificam esses localizadores.
4. **Processos cooperativos.** Leia `lessons/multi-container-pod-patterns.en-US.json` e depois `lessons/cooperating-containers-and-shared-state.en-US.json` ou `.pt-BR.json`. A nova aula torna explícitos namespace de rede, volume, UID/GID, init regular, sidecar nativo e término.
5. **Leitura independente.** Em *Kubernetes Patterns*, leia os capítulos 15, “Init Container”, e 16, “Sidecar”. Os capítulos 17, “Adapter”, e 18, “Ambassador”, são extensão opcional: use-os para comparar responsabilidades, não para memorizar nomes para a prova.

### Evidência para encerrar o domínio

- Você escolhe Deployment, Job ou CronJob a partir da condição de sucesso, sem começar pelo YAML.
- Você segue CronJob → Job → Pod por `ownerReferences` e distingue uma tentativa de uma conclusão.
- Você prova que um init terminou, um sidecar continua rodando e dois contêineres enxergam o mesmo arquivo.
- No caso transferido, você identifica quando `emptyDir` deixa de cumprir o ciclo de vida exigido.

## 2. Implantação de aplicações — 20%

### Sequência de aprendizagem

1. **Revisões e estratégia.** Leia `lessons/rolling-updates-with-deployments.en-US.json` e `lessons/release-risk-and-progressive-delivery.en-US.json`.
2. **Orçamento do rollout.** Estude `lessons/rollout-budget-and-release-evidence.en-US.json` ou `.pt-BR.json`. Calcule piso e teto de Pods, acompanhe os dois ReplicaSets e diferencie conclusão do controlador de aceitação pelo usuário.
3. **Leitura independente.** Em *Kubernetes Patterns*, leia o Capítulo 3, “Declarative Deployment”, seções “Rolling Deployment”, “Fixed Deployment”, “Blue-Green Release” e “Canary Release”. Em *Kubernetes: Up & Running*, Capítulo 10, “Deployments”, leia “RollingUpdate Strategy” e “Slowing Rollouts to Ensure Service Health”. Esses capítulos explicam alternativas; o exame continua limitado ao currículo fixado.
4. **Empacotamento antes de customização.** Leia `lessons/deploy-existing-packages-with-helm.en-US.json` e `lessons/kustomize-bases-overlays-and-generators.en-US.json`.
5. **Fronteira de propriedade.** Estude `lessons/package-values-and-overlay-boundaries.en-US.json` ou `.pt-BR.json`. Renderize, valide no servidor, identifique quem possui cada campo e só então aplique.
6. **Leitura independente.** Em *Cloud Native DevOps with Kubernetes, 2nd Edition* (Justin Domingus e John Arundel, O'Reilly, 2022, ISBN digital 9781098116811), leia o Capítulo 12, “Deploying Kubernetes Applications”: “What's Inside a Helm Chart?”, “Specifying Values in a Helm Release”, “Updating an App with Helm”, “Rolling Back to Previous Versions” e “Advanced Manifest Management Tools — kustomize”. O [sumário da editora](https://www.oreilly.com/library/view/cloud-native-devops/9781098116811/) verifica título, edição e seções.

### Evidência para encerrar o domínio

- Para quatro réplicas, você explica matematicamente o efeito de cada combinação de `maxSurge` e `maxUnavailable`.
- Você prova uma revisão por `generation`, `observedGeneration`, ReplicaSets, réplicas disponíveis e teste funcional.
- Você distingue erro de renderização, negação da API, falha de reconciliação e falha funcional.
- Você consegue apontar um único dono para imagem, réplicas, labels e hostname em valores/overlay.

## 3. Observabilidade e manutenção — 15%

### Sequência de aprendizagem

1. **Processos, sinais e probes.** Leia `lessons/processes-signals-and-exit-codes.en-US.json`, `lessons/health-check-design-foundations.en-US.json` e `lessons/probes-and-health-checks.en-US.json`.
2. **Contrato de saúde.** Estude `lessons/health-signals-and-termination-contracts.en-US.json` ou `.pt-BR.json`. Calcule a janela de startup, acompanhe a entrada nos endpoints e observe drain, TERM, graça e KILL.
3. **Leitura independente.** Em *Kubernetes Patterns*, leia o Capítulo 4, “Health Probe”, e o Capítulo 5, “Managed Lifecycle”, especialmente “SIGTERM Signal”, “SIGKILL Signal” e “PreStop Hook”. Compare as ideias com a documentação atual de término de Pods.
4. **Evidência antes da correção.** Leia `lessons/monitor-applications-with-kubectl.en-US.json`, `lessons/use-container-logs.en-US.json` e `lessons/debug-applications-in-kubernetes-r2.en-US.json`.
5. **Escada de diagnóstico.** Estude `lessons/evidence-first-kubectl-debugging.en-US.json` ou `.pt-BR.json`. O caso produz `CrashLoopBackOff` de modo controlado e exige `lastState`, saída 23, logs anteriores e recuperação observável.
6. **Leitura independente.** Em *Cloud Native DevOps with Kubernetes*, leia o Capítulo 7, “Kubernetes Power Tools”, seções de detailed output, `describe`, logs, exec e troubleshooting containers; depois o Capítulo 15, “Observability and Monitoring”, para distinguir monitoramento de uma investigação pontual.

### Evidência para encerrar o domínio

- Você justifica por que dependência remota costuma pertencer à readiness e não à liveness.
- Você calcula quanto tempo a startup probe permite e prova que o contêiner não reinicia no aquecimento.
- Dado `0/1`, você não adivinha: localiza, classifica, lê eventos, estados e logs na ordem.
- Você explica por que shell ausente em imagem distroless não é a causa da aplicação não pronta.

## 4. Ambiente, configuração e segurança — 25%

### Sequência de aprendizagem

1. **Recursos e cgroups.** Leia `lessons/resource-requests-limits-and-qos.en-US.json` e `lessons/linux-users-permissions-and-capabilities.en-US.json` para as fundações de execução.
2. **Orçamento sob contenção.** Estude `lessons/resource-budgets-under-contention.en-US.json` ou `.pt-BR.json`. A aula separa reserva, uso, throttling, OOM e eviction e pede uma revisão guiada por carga.
3. **Leitura independente.** Em *Kubernetes Patterns*, leia o Capítulo 2, “Predictable Demands”, especialmente “Resource Profiles” e “Project Resources”; leia no Capítulo 6, “Automated Placement”, as seções “Available Node Resources”, “Container Resource Demands” e “Scheduling Process”. O Capítulo 29, “Elastic Scale”, é extensão opcional.
4. **Entrega de configuração.** Leia `lessons/configure-applications-with-configmaps.en-US.json`, `lessons/secret-handling-foundations.en-US.json` e `lessons/create-and-consume-secrets.en-US.json`.
5. **Atualização e rotação.** Estude `lessons/configuration-delivery-and-secret-rotation.en-US.json` ou `.pt-BR.json`. Compare ambiente, volume projetado, `subPath`, nomes imutáveis e sequência de rotação com sobreposição.
6. **Leitura independente.** Em *Kubernetes Patterns*, leia os capítulos 19, “EnvVar Configuration”; 20, “Configuration Resource”; 21, “Immutable Configuration”; 22, “Configuration Template”; e 25, “Secure Configuration”. O último é extensão profissional de segurança, não autorização para atividades ofensivas.

### Evidência para encerrar o domínio

- Você prevê Pending a partir de requests e OOMKilled a partir de limit/estado anterior, sem confundir com uso atual.
- Você calcula QoS a partir de todos os contêineres e explica por que código 137 sozinho não prova OOM.
- Você prevê quais mudanças chegam a um processo por ambiente, volume normal e `subPath`.
- Você descreve rotação antigo+novo → consumidores novos → verificação → revogação, sem expor o Secret.

## 5. Serviços e redes — 20%

### Sequência de aprendizagem

1. **Camadas de rede.** Leia `lessons/network-foundations-for-services.en-US.json` e `lessons/expose-applications-with-services.en-US.json`.
2. **Do nome ao processo.** Estude `lessons/service-discovery-to-endpoints.en-US.json` ou `.pt-BR.json`. O caso mantém DNS e endpoints corretos, mas erra `targetPort`, para impedir o diagnóstico superficial “é DNS”.
3. **Leitura independente.** Em *Kubernetes: Up & Running*, leia o Capítulo 7, “Service Discovery”, especialmente “Service DNS”, “Readiness Checks”, “Endpoints” e “kube-proxy and Cluster IPs”. A aula usa EndpointSlice, o recurso atual, ao aplicar o modelo do capítulo.
4. **Roteamento HTTP e TLS.** Leia `lessons/expose-applications-with-ingress.en-US.json` e depois `lessons/ingress-routing-and-tls-boundaries.en-US.json` ou `.pt-BR.json`.
5. **Leitura independente.** Em *Kubernetes: Up & Running*, leia o Capítulo 8, “HTTP Load Balancing with Ingress”: “Ingress Spec Versus Ingress Controllers”, “Using Hostnames”, “Using Paths”, “Running Multiple Ingress Controllers” e “Terminating TLS with Ingress”. Gateway API é uma extensão profissional explicitamente separada do objetivo CKAD de Ingress.

### Evidência para encerrar o domínio

- Você explica o que um `nslookup` bem-sucedido prova e quais cinco fronteiras ainda podem falhar.
- Você compara seletor, Pod labels, EndpointSlice, `targetPort` e listener antes de mudar a configuração.
- Você distingue Ingress, IngressClass e controlador e sabe por que server dry-run não prova backend existente.
- Você testa host, SNI, path e backend com uma requisição que preserva o hostname.

## Segundo ciclo de aprofundamento — famílias 11 a 20

As famílias seguintes entram depois da sequência principal de cada domínio. Elas mudam uma condição material do primeiro caso e exigem nova decisão, em vez de repetir comandos.

### Design e build

1. Leia `lessons/scheduled-work-deadlines-and-overlap.en-US.json` ou `.pt-BR.json` depois de `workload-intent-and-controller-choice`. A leitura associada é *Kubernetes Patterns*, capítulos 7–8. O caso separa atraso de criação, prazo de execução, concorrência e idempotência; a transferência troca `Forbid` por `Replace`.
2. Leia `lessons/singleton-work-and-lease-boundaries.en-US.json` ou `.pt-BR.json` e o capítulo 10, “Singleton Service”. A aula diferencia uma réplica, identidade estável, PDB, Lease e fencing. O exercício transforma singleton global em liderança por partição.
3. Leia `lessons/storage-lifecycle-and-state-handoffs.en-US.json` ou `.pt-BR.json` depois das aulas de volumes. Use *Kubernetes: Up & Running*, capítulos 5 e 16 nos localizadores indicados. A transferência muda um escritor em um nó para escritores em nós diferentes e exige justificar backend, access mode e consistência.

### Implantação

1. Leia `lessons/canary-metrics-and-promotion-decisions.en-US.json` ou `.pt-BR.json` depois da estratégia progressiva. Cruze *Kubernetes Patterns*, capítulo 3, com *Cloud Native DevOps with Kubernetes*, capítulos 13 e 16. O critério observável inclui amostra, erros, p95 e invariante de negócio; dezoito requests produzem resultado inconclusivo, não promoção automática.
2. Leia `lessons/configuration-hash-rollouts.en-US.json` ou `.pt-BR.json` depois de Kustomize e entrega de configuração. A leitura usa *Kubernetes Patterns*, capítulos 20–21, e *Cloud Native DevOps*, capítulo 12. O caso segue conteúdo → nome com hash → referência reescrita → Pod template → ReplicaSet; a transferência substitui o sufixo por checksum explícito.

### Observabilidade e manutenção

1. Leia `lessons/graceful-shutdown-and-drain-evidence.en-US.json` ou `.pt-BR.json` depois do contrato de probes. Releia *Kubernetes Patterns*, capítulo 5. O exercício muda uma requisição síncrona de 90 segundos para trabalho durável que cabe em uma graça de 30 segundos.
2. Leia `lessons/log-correlation-across-restarts.en-US.json` ou `.pt-BR.json` depois de logs e debugging. Use *Cloud Native DevOps*, capítulos 7 e 15. A evidência conecta request ID, Pod UID, revisão, horário e `lastState`; a transferência trata um Pod já excluído e obriga a declarar lacunas de retenção.
3. Leia `lessons/api-migration-with-server-evidence.en-US.json` ou `.pt-BR.json` depois de deprecações. Use o guia oficial como autoridade e *Kubernetes: Up & Running*, capítulo 18, como contexto de OpenAPI. O caso exige discovery, transformação estrutural, server dry-run, diff e teste de comportamento.

### Ambiente, configuração e segurança

1. Leia `lessons/serviceaccount-least-privilege-and-token-use.en-US.json` ou `.pt-BR.json` depois de autenticação/RBAC e ServiceAccounts. A leitura associada é *Kubernetes Patterns*, capítulo 26, “Access Control”. O passo a passo prova um `yes` e dois `no`; a transferência concede um recurso nomeado em outro namespace sem ampliar privilégios.

### Serviços e redes

1. Leia `lessons/networkpolicy-two-sided-allowance.en-US.json` ou `.pt-BR.json` depois das fundações de rede. A leitura associada é *Kubernetes Patterns*, capítulo 24, “Network Segmentation”. O caso exige os dois portões — egress da origem e ingress do destino —, um teste permitido e um negado; a transferência restaura DNS sem abrir egress geral.

### Evidência para encerrar o segundo ciclo

- Você distingue horário de criação, duração do Job e efeito idempotente.
- Você explica por que uma réplica não é um lock e por que um Lease sem fencing é insuficiente.
- Você consegue justificar storage, promoção canário, rollout de configuração e drain por critérios observados.
- Você preserva identidade de logs e migra API pelo schema servido, não por substituição textual.
- Você prova privilégio mínimo e política de rede com resultados permitidos e negados.

## Bibliografia verificada e política de uso

| Fonte | Localizador usado | Papel nesta trilha |
|---|---|---|
| CNCF, *CKAD Curriculum v1.37*, commit fixado | cinco domínios e objetivos do `coverage.json` | Fonte oficial do escopo da prova |
| Kubernetes Documentation, páginas citadas em cada aula | conceitos, tarefas e referência v1.37 | Fonte autoritativa para API e comportamento atual |
| Ibryam; Huß, *Kubernetes Patterns, 2nd Edition*, O'Reilly, 2023 | capítulos 2–8, 10, 15–16, 19–22 e 24–26 | Leitura independente de padrões e decisões |
| Burns et al., *Kubernetes: Up & Running, 3rd Edition*, O'Reilly, 2022 | capítulos 5, 7, 8, 10, 12, 16 e 18 | Leitura independente de workloads, storage, APIs e rede |
| Domingus; Arundel, *Cloud Native DevOps with Kubernetes, 2nd Edition*, O'Reilly, 2022 | capítulos 7, 12, 13, 15 e 16 | Leitura independente de ferramentas, entrega, métricas e observabilidade |

Os links bibliográficos apontam aos sumários oficiais das editoras. As aulas apresentam síntese original, comandos próprios e casos novos, com a leitura suplementar sempre separada do currículo oficial.

## Checklist final de transferência

- Explique uma decisão de cada domínio sem usar o nome do recurso como justificativa.
- Mostre uma evidência do estado desejado, uma do estado observado e uma do comportamento do usuário.
- Em cada falha, identifique o primeiro limite rompido antes de propor a correção.
- Diga qual parte vem do currículo CKAD, qual vem da documentação e qual é leitura suplementar.
- Remova namespaces e arquivos temporários e registre as perguntas que ainda exigem prática espaçada.

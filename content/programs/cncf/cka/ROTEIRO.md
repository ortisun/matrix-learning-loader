# Roteiro de estudo aprofundado — CKA v1.37

Este roteiro transforma os domínios oficiais do CKA em uma sequência de estudo, prática e diagnóstico. O currículo CNCF fixa o que pode ser cobrado; os livros abaixo são leitura complementar para construir modelos mentais e experiência profissional. Em caso de diferença de versão, a documentação oficial do Kubernetes v1.37 e o cluster da prova prevalecem.

## Fontes e limites

- **Escopo oficial:** [CKA Curriculum v1.37, revisão fixada no repositório CNCF](https://github.com/cncf/curriculum/blob/f5ab45e0ed85cb38a23252a71eb05891e513da66/CKA_Curriculum_v1.37.pdf). Os pesos são Storage 10%, Troubleshooting 30%, Workloads and Scheduling 15%, Services and Networking 20%, e Cluster Architecture, Installation and Configuration 25%.
- **Livro complementar 1:** Brendan Burns, Joe Beda, Kelsey Hightower e Lachlan Evenson, *Kubernetes: Up & Running, 3rd Edition*, O'Reilly Media, agosto de 2022, ISBN 9781098110192. O [sumário publicado pela O'Reilly](https://www.oreilly.com/library/view/kubernetes-up-and/9781098110192/) confirma os capítulos citados abaixo.
- **Livro complementar 2:** Brendan Burns, Eddie Villalba, Dave Strebel e Lachlan Evenson, *Kubernetes Best Practices, 2nd Edition*, O'Reilly Media, outubro de 2023, ISBN 9781098142155. O [sumário publicado pela O'Reilly](https://www.oreilly.com/library/view/kubernetes-best-practices/9781098142155/) confirma os capítulos.
- **Livro complementar 3:** Marko Lukša e Kevin Conner, *Kubernetes in Action, Second Edition*, Manning. O [liveBook da editora](https://livebook.manning.com/book/kubernetes-in-action-second-edition/) confirma a edição e o roteiro de 18 capítulos. Use os localizadores de capítulo/seção abaixo para orientar a leitura.

Os livros não são “material oficial CNCF” nem substituem documentação. Eles explicam mecanismos e práticas; cada aula retorna a links oficiais para comandos, campos e comportamento atual.

## Como usar cada ciclo

1. Leia a aula de fundamentos indicada e explique o diagrama sem consultá-lo.
2. Leia a aula operacional e execute somente em cluster descartável ou ambiente autorizado.
3. Reproduza o caso resolvido, guardando comando, saída e conclusão.
4. Faça a condição alterada sem copiar os passos; escreva a previsão antes do comando.
5. Consulte o capítulo do livro para elaborar o mecanismo, e confirme detalhes dependentes de versão na documentação oficial.
6. Feche com um registro diagnóstico: sintoma, fronteira falha, evidência, mudança mínima, resultado e rollback.

Não há fluxo ofensivo neste roteiro. Operações que alteram certificados, control plane, armazenamento ou nós exigem ambiente descartável ou janela aprovada, backup e verificação explícita.

## Mapa de leitura e aulas locais

### 1. Storage: de bytes a identidade persistente

**Base local existente (links en-US, acompanhados pelos casos pt-BR do mesmo domínio)**

- [Fundamentos de bloco, arquivo e CSI](lessons/storage-foundations-block-file-and-csi.en-US.json)
- [Provisionamento dinâmico com StorageClasses](lessons/dynamic-provisioning-with-storage-classes.en-US.json)
- [PersistentVolumes e Claims](lessons/persistent-volumes-and-claims.en-US.json)
- [Tipos, access modes e reclaim policies](lessons/volume-types-access-modes-and-reclaim-policies.en-US.json)
- [Deletion, finalizers e ownership — en-US](lessons/deletion-finalizers-and-ownership.en-US.json)
- Casos equivalentes em português: [storage-1](lessons/caso-storage-1.pt-BR.json) · [storage-2](lessons/caso-storage-2.pt-BR.json) · [storage-3](lessons/caso-storage-3.pt-BR.json)

**Novas famílias bilíngues**

- Expansão e saúde de volume: [en-US](lessons/pvc-expansion-and-volume-health.en-US.json) · [pt-BR](lessons/pvc-expansion-and-volume-health.pt-BR.json). Resultado: distinguir expansão no backend de expansão do filesystem e recuperar pedido impossível sem falsificar o PV.
- Identidade e recuperação ordenada de StatefulSet: [en-US](lessons/statefulset-identity-and-ordered-recovery.en-US.json) · [pt-BR](lessons/statefulset-identity-and-ordered-recovery.pt-BR.json). Resultado: seguir ordinal → claim → PV → CSI → mount e proteger dados durante scale-down.
- Topologia CSI e binding adiado: [en-US](lessons/csi-topology-and-delayed-binding.en-US.json) · [pt-BR](lessons/csi-topology-and-delayed-binding.pt-BR.json). Resultado: calcular a interseção entre constraints do Pod, topologia da classe e node affinity do PV.
- VolumeAttachment e Multi-Attach: [en-US](lessons/volumeattachment-and-multi-attach-recovery.en-US.json) · [pt-BR](lessons/volumeattachment-and-multi-attach-recovery.pt-BR.json). Resultado: separar binding, attach, stage e mount e fazer fencing antes de force-detach.

**Leitura complementar verificada**

- *Kubernetes: Up & Running, 3rd Edition*: capítulo 16, “Integrating Storage Solutions and Kubernetes”, em especial “Dynamic Volume Provisioning”, “Kubernetes-Native Storage with StatefulSets” e “Persistent Volumes and StatefulSets”.
- *Kubernetes Best Practices, 2nd Edition*: capítulo 16, “Managing State and Stateful Applications”.
- *Kubernetes in Action, Second Edition*: capítulo 10, “Persisting data with PersistentVolumes”, seções 10.2–10.5; para expansão, 10.4.1.

**Evidência de domínio:** você recebe uma claim Pending, uma claim Bound com mount falho e um resize parcial. Em cada caso, identifica a primeira fronteira falha sem excluir a claim.

### 2. Troubleshooting: construir evidência antes de mudar estado

**Base local existente (links en-US, acompanhados pelos casos pt-BR do mesmo domínio)**

- [Diagnóstico e reparo de nós](lessons/diagnose-and-repair-nodes.en-US.json)
- [Fundamentos de systemd e journald](lessons/systemd-journald-node-foundations.en-US.json)
- [Diagnóstico de componentes do cluster](lessons/diagnose-and-repair-cluster-components.en-US.json)
- [Observação de uso de recursos](lessons/observe-cluster-resource-usage.en-US.json)
- [Streams e logs de contêiner](lessons/container-output-streams-and-logs.en-US.json)
- [Diagnóstico de Service e conectividade — en-US](lessons/diagnose-service-and-network-connectivity.en-US.json)
- Casos equivalentes em português: [troubleshooting-1](lessons/caso-troubleshooting-1.pt-BR.json) · [troubleshooting-2](lessons/caso-troubleshooting-2.pt-BR.json) · [troubleshooting-3](lessons/caso-troubleshooting-3.pt-BR.json) · [troubleshooting-4](lessons/caso-troubleshooting-4.pt-BR.json) · [troubleshooting-5](lessons/caso-troubleshooting-5.pt-BR.json)

**Novas famílias bilíngues**

- Pressão, eviction e recuperação de nó: [en-US](lessons/node-pressure-eviction-and-recovery.en-US.json) · [pt-BR](lessons/node-pressure-eviction-and-recovery.pt-BR.json). Resultado: separar bytes, inodes, memória e PIDs; distinguir eviction local, drain e preempção.
- Control plane por Pods estáticos: [en-US](lessons/static-pod-control-plane-triage.en-US.json) · [pt-BR](lessons/static-pod-control-plane-triage.pt-BR.json). Resultado: diagnosticar kubelet → manifesto → CRI → certificado/etcd → API quando `kubectl` não funciona.
- Linha do tempo por condições, Events e métricas: [en-US](lessons/events-conditions-and-metrics-timeline.en-US.json) · [pt-BR](lessons/events-conditions-and-metrics-timeline.pt-BR.json). Resultado: detectar status atrasado e provar que uma hipótese foi corrigida antes de buscar uma segunda falha.
- Debug de Pod sem shell: [en-US](lessons/ephemeral-containers-and-shellless-debugging.en-US.json) · [pt-BR](lessons/ephemeral-containers-and-shellless-debugging.pt-BR.json). Resultado: escolher entre logs, exec, ephemeral container e node debug sem destruir o estado falho.

**Leitura complementar verificada**

- *Kubernetes Best Practices, 2nd Edition*: capítulo 3, “Monitoring and Logging in Kubernetes”; capítulo 8, “Resource Management”; capítulo 19, seções de TLS, etcd access, logging e auditing.
- *Kubernetes: Up & Running, 3rd Edition*: capítulo 3, “Deploying a Kubernetes Cluster”; capítulo 4, “Common kubectl Commands”; capítulo 5, “Pods”; apêndice A, “Building Your Own Kubernetes Cluster”.
- *Kubernetes in Action, Second Edition*: capítulo 4, seções 4.2.3 e 4.3 sobre conditions e Events; capítulo 6, “Managing the pod life cycle and container health”.

**Evidência de domínio:** diante de um incidente, você entrega uma linha do tempo UTC com UID, condição, Event, log e métrica; declara qual observação refutaria sua causa proposta.

### 3. Workloads and Scheduling: controladores finitos e agentes por nó

**Base local existente (links en-US, acompanhados pelos casos pt-BR do mesmo domínio)**

- [Self-healing Deployments](lessons/self-healing-deployments.en-US.json)
- [Processos, sinais e exit codes](lessons/linux-processes-signals-exit-codes.en-US.json)
- [Admission e scheduling controls](lessons/pod-admission-and-scheduling-controls.en-US.json)
- [CPU throttling e OOM killer](lessons/cpu-throttling-and-the-oom-killer.en-US.json)
- [Rolling updates e rollback — en-US](lessons/rolling-updates-and-rollbacks.en-US.json)
- Casos equivalentes em português: [workloads-1](lessons/caso-workloads-1.pt-BR.json) · [workloads-2](lessons/caso-workloads-2.pt-BR.json) · [workloads-3](lessons/caso-workloads-3.pt-BR.json) · [workloads-4](lessons/caso-workloads-4.pt-BR.json) · [workloads-5](lessons/caso-workloads-5.pt-BR.json)

**Novas famílias bilíngues**

- Jobs e CronJobs: [en-US](lessons/jobs-cronjobs-and-failure-policy.en-US.json) · [pt-BR](lessons/jobs-cronjobs-and-failure-policy.pt-BR.json). Resultado: separar conclusão do controlador de efeito de negócio exatamente uma vez; diagnosticar deadline, retry e horários perdidos.
- DaemonSets seguros: [en-US](lessons/daemonsets-safe-node-agents.en-US.json) · [pt-BR](lessons/daemonsets-safe-node-agents.pt-BR.json). Resultado: prever elegibilidade, rollout e impacto de taints/labels, comprovando a função local do agente.
- Reservas, requests e Node Allocatable: [en-US](lessons/scheduler-requests-and-node-allocatable.en-US.json) · [pt-BR](lessons/scheduler-requests-and-node-allocatable.pt-BR.json). Resultado: explicar `Insufficient cpu` por requests admitidos, init containers e overhead, mesmo com uso baixo.
- PDB e drains seguros: [en-US](lessons/pod-disruption-budgets-and-safe-drains.en-US.json) · [pt-BR](lessons/pod-disruption-budgets-and-safe-drains.pt-BR.json). Resultado: ler `disruptionsAllowed`, preservar disponibilidade e não usar force como correção automática.

**Leitura complementar verificada**

- *Kubernetes: Up & Running, 3rd Edition*: capítulo 11, “DaemonSets”; capítulo 12, “Jobs”.
- *Kubernetes in Action, Second Edition*: capítulo 17, “Deploying per-node workloads with DaemonSets”; capítulo 18, “Batch processing with Jobs and CronJobs”.
- *Kubernetes Best Practices, 2nd Edition*: capítulo 8, “Resource Management”.

**Evidência de domínio:** você explica por que Job Complete não prova ausência de duplicidade e por que DaemonSet Up-to-date não prova cobertura funcional.

### 4. Services and Networking: do selector ao endpoint utilizável

**Base local existente (links en-US, acompanhados pelos casos pt-BR do mesmo domínio)**

- [Exposição com Services](lessons/exposing-workloads-with-services.en-US.json)
- [VIP, NAT e connection tracking](lessons/virtual-ips-nat-and-connection-tracking.en-US.json)
- [Rede Pod a Pod e CNI](lessons/pod-to-pod-networking-and-cni.en-US.json)
- [Toolkit de troubleshooting de rede](lessons/network-troubleshooting-toolkit-foundations.en-US.json)
- [CoreDNS — en-US](lessons/operate-and-use-coredns.en-US.json)
- Casos equivalentes em português: [networking-1](lessons/caso-networking-1.pt-BR.json) · [networking-2](lessons/caso-networking-2.pt-BR.json) · [networking-3](lessons/caso-networking-3.pt-BR.json) · [networking-4](lessons/caso-networking-4.pt-BR.json) · [networking-5](lessons/caso-networking-5.pt-BR.json) · [networking-6](lessons/caso-networking-6.pt-BR.json)

**Novas famílias bilíngues**

- EndpointSlices, readiness e política de tráfego: [en-US](lessons/endpointslices-readiness-and-traffic-policy.en-US.json) · [pt-BR](lessons/endpointslices-readiness-and-traffic-policy.pt-BR.json). Resultado: explicar falha por nó com `internalTrafficPolicy: Local`, interpretar `ready/serving/terminating` e não editar slices gerenciados.
- CoreDNS, search e `ndots`: [en-US](lessons/coredns-query-path-and-ndots.en-US.json) · [pt-BR](lessons/coredns-query-path-and-ndots.pt-BR.json). Resultado: enumerar as consultas reais, distinguir NXDOMAIN/SERVFAIL/timeout e separar DNS de conectividade da aplicação.

**Leitura complementar verificada**

- *Kubernetes: Up & Running, 3rd Edition*: capítulo 7, “Service Discovery”, incluindo readiness, Endpoints e kube-proxy/Cluster IPs.
- *Kubernetes in Action, Second Edition*: capítulo 11, “Exposing pods with services”, seções 11.3–11.6.
- *Kubernetes Best Practices, 2nd Edition*: capítulo 9, “Networking, Network Security, and Service Mesh”.

**Evidência de domínio:** você segue selector → EndpointSlice → condição → policy → regra do data plane → porta da aplicação e identifica exatamente onde o caminho se rompe.

### 5. Architecture, Installation and Configuration: confiança e gates da API

**Base local existente (links en-US, acompanhados pelos casos pt-BR do mesmo domínio)**

- [Role-Based Access Control](lessons/role-based-access-control.en-US.json)
- [Identidade e tokens](lessons/identity-and-token-foundations.en-US.json)
- [PKI e mTLS](lessons/cluster-pki-and-mtls-foundations.en-US.json)
- [Clusters com kubeadm](lessons/create-and-manage-clusters-with-kubeadm.en-US.json)
- [Lifecycle, upgrades e backups](lessons/cluster-lifecycle-upgrades-and-backups.en-US.json)
- [API machinery — en-US](lessons/api-machinery-foundations.en-US.json)
- Casos equivalentes em português: [architecture-1](lessons/caso-architecture-1.pt-BR.json) · [architecture-2](lessons/caso-architecture-2.pt-BR.json) · [architecture-3](lessons/caso-architecture-3.pt-BR.json) · [architecture-4](lessons/caso-architecture-4.pt-BR.json) · [architecture-5](lessons/caso-architecture-5.pt-BR.json) · [architecture-6](lessons/caso-architecture-6.pt-BR.json) · [architecture-7](lessons/caso-architecture-7.pt-BR.json) · [architecture-8](lessons/caso-architecture-8.pt-BR.json)

**Novas famílias bilíngues**

- Renovação e recarga de certificados kubeadm: [en-US](lessons/kubeadm-certificate-renewal-and-rotation.en-US.json) · [pt-BR](lessons/kubeadm-certificate-renewal-and-rotation.pt-BR.json). Resultado: inventariar, renovar o leaf correto, recarregar o consumidor e verificar o certificado servido, um membro HA por vez.
- Autorização, admission e auditoria: [en-US](lessons/authorization-admission-and-audit-trace.en-US.json) · [pt-BR](lessons/authorization-admission-and-audit-trace.pt-BR.json). Resultado: classificar o gate falho, testar a tupla RBAC exata e usar auditoria sem coletar corpos sensíveis.
- Releases Helm e rollback: [en-US](lessons/helm-release-values-and-rollback.en-US.json) · [pt-BR](lessons/helm-release-values-and-rollback.pt-BR.json). Resultado: separar values, render, aceitação da API, histórico e saúde do workload.
- Overlays Kustomize: [en-US](lessons/kustomize-overlays-and-patch-targets.en-US.json) · [pt-BR](lessons/kustomize-overlays-and-patch-targets.pt-BR.json). Resultado: provar o alvo na saída renderizada antes de dry-run, diff e apply.
- Discovery de extensões da API: [en-US](lessons/api-extension-discovery-and-availability.en-US.json) · [pt-BR](lessons/api-extension-discovery-and-availability.pt-BR.json). Resultado: separar CRD, APIService, cache do cliente e reconciliação do controller.
- Falha e recuperação de admission webhook: [en-US](lessons/admission-webhook-failure-and-recovery.en-US.json) · [pt-BR](lessons/admission-webhook-failure-and-recovery.pt-BR.json). Resultado: diagnosticar match, endpoint, TLS, timeout e o trade-off de `Fail`/`Ignore`.

**Leitura complementar verificada**

- *Kubernetes: Up & Running, 3rd Edition*: capítulo 14, “Role-Based Access Control for Kubernetes”; capítulo 20, “Policy and Governance for Kubernetes Clusters”; capítulo 3 e apêndice A para instalação.
- *Kubernetes Best Practices, 2nd Edition*: capítulo 17, “Admission Control and Authorization”; capítulo 19, “Security”.

**Evidência de domínio:** você distingue `Unauthorized`, negação do authorizer e negação de admission; numa renovação, comprova tanto o arquivo novo quanto a credencial carregada pelo processo.

## Plano de 40 sessões

| Sessões | Foco | Produto verificável |
|---|---|---|
| 1–2 | PV/PVC, StorageClass e CSI | mapa claim → PV → driver → mount |
| 3–4 | resize e StatefulSet | resize verificado + recuperação de ordinal sem perda |
| 5–6 | condições, Events, métricas e logs | linha do tempo UTC com hipótese refutável |
| 7–8 | node pressure e drain | diagnóstico de recurso e dry-run de drain |
| 9–10 | control plane estático | árvore de triagem que funciona sem API |
| 11–12 | Jobs/CronJobs | matriz retry/deadline/concurrency + recibo idempotente |
| 13–14 | DaemonSet e scheduling | rollout limitado e cobertura por nó |
| 15–16 | Services e EndpointSlices | rastreamento de uma falha Local por nó |
| 17–18 | PKI kubeadm | plano de renovação/reload/verify para HA |
| 19–20 | RBAC, admission e audit | classificação de três negações e regra mínima |
| 21–22 | CSI topology e binding | interseção comprovada entre Pod, nó e storage |
| 23–24 | VolumeAttachment | trilha PV → handle → attachment → mount com fencing |
| 25–26 | Ephemeral containers | diagnóstico sem alterar a imagem da aplicação |
| 27–28 | Scheduler accounting | cálculo de request efetivo contra Allocatable |
| 29–30 | PDB e manutenção | drain em dry-run com capacidade e budget explicados |
| 31–32 | CoreDNS e resolver | sequência de queries e classe de erro DNS |
| 33–34 | Helm | render + server dry-run + histórico + recuperação |
| 35–36 | Kustomize | alvo provado no build, diff e estado live |
| 37–38 | API discovery | CRD/APIService classificados por condições |
| 39–40 | Admission webhook | plano de recuperação sem bypass silencioso |

## Critério de conclusão

O estudo está concluído quando você consegue, sem consultar o caso resolvido:

- prever qual saída deve mudar antes de executar uma correção;
- localizar a primeira fronteira falha e evitar mudanças em camadas saudáveis;
- conservar dados, logs e credenciais necessários para rollback;
- explicar por que a condição alterada exige resposta diferente;
- citar a aula local, a documentação oficial e o capítulo complementar usado;
- entregar estado verificável, não apenas um comando que terminou com código zero.

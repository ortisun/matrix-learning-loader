# Roteiro de estudo e leitura CKS · CKS study and reading route

Este roteiro liga vinte novas aulas bilíngues de fundamentos às aulas aplicadas já revisadas para o currículo CKS v1.37. Ele foi desenhado para estudo profundo: você lê um mecanismo, reproduz uma observação defensiva, resolve uma transferência com uma condição alterada e só então volta à tarefa de certificação.

This route connects twenty new bilingual foundation lessons to the existing applied lessons for the CKS v1.37 curriculum. Each stop moves from mechanism to defensive evidence, then to a changed-condition transfer exercise and finally back to the certification task.

## Como usar as fontes · How to use the sources

As fontes têm papéis diferentes e não devem ser confundidas:

1. O [currículo CKS v1.37 fixado](https://github.com/cncf/curriculum/blob/f5ab45e0ed85cb38a23252a71eb05891e513da66/CKS_Curriculum%20v1.37.pdf) define o que a certificação exige. Uma aula pode aprofundar uma fundação profissional sem afirmar que cada detalhe será cobrado.
2. A documentação oficial do Kubernetes, Linux, OCI, SLSA, in-toto, Sigstore, CISA, NIST, RFCs, systemd e projetos CNCF define comportamento, campos e procedimentos atuais. Para detalhes que mudam por versão, ela prevalece sobre o livro.
3. Os livros fornecem modelos mentais e uma sequência de leitura. Os capítulos abaixo foram conferidos no catálogo da editora; não foram inferidos de resenhas. Eles não substituem o currículo nem a documentação atual.
4. As aulas usam casos defensivos e ambientes autorizados. Não há exploração, reprodução de vulnerabilidades, invasão, evasão ou fluxo ofensivo. Os testes negativos repetem operações benignas e esperam uma recusa controlada.

The pinned curriculum defines exam scope; official technical sources define current behavior; publisher-verified chapters provide durable conceptual reading. The defensive exercises deliberately avoid exploitation and offensive workflows.

### Leituras de livro verificadas · Verified book locators

| Livro | Localizadores usados neste roteiro | Verificação da editora |
|---|---|---|
| *Kubernetes Security and Observability*, Brendan Creane e Amit Gupta | Cap. 2 **Infrastructure Security**; Cap. 3 **Workload Deployment Controls**; Cap. 5 **Observability**; Cap. 6 **Observability and Security**; Cap. 7 **Network Policy**; Cap. 8 **Managing Trust Across Teams**; Cap. 10 **Encryption of Data in Transit** | [Catálogo e sumário da O'Reilly](https://www.oreilly.com/library/view/kubernetes-security-and/9781098107093/) |
| *Container Security*, Liz Rice | Cap. 2 **Linux System Calls, Permissions, and Capabilities**; Cap. 4 **Container Isolation**; Cap. 6 **Container Images**; Cap. 7 **Software Vulnerabilities in Images**; Cap. 8 **Strengthening Container Isolation**; Cap. 9 **Breaking Container Isolation**; Cap. 10 **Container Network Security**; Cap. 11 **Securely Connecting Components with TLS** | [Catálogo e sumário da O'Reilly](https://www.oreilly.com/library/view/container-security/9781492056690/) |

Os títulos são mantidos no idioma da edição verificada para que o leitor os encontre sem ambiguidade. O roteiro referencia apenas números e nomes presentes no sumário da editora.

## Lacunas que motivaram as novas aulas · Gap analysis

As revisões existentes cobrem os 26 objetivos, mas alguns fundamentos apareciam dentro de casos aplicados ou dependiam de experiência prévia. As novas aulas não substituem as revisões atuais; elas dão prática própria a decisões que falham de maneiras diferentes.

| Lacuna antes da ampliação | Decisão profissional que dependia dela | Nova cobertura |
|---|---|---|
| Benchmark sem mapa do sistema nem distinção entre intenção e estado efetivo | Saber qual fronteira um controle protege e qual arquivo realmente governa o processo | Trust boundaries; effective component configuration |
| YAML de NetworkPolicy tratado como prova de enforcement | Separar DNS, endpoint, egress, ingress, plugin e aplicação | NetworkPolicy verification model |
| Autenticação, autorização e admissão diagnosticadas como um único erro da API | Alterar o controle responsável e preservar os demais | API request chain; admission webhook boundaries |
| Kubeconfig, certificado, ServiceAccount e token tratados como “credencial” genérica | Limitar endpoint, emissor, audience, duração e permissão | Kubeconfig hygiene; projected ServiceAccount credentials |
| RBAC efetivo calculado apenas a partir de regras escritas diretamente | Detectar crescimento por agregação de ClusterRoles e bindings | RBAC role aggregation review |
| “Non-root” e “read-only root” usados como rótulos completos de isolamento | Explicar IDs, grupos, capabilities, mounts e volumes caminho por caminho | Linux process credentials; capabilities; filesystem boundaries |
| Serviço de host removido a partir de uma porta, sem cadeia de ativação | Fazer mudança reversível em systemd e comprovar saúde do nó | systemd service sandboxing |
| Assinatura, digest, index, child manifest e proveniência confundidos | Aprovar o subject, builder, plataforma e inputs corretos | OCI descriptors; verified provenance subjects |
| Finding de scanner virava bloqueio ou dispensa sem registro reproduzível | Reconciliar SBOM, advisory, VEX, contexto, owner e expiração | SBOM/VEX remediation decisions |
| Correlação baseada em timestamp e nome reutilizável | Unir UID, container ID, audit ID, clocks e proveniência | Telemetry identity/time/correlation |
| Política de auditoria escolhida por volume máximo | Coletar os campos e estágios necessários com menor exposição | Audit stages, levels and selection |
| Resposta e preservação tratadas como “delete o Pod e guarde logs” | Equilibrar dano, evidência, minimização, integridade e recuperação | Containment decisions; runtime evidence preservation |

## Domínio 1 — Configuração do cluster · Cluster Setup

Objetivo do domínio: chegar às aulas aplicadas sabendo desenhar a fronteira protegida, localizar o estado efetivo e provar conectividade sem confundir camadas.

1. **Mapa de confiança.** Leia [pt-BR](lessons/trust-boundaries-and-control-inventory.pt-BR.json) · [en-US](lessons/trust-boundaries-and-control-inventory.en-US.json). Produza um inventário com ativo, ator, controle, responsável, estado pretendido, observação e incerteza. Use o Cap. 2 de *Kubernetes Security and Observability* como organizador e a [arquitetura oficial](https://kubernetes.io/docs/concepts/architecture/) para o comportamento atual.
2. **Configuração efetiva.** Leia [pt-BR](lessons/effective-component-configuration.pt-BR.json) · [en-US](lessons/effective-component-configuration.en-US.json). Reconstrua a cadeia fonte → gerador → unit/manifest → processo → comportamento. O produto aceito deve distinguir um arquivo stale de uma fonte autoritativa.
3. **Verificação de NetworkPolicy.** Leia [pt-BR](lessons/network-policy-verification-model.pt-BR.json) · [en-US](lessons/network-policy-verification-model.en-US.json). Crie uma matriz com origem, destino, protocolo, porta, direção e resultado. Faça um controle permitido e outro negado contra o mesmo destino.
4. **Volta às aplicações.** Refaça [revisão CIS](lessons/cis-component-review-r4.pt-BR.json) · [CIS review](lessons/cis-component-review-r4.en-US.json) e [NetworkPolicy](lessons/network-policies-r4.pt-BR.json) · [NetworkPolicy](lessons/network-policies-r4.en-US.json). Em cada uma, acrescente ao seu caderno: fonte autoritativa, observação ativa, teste negativo e lacuna restante.

Transferência do domínio: coloque o servidor de API atrás de um endpoint gerenciado e troque o CNI. Preserve os ativos e as alegações, mas atualize responsáveis, evidências e limites de enforcement. Se sua conclusão não mudar em nenhuma coluna, você provavelmente tratou os produtos como caixas idênticas.

## Domínio 2 — Hardening do cluster · Cluster Hardening

Objetivo do domínio: compreender cada barreira da API e cada forma de distribuir privilégio ou credencial.

1. **Cadeia de requisição.** [pt-BR](lessons/api-request-chain-foundations.pt-BR.json) · [en-US](lessons/api-request-chain-foundations.en-US.json). Diagnostique `Unauthorized`, `Forbidden`, mutação e rejeição de admissão mantendo verbo, recurso e namespace explícitos.
2. **Kubeconfigs e certificados.** [pt-BR](lessons/kubeconfig-and-certificate-hygiene.pt-BR.json) · [en-US](lessons/kubeconfig-and-certificate-hygiene.en-US.json). Inspecione endpoint, CA, método ativo e metadados públicos sem usar `--raw` nem copiar segredo.
3. **Agregação RBAC.** [pt-BR](lessons/rbac-role-aggregation-review.pt-BR.json) · [en-US](lessons/rbac-role-aggregation-review.en-US.json). Calcule o conjunto de ClusterRoles selecionado, a união das regras e o efeito de cada binding. Trate a adição de um label como mudança de privilégio.
4. **Credenciais projetadas.** [pt-BR](lessons/projected-service-account-credentials.pt-BR.json) · [en-US](lessons/projected-service-account-credentials.en-US.json). Projete audience, duração e caminho explícitos; verifique refresh e recusa por audience incorreta sem exibir o token.
5. **Fronteiras de admission.** [pt-BR](lessons/admission-webhook-failure-boundaries.pt-BR.json) · [en-US](lessons/admission-webhook-failure-boundaries.en-US.json). Modele allow, deny e timeout; diferencie selector gap de `failurePolicy: Ignore`; compare webhook com ValidatingAdmissionPolicy.
6. **Volta às aplicações.** Refaça [RBAC](lessons/rbac-scope-r5.pt-BR.json), [ServiceAccounts](lessons/service-account-isolation-r4.pt-BR.json) e [API server](lessons/api-server-access-r4.pt-BR.json), ou as versões [RBAC](lessons/rbac-scope-r5.en-US.json), [ServiceAccounts](lessons/service-account-isolation-r4.en-US.json) e [API server](lessons/api-server-access-r4.en-US.json) em inglês.

Transferência do domínio: acrescente uma nova ClusterRole contribuinte, troque um usuário de certificado por exec plugin e deixe o webhook indisponível. Para cada mudança, diga qual barreira mudou, que evidência é segura e qual ação vizinha deve continuar negada.

## Domínio 3 — Hardening do sistema · System Hardening

Objetivo do domínio: explicar privilégio e exposição a partir do processo e do kernel, sem recorrer a “execute como root” ou “feche a porta” como respostas universais.

1. **Credenciais de processo.** [pt-BR](lessons/linux-process-credentials-foundations.pt-BR.json) · [en-US](lessons/linux-process-credentials-foundations.en-US.json). Acompanhe IDs reais/efetivos, grupos suplementares, travessia de diretórios e capabilities.
2. **Ciclo de serviço systemd.** [pt-BR](lessons/systemd-service-sandboxing-foundations.pt-BR.json) · [en-US](lessons/systemd-service-sandboxing-foundations.en-US.json). Vá do listener ao PID, à unit, aos triggers e às dependências. Diferencie stop, disable e mask e escreva rollback.
3. **Filesystem e mounts.** [pt-BR](lessons/filesystem-and-mount-boundaries.pt-BR.json) · [en-US](lessons/filesystem-and-mount-boundaries.en-US.json). Classifique a origem e o ciclo de cada caminho. Prove escrita no volume requerido e recusa na raiz.
4. **Volta às aplicações.** Use as novas fundações para rever [host identity](lessons/host-identity-least-privilege-r3.pt-BR.json), [host footprint](lessons/host-footprint-r3.pt-BR.json) e [kernel profiles](lessons/kernel-workload-profiles-r3.pt-BR.json), ou [host identity](lessons/host-identity-least-privilege-r3.en-US.json), [host footprint](lessons/host-footprint-r3.en-US.json) e [kernel profiles](lessons/kernel-workload-profiles-r3.en-US.json).

Transferência do domínio: substitua `emptyDir` por hostPath e adicione socket activation ao serviço. Explique quais fronteiras, ciclos de vida e evidências mudam. Uma resposta aceitável inclui risco do nó, não apenas o YAML do Pod.

## Domínio 4 — Redução de vulnerabilidades em microsserviços · Minimize Microservice Vulnerabilities

Objetivo do domínio: compor controles de processo e comunicação sem tratar um único rótulo como isolamento completo.

1. **Capabilities e no-new-privileges.** [pt-BR](lessons/capabilities-and-no-new-privileges.pt-BR.json) · [en-US](lessons/capabilities-and-no-new-privileges.en-US.json). Diferencie UID, capability efetiva/bounding, `no_new_privs`, seccomp e LSM. Prefira mapear uma porta a adicionar privilégio quando o caso permitir.
2. **Criptografia, autenticação e autorização.** [pt-BR](lessons/encryption-authentication-and-workload-identity.pt-BR.json) · [en-US](lessons/encryption-authentication-and-workload-identity.en-US.json). Para a mesma requisição, registre modo de transporte, principals e resultado da policy. Um dashboard de mTLS sozinho não encerra a prova.
3. **Volta às aplicações.** Refaça [Pod Security Admission](lessons/pod-security-admission-r3.pt-BR.json) e [tráfego cifrado](lessons/pod-traffic-encryption-r3.pt-BR.json), ou [Pod Security Admission](lessons/pod-security-admission-r3.en-US.json) e [encrypted Pod traffic](lessons/pod-traffic-encryption-r3.en-US.json).

Transferência do domínio: mude a porta interna de 8080 para 80 e a terminação TLS da aplicação para o sidecar. Defenda o menor privilégio necessário, o novo custodiante da chave e a evidência de que o chamador errado continua negado.

## Domínio 5 — Segurança da cadeia de suprimentos · Supply Chain Security

Objetivo do domínio: saber exatamente quais bytes, plataforma, produtor e inventário uma decisão aprova.

1. **Descritores e plataformas OCI.** [pt-BR](lessons/oci-descriptors-digests-and-platforms.pt-BR.json) · [en-US](lessons/oci-descriptors-digests-and-platforms.en-US.json). Desenhe repository reference → index → manifest de plataforma → config/layers. Diferencie tag, digest do index e digest do child.
2. **Proveniência verificada.** [pt-BR](lessons/verified-provenance-subjects.pt-BR.json) · [en-US](lessons/verified-provenance-subjects.en-US.json). Separe a validade criptográfica do verdict semântico sobre subject, builder, build type e dependências.
3. **SBOM e VEX.** [pt-BR](lessons/sbom-vex-and-remediation-decisions.pt-BR.json) · [en-US](lessons/sbom-vex-and-remediation-decisions.en-US.json). Para cada finding, registre digest, namespace do componente, advisory, issuer/status/justificativa VEX, ação, owner, expiração e gatilho.
4. **Volta às aplicações.** Refaça [proveniência e SBOM](lessons/build-provenance-and-sbom-r3.pt-BR.json), [origens confiáveis](lessons/trusted-artifact-origins-r3.pt-BR.json) e [análise estática](lessons/static-risk-analysis-r3.pt-BR.json), ou [provenance and SBOM](lessons/build-provenance-and-sbom-r3.en-US.json), [trusted origins](lessons/trusted-artifact-origins-r3.en-US.json) e [static analysis](lessons/static-risk-analysis-r3.en-US.json).

Transferência do domínio: acrescente uma plataforma ao index e reconstrua com uma base corrigida. Explique por que mudam o digest do index, o subject do novo artefato, a proveniência e o SBOM, mesmo quando o source commit não muda.

## Domínio 6 — Monitoramento, logs e runtime · Monitoring, Logging and Runtime Security

Objetivo do domínio: produzir evidência que outra pessoa consiga conferir, com identidade, tempo, origem, cobertura e decisão de resposta explícitos.

1. **Identidade e tempo.** [pt-BR](lessons/telemetry-identity-time-and-correlation.pt-BR.json) · [en-US](lessons/telemetry-identity-time-and-correlation.en-US.json). Faça joins fortes por UID/container/audit ID antes de usar proximidade temporal. Preserve event time, observation time, ingestion time e incerteza.
2. **Seleção de audit.** [pt-BR](lessons/audit-stages-levels-and-policy-selection.pt-BR.json) · [en-US](lessons/audit-stages-levels-and-policy-selection.en-US.json). Comece pela pergunta, escolha level/stages e prove um match e um não match. Nunca confunda Kubernetes Events com audit events.
3. **Decisão de contenção.** [pt-BR](lessons/containment-evidence-and-recovery-decisions.pt-BR.json) · [en-US](lessons/containment-evidence-and-recovery-decisions.en-US.json). Compare contenções pelo caminho observado, perda de evidência, impacto e reversibilidade. Diferencie contenção, erradicação e recuperação.
4. **Preservação.** [pt-BR](lessons/runtime-evidence-preservation.pt-BR.json) · [en-US](lessons/runtime-evidence-preservation.en-US.json). Entregue um manifesto com fonte, método, UTC, hash, classificação, original restrito, cópia redigida e lacunas.
5. **Volta às aplicações.** Refaça [sinais cruzados](lessons/cross-layer-threat-signals-r3.pt-BR.json), [evidência de incidente](lessons/runtime-incident-evidence-r3.pt-BR.json) e [auditoria](lessons/kubernetes-audit-evidence-r3.pt-BR.json), ou [cross-layer signals](lessons/cross-layer-threat-signals-r3.en-US.json), [incident evidence](lessons/runtime-incident-evidence-r3.en-US.json) e [auditing](lessons/kubernetes-audit-evidence-r3.en-US.json).

Transferência do domínio: atrase a ingestão do flow em cinco minutos, remova o Pod antes da coleta e mude um `get` de Secret para `patch`. Revise, sem reescrever originais, a ordem temporal, a confiança, a regra de audit e as lacunas de atribuição.

## Cadência sugerida e evidência de domínio · Suggested cadence and mastery evidence

Use oito semanas, ajustando ao seu tempo:

| Semana | Trabalho | Evidência mínima |
|---|---|---|
| 1 | Setup: trust boundaries e configuração efetiva | mapa de fronteiras + grafo de configuração |
| 2 | Setup NetworkPolicy + início de Cluster Hardening | matriz de conectividade + cadeia da API |
| 3 | RBAC, kubeconfig e projected credentials | união de regras + revisão redigida + teste de audience |
| 4 | Admission + System Hardening | árvore allow/deny/timeout + plano systemd reversível |
| 5 | Processos, capabilities, mounts e identidade de serviço | tabela de controles + checks positivo/negativo |
| 6 | OCI e proveniência | grafo de descritores + dois verdicts separados |
| 7 | SBOM/VEX, correlação e audit | registro de disposição + timeline + policy testada |
| 8 | Contenção, preservação e retorno às aulas aplicadas | decision log + evidence manifest + simulado defensivo |

Ao final de cada domínio, feche o material e explique em voz alta: fundamento, mecanismo, decisão, observação, condição alterada e limite da conclusão. Se você só consegue repetir o comando, volte à figura de fluxo e refaça a transferência sem consultar a resposta.

## Critério de conclusão · Completion criterion

O roteiro está concluído quando você consegue entregar, sem copiar a solução:

- uma alegação de segurança delimitada, não “está seguro”;
- a fonte oficial que define o comportamento atual;
- o capítulo que sustenta o modelo mental, identificado por livro, número e nome;
- uma observação positiva e uma negativa, ambas defensivas;
- a origem, o tempo e a limitação de cada evidência;
- uma resposta revisada quando audience, namespace, plataforma, mount, clock ou owner muda.

Essa combinação prepara para tarefas CKS e, principalmente, para revisões que um colega pode reproduzir e contestar de forma segura.

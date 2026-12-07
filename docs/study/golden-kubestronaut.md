# Golden Kubestronaut

Em 6 de dezembro de 2026, o título Golden Kubestronaut exige as 15 certificações CNCF da tabela e a LFCS. A CKNE já tem prova e material de preparação e passa a ser obrigatória em **15 de fevereiro de 2027**. A sequência abaixo é uma sugestão de estudo do Matrix. [Programa Golden Kubestronaut](https://www.cncf.io/training/kubestronaut/) · [FAQ da CNCF](https://www.cncf.io/training/kubestronaut/kubestronaut-faq/)

No catálogo em português, abra o curso correspondente ao exame. Cada pacote abaixo reúne o mapa curricular, aulas, questões comentadas e um diagnóstico cronometrado. Nos exames de desempenho, pratique também a execução e a verificação do resultado. Um diagnóstico de múltipla escolha mede decisões que você ainda precisa conseguir executar. [Currículos da CNCF](https://github.com/cncf/curriculum) · [Programa LFCS](https://training.linuxfoundation.org/certification/linux-foundation-certified-sysadmin-lfcs/)

## Leituras e oficinas de Kubernetes

Em **CKA**, acompanhe a decisão do administrador, desde a configuração declarada até a evidência no cluster. Em **CKAD**, acompanhe uma aplicação da imagem ao tráfego recebido. Em **CKS**, verifique a identidade que fez uma solicitação, o controle que a avaliou e a evidência preservada. Cada roteiro cruza o currículo da CNCF com capítulos de leitura complementar e aulas de aplicação. [Roteiro CKA](../../content/programs/cncf/cka/ROTEIRO.md) · [Roteiro CKAD](../../content/programs/cncf/ckad/ROTEIRO.md) · [Roteiro CKS](../../content/programs/cncf/cks/ROTEIRO.md)

## Sequência do Golden Kubestronaut

| Ordem de estudo | Curso | O que você precisa conseguir fazer |
| --- | --- | --- |
| Base de sistemas | [LFCS](../../content/programs/linux-foundation/lfcs) | Administrar usuários, serviços, armazenamento e rede Linux. Recuperar um serviço e demonstrar que a correção sobrevive à reinicialização. |
| Fundamentos cloud native | [KCNA](../../content/programs/cncf/kcna) | Seguir uma aplicação da imagem até o Pod pronto. Explicar o papel da orquestração, da arquitetura distribuída e da entrega. |
| Fundamentos de segurança | [KCSA](../../content/programs/cncf/kcsa) | Modelar ameaças e localizar controles no cluster, no workload e na cadeia de entrega. Relacionar requisito de conformidade com evidência. |
| Operação de clusters | [CKA](../../content/programs/cncf/cka) | Operar o ciclo de vida do cluster, agendar workloads, configurar volumes e serviços e diagnosticar falhas em nós e no control plane. |
| Desenvolvimento | [CKAD](../../content/programs/cncf/ckad) | Construir e publicar uma aplicação, configurar sua identidade e seus recursos, investigar probes e demonstrar que o Service alcança o processo. |
| Segurança de clusters | [CKS · roteiro e aulas](../../content/programs/cncf/cks/README.md#start-the-cks-learning-path--comece-aqui) | Partir de uma compra na loja para entender Pod, nó, API e rede. Aplicar privilégio mínimo, endurecer nós e workloads, avaliar a integridade das imagens e correlacionar eventos de auditoria. |
| Métricas e alertas | [PCA](../../content/programs/cncf/pca) | Escolher o tipo da métrica, escrever consultas PromQL e testar se um alerta representa o sintoma percebido pelo usuário. |
| Telemetria distribuída | [OTCA](../../content/programs/cncf/otca) | Seguir o contexto entre serviços, verificar instrumentação e diagnosticar onde um sinal se perde no Collector. |
| Caminho dos pacotes | [CCA](../../content/programs/cncf/cca) | Explicar onde o Cilium aplica políticas, distinguir falha de encaminhamento de rejeição e usar fluxos do Hubble como evidência. |
| Malha de serviços | [ICA](../../content/programs/cncf/ica) | Explicar quem controla e quem encaminha o tráfego no Istio. Relacionar roteamento, identidade, autorização e telemetria. |
| Políticas declarativas | [KCA](../../content/programs/cncf/kca) | Escrever políticas do Kyverno, decidir quando auditar ou bloquear e interpretar relatórios e exceções. |
| Entrega por reconciliação | [CGOA](../../content/programs/cncf/cgoa) | Explicar estado desejado, histórico de versões, reconciliação e deriva. Mostrar como recuperar uma mudança defeituosa. |
| Automação de entrega | [CAPA](../../content/programs/cncf/capa) | Escolher entre Argo CD, Workflows, Rollouts e Events. Demonstrar a promoção ou a reversão de uma entrega. |
| Portal de desenvolvimento | [CBA](../../content/programs/cncf/cba) | Catalogar componentes, responsáveis e dependências no Backstage. Relacionar plugins, configuração e templates ao fluxo do desenvolvedor. |
| Plataforma como produto | [CNPA](../../content/programs/cncf/cnpa) | Converter uma necessidade de um time em capacidade de autosserviço. Definir um indicador que revele se o time consegue usá-la. |
| Engenharia de plataforma | [CNPE](../../content/programs/cncf/cnpe) | Projetar e operar APIs de plataforma, reconciliar entregas e usar observabilidade e segurança para validar a recuperação. |
| Redes avançadas · transição de 2027 | [CKNE](../../content/programs/cncf/ckne) | Isolar falhas de DNS, CNI, serviços, políticas e tráfego de entrada. Demonstrar o reparo a partir do cliente. |

## Três diagramas oficiais para ler junto das aulas

**CKA · Quem decide e quem executa?** No desenho da arquitetura, localize o API server e siga a comunicação com o kubelet no nó. Se a API aceita a definição de um Pod mas ele ainda não iniciou, indique qual evidência você buscaria primeiro no control plane e qual buscaria no nó. [Kubernetes, componentes do cluster](https://kubernetes.io/docs/concepts/overview/components/)

![Arquitetura oficial do Kubernetes com o API server, os componentes do control plane e os agentes nos nós.](https://kubernetes.io/images/docs/components-of-kubernetes.svg)

**CKAD · Como duas aplicações compartilham um endereço?** Siga as duas saídas do ponto de entrada. O host da requisição determina o Service escolhido neste exemplo. Uma resposta do backend inesperado pede que você confira a regra de host antes de mudar a aplicação. [Kubernetes, Ingress por nome de host](https://kubernetes.io/docs/concepts/services-networking/ingress/#name-based-virtual-hosting)

![Diagrama oficial de Ingress com duas regras de host que levam a Services e Pods diferentes.](https://kubernetes.io/docs/images/ingressNameBased.svg)

**CKS · Em qual etapa uma escrita foi recusada?** Acompanhe a solicitação do usuário ou ServiceAccount por autenticação, autorização e admissão. Para explicar uma recusa, identifique a etapa, o verbo, o recurso e a identidade correspondente. [Kubernetes, controle de acesso à API](https://kubernetes.io/docs/concepts/security/controlling-access/)

![Etapas de autenticação, autorização e admissão entre o cliente e a persistência no Kubernetes.](https://kubernetes.io/images/docs/admin/access-control-overview.svg)

## Prática com provas anteriores de outras bancas

No **Banco de questões**, selecione o curso e o objetivo. Para uma sessão dirigida, abra **Treino com provas públicas** na lista de exames do programa. Leia a questão no caderno oficial pelo link do enunciado, responda no Matrix e confira o gabarito e o comentário. Estes cadernos vêm de concursos brasileiros de TI. Em CKA, CKAD e CKS, use a questão para formular uma hipótese e depois teste-a no laboratório prático.

São **52 questões históricas distintas** com **125 colocações** nos programas abaixo. A mesma questão pode ensinar um fundamento necessário em mais de um curso. Uma questão sobre roteamento IP, por exemplo, permite prever a escolha do próximo salto antes de diagnosticar a rede de um cluster. A coluna conta apenas as atividades desta coleção em português.

| Programa | Atividades | Seleção para estudar |
| --- | ---: | --- |
| LFCS | 23 | [Abrir seleção](../../content/programs/linux-foundation/lfcs/blueprints/provas-publicas-pt-BR.json) |
| KCNA | 8 | [Abrir seleção](../../content/programs/cncf/kcna/blueprints/provas-publicas-pt-BR.json) |
| KCSA | 4 | [Abrir seleção](../../content/programs/cncf/kcsa/blueprints/provas-publicas-pt-BR.json) |
| CKA | 2 | [Abrir seleção](../../content/programs/cncf/cka/blueprints/provas-publicas-pt-BR.json) |
| CKAD | 3 | [Abrir seleção](../../content/programs/cncf/ckad/blueprints/provas-publicas-pt-BR.json) |
| CKS | 1 | [Abrir seleção](../../content/programs/cncf/cks/blueprints/provas-publicas-pt-BR.json) |
| PCA | 2 | [Abrir seleção](../../content/programs/cncf/pca/blueprints/provas-publicas-pt-BR.json) |
| OTCA | 3 | [Abrir seleção](../../content/programs/cncf/otca/blueprints/provas-publicas-pt-BR.json) |
| CCA | 1 | [Abrir seleção](../../content/programs/cncf/cca/blueprints/provas-publicas-pt-BR.json) |
| ICA | 1 | [Abrir seleção](../../content/programs/cncf/ica/blueprints/provas-publicas-pt-BR.json) |
| KCA | 1 | [Abrir seleção](../../content/programs/cncf/kca/blueprints/provas-publicas-pt-BR.json) |
| CGOA | 5 | [Abrir seleção](../../content/programs/cncf/cgoa/blueprints/provas-publicas-pt-BR.json) |
| CAPA | 7 | [Abrir seleção](../../content/programs/cncf/capa/blueprints/provas-publicas-pt-BR.json) |
| CBA | 12 | [Abrir seleção](../../content/programs/cncf/cba/blueprints/provas-publicas-pt-BR.json) |
| CNPA | 18 | [Abrir seleção](../../content/programs/cncf/cnpa/blueprints/provas-publicas-pt-BR.json) |
| CNPE | 32 | [Abrir seleção](../../content/programs/cncf/cnpe/blueprints/provas-publicas-pt-BR.json) |
| CKNE | 2 | [Abrir seleção](../../content/programs/cncf/ckne/blueprints/provas-publicas-pt-BR.json) |

Os rótulos de curso indicam onde aplicar o fundamento. O caderno e o feedback identificam a banca e o cargo da questão. O material autoral e os laboratórios de cada curso continuam disponíveis para as habilidades específicas do produto. [Exemplo de caderno da FGV, infraestrutura de TIC](https://conhecimento.fgv.br/sites/default/files/concursos/analista-judiciario-tecnologia-da-informacao-analista-de-infraestrutura-de-tic-ns-a10-anainfratic-tipo-1.pdf)

## Cursos da Linux Foundation para CKA, CKAD e CKS

Use a coluna de estudo individual para acompanhar o tema no seu ritmo. Os cursos com instrutor oferecem outra forma de praticar o mesmo percurso. As aulas, casos e simulados do Matrix estão nos pacotes da tabela anterior.

| Exame | Estudo individual | Curso com instrutor |
| --- | --- | --- |
| CKA | [Kubernetes Fundamentals · LFS258](https://training.linuxfoundation.org/training/kubernetes-fundamentals/) | [Kubernetes Administration · LFS458](https://training.linuxfoundation.org/training/kubernetes-administration/) |
| CKAD | [Kubernetes for Developers · LFD259](https://training.linuxfoundation.org/training/kubernetes-for-developers/) | [Kubernetes for App Developers · LFD459](https://training.linuxfoundation.org/training/kubernetes-for-app-developers/) |
| CKS | [Kubernetes Security Essentials · LFS260](https://training.linuxfoundation.org/training/kubernetes-security-essentials-lfs260/) | [Kubernetes Security Fundamentals · LFS460](https://training.linuxfoundation.org/training/kubernetes-security-fundamentals-lfs460/) |

## Da aula à execução

Em NetworkPolicy, por exemplo, desenhe o caminho entre o cliente e o servidor. Identifique a resolução DNS, a decisão de roteamento IP, o protocolo e a porta, a seleção dos endpoints e a aplicação das regras de ingresso e saída. Antes de alterar a política, preveja o que deve acontecer com um cliente permitido e com outro fora do seletor. Depois teste ambos e registre em que camada a observação divergiu da previsão. [Caso CKA de alcance e permissão](../../content/programs/cncf/cka/lessons/caso-networking-2.pt-BR.json) · [Caso CKAD de dependências de rede](../../content/programs/cncf/ckad/lessons/caso-networking-1.pt-BR.json)

### Um diagnóstico que atravessa três cursos

Um cliente resolve o nome de uma aplicação e recebe um endereço IP. A conexão TCP à porta 443 expira. **O que isso já permite concluir?** A resposta DNS confirma a resolução usada pelo cliente. Ainda falta verificar o destino que respondeu ao DNS, o encaminhamento IP entre os nós, a porta de destino e a política nos dois extremos. Um timeout isolado não identifica qual dessas etapas falhou.

| Observação em um ambiente de estudo | Fundamento a aplicar | Próxima evidência |
| --- | --- | --- |
| O Service tem IP, mas nenhum backend pronto | Um endereço virtual e a seleção de destinos são etapas distintas | Compare seletor, etiquetas, prontidão dos Pods e EndpointSlices. Esse é um problema que o CKAD deve conseguir demonstrar. |
| O backend funciona a partir de um nó, mas o mesmo cliente falha quando é reagendado em outro | A comunicação entre nós acrescenta roteamento, encapsulamento ou outros elementos do CNI | Confira rotas, interfaces e observações de fluxo para o mesmo par de endpoints. Esse diagnóstico conecta LFCS, CKA e CCA. |
| O mesmo cliente e servidor se alcançam em uma porta permitida e falham em outra | Uma NetworkPolicy pode decidir por endereço ou identidade do par, protocolo e porta. DNS bem-sucedido não concede essa permissão | Compare seletores, ingresso e saída. Repita um caso permitido e um caso bloqueado. Esse exercício conecta CKAD, CKS e CKNE. |
| O TCP conecta, o TLS conclui e o proxy responde HTTP 404 | Já existe comunicação até um servidor HTTP. Ainda é preciso identificar se o proxy ou a aplicação produziu a resposta | Compare host, caminho, regra selecionada e logs dos dois componentes. Esse passo liga o diagnóstico de rede ao roteamento de aplicação. |

Guarde um desenho anotado e a menor observação que descarta cada hipótese. Na próxima tentativa, mude apenas uma condição e peça a um colega para prever qual linha da tabela muda. [NetworkPolicy](https://kubernetes.io/docs/concepts/services-networking/network-policies/) · [Diagnóstico de Services](https://kubernetes.io/docs/tasks/debug/debug-application/debug-service/)

Para a preparação prática, faça uma primeira tentativa sem solução aberta. Registre o estado inicial, o que você alterou e uma observação que comprove o resultado. Repita o cenário mudando uma condição, por exemplo o namespace do cliente. Um colega deve conseguir revisar sua evidência e explicar se a correção ainda funciona. [Provas práticas CKA](../../content/programs/cncf/cka/exams) · [CKAD](../../content/programs/cncf/ckad/exams) · [CKS](../../content/programs/cncf/cks/exams) · [Roteiro prático LFCS](../../content/programs/linux-foundation/lfcs/lessons/performance-practice.pt-BR.json) · [Roteiro prático CKNE](../../content/programs/cncf/ckne/lessons/performance-practice.pt-BR.json) · [Caso com rubrica CNPE](../../content/programs/cncf/cnpe/essays/platform-recovery.pt-BR.json)

O administrador do catálogo pode oferecer as provas compostas pelo fluxo de qualificação de cenários. Os três pacotes de importação fixam os manifestos e seus tempos. Depois da qualificação e da aprovação editorial, o administrador cria a oferta de prova prática para os alunos. [Procedimento de publicação](../architecture/kubernetes-tasks.md#publish-and-take-an-exam) · [Pacote CKA](../../content/programs/cncf/cka/practical-exams-package.json) · [Pacote CKAD](../../content/programs/cncf/ckad/practical-exams-package.json) · [Pacote CKS](../../content/programs/cncf/cks/practical-exams-package.json)

Para aplicar recursos de um Pod, identidades de carga e diagnóstico de rede a uma plataforma de dados financeiros na AWS, consulte o roteiro integrado. [AWS, Kubernetes e finanças](aws.md)

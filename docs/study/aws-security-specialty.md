# AWS Certified Security - Specialty (SCS-C03)

Este guia foi verificado em **6 de dezembro de 2026**. O SCS-C03 é a versão vigente do exame AWS Certified Security - Specialty; seu guia 1.0 foi publicado em 26 de março de 2026 e o exame entrou em uso em 2 de dezembro de 2025. Nessa data de verificação, a página da AWS ainda oferece a prova em português do Brasil, mas anuncia que esse idioma será retirado **depois de 31 de dezembro de 2026**. Confirme idioma e agenda antes de pagar. [Página da certificação](https://aws.amazon.com/certification/certified-security-specialty/) · [histórico do guia](https://docs.aws.amazon.com/aws-certification/latest/security-specialty-03/scs03-revisions.html)

O candidato-alvo protege soluções em nuvem e, segundo o guia, tem experiência equivalente a 3–5 anos nessa atividade. Não há certificação prévia obrigatória. O exame dura 170 minutos e tem 65 questões: 50 pontuadas e 15 não pontuadas, não identificadas. A nota é escalada de 100 a 1.000, com aprovação em 750, e o modelo é compensatório: não há mínimo oficial por domínio. A AWS pode usar múltipla escolha, múltiplas respostas, ordenação e associação. [Guia oficial SCS-C03](https://docs.aws.amazon.com/aws-certification/latest/security-specialty-03.html)

## O mapa completo

| Domínio | Peso | Decisão profissional central | Material Matrix |
| --- | ---: | --- | --- |
| 1. Detecção | 16% | escolher sinais, centralizar registros e transformar evidência em alertas acionáveis | [aulas](../../content/programs/aws/security-specialty/lessons) · [questões](../../content/programs/aws/security-specialty/questions) |
| 2. Resposta a incidentes | 14% | preparar acesso e automação antes do evento; depois preservar evidência, conter e recuperar | [aulas](../../content/programs/aws/security-specialty/lessons) · [questões](../../content/programs/aws/security-specialty/questions) |
| 3. Segurança de infraestrutura | 18% | proteger borda, computação e caminhos de rede sem bloquear o fluxo legítimo | [aulas](../../content/programs/aws/security-specialty/lessons) · [questões](../../content/programs/aws/security-specialty/questions) |
| 4. Identidade e acesso | 20% | separar autenticação de autorização e provar por que uma decisão IAM permite ou nega | [aulas](../../content/programs/aws/security-specialty/lessons) · [questões](../../content/programs/aws/security-specialty/questions) |
| 5. Proteção de dados | 18% | controlar confidencialidade, integridade, retenção, chaves, segredos e certificados | [aulas](../../content/programs/aws/security-specialty/lessons) · [questões](../../content/programs/aws/security-specialty/questions) |
| 6. Fundamentos e governança | 14% | aplicar controles consistentes em muitas contas e produzir evidência de conformidade | [aulas](../../content/programs/aws/security-specialty/lessons) · [questões](../../content/programs/aws/security-specialty/questions) |

Os pesos são percentuais do conteúdo pontuado. Não converta o número de itens de um simulado autoral em nota AWS: a escala real é equacionada e inclui itens não pontuados. [Outline oficial](https://docs.aws.amazon.com/pdfs/aws-certification/latest/security-specialty-03/security-specialty-03.pdf#page=8)

## As 16 competências e o que demonstrar

### 1 · Detecção — 16%

- **1.1 Monitoramento e alertas.** Parta do risco e do comportamento esperado, selecione sinais de saúde e de segurança, agregue eventos e produza métricas, painéis e alertas. Saiba quando GuardDuty, Security Hub, Security Lake, Macie, Config e Systems Manager entram no fluxo.
- **1.2 Logging.** Escolha origens, destino, retenção e proteção; configure CloudTrail organizacional, CloudWatch Logs e registros de rede; analise com Logs Insights ou Athena e normalize/correlacione quando a investigação atravessa fontes.
- **1.3 Troubleshooting.** Prove a cadeia emissor → permissão → entrega → retenção → consulta antes de “aumentar o alarme”. Diagnostique agente, função de serviço, configuração regional e logs ausentes.

### 2 · Resposta a incidentes — 14%

- **2.1 Plano testado.** Defina papéis, acesso de emergência, contas de ferramentas, runbooks, contenção e recuperação antes do incidente. Teste hipóteses com exercícios controlados e automatize apenas passos reversíveis e observáveis.
- **2.2 Resposta.** Preserve artefatos, correlacione registros, valide achados, determine escopo e impacto, contenha, erradique e recupere. Faça análise de causa raiz sem destruir a evidência que sustentará a conclusão.

### 3 · Segurança de infraestrutura — 18%

- **3.1 Borda.** Modele ameaça e fluxo legítimo antes de escolher CloudFront, WAF, Shield, cabeçalhos, rate-based rules, geografia ou integração de terceiros. CORS é política do navegador, não firewall.
- **3.2 Computação.** Use imagens endurecidas, funções de execução adequadas, varredura de vulnerabilidades, patching automatizado, acesso administrativo sem portas permanentes e gates defensivos no pipeline. Inclua guardrails para aplicações de IA generativa.
- **3.3 Rede.** Diferencie security groups stateful, NACLs stateless e Network Firewall; projete segmentação norte–sul e leste–oeste, conectividade híbrida segura e valide alcance desnecessário.

### 4 · Identidade e acesso — 20%

- **4.1 Autenticação.** Escolha identidade humana, de aplicação ou de sistema; prefira federação, MFA e credenciais temporárias. Diagnostique a emissão da sessão em IAM Identity Center, Cognito, STS e integrações com IdP.
- **4.2 Autorização.** Avalie políticas de identidade, recurso, confiança, sessão, permissions boundary e guardrails organizacionais. Aplique RBAC ou ABAC, privilégio mínimo e ferramentas de análise para explicar uma negação ou permissão inesperada.

### 5 · Proteção de dados — 18%

- **5.1 Em trânsito.** Exija TLS e políticas compatíveis, use caminhos privados quando o requisito pedir redução de exposição e habilite criptografia entre nós quando o serviço não a fornece por padrão.
- **5.2 Em repouso.** Escolha KMS, CloudHSM, criptografia cliente ou servidor conforme controle e integração exigidos. Proteja integridade, retenção, replicação e backups contra alteração e ransomware; teste restauração.
- **5.3 Segredos e material criptográfico.** Rotacione segredos, compare material de chave importado e gerado pela AWS, proteja material externo, masque dados sensíveis e administre chaves e certificados em uma ou várias Regiões.

### 6 · Fundamentos e governança — 14%

- **6.1 Contas.** Estruture Organizations e Control Tower, use SCPs, RCPs e outras políticas organizacionais pelo limite que realmente controlam, delegue serviços de segurança e proteja o usuário raiz com procedimento break-glass.
- **6.2 Implantação consistente.** Entregue baseline por IaC, valide templates, use StackSets, tags e Firewall Manager, e compartilhe recursos por Service Catalog ou RAM sem duplicar administração.
- **6.3 Conformidade.** Detecte desvio com Config e Security Hub, remede com controle de mudança, colete evidência com Audit Manager e diferencie relatórios disponíveis no Artifact de evidência específica da carga.

Esses tópicos parafraseiam os task statements e skills do guia; a lista oficial continua sendo a autoridade. [Domínio 1](https://docs.aws.amazon.com/aws-certification/latest/security-specialty-03/security-specialty-03-domain1.html) · [2](https://docs.aws.amazon.com/aws-certification/latest/security-specialty-03/security-specialty-03-domain2.html) · [3](https://docs.aws.amazon.com/aws-certification/latest/security-specialty-03/security-specialty-03-domain3.html) · [4](https://docs.aws.amazon.com/aws-certification/latest/security-specialty-03/security-specialty-03-domain4.html) · [5](https://docs.aws.amazon.com/aws-certification/latest/security-specialty-03/security-specialty-03-domain5.html) · [6](https://docs.aws.amazon.com/aws-certification/latest/security-specialty-03/security-specialty-03-domain6.html)

## Sequência de estudo orientada a decisões

1. **Faça a base primeiro:** responsabilidade compartilhada; contas e Regiões; IAM e avaliação de políticas; VPC e DNS; criptografia simétrica/assimétrica, envelope encryption, TLS e PKI; logs imutáveis e ciclo de incidentes.
2. **Construa uma organização fictícia:** conta de log archive, conta de security tooling, workloads separados e uma rota de acesso de emergência. Desenhe limites de confiança e donos de cada controle.
3. **Passe pelo sinal:** para um evento sintético, identifique origem, entrega, armazenamento, normalização, correlação, alerta e responsável. Se não consegue dizer onde uma evidência desapareceu, volte ao domínio 1.
4. **Passe pela decisão:** justifique um controle por ameaça, dado, latência, custo e complexidade. “Usar KMS” ou “ativar GuardDuty” sem explicar o mecanismo não demonstra domínio.
5. **Passe pelo incidente:** preserve, delimite, contenha, erradique, recupere e aprenda. Registre quais ações alteram evidência e quais podem ser automatizadas com segurança.
6. **Passe pela escala:** refaça a solução para 80 contas e duas Regiões. Decida o que pertence à conta, à OU, à organização, ao pipeline ou ao serviço delegado.

## Caso resolvido: credencial temporária usada fora do padrão

Uma empresa recebe um achado de uso anômalo de uma role de implantação. O primeiro impulso é apagar a role. Isso corta o caminho, mas também pode quebrar produção e eliminar contexto. Uma resposta defensiva melhor separa evidência, contenção e recuperação:

1. confirme a origem e o tempo do achado e correlacione CloudTrail, logs do IdP e do pipeline;
2. preserve os registros em destino com retenção e acesso separados da conta afetada;
3. determine quais sessões, ações, recursos e contas entraram no escopo;
4. aplique contenção de menor impacto — revogar sessões quando suportado, restringir confiança ou anexar uma negação temporária — registrando cada mudança;
5. identifique a causa: trust policy ampla, subject de OIDC sem restrição, permissions boundary ausente ou segredo de pipeline exposto;
6. corrija a causa, reemita credenciais quando necessário, valide a carga e remova a contenção temporária;
7. transforme a descoberta em prevenção e detecção: condição mais estreita, análise de acesso, alarme específico e teste do runbook.

O caso cruza detecção, resposta, computação, IAM, proteção de segredo e governança. A evidência aceitável é uma linha do tempo reproduzível, o conjunto de recursos afetados, a justificativa da contenção e um teste que falha antes da correção e passa depois.

## Prática defensiva

Use uma conta sandbox sem dados reais e orçamento limitado. Não aplique mudanças em produção. Para cada objetivo, a aula propõe uma decisão humana; registre:

- requisito e ameaça;
- diagrama do fluxo ou limite de confiança;
- controle escolhido e alternativa rejeitada;
- evidência antes/depois;
- rollback e dono operacional.

Exemplos seguros: avaliar uma política fictícia no IAM Policy Simulator; consultar logs sintéticos; comparar uma regra de security group com uma NACL; revisar uma política KMS sem executar operações destrutivas; escrever um runbook de isolamento; validar um template localmente. Não faça exploração, evasão, persistência ou coleta de credenciais.

## Critérios de domínio

Você está pronto para um simulado quando consegue, sem consultar a aula:

- explicar o mecanismo, e não apenas nomear o serviço;
- escolher o controle mínimo que atende ao requisito e apontar o trade-off;
- prever o efeito de uma política, caminho de rede, chave ou retenção antes de aplicar;
- diagnosticar uma falha seguindo a cadeia de evidência;
- adaptar a decisão quando mudam conta, Região, volume, classificação ou prazo;
- definir uma verificação observável e um rollback;
- distinguir preparação, detecção, contenção, erradicação e recuperação.

Faça o [simulado autoral Matrix em pt-BR](../../content/programs/aws/security-specialty/blueprints/pt-BR.json) somente depois de percorrer as 16 aulas. Ele é uma amostra curta de 16 itens, um por task statement, e não prediz a nota AWS. Refaça os objetivos errados com uma condição alterada; não memorize a posição da alternativa.

O treino complementar reúne quatro casos em português. Você investiga um alerta do GuardDuty, avalia a recuperação após um incidente, restringe a confiança de uma função IAM e protege leituras do S3 em trânsito. Cada caso inclui as alternativas, a explicação da resposta e a documentação da AWS para aprofundamento. [Praticar os quatro casos](../../content/programs/aws/security-specialty/blueprints/casos-aws-pt-BR.json)

## Limites deste material

O pacote tem aulas e questões nativas em dois idiomas, mas não tem laboratório executável, flashcards ou revisão editorial independente. A cobertura é por task statement e por decisão representativa; a lista de serviços em escopo é não exaustiva e muda. Consulte a [lista oficial de serviços em escopo](https://docs.aws.amazon.com/aws-certification/latest/security-specialty-03/scs-02-in-scope-services.html) e crie nova revisão quando o guia mudar. As questões e casos do Matrix são originais, não reproduzem prova, pretest, practice set ou braindump da AWS.

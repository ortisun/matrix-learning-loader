# AWS Certified Cloud Practitioner reference draft

This reference draft for **AWS Certified Cloud Practitioner (CLF-C02)** exercises
the platform's shared curriculum, lesson and single-choice practice contracts.
It includes original material for one task statement and awaits independent review.

## Verified exam snapshot

The inventory was checked on 2026-11-30 against the current official AWS exam
guide. The downloaded guide identifies CLF-C02, guide version 1.3, published
2026-10-29. Its 19 task statements are represented by their official numeric
IDs (`1.1` through `4.3`) and grouped under the four official domains. Domain
weights are 24%, 30%, 34%, and 12%.

The guide states that 50 questions affect the score, 15 are unscored, results
use a 100–1,000 scale, the passing scaled score is 700, and scoring is
compensatory across domains. Those facts are snapshot metadata, not a local
grading policy for the included practice item.

- [Current certification page](https://aws.amazon.com/certification/certified-cloud-practitioner/)
- [Current HTML exam guide](https://docs.aws.amazon.com/aws-certification/latest/cloud-practitioner-02/)
- [Pinned retrieval URL for the PDF snapshot](https://docs.aws.amazon.com/pdfs/aws-certification/latest/cloud-practitioner-02/cloud-practitioner-02.pdf)
- Retrieved PDF SHA-256: `353bcabb8ea3214dce57946fd8c44c84dc9c241c02216615f6e7db9fa44c3584`

AWS updates exam guides periodically. Recheck the live guide and create a new
curriculum version when its bytes, objectives, weights, or exam policy change;
do not silently replace this snapshot under `clf-c02-v1.3`.

## Exact draft coverage

The inventory maps all **19/19 official task statements**. These objectives have original learning material in both locales:

| Task statement | English lesson | Brazilian Portuguese lesson | Questions (en-US / pt-BR) | Flashcards (en-US / pt-BR) |
| --- | --- | --- | --- | --- |
| `1.1` Define the benefits of the AWS Cloud | [Explain what the AWS Cloud gives a business: six advantages, global reach and resilient design](lessons/cloud-benefits.en-US.json) | [Explique o que a Nuvem AWS oferece a um negócio: seis vantagens, alcance global e projeto resiliente](lessons/cloud-benefits.pt-BR.json) | 61 / 61 | 36 / 36 |
| `1.2` Identify design principles of the AWS Cloud | [Use the AWS Well-Architected Framework: six pillars, design principles and reviews](lessons/well-architected-framework.en-US.json) | [Use o AWS Well-Architected Framework: seis pilares, princípios de design e revisões](lessons/well-architected-framework.pt-BR.json) | 60 / 60 | 35 / 35 |
| `1.3` Understand the benefits of and strategies for migration to the AWS Cloud | [Plan a move to AWS: the Cloud Adoption Framework, the 7 Rs and migration services](lessons/cloud-adoption-migration.en-US.json) | [Planeje a ida para a AWS: o Cloud Adoption Framework, os 7 Rs e os serviços de migração](lessons/cloud-adoption-migration.pt-BR.json) | 61 / 61 | 37 / 37 |
| `1.4` Understand concepts of cloud economics | [Understand cloud economics: fixed and variable costs, TCO, licensing and rightsizing](lessons/cloud-economics.en-US.json) | [Entenda a economia da nuvem: custos fixos e variáveis, TCO, licenciamento e redimensionamento](lessons/cloud-economics.pt-BR.json) | 57 / 57 | 34 / 34 |
| `2.1` Understand the AWS shared responsibility model | [Place security work on the correct side of the AWS boundary](lessons/shared-responsibility.en-US.json) | [Aplique o modelo de responsabilidade compartilhada da AWS no EC2, RDS, Lambda e S3](lessons/shared-responsibility-r2.pt-BR.json) | 58 / 58 | 34 / 34 |
| `2.2` Understand AWS Cloud security, governance, and compliance concepts | [Meet security, governance and compliance needs on AWS: Artifact, detection, encryption and logs](lessons/security-governance-compliance.en-US.json) | [Atenda a necessidades de segurança, governança e conformidade na AWS: Artifact, detecção, criptografia e logs](lessons/security-governance-compliance.pt-BR.json) | 57 / 57 | 35 / 35 |
| `2.3` Identify AWS access management capabilities | [Control who can do what on AWS: the root user, IAM, Identity Center and credentials](lessons/identity-access-management.en-US.json) | [Controle quem pode fazer o quê na AWS: usuário raiz, IAM, Identity Center e credenciais](lessons/identity-access-management.pt-BR.json) | 55 / 55 | 35 / 35 |
| `2.4` Identify components and resources for security | [Layer AWS security components and find trusted security resources](lessons/security-components-resources.en-US.json) | [Combine os componentes de segurança da AWS em camadas e encontre recursos de segurança confiáveis](lessons/security-components-resources.pt-BR.json) | 51 / 51 | 33 / 33 |
| `3.1` Define methods of deploying and operating in the AWS Cloud | [Choose how to deploy and operate in the AWS Cloud](lessons/deploy-operate-methods.en-US.json) | [Escolha como implantar e operar na Nuvem AWS](lessons/deploy-operate-methods.pt-BR.json) | 59 / 59 | 35 / 35 |
| `3.2` Define the AWS global infrastructure | [Use AWS Regions, Availability Zones and edge locations for availability and reach](lessons/global-infrastructure.en-US.json) | [Use Regiões, Zonas de Disponibilidade e pontos de presença da AWS para disponibilidade e alcance](lessons/global-infrastructure.pt-BR.json) | 57 / 57 | 35 / 35 |
| `3.3` Identify AWS compute services | [Match workloads to EC2 instance types, containers and serverless compute](lessons/compute-services.en-US.json) | [Combine cargas de trabalho com tipos de instância EC2, contêineres e computação serverless](lessons/compute-services.pt-BR.json) | 55 / 55 | 35 / 35 |
| `3.4` Identify AWS database services | [Choose managed relational, NoSQL and in-memory databases, and migrate to them](lessons/database-services.en-US.json) | [Escolha bancos gerenciados relacionais, NoSQL e em memória, e migre para eles](lessons/database-services.pt-BR.json) | 55 / 55 | 35 / 35 |
| `3.5` Identify AWS network services | [Build and secure a VPC, route names with Route 53 and connect networks to AWS](lessons/network-services.en-US.json) | [Construa e proteja uma VPC, roteie nomes com o Route 53 e conecte redes à AWS](lessons/network-services.pt-BR.json) | 55 / 55 | 35 / 35 |
| `3.6` Identify AWS storage services | [Match data to S3 classes, block and file storage, gateways and AWS Backup](lessons/storage-services.en-US.json) | [Combine os dados com classes do S3, armazenamento em bloco e de arquivos, gateways e AWS Backup](lessons/storage-services.pt-BR.json) | 55 / 55 | 35 / 35 |
| `3.7` Identify AWS artificial intelligence and machine learning services and analytics services | [Match business tasks to AWS AI/ML and analytics services](lessons/ai-ml-analytics.en-US.json) | [Associe tarefas de negócio aos serviços de IA/ML e de análise de dados da AWS](lessons/ai-ml-analytics.pt-BR.json) | 55 / 55 | 35 / 35 |
| `3.8` Identify services from other in-scope AWS service categories | [Choose integration, business, developer, end-user computing, frontend and IoT services](lessons/other-service-categories.en-US.json) | [Escolha serviços de integração, negócio, desenvolvimento, computação para usuários finais, frontend e IoT](lessons/other-service-categories.pt-BR.json) | 53 / 53 | 35 / 35 |
| `4.1` Compare AWS pricing models | [Compare AWS pricing models for compute, data transfer and storage](lessons/pricing-models.en-US.json) | [Compare os modelos de preço da AWS para computação, transferência de dados e armazenamento](lessons/pricing-models.pt-BR.json) | 55 / 55 | 35 / 35 |
| `4.2` Understand resources for billing, budget, and cost management | [Estimate, track, analyze and allocate AWS costs](lessons/billing-cost-management.en-US.json) | [Estime, acompanhe, analise e aloque os custos da AWS](lessons/billing-cost-management.pt-BR.json) | 55 / 55 | 35 / 35 |
| `4.3` Identify AWS technical resources and AWS Support options | [Find AWS technical resources, support plans, partners and expert help](lessons/technical-resources-support.en-US.json) | [Encontre recursos técnicos, planos de suporte, parceiros e ajuda especializada da AWS](lessons/technical-resources-support.pt-BR.json) | 55 / 55 | 35 / 35 |

The [two-minute original sample blueprints](blueprints/en-US.json) ([pt-BR](blueprints/pt-BR.json)) still use only the original `2.1` practice item.

Therefore the exact status is:

- objectives with an English lesson: **19/19**;
- objectives with a Brazilian Portuguese lesson: **19/19**;
- objectives with a native-language question in each locale: **19/19** (1069 questions and 664 flashcards per locale);
- objectives with practical material: **0/19**;
- independently approved objectives: **0/19**;
- published objectives: **0/19**.

Every objective has draft lessons, questions and flashcards, but none has practical material or
independent approval yet. There is no claim of full theoretical, practical, or exam coverage.

The two-minute blueprints contain only the single original practice item. They
report raw practice credit under the platform's ordinary item policy. They omit
`objective_minimum_bps` deliberately: one raw item is not an AWS exam form, and
its result must not be converted to, presented as, or compared with AWS's 700
scaled passing score. Each blueprint title identifies the practice topic.

## Independent review boundary

Every file in this directory remains a draft. The authoring package contains
no approval flag, reviewer identity, or publication instruction. A reviewer
who did not author the edition must verify the exact imported revision, answer
key, Portuguese terminology, AWS references, and license/originality, then
record approval through the repository's separate lesson and practice review
paths. Program listing remains a separate catalog decision. Until those gates
are completed, the package's published coverage stays 0/19.

The lesson explains how responsibility changes with the selected service. AWS
secures the underlying cloud infrastructure. Customers configure and protect
what they run or store. The original question uses a synthetic EC2 scenario.

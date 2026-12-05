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
| `2.1` Understand the AWS shared responsibility model | [Place security work on the correct side of the AWS boundary](lessons/shared-responsibility.en-US.json) | [Coloque cada tarefa de segurança no lado correto da divisão com a AWS](lessons/shared-responsibility.pt-BR.json) | 1 / 1 | 0 / 0 |

The [two-minute original sample blueprints](blueprints/en-US.json) ([pt-BR](blueprints/pt-BR.json)) still use only the original `2.1` practice item.

Therefore the exact status is:

- objectives with an English lesson: **5/19**;
- objectives with a Brazilian Portuguese lesson: **5/19**;
- objectives with a native-language question in each locale: **5/19** (240 questions and 142 flashcards per locale);
- objectives with practical material: **0/19**;
- independently approved objectives: **0/19**;
- published objectives: **0/19**.

The other 14 objective mappings are inventory only. There is no claim of full
theoretical, practical, or exam coverage.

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

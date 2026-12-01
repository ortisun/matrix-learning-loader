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

The inventory maps all **19/19 official task statements**. Only objective
`2.1`, “Understand the AWS shared responsibility model,” has learning material:

| Material | English | Brazilian Portuguese |
| --- | --- | --- |
| Original lesson draft | [Shared responsibility](lessons/shared-responsibility.en-US.json) | [Responsabilidade compartilhada](lessons/shared-responsibility.pt-BR.json) |
| Original native-language practice draft | [Responsibility boundary](questions/responsibility-boundary.en-US.json) | [Limite de responsabilidade](questions/responsibility-boundary.pt-BR.json) |
| Two-minute original sample blueprint | [English rehearsal](blueprints/en-US.json) | [Ensaio em português](blueprints/pt-BR.json) |

Therefore the exact status is:

- objectives with an English lesson: **1/19**;
- objectives with a Brazilian Portuguese lesson: **1/19**;
- objectives with a native-language question in each locale: **1/19**;
- objectives with practical material: **0/19**;
- independently approved objectives: **0/19**;
- published objectives: **0/19**.

The other 18 objective mappings are inventory only. There is no claim of full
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

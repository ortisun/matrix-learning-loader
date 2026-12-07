# AWS Certified Security - Specialty (SCS-C03) draft

This native Matrix package is an original, defensive study path for the current
SCS-C03 guide snapshot verified on **2026-12-06**. It maps all 16 official task
statements, preserving the six official domain weights: 16%, 14%, 18%, 20%,
18%, and 14%.

Each objective has one lesson and one keyed scenario question in both `en-US`
and `pt-BR`. Every lesson includes foundations, a worked defensive case, an
independent change of conditions, and observable mastery criteria. The two
blueprints are explicitly **Matrix-authored training selections** with one item
per task statement. They are not AWS exam forms and their raw result must not
be interpreted as AWS's scaled score.

## Verified status and source

- Guide: SCS-C03 version 1.0, published 2026-03-26.
- Snapshot: [official PDF](https://docs.aws.amazon.com/pdfs/aws-certification/latest/security-specialty-03/security-specialty-03.pdf), retrieved 2026-12-06, SHA-256 `431e386bf24792d85d9ac888a56f5336659ed0e6623bbce284ae4cd5efff6a87`.
- Live guide: [AWS Certification documentation](https://docs.aws.amazon.com/aws-certification/latest/security-specialty-03.html).
- Exam availability: on 2026-12-06 the certification page lists Brazilian Portuguese, but states that this language retires after **2026-12-31**. Candidates must recheck availability before scheduling.

The guide describes 50 scored and 15 unscored questions, 170 minutes, a
100–1,000 scaled score, a 750 passing score, and compensatory scoring. The AWS
exam can include multiple-choice, multiple-response, ordering, and matching
items. Matrix's current native question contract is single-choice, so the local
practice does not reproduce every interaction type.

## Exact draft coverage

| Domain | Weight | Objectives | Lessons en/pt | Questions en/pt |
| --- | ---: | ---: | ---: | ---: |
| Detection | 16% | 3 | 3 / 3 | 3 / 3 |
| Incident Response | 14% | 2 | 2 / 2 | 2 / 2 |
| Infrastructure Security | 18% | 3 | 3 / 3 | 3 / 3 |
| Identity and Access Management | 20% | 2 | 2 / 2 | 2 / 2 |
| Data Protection | 18% | 3 | 3 / 3 | 3 / 3 |
| Security Foundations and Governance | 14% | 3 | 3 / 3 | 3 / 3 |
| **Total** | **100%** | **16** | **16 / 16** | **16 / 16** |

Coverage means that the task statement and its listed skills are taught and
exercised; it does not mean publication, independent approval, or guaranteed
exam readiness. There are no executable AWS labs, flashcard decks, AWS account
provisioning recipes, or claims that every in-scope service behavior is
exhaustively covered. All 16 objectives include a human-reviewed defensive
exercise, but **0/16** have an automated lab grader. All files remain drafts:
independent approval and catalog publication are separate workflows.

## Safety and originality

Cases use synthetic organizations, identifiers, findings, policies, and logs.
They teach prevention, detection, containment, recovery, governance, and
verification. They do not teach exploitation or evasion. No AWS exam question,
answer, or braindump is reproduced.

The supplementary Portuguese assessment has four original AWS cases covering detection, incident recovery, federated access and encryption in transit. Students can answer each case in Matrix. [AWS cases](blueprints/casos-aws-pt-BR.json) · [Roteiro de segurança](../../../../docs/study/aws-security-specialty.md)

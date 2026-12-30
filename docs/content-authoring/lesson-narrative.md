# Lesson narrative: what it is, real life, then the exam

> Superseded for new lessons and rewrites by [lesson-discovery.md](lesson-discovery.md). This page still governs lessons that have not been rewritten.

Every lesson in every program follows one teaching arc. The owner set it on 2026-12-12 after reading lessons that read like reference manuals:

1. **What it is.** Start with what the subject is, in words a first-time learner can follow, and the problem it exists to solve.
2. **Real life.** Go deeper through examples from real work: situations a professional actually meets, told as short stories with people, stakes, mistakes and consequences. Each story reveals the next layer of the mechanism.
3. **The exam and the fundamentals.** Close with what the certification or public exam asks about the subject, the traps its questions set, and the fundamentals the learner must master to answer any variation.

This page is the contract for that arc; the [lesson-storytelling skill](../../.claude/skills/lesson-storytelling/SKILL.md) is the guide to writing it well. It applies to the Kubernetes packages as well; the [Kubernetes authoring guide](kubernetes-certifications.md) still governs their files, volumes, figures, questions, decks and labs. The [lesson markup](lesson-markup.md) is unchanged.

## Sections, in order

The body opens with a lead and an objectives box, then uses these `##` sections in this order. The headings in **bold** are fixed text, so readers recognise the arc in every lesson and tests can check it; other headings are free.

| # | en-US heading | pt-BR heading | Purpose |
|---|---|---|---|
| 0 | — | — | **Lead**: one or two sentences saying what the subject is and what the learner will be able to do. Then `> [!OBJECTIVES]` with 3–5 observable outcomes. |
| 1 | **What _the subject_ is** (for example `What a Deployment rollout is`) | **O que é _o assunto_** (or **O que são …**) | Plain definition, the problem it solves, an analogy that holds up under questioning, a vocabulary table (`Term \| What it means`), and a figure. No jargon before it is defined. |
| 2 | How it works, or a more specific title | Como funciona, or a more specific title | The core mechanism, step by step: flow, figure, simulation, annotated examples. One or more sections. |
| 3 | **In real life** | **Na vida real** | Two to four stories from real work (see *Writing the stories*). Each one has a `###` title and teaches something the previous section did not. Troubleshooting, production practice and career advice live inside the stories. |
| 4 | Hands-on, optional | Mão na massa, optional | Commands with expected output on a disposable environment, or a worked calculation, for subjects where the learner can do the thing. |
| 5 | **What the exam asks** | **O que cai na prova** | See *The exam section*. |
| 6 | **Check your understanding** | **Teste seu entendimento** | 3–5 open questions that need reasoning, not recall. Answers belong in the flashcards. |
| 7 | **Summary** | **Resumo** | Five to eight lines that walk the arc again: what it is, the mechanism, the lesson of each story, the rule to remember for the exam. |

Extra `##` sections may sit between 2 and 3 (more mechanism) or between 3 and 5 (comparisons, related tools). Nothing comes before section 1.

## Writing section 1: what it is

- Define the subject in the first two sentences of the section. "A rolling update is …", "Uma debênture é …".
- Say what problem existed before it and what goes wrong without it.
- Give one analogy from daily life and say where it stops being true. An analogy with no limit stated misleads.
- Define every term the rest of the lesson uses, once, in a table.
- Draw it: a figure that shows the parts and how they relate.

## Writing the stories

Stories carry the depth. A good one is short (four to ten paragraphs, with code or numbers where the subject has them), concrete and honest.

- **Characters and stakes.** A person in a role (an on-call engineer, an analyst at a brokerage, a public auditor), a moment ("Friday, 6 p.m., the Black Friday campaign goes live in two hours"), and something at stake: money, users, a deadline, a sanction.
- **The situation unfolds in the order a professional would meet it**: what they see first, what they check, the wrong first guess, the evidence that changes their mind, the fix, and what they changed so it does not happen again.
- **Each story teaches one idea** that the mechanism section only stated. Name it at the end in one bold sentence: "**Readiness, not Running, decides when a Pod receives traffic.**"
- **Show the evidence**: the command and its output, the balance sheet line, the clause of the regulation, the number in the statement. The learner should be able to reproduce the reasoning.
- **Fictional people and companies by default.** Use invented names ("Ana, SRE at a ticketing startup", "Corretora Horizonte"). Never attribute an invented incident to a real company or person.
- **Real public cases are welcome** when they are well documented: cite the post-mortem, report, ruling or regulator's decision with a link, and keep to what the source says (for example the 2017 S3 outage report, the 2012 Knight Capital SEC order, a CVM sanction). Do not embellish them.
- **Brazilian context for pt-BR finance, accounting and public-exam programs**: real institutions (CVM, B3, Banco Central, Receita Federal, TCU) as the setting, with the rules as the sources state them.
- Write the pt-BR and en-US editions as the same stories; adapt currency and idiom, not the facts.

Avoid the tells of lazy storytelling: no "imagine that…" openings in every story, no hero who is right from the start, no moral that the story did not earn, no rhetorical questions as headings.

## The exam section

`## What the exam asks` / `## O que cai na prova` gives the learner what the assessment actually tests about this subject. Ground it in the program's curriculum (the pinned coverage document) and the question bank; never in leaked or remembered exam items.

1. **What the curriculum asks**: quote the competency as the curriculum states it and say in one paragraph what a candidate must be able to do.
2. **How it is asked**: the formats in which the subject appears (a hands-on task with a time budget, a calculation, a "which statement is correct" item, a legal-text interpretation) with an original example of each.
3. **Traps**: a table `Trap | Why it catches people | How to avoid it` / `Pegadinha | Por que engana | Como evitar` with the recurring confusions.
4. **Numbers and rules to memorise**: defaults, limits, deadlines, formulas, articles of law, in a table.
5. `### Fundamentals you must master` / `### Fundamentos que você precisa dominar`: the underlying concepts any variation of the question relies on, each in one or two sentences, with a link to the lesson that teaches it when another lesson owns it.
6. Time-savers where the exam is practical: the commands, shortcuts or calculation order that save minutes.

Use `> [!EXAM]` callouts for the single most important exam rule of a section anywhere in the lesson.

## Voice and craft

- Second person, active voice, short paragraphs. One idea per paragraph.
- Explain why before how. Build from what the learner already knows.
- Prefer concrete numbers to adjectives: "four replicas, one extra at a time", not "a few replicas, gradually".
- Keep every technical fact, command and field exactly as precise as the previous revision; the rewrite changes the teaching, not the accuracy. When the previous revision held a correct detail that no longer fits the arc, keep it in the exam section or a `> [!DEEP-DIVE]` callout rather than dropping it.
- Original prose only. Quote at most one short sentence of a source when exact wording matters, and cite it.
- No word limit; no padding either. Every paragraph must teach.

## Revisions, locales and files

- A rewrite is a new revision: copy the latest edition to `<lesson>-r<n>.<locale>.json` with `revision: n` (the next number) and leave the earlier file in place. The learner sees the newest approved revision.
- Each rewritten lesson ships in **both** `en-US` and `pt-BR` at the same revision, with the same objective, the same figures (a translated figure is `<name>-pt-br.svg`) and the same YAML/JSON examples apart from comments. This includes lessons that existed in only one language before.
- Keep `title`, `objective` and `lesson` unless the title was a question or misleading; keep `sources` and add the sources of any public case a story cites (at most 12).
- `catalog-check --lesson <file>` must accept every new file, and `cargo test -p learning-domain narrative` must pass. A package lists its rewritten lessons in `narrative.json` (`{"lessons": [...]}`, or `{"all": true}` once every lesson is rewritten); the test checks the arc and the locale pairing of each listed lesson.

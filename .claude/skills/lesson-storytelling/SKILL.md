---
name: lesson-storytelling
description: Write or rewrite a Matrix Learning Loader lesson in the owner's teaching arc — what the subject is, real-life stories that carry the depth, then what the exam asks and the fundamentals — in pt-BR and en-US. Use for any new lesson, lesson revision or lesson rewrite in any program (Kubernetes, AWS, CNPI, concursos, CNCF), and when briefing agents that write lessons. Triggers on "escreva a aula", "reescreva a aula", "storytelling", "didática", "write a lesson", "rewrite lessons".
---

# Teach in three movements: what it is, real life, the exam

The owner set this form on 2026-12-12: *começa com o que é o assunto, depois se aprofunda com exemplos da vida real, e traz o que cai na prova e os fundamentos.* Every lesson in every program follows it. The contract with the exact headings is [docs/content-authoring/lesson-narrative.md](../../../docs/content-authoring/lesson-narrative.md); the model lesson is CKA `rolling-updates-and-rollbacks` revision 3 (`content/programs/cncf/cka/lessons/rolling-updates-and-rollbacks-r3.pt-BR.json` and `.en-US.json`). Read both before writing. This skill is how to write well inside that contract. For figures, foundations research and practice items, the [content-authoring skill](../content-authoring/SKILL.md) still applies.

## The shape

```text
Lead: what it is + what you will be able to do (1–2 sentences)
> [!OBJECTIVES] 3–5 observable outcomes
## O que é <assunto> / What <subject> is   ← definition, problem, analogy + its limit, vocabulary table, figure
## Como funciona / How it works (or specific titles)   ← the mechanism, step by step
## Na vida real / In real life   ← 2–4 ### stories, each ends with one bold lesson
## Mão na massa / Hands-on (optional)
## O que cai na prova / What the exam asks   ← curriculum, formats, traps, numbers, ### Fundamentos…, time-savers
## Teste seu entendimento / Check your understanding
## Resumo / Summary   ← walks the arc again; nothing after it
```

The bold headings are fixed text: `authoring::narrative` checks them for every lesson listed in the package's `narrative.json`.

## Movement 1 — what it is

Write it for someone who has never met the subject.

1. **Define in the first two sentences.** "Um rollout é…", "Uma debênture é…". Then say what the definition covers that the learner might not expect.
2. **The problem before it existed.** What people did without it and what went wrong. This is what makes the definition matter.
3. **One analogy, with its limit.** Take it from daily life (a restaurant shift change, a building's fire doors, a bank's vault) and end with "a analogia vale até…": the exact point where it misleads. That limit is often the most important idea of the lesson.
4. **Vocabulary table** `Termo | O que significa` with every term the rest of the lesson uses.
5. **A figure** of the parts and their relations. Put the figure where the prose describes the same thing.

## Movement 2 — real life

The mechanism section states the rules; the stories make the learner *need* them. Write two to four, each teaching one thing the previous sections only stated.

**Build each story from these beats** (see the [annotated story](references/story-anatomy.md)):

| Beat | What it does | Example (from the pilot) |
|---|---|---|
| Person, role, moment, stakes | Gives a reason to care | "Sexta-feira, 18h. Ana é SRE… a pré-venda abre às 20h." |
| The action | What they did, exactly | The `kubectl set image` command they ran |
| What they see first | The symptom, as the tool shows it | The `kubectl get pods` output |
| The wrong first reading | The misconception the learner shares | "derrubei o checkout" |
| The evidence | Numbers, output, a clause, a ledger line that reframes it | 4 − 1 = 3 available Pods: the floor held |
| The fix, and why that one | The decision, with its alternative rejected | `--to-revision` instead of two `undo` |
| The aftershock | What the fix did not cover | Monday's `kubectl apply` from Git reverts it |
| The lesson | One bold sentence the story earned | "**A estratégia padrão protegeu o serviço, mas o rollback e a fonte da verdade são responsabilidade sua.**" |

Rules that keep stories honest:

- **Fictional people and organisations by default**, with varied names, genders, roles and sectors across lessons (ticketing startup, digital bank, city hall, brokerage, hospital, factory). Do not reuse the pilot's Ana, Bruno, Carla, Diego and Elisa.
- **Never attribute an invented incident to a real company or person.** Real public cases (an outage post-mortem, a CVM sanction, an SEC order, a court ruling) are welcome when documented: link the source, add it to `sources`, and tell only what it says.
- **The evidence must be reproducible.** The learner can rerun the command, redo the calculation, reread the article. Show the numbers.
- **Troubleshooting, production practice and career advice live inside the stories**, as the decisions people make, not as separate lists.
- **pt-BR finance, accounting and public-exam programs use Brazilian settings and institutions** (CVM, B3, Banco Central, Receita Federal, TCU), with rules exactly as the cited sources state them.

## Movement 3 — what the exam asks

Ground this section in the program's `coverage.json` (competency text, exam format, duration, passing score, board) and in its question bank, never in remembered or leaked items.

1. **O que o currículo pede** — quote the competency and say what a candidate must be able to *do*.
2. **Como o assunto aparece** — each format the subject takes (a timed hands-on task, a calculation, "assinale a correta", an interpretation of a legal text), each with an original example.
3. **Pegadinhas** — table `Pegadinha | Por que engana | Como evitar`. Take traps from the stories' wrong first readings and from the misconceptions the question bank's distractors use.
4. **Números e regras para memorizar** — defaults, limits, rates, deadlines, formulas, articles, in a table.
5. **`### Fundamentos que você precisa dominar`** — the concepts any variation of the question rests on, one or two sentences each; link the lesson that owns a fundamental taught elsewhere.
6. **Para ganhar minutos** — commands, shortcuts or calculation order, when the exam is timed or practical.

## Voice

- Second person, active voice, short paragraphs, one idea each. Concrete numbers instead of adjectives.
- Why before how. Every rule appears first as a consequence someone met.
- Keep every correct fact of the previous revision; rewrite the teaching, not the precision. Never invent numbers, defaults, laws, rates, deadlines or exam statistics.
- No padding, no "imagine que…" opening every story, no hero who is right from the start, no rhetorical-question headings, no moral the story did not earn. Run the humanizer checks mentally: no "não é só X, é Y" formulas, no triads for rhythm.
- pt-BR is natural Brazilian Portuguese, not a literal translation; terms professionals say in English (Pod, rollout, bucket, hedge) stay in English; accents correct. Both locales tell the same stories with the same facts.

## Workflow for a rewrite

1. Read the newest revision in every locale, the program's `coverage.json`, a sample of the objective's questions, and the pilot.
2. Write the pt-BR and en-US bodies as Markdown outside the repo.
3. Create the files as the next revision, shared by both locales, and register the lesson in `narrative.json`. The session scratchpad may hold a `new_revision.py` helper; otherwise copy the newest edition to `<lesson>-r<n>.<locale>.json` with `revision: n` and add the id to `narrative.json` by hand.
4. Figures: the pt-BR edition uses a translated `<name>-pt-br.svg` when the figure has English text. Render it (`rsvg-convert -b white -w 960`) and look at it: shorten labels that overflow. Light theme only.
5. YAML/JSON examples identical in both locales apart from comments.
6. Validate:

   ```sh
   cargo test --locked -p learning-domain --lib authoring
   cargo test --locked -p learning-web --features ssr --lib package_lesson
   ```

7. Read the pt-BR edition top to bottom as a first-time learner: after the first section, could you explain the subject to a friend? After each story, can you state its lesson without rereading? Could you answer an exam question on the subject from the exam section alone?

## Briefing agents

When the rewrite is delegated, give each agent this skill's path, the contract, the pilot, its batch of lessons with their newest files, a scratch directory, and the validation commands. Agents commit without a Co-Authored-By trailer, do not push, and report the lessons rewritten, the figures translated and any fact they dropped or could not verify. Review a sample of each batch against the beats table before merging.

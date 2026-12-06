---
name: content-authoring
description: Specify, create, or deepen Matrix Learning Loader content in any discipline. Use for topic briefs, programs, lessons, questions, flashcards, figures, labs and exam material. Trace professional tasks to the foundations learners need, teach those foundations in context, and design practice that shows whether learners can use them.
---

# Author for professional mastery

Start with something the learner should be able to do at work. Depending on the field, success might be restoring a service, explaining a decision to a client or revising an ambiguous report. Use that performance to choose the foundations, depth and practice. The requested deliverable determines the scope, from one card to a whole program.

Use the [lesson markup guide](../../../docs/content-authoring/lesson-markup.md) for rendering and the [import guide](../../../docs/content-authoring/import.md) for identities, editions and review. The [Kubernetes certifications guide](../../../docs/content-authoring/kubernetes-certifications.md) defines the package requirements for CKA, CKAD and CKS. Use the applicable program's item format, language rules and practical environment. The CKA objective `workloads-1` is a reference for lesson depth.

## 1. Specify the topic and discover its foundations

When asked for a theme, syllabus or specification, **show the learning design in the deliverable**. When asked for finished material, use the same design to write it. Keep working notes out of the lesson JSON. A short request can fit the decisions into a few lines.

| Part of the topic brief | What to establish |
|---|---|
| Audience and performance | State what the audience can already do, which role faces the problem, the situation and the observable result. Make an assumption explicit when the learner's entry level is unknown. |
| Foundations and related subjects | For each important decision, work backwards. What would a novice have to explain, notice or distinguish to make it? Research that underlying idea in its own field as well as in the target topic. Record **foundation → why it changes this decision → where it is taught or revisited**. |
| Teaching sequence | Identify the entry check, the first example that uses each essential foundation and the point where the learner tries it independently. Identify the existing lesson or the specific gap to fill. |
| Practice and evidence | Name a representative work product or action, a change of circumstances, and what sound reasoning or an acceptable result looks like. Include feedback for a plausible wrong choice. |
| Sources | Pin the curriculum or edital when applicable. Identify authoritative sources for both the topic and its underlying principles. Distinguish what the curriculum formally requires from useful professional extensions. |

Look across disciplinary boundaries. Investigate mechanisms, rules, context, trade-offs, common mistakes and conditions that change the answer. For technical topics check data flow, components, fields, defaults, failure modes and operational limits against specifications, official guides, code or release notes. Where a choice depends on security, performance, reliability, cost or historical context, compare the alternatives under those conditions. For other fields consult the corresponding primary texts and evidence. Record the source and version for claims that depend on them.

**Decide how far to go.** Trace a missing idea back until it rests on knowledge this audience can demonstrate. An essential foundation explains a decision in the target task. A related subject merits a comparison or extension when it changes a diagnosis, choice, interpretation or consequence. If removing it changes none of these, leave it out of this unit. Repeat for the other decisions so depth in one branch does not hide a gap in another.

## 2. Put the foundations into the material

Search `content/programs/` for the concept, synonyms and the outcome it supports. Read the actual lesson and compare its level, language, program and revision. A keyword match or file in Git is insufficient evidence that a learner can use it.

- **Teach inline** when a short explanation and concrete example let the learner proceed. Introduce the principle immediately before the step that depends on it and show how it changes the result.
- **Reuse** a suitable foundation by naming the relevant section, briefly recalling its key idea and putting it to work in a new case. Use a verified learner-accessible link when available. If the source belongs to another program or is unavailable in this language, give the necessary bridge locally.
- **Sequence a foundation lesson** when understanding requires a worked example and practice of its own, or several topics depend on it. Give it an owning objective and a place before its first use. In a narrow assignment, identify that curriculum gap and provide the minimum usable bridge in the requested item. Formal planner prerequisites have a separate [reviewed curriculum contract](../../../docs/architecture/curriculum-prerequisites.md).
- **Adapt to prior knowledge.** Ask for a prediction or decision that reveals whether the learner already has the foundation. Give a learner who misses it an explanation and a chance to retry. A learner who can justify the answer can proceed to the application. A successful entry check establishes readiness for that task.

See [two worked topic briefs](references/foundations-in-practice.md) for the selection and depth decisions across disciplines.

## 3. Write lessons with learning techniques

Choose techniques that help the learner perform the task. In review, point to the example, practice and feedback that support the outcome.

| Technique | How it appears in a lesson |
|---|---|
| Advance organizer | Use the lead and `> [!OBJECTIVES]` to introduce the task. Where relationships matter, show the whole before examining the parts. |
| Elaboration | Explain *why* before *how*; ask "why does it work this way?" and answer it. |
| Dual coding | Every central mechanism has a diagram next to the prose that explains the same thing. |
| Concrete examples | A realistic scenario for every abstract rule, with real names, values and output. |
| Worked example, then fading | A fully explained walkthrough, then a similar task with steps left for the learner. |
| Prediction (generation) | "Before running this, what do you expect?" followed by the real output and the explanation. |
| Analogies with limits | An analogy that holds up, followed by where it breaks. |
| Misconception confrontation | State the common wrong belief, show the evidence against it, give the correct model. |
| Contrast and comparison | Tables that set similar concepts side by side (when to use each, what differs). |
| Chunking | Short sections of one idea each; `###` subsections inside long topics. |
| Retrieval practice | `## Check your understanding` with open questions; practice questions right after the lesson. |
| Spaced repetition | Select facts, distinctions and causal links the learner must recall to perform the task. Use atomic cards so FSRS can revisit them after a delay. |
| Interleaving | Questions and labs that mix the objective with earlier ones, as real problems do. |
| Transfer | A workplace case changes a condition that matters. The learner explains what carries over, what changes and how to verify the result. |
| Metacognition | A closing recap of the mental model and a list of signs that the learner has (or has not) understood. |
| Feynman check | Write each foundation so that a learner could teach it from the lesson alone. |

For a core lesson, introduce the professional problem and observable objectives, teach the underlying principle, then demonstrate the decision in a worked case. Give the learner a similar case with fewer cues. Change a meaningful condition in the independent task and ask which reasoning still holds. Show what a colleague would accept as evidence and why a tempting alternative fails. Follow the full section sequence in the certification guide for its programs. These choices draw on the [IES practice guide on instruction and study](https://ies.ed.gov/ncee/wwc/PracticeGuide/1).

## 4. Draw the subject

Diagrams are part of the explanation, not decoration. Choose the drawing by what the learner must understand:

| To show | Draw |
|---|---|
| Components and how they connect | Architecture diagram (boxes, boundaries, trust zones, data stores) |
| An ordered process or a request path | Flowchart, or a ` ```flow ` block for 2–8 steps |
| A decision ("which option when?") | Decision tree |
| Interaction over time between parties | Sequence diagram |
| Lifecycle and transitions | State machine |
| Layers (network stack, storage, security) | Layered stack diagram |
| Change over time or versions | Timeline |
| Quantities, proportions, trends | ` ```chart ` block |
| Behaviour the learner should explore | ` ```simulation ` block when an engine exists |
| Options side by side | Table |

Each core lesson has at least an architecture or mechanism figure and a flow or decision figure; complex objectives have more. Figures are SVG files in `assets/`, following the figure rules in the guides:

- Light theme only: transparent background, main text in `currentColor` (black through `<img>`), the palette `#2f6fde`, `#0f8a6a`, `#c2410c`, `#6b7280`. Never a dark canvas, never white or very light text.
- `viewBox` 640–960 units wide, readable at 360 px, text at least 13 units in `system-ui, sans-serif`, `<title>` and `<desc>` that describe the content.
- A caption that says what to notice, and alt text that conveys the same information.
- Open the lesson on the learner page and check every figure there before submitting.

## 5. Practice that builds skill

Plan the objective's complete practice set to the existing volume targets (at least 60 questions and 60 flashcards per objective). Keep single-item requests scoped to the requested items. Preserve the program's question format, balanced answer lengths where applicable, feedback for each option and referenced answers. Carry a realistic case across the explanation, practice and professional handoff so the learner sees the consequences of each decision. Revisit the principle after an interval in a different case, with fewer cues. Give feedback on the reasoning and a chance to try again.

| Artifact | How it contributes to the same performance |
|---|---|
| Question or exam item | Pose a decision that turns on the principle. Build a plausible distractor from a real misconception and explain the decisive clue in the feedback. |
| Flashcard | Retrieve one durable distinction, prediction or cause. Give a checkable answer. The deck can revisit it later in a different context. |
| Figure | Make a relationship visible. Make the caption tell the learner what to trace or compare and how that helps answer the lesson's question. |
| Lab or applied exercise | Give a realistic constraint and a verifiable outcome. Ask the learner to justify a choice or diagnose a changed case. Verify the resulting state, work product or reasoning with criteria appropriate to the field. |

Include a verified lab for each objective where hands-on work makes sense. Keep feedback or worked solutions accessible after the learner's attempt, in the location supported by the format.

For practice based on past examinations, record the administering body, edition, paper or booklet type, question number, and separately marked subitem when applicable. Verify the item against the published paper and its final key or suggested solution. Use the exam edition's assumptions and exclude annulled items. For a guided historical question, link to the original page or archive in the stem and let the learner submit the original answer in Matrix. For an original transfer exercise, explain the decision in the new case and identify the source question in the feedback. Count historical questions, separately graded assertions, transfer exercises and placements across courses explicitly. Map each placement to a concrete curriculum objective. When another exam shares only a prerequisite, teach that concept in the lesson and assess it through a decision the target candidate actually makes. Label original certification practice as such and include the scenario and answer choices in Matrix.

## 6. Both languages

Write pt-BR and en-US versions with the same depth, structure, figures and examples. Translate meaning, not words; keep commands, field names and code identical. Concursos follow the edital's language and the legal terms in force.

## 7. Verify before calling it done

For a specification, review the sources, sequence and evidence of learning. For authored files, also run the checks for the affected artifact.

1. Every fact, command and number traced to a cited source; version-dependent statements flagged.
2. The package tests validate every lesson, deck, question and lab file: `cargo test -p learning-domain` and `cargo test -p learning-web --features ssr` pass. Import into the dev database with `catalog-check` (`--lesson`, `--deck`, …) as the import guide describes.
3. For changed questions run `cargo test -p catalog-check --locked`. Verify Kubernetes task labs with `kind-task-lab verify`. For other applied work, use the supported grader or provide explicit criteria for human review.
4. The lesson renders on the learner page in the light theme: figures legible, code tabs, callouts and flows correct.
5. Trace each essential foundation from the brief to the place the learner encounters it and the decision or practice where it is used. A heading, glossary entry or reading list alone leaves the gap open.
6. Try the transfer task without the walkthrough. Compare the response to the stated success criteria. If copying the original steps still works without understanding the changed condition, revise the task. For a single item, check the part it contributes to the objective's practice set.

Publish changes to merged lessons, questions and decks as new `-r<n>` revisions following the package guide. Original prose only; never copy exam questions, braindumps or documentation paragraphs.

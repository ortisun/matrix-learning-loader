---
name: content-authoring
description: Specify, create, or deepen Matrix Learning Loader content in any discipline. Use for topic briefs, programs, lessons, questions, flashcards, figures, labs and exam material. Build beginner-accessible lessons from a roadmap through foundations, illustrated explanations, practice and a closing synthesis.
---

# Author for professional mastery

Start with something the learner should be able to do at work. Depending on the field, success might be restoring a service, explaining a decision to a client or revising an ambiguous report. Use that performance to choose the foundations, depth and practice. The requested deliverable determines the scope, from one card to a whole program.

Use the [lesson markup guide](../../../docs/content-authoring/lesson-markup.md) for rendering and the [import guide](../../../docs/content-authoring/import.md) for identities, editions and review. The [Kubernetes certifications guide](../../../docs/content-authoring/kubernetes-certifications.md) defines the package requirements for CKA, CKAD and CKS. Use the applicable program's item format, language rules and practical environment. The CKA objective `workloads-1` is a reference for lesson depth.

## 1. Specify the topic and discover its foundations

When asked for a theme, syllabus or specification, **show the learning design in the deliverable**. When asked for finished material, use the same design to write it. Keep working notes out of the lesson JSON. A short request can fit the decisions into a few lines.

| Part of the topic brief | What to establish |
|---|---|
| Audience and performance | Identify who faces the problem and what a successful result looks like. Unless the brief establishes prior knowledge, assume the reader is new to the topic and its foundations. |
| Foundations and related subjects | For each important decision, work backwards. What would a novice have to explain, notice or distinguish to make it? Research that underlying idea in its own field as well as in the target topic. Record **foundation → why it changes this decision → where it is taught or revisited**. |
| Teaching sequence | Outline the four stages below in the order the learner will read them. Identify the first example that uses each foundation, the visual that explains it and where independent practice begins. |
| Practice and evidence | Name a representative work product or action, a change of circumstances, and what sound reasoning or an acceptable result looks like. Include feedback for a plausible wrong choice. |
| Sources | Pin the curriculum or edital when applicable. Identify authoritative sources for both the topic and its underlying principles. Distinguish what the curriculum formally requires from useful professional extensions. |

Look across disciplinary boundaries. Investigate mechanisms, rules, context, trade-offs, common mistakes and conditions that change the answer. For technical topics check data flow, components, fields, defaults, failure modes and operational limits against specifications, official guides, code or release notes. Where a choice depends on security, performance, reliability, cost or historical context, compare the alternatives under those conditions. For other fields consult the corresponding primary texts and evidence. Record the source and version for claims that depend on them.

**Decide how far to go.** Trace a missing idea back until it rests on knowledge this audience can demonstrate. An essential foundation explains a decision in the target task. A related subject merits a comparison or extension when it changes a diagnosis, choice, interpretation or consequence. If removing it changes none of these, leave it out of this unit. Repeat for the other decisions so depth in one branch does not hide a gap in another.

**Turn extensive reading into a course.** For a book-led program, map each exam block to the distinct decisions a learner must practice. Give a decision its own lesson when it needs a separate model, worked example and transfer task. Keep the sequence visible in a course reading guide, including a task that draws on more than one reading. Count distinct lessons separately from translations and revisions.

Identify who recommended each work. Cite the edition and the chapter, section or named topic you can verify against the exam manual, publisher or supplied copy. When the source names a whole book, give an index term instead of an inferred chapter number. Give the reader a question to take into the reading and an original case they can solve afterwards. When regulations or software have changed since publication, use the current primary source for the procedure and explain the book’s contribution.

## 2. Put the foundations into the material

Search `content/programs/` for the concept, synonyms and the outcome it supports. Read the actual lesson and compare its level, language, program and revision. A keyword match or file in Git is insufficient evidence that a learner can use it.

- **Teach inline** when a short explanation and concrete example let the learner proceed. Introduce the principle immediately before the step that depends on it and show how it changes the result.
- **Reuse** a suitable foundation by naming the relevant section, briefly recalling its key idea and putting it to work in a new case. Use a verified learner-accessible link when available. If the source belongs to another program or is unavailable in this language, give the necessary bridge locally.
- **Sequence a foundation lesson** when understanding requires a worked example and practice of its own, or several topics depend on it. Give it an owning objective and a place before its first use. In a narrow assignment, identify that curriculum gap and provide the minimum usable bridge in the requested item. Formal planner prerequisites have a separate [reviewed curriculum contract](../../../docs/architecture/curriculum-prerequisites.md).
- **Adapt to prior knowledge.** Ask for a prediction or decision that reveals whether the learner already has the foundation. Give a learner who misses it an explanation and a chance to retry. A learner who can justify the answer can proceed to the application. A successful entry check establishes readiness for that task.

See [two worked topic briefs](references/foundations-in-practice.md) for the selection and depth decisions across disciplines.

## 3. Write the lesson for someone encountering the subject for the first time

Give every lesson this visible reading order. Use headings in the learner’s language that name the actual subject. A topic brief outlines the same progression. A standalone question or card keeps its own format.

1. **What the subject is and where the lesson goes.** Open with a familiar situation, a plain-language definition and the problem the idea solves. Set observable outcomes in `> [!OBJECTIVES]`. Give the reader a short roadmap in sequence. In pt-BR, “Primeiro vamos acompanhar um pedido. Depois veremos o que acontece quando a entrega falha” tells the reader more than a list of section names.
2. **Foundations before first use.** Work from everyday experience toward the topic. For each essential prerequisite, explain the term, show it in a small example and connect it to the question it will help answer. If that explanation relies on another unfamiliar idea, introduce it first. A link supports deeper study; the reader must be able to follow the main case from this lesson alone.
3. **The subject in detail.** Return to the opening situation. Walk through a whole case from initial conditions to outcome. At each consequential step, identify who does what, why it works and what the learner could observe. Place the diagram at the step it explains. Change one condition and have the learner predict and check the result. For the Kubernetes certifications, use the walkthrough, troubleshooting, production and exam sections from the package guide here.
4. **A final summary that answers the opening problem.** After practice, close with `## Resumo` or `## Summary`. Connect each essential foundation to the mechanism, the decision it supports and a way to check it. Account for every learning objective. Use concrete conclusions a learner can reconstruct from memory. Keep new concepts in the body, where they can be taught.

**Voice and depth.** Address one learner. Start with a concrete action or observation, then give it its technical name. Expand an acronym on first use and explain what its referent does in this case. Keep an exact field, command or formula alongside its plain-language meaning. Replace strings of nouns and unexplained imperatives (“correlacione a telemetria”) with reasoning the reader can follow (“compare o horário dos dois registros para saber se descrevem a mesma tentativa”). Explain what evidence would change the answer. Add detail where a step would otherwise require guessing.

For a model of the language, diagram and recap, read the [worked lesson excerpt in Brazilian Portuguese](references/roteiro-de-aula.md). Select learning techniques according to the task.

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

For independent practice, reduce the cues and explain what a colleague would accept as evidence. Keep the package-specific practical sections inside the four-stage progression. These choices draw on the [IES practice guide on instruction and study](https://ies.ed.gov/ncee/wwc/PracticeGuide/1).

## 4. Draw the subject

Choose the diagram according to the relationship the learner needs to understand.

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

Each core lesson shows both the mechanism and the flow or decision it enables. A labeled process, timeline or chart often explains a nontechnical topic better than system architecture. Before the figure, pose the question it answers. Walk through a specific arrow, value or boundary afterwards. State its meaning in prose so the learner can follow without seeing the image.

**Use the official supporting material.** Inspect the actual manual, standard, report or supplied PDF for the relevant figure. Record its publisher, title, section or figure number, page and edition where applicable, and a verified source link. Explain what to look at. Embed the official figure when its reuse terms permit the intended use and its format meets the [Matrix figure contract](../../../docs/content-authoring/lesson-markup.md#figures). Credit it beside the figure and include the source in the lesson’s `sources`. Identify any permitted translation or adaptation. For a PDF illustration, raster screenshot or figure without clear reuse terms, link to the publisher’s figure or exact page and teach the relationship inline with an original labeled diagram. Describe it as a Matrix illustration. If the source has no suitable figure, use an original diagram grounded in the cited material.

For example, a native `flow` block can show the sequence and a local SVG can show the components. Reference an embedded file on its own line as `![Alt text](asset:name.svg "Caption")`. Keep original SVGs in `assets/` and follow the figure rules:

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

For practice based on past examinations, record the administering body, edition, paper or booklet type, question number, and separately marked subitem when applicable. Verify the item against the published paper and its final key or suggested solution. Use the exam edition's assumptions and exclude annulled items. For a historical question, transcribe the whole item into the stem and options: base text, statements, tables (as Markdown tables), figures (as `asset:` PNG cuts or redrawn SVG) and every alternative, exactly as printed, with a first line naming the board, exam, year and question number. Keep the link to the paper and to the final key in `references`; the learner must never need to open the PDF to read the question ([transcribed questions](../../../docs/architecture/theoretical-assessment.md#questions-transcribed-from-public-exams)). For an original transfer exercise, explain the decision in the new case and identify the source question in the feedback. Count historical questions, separately graded assertions, transfer exercises and placements across courses explicitly. Map each placement to a concrete curriculum objective. When another exam shares only a prerequisite, teach that concept in the lesson and assess it through a decision the target candidate actually makes. Label original certification practice as such and include the scenario and answer choices in Matrix.

## 6. Both languages

For bilingual packages, write pt-BR and en-US editions with the same depth, structure, figures and examples. For a standalone lesson or sample requested in one language, use that language. Translate meaning, not words; keep commands, field names and code identical. Concursos follow the edital's language and the legal terms in force.

## 7. Verify before calling it done

For a specification, review the sources, sequence and evidence of learning. For authored files, also run the checks for the affected artifact.

1. Every fact, command and number traced to a cited source; version-dependent statements flagged.
2. The package tests validate every lesson, deck, question and lab file: `cargo test -p learning-domain` and `cargo test -p learning-web --features ssr` pass. Import into the dev database with `catalog-check` (`--lesson`, `--deck`, …) as the import guide describes.
3. For changed questions run `cargo test -p catalog-check --locked`. Verify Kubernetes task labs with `kind-task-lab verify`. For other applied work, use the supported grader or provide explicit criteria for human review.
4. The lesson renders on the learner page in the light theme: figures legible, code tabs, callouts and flows correct.
5. Read the learner-facing lesson in order as a first-time reader. Can you explain the topic after the lead, follow the roadmap, and use each term before the first decision that depends on it? Cover the figures and repeat the reasoning from the text. Check the official figure credit and destination, and whether the summary answers each objective using only material already taught.
6. Trace each essential foundation from the brief to the place the learner encounters it and the decision or practice where it is used. A heading, glossary entry or reading list alone leaves the gap open.
7. Try the transfer task without the walkthrough. Compare the response to the stated success criteria. If copying the original steps still works without understanding the changed condition, revise the task. For a single item, check the part it contributes to the objective's practice set.

Publish changes to merged lessons, questions and decks as new `-r<n>` revisions following the package guide. Original prose only in lessons, flashcards and original practice; never copy braindumps or documentation paragraphs. Historical questions from public exam papers are the exception: they are transcribed in full, with their source.

---
name: content-authoring
description: Create or extend learning content for Matrix Learning Loader (lessons, foundation lessons, practice questions, flashcards, labs, exam material, figures) for any program — certifications, concursos, cloud, languages. Use whenever someone asks for new content, a new program or track, more questions or cards, a deeper lesson, or to fill a curriculum gap. The bar is specialist mastery, not exam passing: research the subject to its smallest detail and teach it with learning techniques, diagrams, flowcharts and architecture drawings.
---

# Content authoring: teach to mastery

A learner who studies everything we publish on a subject must come out a **specialist** in it: able to design, build, operate, troubleshoot, secure, explain and teach it in a real job. Passing the exam is a side effect, never the target. Every lesson, question, card, figure and lab serves that goal.

The formats are fixed by the guides; this skill says how to reach the depth and how to teach it. Read before writing:

- [Lesson markup and figures](../../../docs/content-authoring/lesson-markup.md): what the renderer accepts (callouts, flows, charts, simulations, code tabs, figures).
- [Kubernetes certifications guide](../../../docs/content-authoring/kubernetes-certifications.md): file layout, identifiers, volumes per objective, question and card rules, labs. Its rules apply to every program, adapted to the subject.
- [Importing content](../../../docs/content-authoring/import.md): curricula, drafts, review and release.
- The reference package, `workloads-1` in `content/programs/cncf/cka`, for tone and depth.

## 1. Research the subject to the smallest detail

Do not write from memory. Before the first line of a lesson, build a **subject map** from primary sources and keep it in the working notes:

1. **Scope.** The official curriculum or edital (pinned version), then everything a professional in the role uses that the curriculum assumes or omits.
2. **Primary sources.** Official documentation, specifications and standards (RFCs, ISO, NIST, OCI, W3C, laws and regulations for concursos), reference source code, release notes and changelogs, design documents and enhancement proposals, vendor-neutral books. Record each URL; check every command, field, default, limit and number against one of them.
3. **Decompose.** For each objective list:
   - concepts and vocabulary, with precise definitions;
   - prerequisites and the computing or domain foundations underneath (networking, operating systems, cryptography, data structures, law, grammar — whatever the subject rests on);
   - how it works internally: components, data flow, state, algorithms, protocols;
   - every subskill, command, API field, option and default value;
   - edge cases, limits, quotas and version differences;
   - failure modes, their symptoms and how to diagnose them;
   - security, performance, cost, reliability and observability concerns;
   - design trade-offs and alternatives, and when each is the better choice;
   - history and evolution where it explains the current design;
   - real-world scenarios, incidents and what a senior professional checks;
   - common misconceptions and the traps exams and interviews use.
4. **Gap check.** Search `content/programs/` for what already exists (`rg -l "<term>" content/programs`). Extend or link to it; never duplicate a foundation that another lesson already owns.

The map is complete when nothing a specialist would be asked about in a job interview, an incident or a design review is missing from it.

## 2. Sequence the learning

Order lessons from prerequisites to expertise: foundations → core mechanism → everyday use → operations and troubleshooting → advanced design and edge cases. Each lesson states what it builds on and links to it. A foundation lives in the objective where it matters most; other lessons link back to it.

## 3. Write lessons with learning techniques

Use the techniques where they fit the material, and name the technique in your own review, not in the text:

| Technique | How it appears in a lesson |
|---|---|
| Advance organizer | The lead and `> [!OBJECTIVES]` say what the learner will be able to do; a figure of the whole system comes before its parts. |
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
| Spaced repetition | Atomic flashcards for every fact, command, field, default and cause-and-effect pair, so FSRS can schedule them. |
| Interleaving | Questions and labs that mix the objective with earlier ones, as real problems do. |
| Transfer | A production scenario and a lab where the learner applies the idea in a new context. |
| Metacognition | A closing recap of the mental model and a list of signs that the learner has (or has not) understood. |
| Feynman check | Write each foundation so that a learner could teach it from the lesson alone. |

Each core lesson keeps the structure in the certification guide (hook, objectives, foundations, mechanism, walkthrough, troubleshooting, in production, exam notes, check your understanding) and adds what the subject needs: internals, design trade-offs, security, performance, history. There is no length limit; a lesson is as long as mastery requires.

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

Follow the volumes and rules of the certification guide (at least 60 questions and 60 flashcards per objective, plausible distractors, key length balanced, feedback that explains every option, 1–3 references each). For mastery, spread questions across recall, understanding, application, analysis of a scenario, troubleshooting and design decisions, and include foundations and production items. Write a lab for every objective where hands-on work makes sense; it must pass its verification before review.

## 6. Both languages

Write pt-BR and en-US versions with the same depth, structure, figures and examples. Translate meaning, not words; keep commands, field names and code identical. Concursos follow the edital's language and the legal terms in force.

## 7. Verify before calling it done

1. Every fact, command and number traced to a cited source; version-dependent statements flagged.
2. The package tests validate every lesson, deck, question and lab file: `cargo test -p learning-domain` and `cargo test -p learning-web --features ssr` pass. Import into the dev database with `catalog-check` (`--lesson`, `--deck`, …) as the import guide describes.
3. Labs pass `kind-task-lab verify`.
4. The lesson renders on the learner page in the light theme: figures legible, code tabs, callouts and flows correct.
5. Mastery check, answered honestly for each objective: could a learner who studied only this material design it, run it in production, diagnose its failures, choose between alternatives and explain it to a colleague? If not, go back to the subject map.

Merged files are immutable: a change goes in a new `-r<n>` revision, as the guide describes. Original prose only; never copy exam questions, braindumps or documentation paragraphs.

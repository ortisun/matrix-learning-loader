---
name: lesson-storytelling
description: Write or rewrite a Matrix Learning Loader lesson in the owner's approved form, discovery in the manner of 3Blue1Brown with real technical depth, in pt-BR and en-US. Use for any new lesson, lesson revision or lesson rewrite in any program (Kubernetes, CNCF, AWS, CNPI, systems programming, concursos), and when briefing agents that write lessons. Triggers on "escreva a aula", "reescreva a aula", "aprofunde a aula", "didática", "write a lesson", "rewrite lessons".
---

# Teach by discovery

The contract is [docs/content-authoring/lesson-discovery.md](../../../docs/content-authoring/lesson-discovery.md) and the markup is [lesson-markup.md](../../../docs/content-authoring/lesson-markup.md). The approved model is CKA `rolling-updates-and-rollbacks` revision 4 (`content/programs/cncf/cka/lessons/`). Read the three completely before writing. For figures, sources and practice items, the [content-authoring skill](../content-authoring/SKILL.md) still applies.

The older arc (objectives box, "O que é", "Na vida real" stories, "O que cai na prova", summary) is superseded. Do not write new lessons in it.

## Work in this order

1. **Find the question.** Write one concrete case whose outcome surprises, and the question it raises. If the lesson needs two questions, it is two lessons. Then write the opening that presents it: the subject in plain words, who takes part in the case and what each one does, and why this example was chosen. A reader who does not know the case yet cannot be surprised by it.
2. **Find the picture.** Choose the one object that carries the idea and that can be redrawn after every step: tables of descriptors, a line of cash flows, a stack of Pods, the samples of a series.
3. **Outline the discovery.** Smallest case, natural attempt, how it fails, smallest repair, name, general rule, limits, a new case. Each step must be something the reader could have proposed.
4. **Go one level below the interface.** Read the primary source, then run or calculate. Collect the evidence (trace, output, derivation) before writing the sentence that relies on it.
5. **Write Portuguese first,** as original prose, then the English edition with the same blocks.
6. **Draw, render and look** at every figure.
7. **Prove it.** Run every command and program and compare the output. Recalculate every number with a script that asserts the printed values.
8. **Reread as the learner.** Cut what sounds like a template, a slogan or a summary of what was just said.

## Before handing it over

- Can the reader predict a case that the lesson did not show?
- Is there a wrong version that a professional would write, run to its wrong result, with the exact step where it fails?
- Does every number come with its derivation, and does one changed premise show which input matters?
- Do the captions alone tell the argument?
- Are all facts, traps, defaults and exam requirements of the previous revision still there?
- Is the lesson id in `discovery` in the package's `narrative.json`, and does `cargo test -p learning-domain narrative` pass?

## Briefing writers

Give each writer one course, the contract, the approved model and at most two lessons per batch. Verify each batch by running its blocks before asking for the next one. Writers do not use Docker, databases or git.

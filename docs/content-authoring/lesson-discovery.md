# Lesson discovery: the case first, the name later

This is the lesson form that replaces the fixed arc of [lesson-narrative.md](lesson-narrative.md). The owner rejected that arc on 2026-12-29 because lessons read as if they were filled into a template. The pilot is the CKA lesson `rolling-updates-and-rollbacks`, revision 4. Lessons listed under `discovery` in a package's `narrative.json` follow this page; the others keep the earlier contract until they are rewritten.

The model is the way 3Blue1Brown builds an explanation: concrete before abstract, and never a definition at the start ([FAQ](https://www.3blue1brown.com/faq/)).

## How a lesson unfolds

1. **Say what the lesson is about, then present the case.** The first paragraph names the subject in plain words and says what the reader will be able to do. The next one introduces the case: who the parts are, what each program or document does, and what happened. It also says why this example was chosen ("two sensors, because that is the smallest number in which one can delay the other"). Only then comes the first command, bill, contract clause or exam item, with a precise question ("why three and two?").
2. **Let the reader try the obvious solution** and watch it fail. The failure is what makes the next idea necessary.
3. **Fix it, then name it.** A term appears after the reader has met the thing it names.
4. **Generalise from the small case**, then return to the opening case and solve it with what was learned.
5. **Keep one case from start to finish.** New sections change the case; they do not start another story.

The owner rejected openings that drop the reader into a scene ("sensor 18 did not send that measurement") on 2026-12-30: "se for pra colocar, explique o case, explique porque vamos começar com esse exemplo". The same rule holds inside the lesson. Each section begins by saying what it is about and why it comes now, and each program is introduced before its code: what it does, what was left out, and what to look at in the output. A reader may open any lesson directly, so a course with a running project recalls it in the opening of every lesson. The first lesson of [System Programming](../../content/programs/matrix/system-programming/lessons/m1-00-start-r2.pt-BR.json) is the model.

Facts, traps, defaults and exam requirements stay complete. They appear where the case needs them, and a table may collect them near the end.

## The 3Blue1Brown moves

The owner's reference is exact: "a didática do canal 3Blue1Brown pra mim é perfeita". These are the moves to copy.

- **One question worth answering.** Once the case is clear, it makes the reader want the answer before the technical terms arrive.
- **One visual object that changes.** Choose the picture that *is* the idea (a table of descriptors, a line of cash flows, a stack of Pods) and draw it again after each step, with the same layout and colors, so that only what changed moves. At least one figure shows three or more frames of the same object.
- **You could have invented this.** Each rule arrives as the reader's own next step: try, see what breaks, repair it with the smallest change. The official name and formula come last, as a label for something already understood.
- **Numbers small enough to hold in the head** first, realistic numbers second.
- **Two views of the same thing.** After the picture, look again as code, as algebra or as a trace, and say which part of one is which part of the other.
- **Pause where the reader can really get it.** Ask right before the step that the previous paragraphs made possible.
- **Say why, and say when intuition fails.** Show the case where the picture misleads and what replaces it.
- **Pay the opening off.** The end answers the first question in one paragraph that would have been unreadable at the start.

## What every lesson has

- A lead that says the subject, followed by the case and the reason for it, with no objectives box.
- Headings that say what the section teaches, so that the outline makes sense before the lesson is read. "In real life", "Fundamentals" and "Summary" name a template; "The byte nobody asked for" is a riddle.
- Four or more `[!PAUSE]` questions that the text so far is enough to answer.
- At least two figures, charts or simulations, and the same colors for the same things in all of them.
- A caption on every code block, output, table, figure, flow and simulation. The caption states what to conclude, not what the block is.
- Commands and outputs that were run. Lines stay within 66 columns so nothing hides behind a scroll bar; break long commands with `\`. They must work in bash and in zsh, the macOS default: zsh keeps an unquoted variable as one word, so use an array (`"${OPTS[@]}"`) or a function for a list of options, never `cmd $OPTS`.
- Setup that shows its errors. An install may write to a log file, but it prints that file when it fails (`helm install … > helm.log 2>&1 || cat helm.log`). Every wait has a limit.
- The same revision in pt-BR and en-US, with the same blocks in the same order.
- Second person, plain verbs, no em dash.

## Depth

The owner found the first editions shallow. A lesson is deep when a reader who finishes it can predict a case the lesson did not show. Check a draft against this list:

- **One level below the interface.** For each behaviour the lesson relies on, say what causes it: the structure the kernel keeps, the identity behind the ratio, the reconcile step behind the field. Then show how the reader can observe it.
- **Every number is derived.** Show the formula, the substitution with units, the intermediate values and the result. Change one premise and calculate again, so the reader sees which input moves the answer.
- **The version that looks right and fails.** Run it, show the wrong output or the wrong total, find the exact step where it goes wrong, and correct it. Do this for the mistake professionals make, not for a straw man.
- **Exact conditions.** Units, defaults, limits, versions, article and section numbers, return values and error names. Where a rule has an exception, state the exception.
- **The alternatives and when each one wins,** with a measured or calculated comparison.
- **What a professional checks afterwards.** The command, the reconciliation or the query that proves the result.
- **Exercises with full solutions.** At least four `[!PAUSE]` questions. The last ones transfer the idea to a new case, and their answers show the work.

One lesson answers one question. When a syllabus topic holds several questions, write several lessons: splitting is how a broad domain gets deep. A lesson of 4,500 to 7,000 words per language usually fits one question with this depth; 3,500 is the floor and padding does not count.

`cargo test -p learning-domain narrative` checks the parts a program can check.

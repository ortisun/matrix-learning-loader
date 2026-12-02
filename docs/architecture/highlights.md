# Lesson highlights

Learners select a passage in a lesson, choose a colour (yellow, green, blue or pink) and can add a note. Highlights appear on the lesson page, in "My highlights" (`/{locale}/highlights`), in a spaced highlight review and in a Markdown export.

## Anchoring

A highlight stores the exact passage plus up to 64 characters before and after it (a text-quote anchor). The browser module `highlight_marks` locates the passage in the rendered text, preferring the occurrence whose context matches best, and wraps it in `<mark>` elements. Offsets are UTF-16 code units, like DOM offsets. Highlights belong to the lesson identity and locale, so they follow the lesson to newer revisions; a passage that no longer exists is listed as not found in this revision.

## Review

A highlight is due when it was never reviewed, or when 1, 2, 4 … 128 days have passed since the last review, doubling with each review. "Turn into flashcard" opens the card form with the note as the question and the passage as the answer.

## Access

Every operation goes through SECURITY DEFINER functions in `workspace` (migration 0094) that authorize the session with `workspace.mistake_authority`. Highlights are private to the learner, and a closed-book exam hides and locks them. Writes require the session-bound key rendered on the page.

## Deployment

Apply migration 0094 and grant the web login `workspace.save_highlight(text,uuid,text,text,text,text,text)`, `workspace.change_highlight(text,uuid,text,text,text)`, `workspace.lesson_highlights(text,uuid)`, `workspace.highlight_library(text,text,text,boolean,integer)` and `workspace.read_highlight(text,uuid)`.

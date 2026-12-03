# Lesson highlights

Learners select a passage in a lesson and mark why it matters. Highlights appear on the lesson page, on "Highlights and notes" (`/{locale}/highlights`), in a resurfacing card and in a Markdown export. The interface follows the "Destaques e anotações" artboard of the design canvas.

## Meaning and style

Every highlight has a category with one colour: key concept, command and syntax, exam trap, or doubt. Its style is a highlight or an underline, and it may carry a note; a note shows as a numbered badge after the passage. The selection toolbar offers the four categories plus Underline, Note (highlight and open the editor), Flashcard (highlight and open the card form) and Copy.

## Anchoring and location

A highlight stores the exact passage plus up to 64 characters before and after it (a text-quote anchor). The browser module `highlight_marks` locates the passage in the rendered text, preferring the occurrence whose context matches best, and wraps it in `<mark>` elements. Offsets are UTF-16 code units, like DOM offsets. Highlights belong to the lesson identity and locale, so they follow the lesson to newer revisions; a passage that no longer exists is listed as not found in this revision.

The section (`##` heading id) and position (percentage through the lesson text) are stored for display ("§02 · 40%") and for lesson-order sorting. They never anchor the highlight.

## Highlights and notes page

Filters combine categories (with counts that ignore the category filter), "only with a personal note", a track, and a text search over passages and notes. The list sorts by most recent, lesson order or meaning, grouped by lesson.

## Resurfacing

A highlight is due when it was never reviewed, or when 1, 2, 4 … 128 days have passed since the last review, doubling with each review. The page shows the highlight that has waited longest at the top with "I still remember" (records a review), "Reread the passage" and "Turn into flashcard". The card form takes the note as the question and the passage as the answer.

## Access

Every operation goes through SECURITY DEFINER functions in `workspace` (migration 0094) that authorize the session with `workspace.mistake_authority`. Highlights are private to the learner, and a closed-book exam hides and locks them. Writes require the session-bound key rendered on the page.

## Deployment

Apply migration 0094 and grant the web login `workspace.save_highlight(text,uuid,text,text,text,text,text,text,text,smallint)`, `workspace.change_highlight(text,uuid,text,text,text,text)`, `workspace.lesson_highlights(text,uuid)`, `workspace.highlight_library(text,text[],uuid,text,boolean,boolean,text,integer)` and `workspace.read_highlight(text,uuid)`.

## Flashcards from highlights

A card made from a highlight is linked to it (`workspace.highlight.card_id`, migration 0098), so the lesson's highlight list and the "Highlights and notes" page show "Flashcard · due now" or the next review date instead of "Turn into flashcard". The card form opened from a highlight carries the highlight id and links it in the same transaction as the card; `workspace.link_highlight_card` accepts only the learner's own highlight and card, and deleting the card clears the link.

"Make flashcards from highlights (N)" in the lesson's notes column makes a card for every highlight of the lesson that has none, with the default 90 % retention. A highlight with a note becomes a question (the note) and answer (the passage). Without a note, `learning_domain::highlight_cards` makes a cloze card: the first technical term (inner capitals, digits, inner punctuation or an all-capital acronym) or else the longest uncommon word of five letters or more is replaced by a blank, and the answer gives the term and the passage. A passage with nothing to hide is skipped, and N counts only highlights that would produce a card.

Deployment: apply migration 0098 and grant the web login `EXECUTE` on `workspace.link_highlight_card(text,uuid,uuid)`.


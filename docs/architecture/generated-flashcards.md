# Flashcards from cited drafts

From a completed Library draft, choose **Create flashcard** on a cited claim. The card editor shows the exact approved lesson excerpt and links to the pinned edition in its original language. The page and editor can be switched between English and Brazilian Portuguese independently of the source.

Rust suggests a fill-in-the-blank prompt from the quotation. The algorithm masks a short extractive span and keeps the surrounding text as the cue. Case and canonical Unicode equivalence are used to check that the proposed answer is absent from the visible cue. The stored draft keeps the exact source spelling. When the quotation offers too little context, the editor starts with the verified excerpt as the answer and leaves the prompt for the learner. The learner can edit both fields and set their desired retention before saving. Citation verification establishes that the quoted text matches the source. Learners review the meaning and suitability of the card before saving it. [Grounded generation](grounded-generation.md) · [Unicode normalization](https://www.unicode.org/reports/tr15/)

The learner confirms the native form to create an ordinary lesson-backed card. It enters the existing FSRS queue with the requested retention and the same review sequence as a manually authored card. The card and subsequent reviews remain the learner's records if the original draft or saved source set is removed. That removal also deletes the generation lineage. [Personal recall](memory.md)

## Ownership and authorization

Retrieval owns the completed draft and its current evidence projection. Memory owns the card and review events. The generated-card lineage binds the approved lesson edition and source digest to the generation job and claim ordinal. It preserves the original claim and quotation for provenance while that job exists. Confirmation derives the source from current approved content and the owned receipt. The browser submits only the edited fields, retention and form identity.

`GET` and `POST` use `/{locale}/library/evidence/{evidence}/generations/{receipt}/cards/{ordinal}`. The ordinal identifies a single claim in the receipt. The page, errors and redirect are private and non-cacheable and carry a no-referrer policy. The form seal binds the session, UI locale, evidence set, generation receipt, ordinal and card UUID. The strict study policy applies to both reading and confirming the draft. PostgreSQL verifies the stored quote against the matching public excerpt, content hash, revision and character offsets.

Confirmation writes the card and lineage atomically. An exact retry for the same card UUID and source preserves its review history. Changed fields or another source under the same UUID conflict. Withdrawn or deleted evidence prevents new confirmation. The source projection is revalidated after relevant locks.

The renderer works without JavaScript. Opening the form makes no provider request. The model-generated claim and verbatim citation already exist in the completed receipt. General generation of new question-and-answer sets and independent pedagogical evaluation remain separate work.

## Deployment

Apply migration 0060. The web role uses its existing verified memory and examination grants plus the two scoped functions below. The generation worker needs no new grant.

```sql
GRANT USAGE ON SCHEMA memory TO learning_web;
GRANT EXECUTE ON FUNCTION memory.generation_card_source(text,uuid,uuid,smallint),
    memory.create_generation_card(text,uuid,uuid,smallint,uuid,text,text,smallint)
    TO learning_web;
```

The PostgreSQL, local-model and Chromium fixtures run in disposable instances. Use the generation harness with a pinned model and the application backup harness to exercise the lifecycle. [Generation verification](grounded-generation.md#deployment-and-verification) · [Application recovery](../../infrastructure/postgres/verify-app.sh)

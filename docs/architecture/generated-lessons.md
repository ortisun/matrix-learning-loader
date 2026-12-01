# Lesson drafts from cited generation

A catalog manager can choose **Create lesson draft** on a cited claim in their own completed Library receipt. The bilingual confirmation screen shows the generated claim and exact verified excerpt separately. The displayed citation proves that the excerpt matches an approved edition. The editor and reviewer assess the meaning, usefulness and factual support of the manuscript.

The cited lesson supplies the program, curriculum version, objective, content language and initial reference list. The manager supplies a fresh lesson identifier and can edit the title and manuscript. An explicit confirmation shares the edited lesson and source snapshot with editorial reviewers. Opening and saving this form reuse the completed generation. They make no additional model request and omit the original private question.

The saved edition appears in Content Studio and the existing review queue. The existing review form approves the exact immutable lesson material and records a rationale and independent reviewer. The reviewed edition becomes available on its lesson route when the program is listed. A later revision retains the same source snapshot in the authoring preview and review screen, and requires its own independent decision. [Content Studio](content-studio.md) · [Grounded generation](grounded-generation.md)

## Authorization and consistency

The private route is `/{locale}/library/evidence/{evidence}/generations/{receipt}/lesson-drafts/{ordinal}`. Study authorization applies for both methods. PostgreSQL verifies the exact session, catalog manager membership and ownership of the cited receipt. The preview seal binds the session, UI locale, evidence set, receipt, claim ordinal, nonce and current canonical source proof. The form submits the nonce, seal, editable manuscript fields and confirmation. Scope and provenance come from the server.

The write creates revision 1 of a fresh lesson and records the normal authoring event and generated origin in a single transaction. An exact retry under the same current source proof returns the edition. Changed input under the same nonce and occupied lesson identities conflict. Source withdrawal or evidence deletion prevents confirmation. The saved editorial draft and its origin remain available under editorial permissions after private Library deletion.

The origin is attached to the lesson identity across revisions. The Studio binds a generated lesson's revision form to its saved parent edition, curriculum, lesson identifier and content language. The origin pins the source edition, quotation, hash, model and receipt without keeping the private question or depending on a live generation row. The original author and the author of the current edition are ineligible to approve it. A database constraint on canonical approvals requires the corresponding browser review audit with an exact material digest and rationale. It can verify the audit written in the same transaction even when the approval statement runs first. Ordinary editorial publication continues through the existing approval path. [PostgreSQL constraint trigger timing](https://www.postgresql.org/docs/17/sql-createtrigger.html)

## Deployment and verification

Apply migration 0062. Give the web role the existing authoring, reviewer, generation and examination permissions and the scoped functions below. Generation workers use their existing permissions.

```sql
GRANT EXECUTE ON FUNCTION content.generated_lesson_source(text,uuid,uuid,smallint),
    content.create_generated_lesson(text,uuid,uuid,smallint,uuid,jsonb,text,text,text),
    content.lesson_generation_provenance(text,uuid,uuid)
    TO learning_web;
```

Run the local generation drill with `VERIFY_GENERATED_LESSON_DRAFTS=1` and its pinned loopback model. The application recovery drill checks the approved manuscript and reviewer-visible source snapshot across WAL restore. [Generation drill](../../infrastructure/retrieval/verify-generation.sh) · [Recovery drill](../../infrastructure/postgres/verify-app.sh)

The intake covers one selected cited claim and one draft lesson. Program-wide research, generation across multiple sources and automatic coverage validation still need dedicated workflows and independently reviewed evaluation data.

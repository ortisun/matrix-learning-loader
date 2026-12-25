# 0034. Private tracks built from notebook sources

Accepted · 2026-12-24

## Why

A learner can study a subject for which the catalog has no curriculum. They need to bring their own documents, return to a question with its supporting text, and review cards without publishing material or affecting a certification score.

## Decision

Workspace owns the learner's title, goal, archive state and links to notebook notes. A track and each source link carry the same membership as the note. PostgreSQL enforces this with composite keys and forced row policies. The web adapter resolves a session inside each transaction. Normal study admission also applies to the new routes during strict exams.

A file becomes a standalone notebook note. Existing notes, including notes on published lessons, can be linked without copying content. The current local passage selector ranks matching text. Its validator reconstructs Unicode character spans. The answer displays the exact text, source link, revision and range. It reports a lack of evidence for a query with no matching passage.

A learner chooses a passage and can edit the card question. The signed form binds the track, note, revision, range and new card ID. The server locks the source for the final check, reconstructs the excerpt and writes the card once. Memory owns the answer snapshot and the existing review schedule. Later changes to a note leave reviewed cards intact. The topic deck remains available after archiving the goal. These cards are excluded from program-specific readiness.

## Alternatives and cost

Creating placeholder catalog programs would require publication, objectives and scoring rules for arbitrary private files. Keeping a second document store would duplicate the notebook's revision and ownership rules. Reusing notes adds two small relational tables, four source columns on cards and a deck projection. Schema changes must keep deck isolation, revision checks and the shared review queue covered by tests.

The local PDF reader requires a patched Poppler installation. It reads from a pipe, with bounded concurrency, elapsed time and output. Run the service with restricted OS privileges and resource limits when accepting untrusted uploads. The binary document is discarded. Supporting OCR, original page layout or external generation would need separate operational and privacy decisions.

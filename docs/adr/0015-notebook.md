# 0015 Gather personal documents in one notebook

## Context

Learners write in several places: one Markdown note per lesson, one Excalidraw and one Draw.io drawing per lesson, and notes linked on the personal knowledge map. The design canvas shows a "Notebook" that lists all of them, adds standalone documents not tied to a lesson, and filters them by kind, text and tag. `workspace.note` already allows a note without a lesson edition (migration 0003), but no page creates or edits one. [Personal knowledge map](../architecture/personal-note-graph.md)

## Decision

The notebook is a read model over the existing documents plus standalone Markdown notes. Standalone notes stay in `workspace.note` with no edition; notes gain an optional title, up to 12 tags (`a-z`, digits and `-`) and an update time (migration 0100). They keep the existing row-level security, revision archive and optimistic conflict check, and appear on the knowledge map like lesson notes.

`/{locale}/notebook` lists the learner's standalone notes, lesson notes and the latest lesson drawings, newest first, filtered by kind, a text search over titles and bodies, and a tag. Standalone notes are created and edited on notebook pages with native forms; lesson notes and drawings open on their lesson pages as before.

Standalone drawings and charts, imports and exports are later steps: drawings would need the editor integration to accept a document without a lesson, which is a separate change to the diagram storage. [ADR 0028](0028-notebook-drawings.md) adds standalone drawings.

## Alternatives

- A new `notebook.document` table for every kind. Rejected for now: it would duplicate notes, revisions and their security, and require migrating lesson notes, for no behaviour the existing table cannot give.
- Copying lesson notes into the notebook. Rejected: two copies would drift.

## Consequences

The notebook list joins notes and drawings at read time, which is fine for one learner's documents. Titles are optional, so the list falls back to the lesson title or the note's first line. The web login needs `INSERT (note_id,title,tags)` and `UPDATE (title,tags)` on `workspace.note`.

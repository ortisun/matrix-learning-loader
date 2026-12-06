# 0028 Standalone drawings in the notebook

## Context

The design canvas's Caderno creates sketches (Excalidraw) and diagrams (Draw.io) from the notebook itself, not only from a lesson. [ADR 0015](0015-notebook.md) listed lesson drawings in the notebook and deferred standalone ones, because `workspace.diagram_revision` keys every revision by its lesson edition: `edition_id` is part of the primary key and references `content.lesson`.

## Decision

A notebook drawing is a `workspace.drawing` row (id, provider, optional title, update time) with its saved documents in `workspace.drawing_revision`, both under the same personal row-level security as lesson drawings (migration 0117). The title follows the note title rule, `learning_domain::notebook::parse_title`.

Lesson and notebook drawings share one save rule in `apps/server/src/diagrams.rs`: the posted document must be the provider's native format, becomes the revision after the one the form was opened at, and returns a conflict when another revision with a different document was saved in between. Only the owner (a lesson edition and provider, or a drawing id) differs.

`/{locale}/notebook/drawings/new/{provider}` opens an empty editor under a fresh id, and the first save creates the drawing with its first revision in one transaction, so the notebook never lists an empty drawing. `/{locale}/notebook/drawings/{id}` opens and saves it, and `/native` downloads the latest document named after its title. A new revision or a new title moves the drawing to the top of the notebook.

## Alternatives

- A nullable `edition_id` in `workspace.diagram_revision`. Rejected: the column is part of the primary key, so it would need a surrogate key and a migration of every saved lesson drawing.
- Storing drawings as notes. Rejected: notes hold Markdown up to 64 KB with tags, while drawings are native documents up to 4 MB checked by provider.

## Consequences

The notebook read model gains a third source. Deleting a drawing is not offered yet; a membership deletion still cascades to drawings and their revisions. The web login needs `SELECT, INSERT, UPDATE(title)` on `workspace.drawing` and `SELECT, INSERT` on `workspace.drawing_revision`.

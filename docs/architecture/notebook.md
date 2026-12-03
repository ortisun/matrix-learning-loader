# Notebook

The notebook (`/{locale}/notebook`, [ADR 0015](../adr/0015-notebook.md)) lists a learner's documents newest first: standalone notes, lesson notes and the latest Excalidraw and Draw.io drawing of each lesson. It filters by kind, by a text search over titles, bodies and lesson titles (the characters `%`, `_` and `\` match literally) and by tag, and shows the 30 most used tags. Lesson notes and drawings open on their lesson pages.

Standalone notes are `workspace.note` rows without a lesson edition. They have an optional title (1 to 160 characters), up to 12 tags (`a-z`, digits and `-`, at most 40 characters, typed with spaces or commas and an optional `#`) and a Markdown body. `learning_domain::notebook::parse_tags` normalizes what the learner typed and `workspace.valid_note_tags` enforces the same rule in PostgreSQL. A note's title in the list falls back to the lesson title or its first line.

Creating a note posts a form with a client id and a session-bound key; a replay of the same form is accepted and a different body under the same id conflicts. Saving checks the revision the form was opened at: another tab's newer revision returns 409 with the learner's text kept in the form, and saving again makes it the next revision. Body edits are archived as note revisions, and every edit moves `updated_at`. Reads and writes run under the learner's row-level security scope, so notes stay private to their author, and standalone notes appear on the [personal knowledge map](personal-note-graph.md) like lesson notes.

Deployment: apply migration 0100 and grant the web login `INSERT (note_id,title,tags)` and `UPDATE (title,tags)` on `workspace.note`, in addition to its existing note grants.

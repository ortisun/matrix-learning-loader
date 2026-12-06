# Personal knowledge map

Open **Knowledge map** from a saved contextual note, or from a lesson note in the [connections graph](notebook.md#connections-graph). Find a note by its approved lesson title. On a focused note, link another saved note as **Related to**, **Explains**, or **Contrasts with**. Follow an outgoing link from its authoring endpoint or follow the backlink from its destination. Either endpoint can remove an incident link. **Open note** opens the contextual editor in the edition's language.

The two views use native forms and links in English and Brazilian Portuguese. The directory and neighborhood each page by a stable UUID cursor. Screen and response data stay private to the active membership. Strict closed-book attempts restrict directory and focused access, creation, and removal. The map stores learner-authored assertions. A link does not change the official curriculum or an assessment result.

The relational link and the Apache AGE projection commit together. Direct graph reads require both projected endpoints and the edge to match the same membership. The read also checks the direction and endpoint UUIDs against the canonical link. It resolves visible titles from approved editions in the same result query. Content withdrawal hides affected results. Note or membership deletion removes the derived access. [Storage and authorization decision](../adr/0006-private-note-graph.md)

## Operations

Apply migrations 0056 and 0057. Grant the learner web login schema usage and execution of `workspace.list_personal_notes(text,text,uuid,uuid,integer)`, `workspace.read_personal_note_graph(text,uuid,uuid,integer)`, `workspace.create_personal_note_link(text,uuid,uuid,text)`, and `workspace.delete_personal_note_link(text,uuid,uuid)`. Keep access to raw graph labels, the personal link table and projection functions with the administering role. [Web verification](../../infrastructure/web/verify.sh)

Run `SELECT * FROM workspace.rebuild_personal_note_graph()` as the database migration owner to rebuild the projection from committed link records. The rebuild serializes with projection writers. The graph fixture tests a missing projected link, continued pagination, a wrong endpoint, scope denial and restoration through rebuild. [SQL fixture](../../tests/sql/personal-note-graph.sql)

The initial map covers saved contextual notes on approved editions. Additional workspace entity types, multi-hop views, export, and production graph sizing remain open.

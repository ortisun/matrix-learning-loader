# 0029 Connections graph of related subjects

## Context

The design system's Caderno has a "Grafo de conexões": the learner's lessons, notes, highlights and questions as one graph, coloured by track, with bridges between tracks, a panel for the selected item and connections the tutor suggests. The personal knowledge map ([ADR 0006](0006-private-note-graph.md)) links lesson notes only, by typed links the learner writes, and shows one note's neighborhood at a time.

## Decision

`learning_domain::connections` owns the graph. Its items are lessons (by program and lesson, in any edition), notes, highlights, missed questions from the error notebook and drawings, with stable ids (`l:{program}/{lesson}`, `n:`, `h:`, `q:` or `d:` and a UUID). Edges come from four sources, and a pair keeps the strongest:

1. a connection the learner made;
2. an item that belongs to a lesson: a lesson note, a highlight, a missed question of the lesson's objective;
3. a mention: a note or highlight whose title or text names another item's title as a whole phrase (four characters or more);
4. related subjects: TF-IDF cosine similarity of titles and texts, with English and Portuguese function words left out and plurals folded. Each lesson keeps its two closest lessons at a score of 0.2 or more.

Similarity also feeds suggestions: the items most similar to the selected one (0.12 or more) that it is not connected to, other tracks first. A bridge is an edge between items of two tracks. On the published CKS, CKA, CKAD and AWS lessons the related edges pair, for example, RBAC with access to the API server, and the strongest bridges pair CKS RBAC with AWS IAM and NetworkPolicy with the VPC lesson.

The layout is a deterministic force-directed simulation scaled into the drawing box, so the server renders the graph as SVG without a script. Every point is a link that selects it; the views (all, neighbors, two levels), kind filters, search and bridge highlight are a GET form.

`workspace.connection_sources(session, locale)` reads, under the session's learner, the lessons of active tracks and the lessons studied or annotated (at their published revision, in the page's language), notes, highlights, the last 60 error notebook entries, drawings, note links and the learner's connections. Lessons of a track that the learner has not touched are not drawn; they only feed suggestions until selected. The learner's connections are rows of `workspace.connection` (migration 0118), one per pair in id order, under personal row-level security.

## Alternatives

- Semantic embeddings (`retrieval.lesson_embedding`) for related subjects. Not chosen for now: they exist only where the embedding worker ran with a model key, and the graph must work locally. Lexical similarity runs anywhere and can be replaced behind the same edge rule.
- Extending the knowledge map's typed links to every kind. Rejected: those links live in an Apache AGE projection designed for note-to-note links; a plain table with item ids covers learner connections between any kinds.

## Consequences

The knowledge map stays at `/{locale}/knowledge-map` for typed links between lesson notes, reached from a lesson note's panel; the Caderno tab opens the connections graph at `/{locale}/notebook/graph`. The graph is computed per request; with a few hundred items the similarity and layout stay in milliseconds, and larger libraries would need a cached layout. The web login needs `SELECT, INSERT, DELETE` on `workspace.connection` and `EXECUTE` on `workspace.connection_sources(text,text)`.

# Evidence maps from cited drafts

From a completed Library draft, a learner can open **Create evidence map** on an individual cited claim. The bilingual preview pairs the claim with the exact verified lesson excerpt and its title and revision. Citation verification checks that the quotation matches the approved edition. The generated claim still requires learner judgment. Changing the interface language preserves the source language and pinned lesson link. [Grounded generation](grounded-generation.md)

The learner confirms the destination editor on the preview. Rust renders an editable map with a claim node, a quotation and a directed citation connector. The Excalidraw document uses native JSON elements and the Draw.io document uses native XML cells. The renderer uses fixed document structure, bounds the text and serializes labels as plain text. Opening or confirming the map makes no model call. [Excalidraw JSON format](https://plus.excalidraw.com/docs/sdk/codebase/json-schema) · [Draw.io XML format](https://www.drawio.com/docs/manual/advanced/diagram-source-edit/)

Each editor has one map slot per tenant, author and approved lesson edition, shared with the manual editor. Creation writes revision 1 only when the slot is empty. If a drawing exists, the learner can open it from the conflict page. Each provider has its own confirmation identity under the preview nonce. An exact retry reopens the saved drawing, including any later edits. The editor appends revisions and downloads the current native document through the existing private routes. [Native editor integration](../../infrastructure/editors/README.md)

## Ownership and authorization

The private GET and POST route is `/{locale}/library/evidence/{evidence}/generations/{receipt}/diagrams/{ordinal}`. The route requires an owned completed receipt and permits only current, approved lesson citations. Strict examination policy applies on both requests. Responses carry private, non-cacheable headers and a no-referrer policy. The form seal binds the authenticated session, interface locale, requested claim, nonce and the exact source projection. Browsers submit the nonce, seal and editor choice. The server builds the native document from the current proof and checks the provider envelope before writing.

Retrieval owns the receipt, evidence and canonical `verified_generation_claim` resolver. The existing flashcard resolver delegates to it. Workspace owns the editable map. A single transaction writes the diagram revision and its lineage, including the receipt job, claim ordinal, source revision, exact quotation and hash. The write rechecks authority and source after acquiring the relevant locks. Concurrent manual saves and confirmations are arbitrated by the revision key. Deleting the generation job removes its lineage. The learner's diagram revisions remain available subject to ordinary editor authorization. [Migration 0061](../../migrations/0061_generated_diagrams.sql)

## Deployment and verification

Apply migration 0061. Configure one or both isolated editor origins. In addition to the existing examination, Library and editor permissions, give the web role the following scoped permissions. The generation worker needs no new grant.

```sql
GRANT USAGE ON SCHEMA retrieval, workspace TO learning_web;
GRANT EXECUTE ON FUNCTION retrieval.verified_generation_claim(text,uuid,uuid,smallint),
    workspace.create_generation_diagram(text,uuid,uuid,smallint,text,uuid,jsonb,text)
    TO learning_web;
```

Build the server, worker and editor assets. Run the generation drill with `VERIFY_GENERATED_DIAGRAM_EDITORS=1` and an approved loopback model. Use the application recovery drill to compare the persisted diagram and lineage before and after WAL recovery. [Generation drill](../../infrastructure/retrieval/verify-generation.sh) · [Application recovery drill](../../infrastructure/postgres/verify-app.sh)

The current map covers one draft claim and one citation. Other map layouts, generation from several sources and multiple diagrams per editor and edition remain open.

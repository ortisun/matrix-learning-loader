# Content studio and editorial authority

Catalog ownership covers the shared program record and listing state. Curriculum owns immutable inventories and objective identities. Content owns immutable lesson editions and their approval records. The studio coordinates authoring across these boundaries. It addresses a program by public UUID and a saved lesson by program and edition UUID together.

```mermaid
flowchart LR
    Manager[Catalog manager] --> SSR[Leptos authoring forms and draft previews]
    SSR --> Web[Axum authoring routes]
    CLI[Catalog CLI] --> Validation[Rust authoring validation]
    Web --> Validation
    Web --> Authorized[PostgreSQL exact-session operations]
    Authorized --> Store[Immutable inventory and lesson writes]
    CLI --> Store
    Authorized --> Events[Authoring audit events]
    Reviewer[Editorial reviewer] --> Review[Exact edition and material digest]
    Review --> Approval[Edition approval]
    Manager --> Listing[Versioned catalog visibility]
    Approval --> Published[Published views]
    Listing --> Published
    Store --> Published
```

Browser forms and the CLI validate the same typed curriculum and lesson documents. The CLI persists the input inventory JSON so source provenance, weights and extension fields survive validation. The browser constructs an inventory from structured objective rows. Its authors identify lessons by program, curriculum version, lesson identifier, language and positive revision. Starting a new revision prefills the form from an exact saved edition and proposes its next revision.

The PostgreSQL functions shared by both adapters insert the immutable key and compare a concurrent or repeated attempt with the committed value. An identical request keeps the original edition UUID and revision. Changed content under the same key yields a conflict. The browser returns the submitted fields with that error. Browser writers also record the actor membership and new version in the same transaction as the write. An identical request does not add an audit event.

The web role executes narrow functions whose authority comes from the exact active session and manager membership. The session and grant locks serialize authoring with revocation. An expiry detected during a blocked write rolls the write back. Form keys bind to the session, program and action. Lesson form keys also bind to the selected curriculum. Draft reads, error pages and form submissions are private and non-cacheable. Preview content is escaped as text, and references require HTTPS. The preview does not retrieve reference URLs.

An explicit reviewer membership grants access to the editorial queue and review material. A browser approval verifies the digest of the displayed material and records the real reviewer membership and rationale. Browser authors are ineligible to approve their own recorded drafts, even through another membership. The separate CLI reviewer path keeps existing database-login attribution. Older records keep their original attribution.

The catalog manager controls visibility separately. A publish request needs at least one exact approved lesson. An unpublish request hides the program. The program's listing version increases with every visibility change. Browser writes record the previous state, new state, actor and rationale. A saved request ID can be replayed after later visibility changes and retains its original effect. The next visibility decision requires a new request and the current listing version.

The learner views expose approved editions from listed programs. Publishing a program never approves an edition. Submitting a new draft leaves the preceding approved revision visible. Approving a newer revision advances the program's lesson list and preserves previously approved bookmarks while the program is listed. Search, graph projection and embedding eligibility read through the same publication constraints. The availability count measures approved editions and is independent of curriculum coverage.

A catalog manager can bring a cited Library claim into an editable draft and keep its exact source snapshot in editorial review across revisions. The original intake author and each edition's author are excluded from that edition's review. [Lesson drafts from cited generation](generated-lessons.md)

The authoring overview returns at most 100 curriculum versions and 100 lesson editions per program. The editorial queue shows at most 50 pending lessons. The browser curriculum form supports 32 objective rows. The CLI imports larger, versioned inventories with their original provenance. [Question authoring and review](theoretical-assessment.md#question-studio) use the same manager and reviewer capabilities. Course-scoped editorial delegation, queue pagination and coverage-based release workflows remain open.

[Authoring guide](../content-authoring/import.md) · [Operational verification](../../infrastructure/web/README.md#catalog-administration)

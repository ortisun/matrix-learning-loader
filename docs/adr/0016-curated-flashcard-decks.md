# 0016 Publish curated flashcard decks through editorial review

## Context

Learners make their own flashcards, from lessons, highlights and mistakes. Certification packages also need curated cards per objective (definitions, commands, defaults, cause and effect) written and reviewed like lessons, so a learner can start reviewing without writing every card. Cards in `memory.card` belong to one learner and carry their own schedule; content in `content.*` is shared, versioned and approved by a reviewer. [Content authoring](../content-authoring/import.md)

## Decision

A deck is content: one immutable revision per program, curriculum version, deck ID and language, tied to one objective, with 1 to 60 cards (front, back, references). Authors import drafts with `catalog-check --deck`; a reviewer approves the exact file with `catalog-check --approve-deck` and a rationale, as for practice questions. The newest approved revision of each deck in a listed program is published.

The lesson page lists the published decks of its objective and language. "Add to my reviews" copies the deck's cards into the learner's `memory.card` rows, linked to the lesson edition and to their source (`program/deck/card`). A unique source per learner makes adding again idempotent and adds only cards that are new in a later revision; the learner's copies keep their own schedule and are never changed by a new deck revision.

## Alternatives

- Shared cards scheduled per learner without copying. Rejected: every review path reads `memory.card`, and editing a shared card would silently change what a learner has already learned.
- Importing decks straight into learners' cards. Rejected: no editorial review and no choice for the learner.

## Consequences

Corrections in a new deck revision reach only cards a learner has not yet added; existing copies stay as they were. Removing a deck from the catalog does not remove learners' copies. Decks need the same author and reviewer grants as other content.

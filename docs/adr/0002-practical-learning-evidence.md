# ADR 0002 — Derive study recommendations from assessed practice

Accepted.

A learner needs to know what to study after a laboratory. They may reopen a past result after completing a newer attempt. The grade on the page belongs to the opened attempt. The next activity uses the latest comparable submission.

The simulation and assessment modules own sealed submissions and grades. Learning owns the interpretation of those grades. The `learning-domain` crate contains the rule that validates a grade and identifies an unmet criterion. The server joins the authorized evidence and published catalog in PostgreSQL. The web client renders the result. The learning crate depends on serialization and has no database, HTTP, runtime-provider or Leptos dependencies.

The existing submission and grade supply the history. A security-barrier view scopes it by tenant and learner and projects grade and provenance. Program, curriculum, objective, exercise fingerprint and evaluator define comparability. This adds a scoped read query to the result page. It avoids another table requiring consistency checks against the grader and leaves a future projection available if measured query costs warrant one.

An assessment remains understandable after evidence expires or after a historical import. Such a result can display its existing grade. The study recommendation requires a sealed submission in the current evidence view.

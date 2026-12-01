# Practical evidence and the next study activity

The learner opens a completed attempt to see its grade and a recommendation based on the latest sealed submission for the same exercise. The exercise definition, evaluator, program, curriculum version, objective and owner define the record. The count includes completed submissions with retained evidence. A zero-point grade counts as an assessed attempt.

PostgreSQL exposes result and provenance through the owner-scoped `simulation.my_practical_evidence` view. The captured files remain private to the lab worker. The shared Rust learning domain validates earned points against the rubric totals. The server resolves an eligible activity from published lessons and approved laboratories inside the authenticated transaction. The Leptos component links back to the latest submission so a learner viewing an older result can trace the suggestion.

A partial result selects a published lesson for the same objective and cites an unmet criterion. A full result looks for another approved exercise for that objective. An already open attempt can be resumed. If the inventory supplies no eligible activity, the page says so. Publication and locale determine the destination. Flashcard ratings are tracked separately. These observed results establish neither general mastery nor a calibrated examination prediction.

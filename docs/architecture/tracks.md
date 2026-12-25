# Learner tracks

A track is a goal the learner declares: a certification program and curriculum version, an optional exam date and optional weekly hours ([ADR 0020](../adr/0020-learner-tracks.md)). `/{locale}/tracks` lists the active tracks and has a form to add or update one; saving the same program again updates its track.

| Piece | Owner |
|---|---|
| `workspace.learner_track` | Tracks; private, reached only through the functions below |
| `workspace.save_track`, `archive_track`, `learner_tracks` | Session-checked writes and the page listing (exam facts, lessons, next lesson, plan focus, available programs) |
| Readiness per track | `home::readiness_profile`, the same evaluation as the home page |
| Exam facts | The optional `exam` block of the stored inventory (`learning_domain::authoring::ExamFacts`) |

The page follows the design's "Trilhas". The active tracks come first. Below them, "Create a track" offers four kinds of goal as links (`?kind=certification|concurso|language|any#track-new`), so the form works without a script:

- Certification and public-service exam ("concurso") each show their own list of programs, with the exam date and weekly hours. A program's kind is the one `save_track` gives its track: a true-or-false exam makes a concurso. `learner_tracks` returns that kind with each program.
- Language links to the conversation and speaking areas.
- Any subject creates a private goal with a title and a learning outcome. It also links to the knowledge library.

After the form come a table of how each kind is taught, assessed and remembered, and "Explore the catalog", which lists every program grouped into certifications and concursos, each linking to its outline.

The study plan keeps one program. The page marks the track whose program is the plan's focus and links to the plan to change it; tracks never write the plan.

Deployment: apply migrations 0108 and 0123 (which adds each program's kind to `learner_tracks`) and grant the web login `EXECUTE` on the three functions.

## Personal subjects

[ADR 0034](../adr/0034-personal-topics.md) covers storage and privacy. Open `/{locale}/tracks?kind=any#track-new` or follow **Study your own files** from the library. Name the subject and describe the goal. A personal track can link up to 20 notes. The picker offers recent notes. Imports create a note and attach it in one transaction.

Supported formats are UTF-8 text, Markdown, the notebook's chart CSV and PDFs with extractable text. Install Poppler's `pdftotext` on the server PATH for PDFs. PDF input is capped at 2 MiB. Each imported text is capped at 64 KiB. Extraction allows two concurrent processes and four seconds per document. Scans require OCR before upload.

Ask a question of up to 512 characters. Results are up to three matching passages of up to 500 characters each. Search runs locally on all linked notes by default. When a track has multiple sources, the learner can limit a question to one note. An unlinked source returns HTTP 404 and never falls back to searching the other notes. The question stays in the POST body. Adding a card after the source changes returns HTTP 409 with instructions to repeat the question. The track shows due counts and opens `/{locale}/reviews?deck=topic:{id}`. Reviewing cards uses the usual FSRS scheduler.

Apply migration 0130. Grant the web role SELECT and INSERT on `workspace.personal_topic` and `workspace.topic_source`, UPDATE on `personal_topic.archived_at`, and INSERT on the four new card columns. The notebook and memory grants still apply. See the restricted role in `infrastructure/web/verify.sh`. The SQL fixture checks both another member and a second membership of the same user. The browser journey covers stale evidence, replay, scheduled review and archive. Set `TEST_PDF_TEXT=1` to exercise a real PDF with Poppler.

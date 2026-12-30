# Courses and tracks

Everything a learner studies is a course, and a track groups courses under one goal ([ADR 0035](../adr/0035-courses-tracks-and-lesson-questions.md)).

| Piece | Owner |
|---|---|
| Subjects, tracks and live practice of a course | `learning_domain::course` |
| Catalog, one course, the learner's lessons done | `workspace.courses(session, locale, program)`, read by `apps/server/src/courses.rs` |
| `/{locale}/courses` and `/{locale}/programs/{id}` | `apps/web/src/courses_page.rs` |
| `/{locale}/tracks` | `apps/web/src/tracks_page.rs` |

A new package needs a subject in `SUBJECTS`; a test fails without one. Conversation and speaking practice open from their course and lead back to it.

Deployment: apply migration 0133 and grant the web login `EXECUTE` on `workspace.courses(text,text,uuid)`.

## The goal for a course

An enrolment is a goal the learner declares for one course: a certification program and curriculum version, an optional exam date and optional weekly hours ([ADR 0020](../adr/0020-learner-tracks.md)). Saving the same course again updates its goal. The table keeps the older name, `learner_track`.

| Piece | Owner |
|---|---|
| `workspace.learner_track` | Tracks; private, reached only through the functions below |
| `workspace.save_track`, `archive_track`, `learner_tracks` | Session-checked writes, and the goals with their next lesson for Today and the map |
| Readiness per track | `home::readiness_profile`, the same evaluation as the home page |
| Exam facts | The optional `exam` block of the stored inventory (`learning_domain::authoring::ExamFacts`) |

The course page holds the goal: "Your goal" has the exam date and the weekly hours, posts to `/{locale}/programs/{id}/enrolment` and leaves through `/{locale}/programs/{id}/leave`. A visitor sees the lessons without it.

`/{locale}/courses` lists the courses in progress first, then every subject. `/{locale}/tracks` lists each track that has at least two published courses, in study order, with the lesson matrix of each course. It marks the first course with lessons left once the learner has started one of them. Both pages are links and forms, so they work without a script.

The study plan keeps one program. An enrolment never writes the plan.

Deployment: apply migrations 0108 and 0123 (which adds each program's kind to `learner_tracks`) and grant the web login `EXECUTE` on the three functions.

## Personal subjects

[ADR 0034](../adr/0034-personal-topics.md) covers storage and privacy. Open **Create a course** at `/{locale}/courses#own-course`. Name the subject and describe the goal. A personal track can link up to 20 notes. The picker offers recent notes. Imports create a note and attach it in one transaction.

Supported formats are UTF-8 text, Markdown, the notebook's chart CSV and PDFs with extractable text. Install Poppler's `pdftotext` on the server PATH for PDFs. PDF input is capped at 2 MiB. Each imported text is capped at 64 KiB. Extraction allows two concurrent processes and four seconds per document. Scans require OCR before upload.

Ask a question of up to 512 characters. Results are up to three matching passages of up to 500 characters each. Search runs locally on all linked notes by default. When a track has multiple sources, the learner can limit a question to one note. An unlinked source returns HTTP 404 and never falls back to searching the other notes. The question stays in the POST body. Adding a card after the source changes returns HTTP 409 with instructions to repeat the question. The track shows due counts and opens `/{locale}/reviews?deck=topic:{id}`. Reviewing cards uses the usual FSRS scheduler.

Apply migration 0130. Grant the web role SELECT and INSERT on `workspace.personal_topic` and `workspace.topic_source`, UPDATE on `personal_topic.archived_at`, and INSERT on the four new card columns. The notebook and memory grants still apply. See the restricted role in `infrastructure/web/verify.sh`. The SQL fixture checks both another member and a second membership of the same user. The browser journey covers stale evidence, replay, scheduled review and archive. Set `TEST_PDF_TEXT=1` to exercise a real PDF with Poppler.

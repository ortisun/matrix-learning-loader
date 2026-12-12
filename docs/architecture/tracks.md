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
- Language and "any subject" are not tracks yet. They explain where that study happens today (the conversation and speaking areas, and the library's grounded drafts) and link there.

After the form come a table of how each kind is taught, assessed and remembered, and "Explore the catalog", which lists every program grouped into certifications and concursos, each linking to its outline.

The study plan keeps one program. The page marks the track whose program is the plan's focus and links to the plan to change it; tracks never write the plan.

Deployment: apply migrations 0108 and 0123 (which adds each program's kind to `learner_tracks`) and grant the web login `EXECUTE` on the three functions.

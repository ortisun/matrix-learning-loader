# Learner tracks

A track is a goal the learner declares: a certification program and curriculum version, an optional exam date and optional weekly hours ([ADR 0020](../adr/0020-learner-tracks.md)). `/{locale}/tracks` lists the active tracks and has a form to add or update one; saving the same program again updates its track.

| Piece | Owner |
|---|---|
| `workspace.learner_track` | Tracks; private, reached only through the functions below |
| `workspace.save_track`, `archive_track`, `learner_tracks` | Session-checked writes and the page listing (exam facts, lessons, next lesson, plan focus, available programs) |
| Readiness per track | `home::readiness_profile`, the same evaluation as the home page |
| Exam facts | The optional `exam` block of the stored inventory (`learning_domain::authoring::ExamFacts`) |

The study plan keeps one program. The page marks the track whose program is the plan's focus and links to the plan to change it; tracks never write the plan.

Deployment: apply migration 0108 and grant the web login `EXECUTE` on the three functions.

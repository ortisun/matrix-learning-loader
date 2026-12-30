# 0035. Everything is a course, and a lesson owns its questions

Accepted · 2026-12-29

## Why

The navigation had an area for languages and another for speaking beside the certification programs, so the same kind of thing was found in three places. A learner's goal was called a track and stood for one program, while people talk about a track as a set of courses: Kubestronaut is five certifications and CNPI-P is three exams.

The lesson rewrite split long objectives into several lessons. Practice questions were filed by objective, so each of those lessons showed the questions of all the others.

## Decision

A course is a listed program. A language or public speaking is a course like a certification. `workspace.courses(session, locale, program)` answers the catalog or one course from the curriculum inventory, the published lessons and, with a valid session, the learner's enrolment and completed lessons. During a strict exam it answers the public catalog only.

`learning_domain::course` owns what the catalog does not say: the subject a course is shelved under, the live practice it brings (role-play conversation or recorded speaking) and the tracks. A track is an ordered list of courses with one goal. It has no content and no progress of its own, so one course can be in several tracks. The learner's goal for a course remains the enrolment of [ADR 0020](0020-learner-tracks.md). Personal subjects remain as in [ADR 0034](0034-personal-topics.md).

The groups follow the bodies that grant the titles:

- [CNCF Kubestronaut](https://www.cncf.io/training/kubestronaut/), read on 2026-12-29: KCNA, KCSA, CKA, CKAD and CKS for Kubestronaut; every CNCF certification and LFCS for Golden Kubestronaut. CKNE is required for both from 15 February 2027, so both tracks list it.
- [APIMEC](https://www.apimecbrasil.com.br/certificacao/sobre-o-cnpi/): Brazilian Content with Global Content 1 for CNPI, with Technical Content 1 for CNPI-T, and all three for CNPI-P.

A package may hold `lesson-questions.json`, which lists the question ids of each lesson in the order they appear. `catalog-check --lesson-questions PACKAGE_DIR` stores the list in `assessment.lesson_item`. `assessment.lesson_prompt` is the one place that answers which approved questions a lesson shows, and the lesson page, Today and the question screens read it. Once an objective has a list, its lessons show only what is listed. An objective without a list keeps the old rule and shows all its questions.

The same goes for laboratories. The owner's rule is that a lesson opens the laboratory of its own topic only, and a topic such as the CKA's scheduling one now holds six lessons. `lesson-labs.json` lists the laboratories of each lesson, `catalog-check --lesson-labs PACKAGE_DIR` stores it in `simulation.lesson_lab_link`, and the view `simulation.lesson_lab` answers for every screen. A laboratory no lesson lists keeps following its objective.

A package may also hold `lesson-order.json`, the list of its lessons in reading order. `catalog-check --lesson-order PACKAGE_DIR` stores it in `content.lesson_order`, and `content.published_lesson` exposes it as `reading_position`. Lesson ids are permanent addresses, so they cannot carry the order. The list decides the whole course: a module takes the place of its first listed lesson. The CKA outline opens with storage, for example, and a learner needs the cluster's architecture first. Without a list, the course follows the outline, and the lessons of an objective are sorted by id.

When a rewritten lesson absorbs an older one, the package lists the pair in `retired-lessons.json`, and `catalog-check --retired-lessons PACKAGE_DIR` stores it in `content.retired_lesson`. `content.published_lesson` leaves retired lessons out, so every reader of that view (course, search, study plan, MCP) follows. The editions stay approved, because notes and highlights point at them. Withdrawing the approval would also remove the lesson from the course, but it would close the page those notes link to.

## Alternatives and cost

Tracks could be rows edited in the catalog. They change when a certifying body changes its rules, a few times a year, and a test must check them against the packages. A table would need a screen, permissions and a review step for eight lists. The cost of the constant is a release for each change.

Splitting each objective in the inventory would give every lesson its own questions without a new table. The inventory mirrors the official exam outline, and readiness is computed by objective, so the split would misreport exam coverage.

Naming the lesson inside each question would need a new approved revision of the question whenever a lesson is split. The list is a separate file, so questions keep their approvals.

The list must be updated when a lesson or question is added. A test in `learning_domain::authoring` rejects a list that names a missing item or one of another objective. A lesson of a listed objective that the file does not mention shows no questions, and only the author can notice that.

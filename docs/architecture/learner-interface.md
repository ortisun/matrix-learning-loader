# Learner interface

The laboratory layout follows the attempt state. Active attempts put the instructions beside the runtime status, deadline and available action. A completed attempt opens with the total score, completion status and number of fully met criteria. Each artifact row names its outcome and points. Instructions remain available beside the report and follow it on mobile. Language switching preserves the attempt.

The interface follows the design system ("Matrix Learning Loader", revised in December 2026): a warm light palette with a blue accent, set in the system fonts (`system-ui` for text and headings, `ui-monospace` for code, numbers and labels). Colours come from semantic tokens in `apps/web/style.css`: `--bg`, `--surface`, `--card`, `--raised`, `--chip`, `--line`, `--line-strong`, the text steps `--text`, `--text-body`, `--text-2`, `--text-3` and `--text-4`, the accent (`--accent`, `--accent-tint`, `--accent-line`, `--accent-text`), and teal, orange, amber, purple and pink for meaning. Light is the design's palette and the default whatever the system preference; a dark variant with the same roles and contrast targets applies only when the root element carries `data-theme="dark"`. The catalog browser check confirms the page stays light when the browser prefers dark. Every text pair meets WCAG AA; `--text-4` is reserved for placeholders and decoration. Cards use a 12 px radius, buttons a 12 px radius or a pill, filter chips a pill that turns blue when picked (`.chip` with `aria-current`, `aria-pressed` or `aria-checked`), and raised panels a soft warm shadow. Icons accompany written outcomes.

The application shell is a top bar: the brand, the seven areas (Today, Map, Study, Practice, Notebook, Progress, Tutors), the language switch and "Start session", which opens the study plan. Under it, the tabs of the current area (for example Notebook, Connections graph, Highlights and notes, Spaced review). The area link carries `aria-current="true"` and the tab `aria-current="page"`; both carry a `data-nav` key. Lessons and programs belong to Study without a tab. A skip link precedes the bar. Timed exams and lab attempts use a focus layout with only the brand and the language. On narrow screens the areas become a scrollable row and "Start session" keeps only its icon.

## Home

Signed-in learners land on the home ("Painel") at `/{locale}`; visitors, and sessions that cannot read it during a strict exam, keep the program catalog. `workspace.home_dashboard(session, locale)` returns, from evidence already stored:

- active study seconds per UTC day for 22 weeks, 30-day totals against the previous 30 days, and the current and best streaks of days with at least one minute of study;
- flashcards due now, all cards, and the reviews and "again" ratings of the last 30 days (retention is the share of reviews not rated "again");
- tracks: programs in the study plan or with study time, with published lessons in the page's language, lessons started and the last lesson opened. The server adds the lessons marked as completed from `workspace.completed_lessons`. The study plan's program is the focus, otherwise the most recently studied one;
- for the focus program, each curriculum domain with its weight, lessons started and the score of theoretical practice answers in it;
- submitted timed examinations, the last lesson studied, an active laboratory attempt, the latest error notebook entries and the study plan's target date and daily minutes.

The server adds the readiness evaluation of the focus program (the same evaluator as the readiness page) when that program has a readiness profile. Without enough evidence, cards show a dash and say what is missing instead of estimating. The design's global search box is not shown yet because there is no search across lessons, notes and flashcards.

Deployment: apply migration 0096 and grant the web login `EXECUTE` on `workspace.home_dashboard(text,text)`.

## Lesson page

A lesson page has three columns, in the document order reading column, notes, course outline; the grid places the outline on the left so keyboard users reach the lesson first.

- **Course outline.** `workspace.lesson_outline(session, edition)` returns the program, the curriculum version and its modules. Modules are the inventory's domains in inventory order, titled from the inventory or derived from the domain ID; domains without lessons in the page's language are left out. Lessons are the published lessons in that language, ordered by their objective's position and then by lesson ID, with the learner's active study seconds from `workspace.study_time`. The page numbers them `module.lesson`, opens the current module, lists the current lesson's sections, marks lessons with at least one minute of study as started and lessons the learner marked as done as completed. Its progress counts completed lessons. [Lesson completion](../adr/0013-lesson-completion.md)
- **Reading column.** A top bar with the breadcrumb and the reading options (text size and focus mode, which hides both side columns and the navigation; both are remembered in the browser). The header shows module and lesson position, the title, the lead, the reading time, lab and question counts, revision, curriculum version, the study timer and the objectives box. After the text come further reading, "Check what you learned" with the approved practice questions of the lesson's objective and language (see [theoretical assessment](theoretical-assessment.md#questions-inside-lessons)), the completion form ("Mark as completed", or the completion date and "Undo completion"), "Practise what you just studied", "Practice this lesson" and links to the previous and next lessons. The form posts to `/{locale}/lessons/{edition}/completion` with a session-bound key and works without JavaScript; `workspace.set_lesson_completion` records or removes the mark and a strict examination blocks it. Marking a lesson as completed returns to `#lesson-next`.
- **Practise what you just studied.** Right after the completion form, the lesson leads to practice on its own topic only:
  - the questions of its objective and language, opened at `/{locale}/lessons/{edition}/assessments`;
  - each laboratory of the same objective from `simulation.lesson_lab`, up to three. Each lab has a form that posts the lab list's own launch request, so one click opens the environment, a kind cluster for a Kubernetes task. A lesson with more labs links to its lab list.
- **Notes.** Tabs for highlights, the personal note (an excerpt and a link to the editor) and drawings (the latest Excalidraw and Draw.io revisions, and links to start one). The server renders every panel with a heading; `lesson_reader` turns them into ARIA tabs with arrow-key, Home and End navigation.

The outline, note, drawings and counts are read best effort: if one read fails, the lesson still renders without that part. Below 80rem the notes move under the text; below 60rem the outline follows them.

Deployment: apply migration 0095 and grant the web login `EXECUTE` on `workspace.lesson_outline(text,uuid)`. Apply migration 0097 and grant it `EXECUTE` on `workspace.set_lesson_completion(text,uuid,boolean)` and `workspace.completed_lessons(text)`.

For future screens, apply the frontend-design skill to the visual hierarchy, frontend-ui-engineering to responsive implementation and keyboard interaction, and browser-testing-with-devtools to runtime inspection when available. The repository's Playwright harness runs a real Chromium browser and exercises the Leptos application with PostgreSQL-backed synthetic attempts. Keep first-party interaction logic in Rust.

## Browser acceptance

Run the laboratory path in the [web verification harness](../../infrastructure/labs/README.md). The layout check opens the completed attempt in each interface language, verifies the back link receives visible keyboard focus and checks column placement and horizontal overflow at 320, 768, 1024 and 1440 CSS pixels. Set `LAB_SCREENSHOT_DIR` to an existing directory when running the harness to capture the narrow and wide views. The synthetic exercise text is authored in English.

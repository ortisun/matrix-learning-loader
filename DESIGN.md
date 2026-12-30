# Matrix Learning Loader: design direction

Design Read: a study tool for one adult who prepares for technical exams, a public-service exam and a language, several times a week, mostly on a laptop and sometimes on a phone. The visual language is a course workbook: white paper, ruled lines, board green, a yellow marker.

Dial: ENERGY 1 / RHYTHM 2 / MOTION 1

ENERGY is 1 because the lesson text and its figures carry the attention. RHYTHM is 2 because a catalogue, a course and a lesson are different kinds of page and must not share one card layout. MOTION is 1 because only feedback moves: hover, press and the reading position.

## The motif: the lesson matrix

Every course is drawn as its own matrix. A cell is a lesson, a row is a module, a filled cell is a completed lesson, and the marked cell is where the learner is. It is real data and it links to the lessons, so it replaces progress bars, percentages in circles and stat cards. It appears on Today, Courses, Tracks, the course page and the brand mark.

A learner tells two courses apart by the shape of their matrices: CKA is long and dense, KCNA is four cells.

## Decisions and reasons

| Decision | Reason |
| --- | --- |
| White page, `#FFFFFF` | The owner's default theme is white, and figures and screenshots are drawn on white. |
| Board green `#0B5D4B` for actions and completed cells | One color means "done or do it". It reaches 7.8:1 on white. |
| Marker yellow `#F2C230` only for "you are here" | It is the single accent, and it always sits inside an ink outline because yellow on white is 1.7:1. |
| Orange-red `#A83409` for errors and wrong answers | It never appears without a word saying what is wrong. |
| Atkinson Hyperlegible Next, and its Mono for code | Learners read commands, flags and hashes. Its `I l 1 O 0` cannot be confused. It is served by the application itself. |
| One size scale: 14, 16, 18, 20, 24, 32 px | A page needs body, small, lead and three heading levels. Nothing is smaller than 13 px. |
| Titles name the screen, 32 px, weight 650 | The learner checks where they are, then works. Titles are not questions or slogans. |
| Structure by rules and space | Lessons, questions and results are lists. A box around every item hides which one matters. |
| Radius 2 px for cells, 6 px for controls and panels | Two radii, one for data and one for things you press or read inside. |
| No shadow except on a layer above the page | Shadow says "this floats". Menus and the highlight toolbar float. Nothing else does. |
| Light code panels in the light theme | A dark slab in white text breaks the reading. The laboratory terminal stays dark because it is a terminal. |
| Dark theme only when the learner chooses it | `data-theme="dark"` on the root. The system preference does not switch it. |

## Page shapes

- **Today**: one session to start, then what is behind it. The session is the only filled panel.
- **Courses**: a ruled index grouped by subject, one line per course with its matrix.
- **Tracks**: a column of courses in study order under one goal.
- **Course**: the syllabus in curriculum order beside the learner's exam date and practice.
- **Lesson**: one reading column of 68 characters. Code and figures may be wider than the text. The syllabus and the notebook stay at the sides and can be hidden.

## Captions

Every code block, figure, chart and diagram has a caption below it. The caption says what to conclude, not what kind of thing it is. "The Service still answers because two Pods stayed ready" is a caption. "Deployment diagram" is not.

## Words on screen

Sentence case. No uppercase labels, no monospace labels, no em dash. A button says what happens: "Continue lesson 2.4", "Mark as completed". An empty state says why it is empty and gives the action that fills it.

# Study time

Each lesson page shows how long the signed-in learner has actively studied that lesson, its objective (the topic) and the current UTC day. The counter renders on the server, so it is visible without JavaScript, and a small Rust/WebAssembly module advances it live.

## Counting rules

- The browser counts a second only while the tab is visible and the learner moved, scrolled, typed or touched within the last two minutes.
- It reports a heartbeat every 30 counted seconds and flushes pending time when the tab is hidden.
- `workspace.record_study_time` adds at most 30 seconds per beat and never more than the real time elapsed since the learner's previous beat, under a per-learner lock. Faster, larger or parallel beats from several tabs cannot inflate the total.
- Time belongs to the lesson identity (program, curriculum version and lesson), so it accumulates across revisions and languages. The topic total sums the lessons of the same objective. Draft lessons are not counted.
- A closed-book examination stops recording, like other study operations.

`POST /api/lessons/{edition}/study-time` takes `{"seconds": n, "csrf": "…"}` with a session-bound form key rendered on the page, and returns the lesson, topic and day totals. The table stores only counts and timestamps per learner, lesson and day.

## Deployment

Apply migration 0093 and grant the web login `workspace.record_study_time(text,uuid,integer)` and `workspace.read_study_time(text,uuid)`.

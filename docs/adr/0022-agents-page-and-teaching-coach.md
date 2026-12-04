# 0022 Gather the AI agents on one page and start with an evidence-based teaching coach

## Context

The design gives learners one page for their AI agents:
- a lesson preparer;
- a teaching coach that adapts practice;
- a planner;
- an essay grader;
- a conversation partner and a speaking coach.

For each agent the page shows what it does, its current state and what it may use. Some of these capabilities already exist in separate places:
- cited Library drafts (ADR 0009 and the grounded generation design);
- the study plan;
- question notebooks (ADR 0021).

Others need voice or essay grading, which do not exist yet.

The teaching coach is the first agent that acts on the learner's own study data, so its suggestions have to be explainable and under the learner's control.

## Decision

- **Agents page** (`/{locale}/agents`): one card per agent with its live state, read from existing data:
  - the lesson preparer counts completed and running Library drafts;
  - the planner shows the plan's focus and the weekly hours of active tracks;
  - the essay grader, conversation partner and speaking coach say *coming soon*, instead of pretending to work.
- **Coach rules** live in `learning_domain::coach` and are deterministic. They need minimum evidence and a clear gap; no model call is involved.
  - **Suggestions.** Three or more wrong answers on one topic within 14 days, from question notebooks or lesson practice, produce a suggestion. When practice items exist the suggestion is a question notebook on that topic; otherwise it is to reread the lesson. At most three suggestions are shown at once.
  - **Learning profile.** It holds descriptive facts from the last 90 days of reviews, each needing at least 20 reviews per compared group:
    - shorter sessions, when recall after 40 minutes of a session is at least 10 points lower;
    - the best two-hour window of the day, in the calendar's time zone;
    - better recall of image cards than of text cards.
- **Learner control.**
  - **Applying a suggestion** records the decision and opens its remedy. The server recomputes the remedy from current evidence; it never takes it from the form.
  - **Dismissing a suggestion** hides it for 14 days.
  - **Profile facts** can be deleted and restored.
  - **Turning the coach off** stops it reading study data and forgets its decisions and hidden facts.
- **Recent activity** merges finished drafts, coach decisions and new notebooks.

## Alternatives

- **Asking a language model to read the learner's history and write advice.** Rejected for this slice. Its output is hard to verify, and it would send private study history to a provider for something simple rules explain better.
- **Per-agent autonomy levels** (suggest, with approval, automatic), as in the design. Deferred: no agent acts on its own yet. Generated material is never published without editorial review, and the coach only suggests.

## Consequences

The essay grader, the conversation partner and the speaking coach still need their own decisions. A lesson preparer that drafts a full lesson for a syllabus gap, rather than from a Library answer, is a separate slice.

# AI agents and the teaching coach

`/{locale}/agents` lists the learner's AI agents with their current state, the teaching coach's suggestions, the learning profile, recent activity, and the coach's privacy switch ([ADR 0022](../adr/0022-agents-page-and-teaching-coach.md)).

| Piece | Owner |
|---|---|
| Suggestion and profile rules (thresholds, remedies, keys) | `learning_domain::coach` |
| Evidence, decisions, hidden facts, drafts, plan, activity | `workspace.agents_overview(token, locale)` |
| Decisions, hidden facts and the on/off switch | `workspace.decide_coach_insight`, `set_coach_fact_hidden`, `set_coach_enabled` |
| Applying a notebook remedy | `assessment.create_question_notebook` (ADR 0021) |
| Page and forms | `apps/web/src/agents_page.rs`, `apps/server/src/agents.rs` |

The coach's evidence comes from three places:
- wrong answers in question notebooks and lesson practice, from the last 14 days;
- review sessions from the last 90 days, split at gaps longer than 30 minutes;
- card type, where image cards are cards with a `memory.visual_card` row.

Nothing leaves the database, and no model is called.

Deployment: apply migration 0110 and grant the web login `EXECUTE` on the four functions above.

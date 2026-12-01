# Daily study plan

The study planner saves a learner's exact program and curriculum version, daily minutes and optional target date. The selected curriculum needs a published lesson. Submit the settings to generate today's plan. Changing the settings or submitting them again creates a new plan revision. The saved plan includes the time budget, recommended lesson, rationale and the exact review assignments.

## Weekly availability

Set an IANA time zone and the minutes available on each weekday. The planner displays the current Monday–Sunday week, marks the learner's current local date and applies that day's saved budget. A zero-minute day is a rest day. Older plans and learners without a calendar use UTC and retain an editable daily budget.

Calendar updates use an optimistic revision for the exact tenant and learner. Identical retries preserve the revision. Saving changed availability or a changed time zone deactivates the previous batch. The learner generates a new plan using the current date and availability. The old plan preserves the calendar revision and time zone under which it was created.

## Time and evidence

The deterministic Rust allocation accepts 10 to 180 minutes. It reserves half the available time, up to 20 minutes, for a study activity. Each due card uses a two-minute allocation. PostgreSQL fills the available slots from the oldest due cards for the selected curriculum. Lesson cards use their lesson's curriculum and remedial cards use their notebook entry's curriculum. Already recorded reviews from today's plan revisions reduce the available slots when generating the next revision. The target date is stored and displayed with the budget. The allocations represent planned time.

A current below-maximum assessment can suggest a published lesson for the same objective. The planner compares the latest grade in the exact item or practical scenario context before treating a miss as current. A comparable later success supersedes the miss for planning purposes. The recommendation links to the published lesson and to the result that informed it. When no eligible miss supplies a lesson, the plan chooses a published lesson in the selected curriculum with a stable ordering.

Opening today's plan evaluates the recommendation against the latest committed practice and laboratory results in the selected curriculum. Generation and refresh share the same ranking rule and use the locale selected at generation. The page indicates when the current recommendation differs from the saved one. If no lesson remains published in the curriculum, the original activity stays visible without an actionable lesson link. Refresh derives the activity from PostgreSQL on read. The original recommendation, plan revision, time allocation, assigned cards and existing review progress remain durable. Graders commit independently of the planner.

## Planned review batch

Each assignment pins a card and the next FSRS review sequence. Open the current day's batch to review those cards. The batch stops after its assigned work is done. A review completed from the regular daily queue also completes a matching assignment. New cards remain eligible for the regular queue and can enter a later plan. The planned route reuses the memory module's deterministic FSRS evaluation and event identity. It checks the current plan, calendar revision, local day, exact membership, strict-examination policy and session expiry before persisting the rating. FSRS due times remain absolute PostgreSQL timestamps.

Request IDs make identical generation retries idempotent. Preference and calendar revision checks protect edits from a second tab. A new plan supersedes the preceding plan as an actionable batch. Regeneration carries completed assignments in the selected curriculum and counts planned review events that occurred on the current local date against the daily budget. The event timestamp determines that date even when an assignment was made under an earlier time zone. Membership deletion cascades through planner records and card deletion removes its assignments.

## Upcoming schedule

Once study preferences are saved, the planner projects the next seven local dates starting tomorrow. The optional target date is inclusive and can shorten the forecast. The forecast uses the configured weekday budgets or the saved daily budget in UTC for learners who have yet to configure a calendar. A rest day retains its place in the date range and allocates no time.

The existing evidence ranking also supplies one published lesson per distinct objective. Current mistakes come first, followed by published lessons in a deterministic order. The effective activity in today's saved plan is omitted from future dates. A scheduled activity establishes no completion evidence. The Rust planner assigns at most one activity to each available date. It reserves the same study time as the daily plan, using the rest of the budget for reviews at two minutes per card. When no further activity is available, the full budget can be used for reviews.

Approved prerequisite sets can place a published foundation ahead of its dependent. The order applies to today's suggestion and to upcoming dates. Qualifying full-credit results let the planner advance past a prerequisite. Both the approved set and the supporting grades must match the selected curriculum version. [Curriculum prerequisites](curriculum-prerequisites.md)

PostgreSQL reads eligible cards in the exact curriculum and learner membership, including cards linked to notebook entries. Each card contributes its currently known next due date once. An outstanding review due before the start of the forecast enters the first date. Overflow carries forward within the available time, and the page reports reviews that still need time after the last date. Future review times after a rating depend on FSRS and are outside this estimate.

Today's recommendation, review progress and future inputs share one database snapshot. Opening the planner recomputes the evidence and review forecast. Future days provide lesson links and estimated workloads. Today's generated plan is still the durable source of exact card assignments and grading authorization.

## Validation and next capabilities

The SQL integration fixtures exercise time bounds, revision conflicts, replay, owner scope, direct strict-mode denial, exact planned assignment and recommendation refresh after graded evidence. The browser journey opens the plan after a full-credit practice result and finishes the original card batch. The application recovery drill checks the saved recommendation, refreshed result and original pending card after restoration. [Web runbook](../../infrastructure/web/README.md#daily-study-plan) · [Recovery drill](../../infrastructure/postgres/README.md)

The CKS prerequisite sets still require editorial review. Future work also includes milestones, activity completion, additional activity types and background schedule regeneration. [Validation backlog](../discovery/delivery.md)

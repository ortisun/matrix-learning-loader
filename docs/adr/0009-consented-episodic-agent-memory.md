# ADR 0009 — Consented episodic agent memory

Accepted for the first durable agent-memory workflow. A learner can retain a cited result that is worth revisiting, then select it in a later learning session. Generation receipts serve a separate job and provenance lifecycle. Keeping an episode requires its own learner action and retention choice.

Agent Memory owns the retained episode, its consented retention, provenance and deletion state in PostgreSQL. Retrieval owns verification of the generated claim and its cited source. Examination owns study authorization. The episode is attached to the exact learner membership and completed receipt. Deleting the source job or membership removes the dependent episode. The retention choice controls the maximum lifetime within that boundary.

The supported reuse is explicit selection of one episode. The follow-up form uses its public lesson title to suggest an editable question and displays the verified excerpt as a cue. Model dispatch uses the existing question and approved passage workflow after fresh consent. The selected memory record defaults to private storage and stays out of the model payload.

We considered automatically retaining all conversations and sending similarity-selected memories with later requests. That approach requires consent for continued private-data use, controls for mistaken associations, independent relevance evidence and synchronized deletion of derived indexes. Selective learner control lets this slice recover an episode and its source across restarts while meeting the existing study and publication boundaries. [Agent memory workflow](../architecture/agent-memory.md) · [Grounded generation](../architecture/grounded-generation.md)

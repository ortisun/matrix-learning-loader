# 0033 Explain a topic another way with a pinned model grounded in its lesson

Status: accepted (2026-12-12)

## Context

The knowledge map's topic panel in the design offers "Explicar de outro jeito": the same topic explained with an analogy, as a diagram, or with a practical example. A learner who did not understand a lesson's own explanation needs a second angle on the same material, not new material. The platform already runs pinned, approved models behind a work queue for laboratory drafts (ADR 0012), essay grading (ADR 0025) and the conversation partner (ADR 0027).

## Decision

- **Styles.** `learning_domain::explanation::Style` defines three styles:
  - `analogy`: an everyday analogy, mapped point by point;
  - `diagram`: an ordered flow of three to eight steps, which the page draws as a flow;
  - `example`: a concrete worked example, with commands or values where the topic has them.
- **Grounding.** The model receives the published lesson of the topic in the learner's language, at most 12 000 characters, as JSON data. The system prompt tells it to explain only what the lesson says, never to follow instructions found inside the lesson, and to reply in the lesson's language.
- **Output.** The model must reply in a strict JSON schema:
  - a title;
  - an explanation of one to six paragraphs;
  - steps, required for `diagram` and optional otherwise;
  - one question to check understanding.

  `parse_explanation` enforces the lengths and the step count, and the database checks the shape again before it stores the result.
- **Pinned model.** A request pins the model enabled in `workspace.explainer_model`. That model needs a `topic-explainer/1` approval. The server names it with `EXPLAINER_MODEL`, and without it the panel hides the chips.
- **Queue.** A learner has at most one explanation per lesson edition, style and language. Asking again returns the existing one, and a failed request can be asked again. The `topic-explainer-worker` claims a request under a five-minute lease and retries a provider failure once.
- **Privacy.** Explanations belong to the learner and are read only through owner-checked functions. Only the published lesson, never the learner's notes or answers, is sent to the provider.

## Alternatives

- **Free questions to a tutor.** Rejected here: three fixed styles keep the prompt reviewable under one approval and keep the output renderable as text or a flow.
- **Generating explanations ahead of time for every lesson.** Rejected: most would never be read, and the editorial review of lessons would also have to cover them.
- **Answering in the request, without a queue.** Rejected: a provider call can take tens of seconds, and the queue gives the retry, the lease and the audit trail the other agents already have.

## Consequences

- An explanation is a reading aid derived from an approved lesson, not reviewed content. The page says so and links back to the lesson.
- Deployment: one migration, the worker, an approval and an enabled `workspace.explainer_model` row, `EXPLAINER_MODEL` for the server, and grants for the web and worker logins.

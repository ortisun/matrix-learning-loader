# 0012 Allow OpenAI as a hosted model provider

## Context

Grounded generation and laboratory drafts were designed for a local, pinned Ollama model, so lesson material and learner questions never left the host. On 2026-12-01 the project owner decided to use OpenAI models and provided an API key through `MATRIX_AI_API_KEY`. The platform still runs locally for now. [Grounded generation worker](0005-grounded-generation-worker.md)

## Decision

Support OpenAI as a second provider beside Ollama. Each model registry entry names its provider, and the binding stays immutable. An OpenAI entry pins a dated snapshot such as `gpt-5.5-2026-04-23`, never a moving alias. Its registry digest is the SHA-256 of `openai-model:` followed by the snapshot ID. The worker verifies before and after each request that the snapshot is available under that exact ID and that the response reports it.

Requests use Chat Completions with strict JSON-schema structured output. Rust keeps validating every response with the same contract as for Ollama. A refusal, an unfinished response, a different reported model or invalid output is rejected. The API key is read only by the worker process from `MATRIX_AI_API_KEY`. It is never stored in PostgreSQL, logged or sent to the browser. [Structured outputs](https://platform.openai.com/docs/guides/structured-outputs) · [Model snapshots](https://platform.openai.com/docs/models)

The first use is laboratory drafts, which send only approved public lesson text. Consent screens name the provider and the snapshot. Grounded generation sends a learner's private question. Moving it to OpenAI requires consent text that names OpenAI and a separate approval under its own prompt policy.

## Alternatives

Keeping only a local model avoids sending material to a third party, but the owner chose OpenAI for model quality and operational simplicity. Using a moving alias such as `gpt-5.5` would make approvals irreproducible.

## Consequences

Approved lesson text leaves the host and is subject to OpenAI's API data policies. Each OpenAI snapshot still needs an evaluation and a human approval for each prompt policy before it can be enabled. Retiring a snapshot requires a new registry entry and approval. Network failures and rate limits surface as provider unavailability and use the existing retry budget.

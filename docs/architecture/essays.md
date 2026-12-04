# Essay questions

`/{locale}/essays` lists approved essay prompts, and `/{locale}/essays/{prompt}` shows the statement and the criteria, the answer form and the learner's graded answers ([ADR 0025](../adr/0025-essay-grading.md)).

| Piece | Owner |
|---|---|
| Prompt format, line count, model messages, grade validation | `learning_domain::essay` |
| Prompts and approvals | `assessment.essay_prompt`, `essay_approval`, `approved_essay`; `catalog-check --essay` and `--approve-essay` |
| Grading model registry | `assessment.essay_grading_model`, which needs a `retrieval.generation_model_approval` with policy `essay-grading/1` |
| Learner reads and writes | `assessment.essay_list`, `read_essay`, `submit_essay` |
| Grading queue | `assessment.claim_essay_grading`, `finish_essay_grading`; the binary `essay-grading-worker` (`workers/generation`) |

## Configuration

- **Server:** `ESSAY_GRADING_MODEL` names the enabled model entry.
- **Worker:** reads `DATABASE_URL`, plus `ESSAY_GRADING_OLLAMA_ORIGIN` for Ollama models and/or `MATRIX_AI_API_KEY` for OpenAI snapshots.
- **Grants:**
  - the web login gets `EXECUTE` on the three learner functions;
  - a dedicated worker login gets `EXECUTE` on the two queue functions;
  - the author role gets `INSERT` on `essay_prompt`;
  - the reviewer role gets `INSERT` on `essay_approval`.
- **Local environment:** `infrastructure/dev/up.sh` registers an OpenAI snapshot (`ESSAY_OPENAI_SNAPSHOT`) when the key is set, and runs the worker.

Apply migration 0113.

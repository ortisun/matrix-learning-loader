# Conversation partner

`/{locale}/conversation` lists the role-play scenarios and the learner's sessions. `/{locale}/conversation/{session}` shows the thread with each correction marked in the learner's words, the composer, and a running summary beside the thread that is final once the session ends ([ADR 0027](../adr/0027-conversation-partner.md)).

| Piece | Owner |
|---|---|
| Scenarios, prompt, reply validation, summary, card text | `learning_domain::conversation` |
| Pinned model | `workspace.conversation_model` with a `conversation-partner/1` approval |
| Sessions, turns and queue | `workspace.conversation_session`, `workspace.conversation_turn`; `start_conversation`, `conversations`, `read_conversation`, `submit_conversation_turn`, `end_conversation`, `delete_conversation` |
| Transcription and replies | `workspace.claim_conversation_turn`, `finish_conversation_turn`; the binary `conversation-partner-worker` (`workers/generation`), which uses `OpenAi::transcribe` and the `GradingProvider` adapters |
| Flashcards from corrections | `memory.create_conversation_card`; `memory.card.conversation_turn_id` |
| Pages and forms | `apps/web/src/conversation_page.rs`, `apps/server/src/conversation.rs`; recording, read-aloud and refresh are the progressive enhancement `/conversation.js` |

## Configuration

- **Server:**
  - `CONVERSATION_MODEL` names the enabled model and enables starting sessions.
  - `SPEECH_TRANSCRIPTION_ENABLED=true` also shows the voice form.
- **Worker:**
  - `DATABASE_URL` is a login with `EXECUTE` on the two queue functions.
  - `CONVERSATION_OLLAMA_ORIGIN` points at Ollama for Ollama models.
  - `MATRIX_AI_API_KEY` enables OpenAI models and transcription.
  - Tests set `CONVERSATION_OPENAI_ORIGIN` to a loopback stand-in for transcription.
- **Grants:** the web login gets `EXECUTE` on the six learner functions and `memory.create_conversation_card`.

Apply migration 0115.

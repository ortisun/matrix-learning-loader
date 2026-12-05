# 0027 Role-play conversations with a pinned partner model

## Context

The design's conversation partner (*Idiomas*) lets a learner practise English or Portuguese in work situations: a sprint planning meeting, a post-incident review, a job interview, a support call. The learner answers by voice or by typing. The partner replies in the target language, translates its reply, points out one mistake and offers a few useful words. [ADR 0026](0026-speaking-coach.md) already records audio with consent and transcribes it with OpenAI `whisper-1`. The partner's spoken replies still need a decision.

## Decision

- **Scenarios.** `learning_domain::conversation::SCENARIOS` holds eight fixed role-plays: five in English and three in Portuguese.
  - Each scenario has a level, a setting, an opening line with its translation, and three hints.
  - A session stores the opening it showed.
- **Pinned model.** A session pins the model enabled in `workspace.conversation_model` when it starts.
  - The model is Ollama or a dated OpenAI snapshot.
  - It needs a `conversation-partner/1` approval in `retrieval.generation_model_approval`.
  - The server names the model with `CONVERSATION_MODEL`.
- **Turns.**
  - A turn is typed text, up to 2,000 characters, or a recording, up to 10 MB, that the learner consents to send to `whisper-1`.
  - One turn waits at a time, and a session holds at most 30 turns.
  - The `conversation-partner-worker` claims a turn under a five-minute lease and retries a provider failure once. It transcribes a recording in the target language, then sends the scenario, the last eight exchanges and the learner's words to the pinned model.
  - The learner's words travel as JSON data in the user message, and the system prompt tells the model to treat them as data.
  - The audio is deleted when the turn completes, fails, or is abandoned by ending the session.
- **Replies.** The model answers in a strict JSON schema: `reply`, `reply_translation`, an optional `correction` and up to three vocabulary items.
  - `parse_reply` drops a correction whose quote is not in the learner's words, or that changes nothing.
  - The database checks the shape again before it stores a reply.
- **Spoken replies.** The browser reads replies aloud with the Web Speech API (`speechSynthesis`), at normal speed or 0.75×. No audio is generated or stored on the server.
- **Flashcards.** The learner can turn a correction into one flashcard.
  - `memory.card.conversation_turn_id` becomes a third exact source beside an edition and a notebook mistake.
  - Deleting the session deletes its cards.
- **Summary.** Ending a session shows a summary with turns, voice turns, words, corrections and new vocabulary. Words per minute appears only after at least 30 seconds of recorded speech.
- **Learner control.** Sessions are private, and the learner can delete one at any time.

## Alternatives

- **Server-side text-to-speech, such as OpenAI TTS.** Natural voices, but it needs another provider call per turn and audio storage or streaming. The browser voices cost nothing and keep replies on the device; this can be revisited if their quality is a problem.
- **A real-time voice session, such as the OpenAI Realtime API.** It would feel more fluid, but it needs WebRTC or WebSockets, which the server-rendered pages do not use, and it would bypass the pinned-model approval and the queue's retry and audit trail.
- **Free-form topics.** Fixed scenarios keep prompts reviewable under one approval and give the learner a clear role.

## Consequences

- Voice quality and the available languages depend on the learner's browser and operating system. The read-aloud buttons stay hidden when speech synthesis is missing.
- A turn takes a few seconds; the page refreshes until the reply arrives.
- One learner's mistakes are visible only to that learner. Cards from corrections land in the same review queue as other cards.

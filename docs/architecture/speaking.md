# Speaking coach

`/{locale}/speaking` records or uploads a talk, and `/{locale}/speaking/{recording}` shows the analysis: words per minute, duration, pauses, the longest pause, fillers per minute, pace per 30 s with a dot where each filler starts, suggestions, and the transcript with fillers and pauses marked where they happened ([ADR 0026](../adr/0026-speaking-coach.md)).

| Piece | Owner |
|---|---|
| Measures, suggestions and the marked transcript | `learning_domain::speech` (`analyze`, `transcript`) |
| Recordings and queue | `workspace.speech_recording`; `submit_speech_recording`, `speech_recordings`, `read_speech_recording`, `delete_speech_recording` |
| Transcription | `workspace.claim_speech_transcription`, `finish_speech_transcription`; the binary `speech-transcription-worker` (`workers/generation`) calling `OpenAi::transcribe` |
| Pages and upload | `apps/web/src/speaking_page.rs`, `apps/server/src/speaking.rs`; in-browser recording is the progressive enhancement `/speaking.js` |

## Configuration

- **Server:** `SPEECH_TRANSCRIPTION_ENABLED=true` shows the upload form.
- **Worker:** needs `DATABASE_URL` (a login with `EXECUTE` on the two queue functions) and `MATRIX_AI_API_KEY`. Tests set `SPEECH_OPENAI_ORIGIN` to a loopback stand-in.
- **Grants:** the web login gets `EXECUTE` on the four learner functions.

Apply migration 0114.

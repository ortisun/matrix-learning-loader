# 0026 Coach speaking from timed transcriptions

## Context

The design's speaking coach (*Oratória e dicção*) listens to a learner's talk and shows pace, pauses and filler words with concrete advice. Measuring these needs a transcription with a timestamp per word. On 2026-12-04 the owner chose OpenAI `whisper-1` as the speech-to-text provider, with the learner's consent on every recording.

## Decision

- **Recording.** The learner records in the browser, or uploads an audio file when page script or `MediaRecorder` is unavailable, and consents to send that recording to OpenAI (`whisper-1`).
  - Recordings are private, up to 10 MB, in a format the model accepts (WebM, Ogg, MP4, MP3, WAV, M4A).
  - One recording waits at a time.
- **Transcription.**
  - The `speech-transcription-worker` binary claims a recording under a five-minute lease and calls `audio/transcriptions` with `response_format=verbose_json` and `timestamp_granularities[]=word`.
  - The worker builds the multipart request itself, so no new dependency is needed. It accepts only ordered, finite word times within the reported duration.
  - **The audio is deleted** when the transcription completes or fails; only the transcript and the timed words remain.
  - A provider failure is retried once.
- **Analysis.** `learning_domain::speech::analyze` is deterministic:
  - words per minute overall and per 30-second window;
  - filler words and phrases per language;
  - pauses of 1 s or longer, and long pauses of 3 s or longer.

  Suggestions follow fixed thresholds:
  - pace outside 120–160 words per minute;
  - more than 3 fillers per minute;
  - any long pause;
  - a swing of more than 50 words per minute between windows.

  At least 20 words are needed before any advice.
- **Learner control.** The learner can delete a recording and its transcript at any time.

## Alternatives

- **A local Whisper model.** Keeps audio on the machine but needs model setup and is slower. The owner preferred OpenAI.
- **Scoring with a language model.** Rejected for these measures: timestamps make them exact and explainable.

## Consequences

- `whisper-1` tends to omit some disfluencies, such as "um" and "ahn", so filler counts can be low.
- The conversation partner (Idiomas) builds on the same recording and transcription path, but needs its own decision on spoken replies.

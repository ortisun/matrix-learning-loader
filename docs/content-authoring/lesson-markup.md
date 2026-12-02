# Lesson markup and figures

Lesson bodies are plain text with a small markup. The renderer interprets only the forms below and shows anything else, including HTML, as text. Older lessons keep working: a short standalone line without closing punctuation becomes a section heading.

| Markup | Renders as |
|---|---|
| Blank line | Paragraph break |
| `## Title` / `### Title` | Section / subsection heading. `##` headings are numbered and form the "On this page" contents |
| `- item` / `1. item` | Unordered / ordered list item, one line each |
| `**bold**`, `*italic*`, `` `code` `` | Inline emphasis and code |
| `[label](https://…)` | External link, HTTPS only, opens in a new tab |
| `> [!KIND] Optional title` followed by `> text` lines | Callout. `KIND` is `NOTE`, `TIP`, `WARNING`, `EXAM`, `CAREER` or `DEEP-DIVE`; the body may contain paragraphs and lists |
| `\| a \| b \|` header, `\|---\|---\|` separator, then rows | Table |
| `![Alt text](asset:name.svg "Caption")` on its own line | Figure |
| Fenced block with a language such as ` ```yaml ` | Code block labelled with the language |
| Fenced ` ```flow ` block: caption line, then 2–8 `Step \| detail` lines | Step diagram |

The learner page adds the reading time, numbered section contents, a practice rail and a "Further reading" list built from the lesson's sources.

## Figures

Store figures as SVG files in the package's `assets/` directory, next to `lessons/`. Names use lowercase letters, digits, `-`, `_` and `.`, end in `.svg` and have at most 96 characters.

`catalog-check --lesson` reads every figure referenced by the body and validates it before storing it with the edition. A figure must be UTF-8 SVG with a `viewBox`, at most 256 KiB, and must not contain scripts, `foreignObject`, embedded documents or images, event attributes, external `href` values, external `url(...)` references, entities or `@import`. Bytes are stored once per SHA-256 in `content.asset` and attached by name in `content.lesson_asset`. A replay with identical bytes is accepted; different bytes under the same name conflict. An approved edition cannot gain figures, so its material stays fixed.

`GET /lesson-assets/{edition}/{name}` serves a figure through `content.read_lesson_asset`. Any signed-in session can read figures of approved editions in listed programs; catalog managers and content reviewers can also read draft figures for previews. Responses use `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; sandbox`, `X-Content-Type-Options: nosniff`, a private one-hour cache and the SHA-256 as `ETag`.

## Deployment

Apply migration 0092. Grant the web login `content.read_lesson_asset(text,uuid,text)` and the authoring login `content.attach_lesson_asset(uuid,text,text,bytea)`.

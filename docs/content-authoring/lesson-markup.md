# Lesson markup and figures

Lesson bodies are plain text with a small markup. The renderer interprets only the forms below and shows anything else, including HTML, as text. Older lessons keep working: a short standalone line without closing punctuation becomes a section heading.

| Markup | Renders as |
|---|---|
| Blank line | Paragraph break |
| `## Title` / `### Title` | Section / subsection heading. `##` headings are numbered and form the "On this page" contents |
| `- item` / `1. item` | Unordered / ordered list item, one line each |
| `**bold**`, `*italic*`, `` `code` `` | Inline emphasis and code. Bold, italic and link labels may contain code (`` **`exec` first** ``); headings and callout titles accept the same inline markup |
| `[label](https://…)` | External link, HTTPS only, opens in a new tab |
| `> [!KIND] Optional title` followed by `> text` lines | Callout. `KIND` is `NOTE`, `TIP`, `WARNING`, `EXAM` (shown as "Exam tip"), `CAREER` or `DEEP-DIVE`; the body may contain paragraphs, lists and code |
| `> text` lines that name no callout | Quotation: the words of a standard, a task or a report |
| `> [!PAUSE] Question` followed by `> answer` lines | A question shown in full, with its answer closed until the reader opens it |
| `: caption` on the line right after a code block, table, chart or simulation | Caption, one line, inline markup allowed. Each file of a tab group has its own. Figures and flows keep the caption in their own syntax |
| `> [!OBJECTIVES]` followed by `> - outcome` lines | Learning outcomes, shown in the lesson header as "By the end you will be able to" |
| `\| a \| b \|` header, `\|---\|---\|` separator, then rows | Table |
| `![Alt text](asset:name.svg "Caption")` on its own line | Figure, numbered by lesson on the learner page. The caption accepts inline markup |
| Fenced block with a language such as ` ```yaml ` | Code block labelled with the language, with line numbers, colouring for YAML, shell and JSON, and a copy button |
| Fence with a language and a file name, such as ` ```yaml policy.yaml ` | Code block labelled with the file name. Consecutive named blocks become one block with a tab per file |
| `# (1)` or `// (1)` at the end of a code line | Numbered marker on that line. An ordered list right after the block explains the markers in order |
| Fenced ` ```flow ` block: an optional title line, then 2–8 `Step \| detail` lines. The first line is a title only when it has no `\|`. Title, steps and details accept inline markup | Step diagram |
| Fenced ` ```simulation ` block: `rolling-update`, then `replicas`, `max-surge`, `max-unavailable` and `readiness` (`passes` or `fails`) as `key: value` lines | Interactive Deployment rolling-update simulation ([ADR 0014](../adr/0014-interactive-simulations.md)) |
| Fenced ` ```chart ` block: `bar`, `line` or `pie`, optional `title:` and `unit:` lines, then one `label, value` row per line | A chart drawn from the table, with its numbers kept in a table for screen readers |

The learner page lifts two parts of the body into the lesson header:

- **Lead.** When the body opens with a paragraph and has at least one `##` section, that first paragraph becomes the lead under the title. Write it as one or two sentences that say what the learner will understand or be able to do. A body without `##` sections keeps its paragraphs in place.
- **Objectives.** The first `> [!OBJECTIVES]` callout that contains a list becomes the outcomes box. Write each item as an observable action ("Write a policy that admits one source and port"). Other forms of the callout render in the text like any other callout.

```text
By default every Pod can reach every other Pod. This lesson shows when a Pod becomes isolated and how to admit one source.

> [!OBJECTIVES]
> - Explain when a Pod becomes isolated for ingress and egress.
> - Write a policy that admits a single source and port.

## The isolation model
…
```

The page also adds the reading time, the number of labs and practice questions, the curriculum version, numbered sections, a "Practice this lesson" list, a "Further reading" list built from the lesson's sources and links to the previous and next lessons. The [course outline](../architecture/learner-interface.md#lesson-page) numbers modules and lessons from the curriculum inventory.

## Code

File names in fences use letters, digits, `.`, `_`, `-` and `/`, up to 80 characters. Write one fence per file and nothing between them to show them as tabs:

````text
```yaml allow-checkout.yaml
spec:
  podSelector:
    matchLabels:
      tier: payments # (1)
  policyTypes:
  - Ingress # (2)
```
```yaml default-deny.yaml
spec:
  podSelector: {}
```

1. The protected Pods, always in the policy's namespace.
2. State the policy type explicitly.
````

Markers, line numbers and the copy button are drawn by the page, so the copied text is exactly the code without the marker comments. Use markers only where the explanation helps; a list after a block without markers stays an ordinary list.

In a `bash`, `sh` or `console` block without a file name, the copy button copies only what the reader types: it leaves out comments, prompts and outputs, because an interactive zsh runs a `#` as a command. A `#` inside quotes or a here-document stays. A named file is copied whole.

## Formulas

A `formula` fence typesets mathematics as MathML. Each line of the fence is one line of the derivation. Use it whenever a fraction, a sum or an exponent carries the idea; keep `text` for tables of numbers, layouts and sketches. The caption line follows the fence as usual.

````text
```formula
P &= sum_{t=1}^{n} {F_t}/{(1 + y)^t}
"mudança"/"preço" &≈ −{1}/{1 + y} · {@new{sum_{t} t · PV_t}}/{P} · h
```
: The highlighted sum is the balance point of the ruler.
````

| Notation | Result |
| --- | --- |
| `{a}/{b}` | A stacked fraction. A plain `/` stays on the line |
| `x^2`, `x^{t+1}`, `x_t`, `x_{t+1}` | Superscript and subscript |
| `sum_{t=1}^{n}`, `prod_{…}^{…}` | Sum and product with limits above and below |
| `sqrt{…}` | Square root |
| `"words"` | Upright text. A name of two or more letters is upright too; a single letter is a variable |
| `40 "ms"` | A number and its unit: the space before the quoted word is kept |
| `&=` | Lines the rows up at the sign |
| `@new{…}`, `@bad{…}`, `@old{…}` | The green, orange and grey of the lesson's figures |

Unbalanced braces make the block show as code, and `every_package_lesson_renders_without_leftover_markup` fails.

## Simulations

A simulation fence runs a deterministic engine, so the lesson shows the complete scenario as numbered steps even without JavaScript; on the learner page the steps appear one at a time and the learner can change the parameters. Defaults are 4 replicas, `max-surge: 1`, `max-unavailable: 1` and `readiness: passes`. Replicas go from 1 to 10; `max-surge` and `max-unavailable` cannot both be 0 or exceed the replicas. An invalid block shows as code. Say in the text what the model leaves out: Pods become ready in one step and nothing runs on a cluster.

````text
```simulation
rolling-update
replicas: 4
max-surge: 1
max-unavailable: 0
readiness: fails
```
````

### NetworkPolicy

A `network-policy` simulation lists namespaces, Pods, the destination and the policies; the page shows, for every other Pod, whether a request to the destination's port is allowed and why, and the learner switches policies on and off. Policies follow the Kubernetes ingress rules: a Pod is isolated once a policy selects it, policies only add permissions, a Pod selector alone means the policy's namespace, selectors in one peer combine with AND and separate peers with OR.

````text
```simulation
network-policy
namespace: observability team=obs
pod: shop/payments tier=payments
pod: shop/checkout tier=checkout
pod: observability/prometheus app=prometheus
target: payments 8443
policy: shop/default-deny on * off
policy: shop/allow-checkout on tier=payments from pods tier=checkout port 8443
policy: shop/allow-observability on tier=payments from namespaces team=obs off
policy: shop/allow-scraper on tier=payments from namespaces team=obs pods app=prometheus or pods tier=checkout port 9090
```
````

Selectors are `*` or `key=value[,key=value]`. A policy line without `from` only isolates; `from all` admits every source; `port N` may repeat; `off` starts the policy switched off; lines with the same policy name add rules. At most 8 policies and 12 Pods.

## Charts

A chart fence draws a small table as bars, a line or a pie. Lessons and notebook notes both accept it. Put the kind on the first line, then optional `title:` and `unit:` lines, then one row per line. A comma, semicolon or tab separates the label from the value. A label may contain commas when a semicolon or tab separates the value, and `10,5` after a comma reads as 10.5. A chart holds 1 to 24 rows, labels of up to 60 characters, a title of up to 120 and a unit of up to 12. Pie slices must be positive. An invalid block shows as code.

````text
```chart
bar
title: CKA exam weights
unit: %
Troubleshooting, 30
Cluster architecture, 25
Services and networking, 20
```
````

## Figures

Store figures as SVG files in the package's `assets/` directory, next to `lessons/`. Names use lowercase letters, digits, `-`, `_` and `.`, end in `.svg` and have at most 96 characters.

Draw on a transparent background and assume light paper: the lesson page shows figures through `<img>`, where `currentColor` resolves to black, inside a frame that stays light in every theme. Never fill the canvas with a dark background or use white or very light text. Check a new figure on the learner page before submitting it.

`catalog-check --lesson` reads every figure referenced by the body and validates it before storing it with the edition. A figure must be UTF-8 SVG with a `viewBox`, at most 256 KiB, and must not contain scripts, `foreignObject`, embedded documents or images, event attributes, external `href` values, external `url(...)` references, entities or `@import`. Bytes are stored once per SHA-256 in `content.asset` and attached by name in `content.lesson_asset`. A replay with identical bytes is accepted; different bytes under the same name conflict. An approved edition cannot gain figures, so its material stays fixed.

`GET /lesson-assets/{edition}/{name}` serves a figure through `content.read_lesson_asset`. Any signed-in session can read figures of approved editions in listed programs; catalog managers and content reviewers can also read draft figures for previews. Responses use `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; sandbox`, `X-Content-Type-Options: nosniff`, a private one-hour cache and the SHA-256 as `ETag`.

## Deployment

Apply migration 0092. Grant the web login `content.read_lesson_asset(text,uuid,text)` and the authoring login `content.attach_lesson_asset(uuid,text,text,bytea)`.

# Authoring guide: CKA, CKAD and CKS packages

This guide is the contract for the English Kubernetes certification packages under `content/programs/cncf/{cka,ckad,cks}`. Every file must import with `catalog-check` and render with the lesson renderer described below.

## Purpose and voice

Write for learning and for a career, not only for the exam. Each objective teaches the Kubernetes skill **and** the underlying computing foundations a professional needs to reason about it: networking layers, TCP/IP, DNS, DHCP, routing, NAT, iptables and nftables, TLS, X.509 certificates and PKI, HTTP, load balancing, Linux processes, namespaces, cgroups, filesystems, systemd, container images and OCI, storage, consensus and etcd, security models and similar. Put a foundation in the objective where it matters most, and link back to it from related lessons instead of repeating it.

- Original prose only. Never copy exam questions, braindumps or documentation paragraphs. Quote at most one short sentence when exact wording matters, and cite it.
- Explain *why* before *how*. Use mental models, analogies that hold up, failure modes, history where it clarifies, and what a senior engineer checks in production.
- Be precise and current for Kubernetes v1.37. Prefer `kubectl` and API field names exactly as documented. Flag anything version-dependent.
- Write in clear US English, second person, active voice. Define a term the first time it appears.

## Files and identifiers

| Kind | Path | Identity |
|---|---|---|
| Curriculum | `coverage.json` | Pinned official PDF; do not edit |
| Lesson | `lessons/<lesson-id>.en-US.json` | `lesson` + `revision` + `locale` |
| Practice question | `questions/<question-id>.en-US.json` | `prompt.id` + `revision` + `locale` |
| Flashcard deck | `flashcards/<deck-id>.en-US.json` | `deck` + `revision` + `locale` |
| Kubernetes lab | `labs/<lab-id>.json` | `id` + `version` |
| Figure | `assets/<objective>-<name>.svg` | File name |

IDs are lowercase kebab-case, unique within the program, at most 64 characters. Use `revision: 1` for new material. In `cks`, an existing lesson gets a new file with the next revision number.

## Lessons

```json
{
  "program": "cka",
  "curriculum_version": "1.37",
  "objective": "networking-6",
  "lesson": "dns-from-first-principles",
  "revision": 1,
  "locale": "en-US",
  "title": "DNS from first principles to CoreDNS",
  "body": "…lesson markup…",
  "sources": ["https://kubernetes.io/docs/…", "https://www.rfc-editor.org/rfc/rfc1034"]
}
```

Each objective has one **core lesson** for the competency and, where useful, **foundation lessons** (for example `tls-and-x509-foundations` under the certificate objective). Aim for 3,000–7,000 words in a core lesson and 2,000–5,000 in a foundation lesson. `sources` lists 2–12 authoritative HTTPS references: kubernetes.io, the Kubernetes GitHub organization, CNCF projects, RFCs, the Linux man pages, OCI specifications, vendor-neutral standards bodies. The first source of a core lesson is the pinned curriculum PDF.

### Lesson structure

1. A short hook: the real problem this solves.
2. A `> [!OBJECTIVES]` list of 3–5 observable outcomes (shown in the lesson header).
3. Foundations sections that build the mental model.
4. Kubernetes sections with annotated YAML and commands.
5. `## Hands-on walkthrough` with commands and expected output.
6. `## Troubleshooting` with symptoms, causes and checks.
7. `## In production` with operational and career guidance.
8. `## Exam notes` with what the CKA/CKAD/CKS task usually expects and time-saving commands.
9. `## Check your understanding` with 3–5 open questions (answers belong in the flashcards).

Every lesson has at least one figure and at least two inline links to official documentation.

### Lesson markup

The body is plain text with this markup. Nothing else is interpreted; HTML is shown as text.

| Markup | Renders as |
|---|---|
| Blank line | Paragraph break |
| `## Title` / `### Title` | Section / subsection heading; `##` headings form the table of contents |
| `- item` / `1. item` | Unordered / ordered list item (one line each, no nesting) |
| `**bold**`, `*italic*`, `` `code` `` | Inline emphasis and code |
| `[label](https://…)` | External link (HTTPS only), opens in a new tab |
| `> [!NOTE] Optional title` followed by `> text` lines | Callout. Kinds: `NOTE`, `TIP`, `WARNING`, `EXAM`, `CAREER`, `DEEP-DIVE` |
| `\| a \| b \|` rows with a `\|---\|---\|` separator after the header | Table |
| `![Alt text](asset:file.svg "Caption")` on its own line | Figure from `assets/` |
| Fenced block with a language (` ```yaml `, ` ```bash `, ` ```console `, ` ```text `, ` ```json `) | Code block with a language label |
| Fenced ` ```flow ` block: a caption line, then 2–8 `Step \| detail` lines | Step diagram |
| The first paragraph before the first `##` section | The lesson's lead, shown under the title |
| `> [!OBJECTIVES]` followed by `> - outcome` lines | The "By the end you will be able to" box in the lesson header; use it instead of a `## Learning goals` section |
| Fence with a language and a file name: ` ```yaml deployment.yaml ` | Code block labelled with the file; consecutive named fences become tabs |
| `# (1)` at the end of a code line, then an ordered list after the block | Numbered markers explained by the list |
| ` ```simulation ` fence (`rolling-update` or `network-policy`) | Interactive simulation; see `docs/content-authoring/lesson-markup.md` |

### Figures

Figures are hand-authored SVG files in `assets/`, referenced by `asset:` name.

- `viewBox` required; width 640–960 units; readable at 360 px wide.
- No `<script>`, `<foreignObject>`, event attributes, external `href`/`xlink:href`, external fonts or embedded raster images. Internal `#id` references are allowed.
- Use `currentColor` and a restrained palette that works on light and dark backgrounds: `#2f6fde` (accent), `#0f8a6a` (positive), `#c2410c` (warning), `#6b7280` (muted). Text uses `font-family="system-ui, sans-serif"`, at least 13 units.
- Every figure must have a meaningful alt text and caption in the lesson. At most 256 KiB.

## Practice questions

Use the existing single-choice format (see `content/programs/cncf/cks/questions/role-scope.en-US.json`). Write 4–6 questions per objective. Each is a realistic scenario with 3–5 plausible options, exactly one correct; feedback explains why the answer is right and why the distractors fail. Include questions on foundations, not only Kubernetes syntax. `references` lists 1–3 HTTPS sources.

## Flashcard decks

```json
{
  "program": "cka",
  "curriculum_version": "1.37",
  "objective": "networking-6",
  "deck": "dns-coredns",
  "revision": 1,
  "locale": "en-US",
  "title": "DNS and CoreDNS",
  "cards": [
    {"id": "ndots", "front": "What does ndots:5 in a Pod's resolv.conf change?", "back": "Names with fewer than five dots are tried against each search domain before being resolved as absolute names.", "references": ["https://kubernetes.io/docs/concepts/services-networking/dns-pod-service/"]}
  ]
}
```

One deck per objective with 15–30 cards. Each card tests one idea: definitions, commands, field names, defaults, cause-and-effect and foundations. `front` ≤ 300 characters, `back` ≤ 800 characters, plain text with inline `` `code` `` allowed. Card IDs are unique within the deck.

## Kubernetes labs

Labs run in a disposable kind cluster. The learner uses a terminal with `kubectl`, and the provider grades the resulting cluster state. Write at least one lab per objective where a cluster task makes sense.

```json
{
  "format": "kubernetes-task/v1",
  "id": "cka-coredns-stub-domain",
  "version": 1,
  "program": "cka",
  "objective": "networking-6",
  "title": "Forward a private zone with CoreDNS",
  "instructions": "…markdown-free task text, 1–3 short paragraphs…",
  "source": "https://kubernetes.io/docs/tasks/administer-cluster/dns-custom-nameservers/",
  "ttl_seconds": 1800,
  "cluster": {"nodes": 1, "access": "cluster-admin"},
  "setup": [
    {"apply": "apiVersion: v1\nkind: Namespace\nmetadata:\n  name: dns-lab\n"},
    {"kubectl": ["-n", "dns-lab", "create", "deployment", "web", "--image=registry.k8s.io/e2e-test-images/agnhost:2.53", "--", "/agnhost", "netexec"]}
  ],
  "checks": [
    {"id": "replicas", "description": "web runs three replicas", "points": 40, "type": "jsonpath", "resource": "deployment/web", "namespace": "dns-lab", "path": "{.spec.replicas}", "equals": "3"},
    {"id": "ready", "description": "all replicas are ready", "points": 30, "type": "ready", "resource": "deployment/web", "namespace": "dns-lab"},
    {"id": "resolves", "description": "web.dns-lab resolves from another namespace", "points": 30, "type": "exec", "namespace": "default", "image": "registry.k8s.io/e2e-test-images/agnhost:2.53", "command": ["nslookup", "web.dns-lab.svc.cluster.local"], "expect_exit": 0}
  ],
  "solution": [
    {"kubectl": ["-n", "dns-lab", "scale", "deployment/web", "--replicas=3"]}
  ]
}
```

- `cluster.nodes` is 1 or 2. `cluster.access` is `namespace` (the learner's kubeconfig is limited to the namespaces created in `setup`) or `cluster-admin`.
- `setup` and `solution` steps: `apply` (one YAML document stream), `kubectl` (argument list without `kubectl`), or `node_shell` (`{"node": "control-plane"|"worker", "script": "…"}` run as root on that kind node).
- Check types:
  - `jsonpath`: `resource`, `namespace` (omit for cluster-scoped), `path` (kubectl JSONPath), and one of `equals`, `contains`, `matches` (RE2).
  - `exists` / `absent`: `resource`, `namespace`.
  - `ready`: a Deployment, StatefulSet, DaemonSet or Pod is fully ready.
  - `can_i`: `as` (user or `system:serviceaccount:ns:name`), `verb`, `resource`, `namespace`, `expect` (`true`/`false`).
  - `exec`: runs `command` in a temporary Pod using `image` in `namespace`; `expect_exit` and optional `stdout_contains`.
  - `node_file`: `node`, `path`, `exists` (`true`/`false`) and optional `contains`.
- Points across checks total exactly 100. The reference `solution` must reach 100 from the `setup` state, and the untouched `setup` state must score below 50.
- Images: only `registry.k8s.io/…` and `docker.io/library/…` with an explicit tag.

### Verify a lab before review

Every lab must pass on a real cluster before it is submitted:

```sh
cargo build --locked -p kind-rbac-lab --bin kind-task-lab
target/debug/kind-task-lab verify content/programs/cncf/cka/labs/<lab-id>.json
```

The command creates a disposable kind cluster, applies the setup, requires a score below 50, applies the reference solution, requires 100 and deletes the cluster. Unit tests also validate every lesson, deck and lab file in the packages (`cargo test -p learning-domain`, `cargo test -p learning-web --features ssr`).

## Reference package

`workloads-1` in `cka` is the reference objective: the lesson `rolling-updates-and-rollbacks`, five questions, the `rolling-updates` deck and the `cka-rollout-recovery` lab. Match its depth, structure and tone.

## Quality checklist

- Accurate for v1.37, with every command and field checked against the cited documentation.
- Foundations explained deeply enough that a learner could teach them.
- At least one figure, one table or flow, one hands-on walkthrough, troubleshooting, production and exam notes in each core lesson.
- Questions, flashcards and labs aligned with the lesson they support.

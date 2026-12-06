# 0031 BPMN 2.0 process modeler

## Context

The master prompt lists BPMN among the diagrams a learner must be able to draw (sections 16.2 and 16.4). Draw.io offers BPMN 2.0 shapes, now enabled in its sidebar, but a Draw.io document is a picture of a process: it stores `mxGraphModel` cells, not BPMN semantics. A learner studying process modeling, or a concurso syllabus that covers BPMN, needs the standard model: events, activities, gateways, flows, pools and lanes with their BPMN types and properties, saved as BPMN 2.0 XML that other modelers and process engines open.

## Decision

BPMN becomes a third drawing provider, `bpmn`, beside Excalidraw and Draw.io, for lesson drawings and notebook drawings.

- **Editor.** `integrations/bpmn` bundles the bpmn.io modeler (`bpmn-js` 18.33.1) with its properties panel (`bpmn-js-properties-panel` 5.65.4, BPMN properties only: name, id, documentation, conditions, timers, messages, signals, errors, escalations, multi-instance). It is built with Vite and served by nginx from its own origin with the same CSP as the Excalidraw wrapper, so the editor code never shares the platform's host or session cookie. Labels are translated to Brazilian Portuguese by a `translate` module; labels outside it stay in English.
- **Protocol.** The wrapper speaks the Excalidraw messages (`init`, `load`, `loaded`, `serialize`, `save`) with the BPMN XML as the document, so `integrations/bridge.js` and the revision-checked save form are unchanged. An unreadable document leaves saving off, so it is never overwritten with an empty model.
- **Validation.** The server accepts a document when it is well-formed XML without a DTD whose root is the `definitions` element of the BPMN 2.0 model namespace and holds a process or a collaboration. A new drawing starts from one start event with its diagram interchange. Downloads are `.bpmn` files.
- **Storage.** Migration 0119 widens the provider check of `workspace.diagram_revision` and `workspace.drawing`. Generated evidence maps keep Excalidraw and Draw.io: a map of a claim and its citation is not a process.
- **Deployment.** `BPMN_ORIGIN` names the editor, under the same rules as the other two (a different host from the platform, HTTPS outside loopback, path `/`).

## Alternatives

- **Draw.io's BPMN shapes only.** Already enabled; kept for quick sketches. Rejected as the only option: no BPMN semantics, no properties, no BPMN XML.
- **Camunda Modeler or another desktop tool.** Rejected: it does not run in the platform's frame and would keep the learner's models outside the notebook.
- **Converting between Draw.io and BPMN XML.** Rejected: the master prompt forbids lossy automatic conversion between native formats.

## Consequences

The bpmn.io license requires the bpmn.io watermark to stay visible in the canvas; the wrapper keeps it. The bundle is about 1.8 MB, served by the editor's own container. Upgrading `bpmn-js` or the properties panel means checking the Portuguese labels against the new source strings. The browser check appends a task to the start event from the context pad, saves, reopens and downloads the model.

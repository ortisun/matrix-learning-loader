# Self-hosted lesson diagram editors

Build the Excalidraw and BPMN wrappers with their lock files, then start the three editors on independent loopback origins.

```sh
npm ci --ignore-scripts --prefix integrations/excalidraw
npm run build --prefix integrations/excalidraw
npm ci --ignore-scripts --prefix integrations/bpmn
npm run build --prefix integrations/bpmn
docker compose -f infrastructure/editors/compose.yaml up -d --build
```

Start learning-server with EXCALIDRAW_ORIGIN=http://localhost:8091, DRAWIO_ORIGIN=http://localhost:8092 and BPMN_ORIGIN=http://localhost:8093. Visit the platform at http://127.0.0.1:3000. The host distinction isolates the platform's host-only session cookie from both editor services. Set PLATFORM_ORIGIN before starting Compose if the parent application uses a different origin. Production deployments need separate HTTPS hostnames, restricted editor egress, TLS termination and their own reviewed frame policies. Keep PostgreSQL credentials exclusively in the platform process.

The diagram page requires an active session and an approved lesson edition. The editor appears inside a sandboxed frame. The bridge validates both the sending window and the configured origin, loads the native scene using the provider protocol and submits an explicitly saved document using the scoped form token. The Excalidraw wrapper bundles the official npm editor, React and local fonts. Its static host restricts connections and assets through CSP. Draw.io uses its official Docker distribution and JSON embed protocol. Editor code and third-party iframe interoperability are isolated from Rust authorization, revision control and persistence.

Draw.io opens with the shape libraries for the subjects taught here: general, basic, arrows, flowchart, UML (sequence and state diagrams), entity relationship, BPMN 2.0, C4, Kubernetes, AWS, Azure, Google Cloud, networking (2025), data flow and threat modelling. The list is `DRAWIO_LIBRARIES` in `apps/server/src/diagrams.rs`; Draw.io ignores unknown keys, so check a new key against the pinned image (BPMN is `bpmn2`). The learner can add other libraries from "More shapes".

The BPMN wrapper ([ADR 0031](../../docs/adr/0031-bpmn-modeler.md)) bundles the bpmn.io modeler and its BPMN properties panel, speaks the Excalidraw messages with BPMN 2.0 XML as the document and keeps the bpmn.io watermark visible as its license requires. The server accepts a document whose root is the BPMN 2.0 `definitions` element with a process or a collaboration, and downloads it as a `.bpmn` file.

The drawing page is a workspace: a bar with the title, save, download and a full screen button above the editor, which fills the rest of the window. Full screen covers the screen with the bar and the editor through the Fullscreen API, or the window where the API is missing; Esc or the button leaves it. A save made while expanded reopens the page expanded once, filling the window, since a browser enters real full screen only on a click. The logic is in `integrations/bridge.js`.

The current lesson workspace offers one drawing per editor, author, tenant and lesson edition. Each changed save appends a PostgreSQL revision. An identical retry reuses the existing revision. Concurrent writes to the same revision key are arbitrated by the database. A stale write returns 409 with the submitted drawing available for review. Download retrieves the exact saved UTF-8 document with an attachment disposition. Document size is capped at four MiB. Uncompressed and compressed Draw.io pages are parsed with node, page and inflated-size bounds. Database policies scope all revisions to the authenticated tenant and author.

## Reproduce the browser check

Follow the web experiment build steps and build the Excalidraw wrapper above. Run:

```sh
VERIFY_EDITORS=1 infrastructure/web/verify.sh
```

The harness builds the static editor image and starts both editors on ephemeral loopback ports. It exercises the real editors, tests access with two accounts, and checks native download, stale writes and invalid input. Private fixture data and database containers are removed on exit.

The Library generation drill can also start both editors with `VERIFY_GENERATED_DIAGRAM_EDITORS=1`. It creates a native evidence map from a cited draft, opens it in each editor and saves a second revision. The retry and conflict checks compare that revision with the downloaded native file. [Generated maps and scoped grants](../../docs/architecture/generated-diagrams.md#deployment-and-verification)

The Rust provider validator handles native scene envelopes. Content sanitization of generated SVG previews, image attachment quotas, multi-document libraries, autosave, offline diagram recovery and administrative editor deployment hardening remain separate release requirements.

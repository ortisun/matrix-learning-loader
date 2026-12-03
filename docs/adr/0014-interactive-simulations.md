# 0014 Run lesson simulations as deterministic Rust engines

## Context

The design canvas places interactive simulations inside lessons: a Deployment rolling update that the learner steps through, changing replicas, `maxSurge`, `maxUnavailable` and a failing readiness probe, and a NetworkPolicy model where the learner switches policies on and off and sends a request from a chosen source. Laboratories already run real clusters on kind, but they are slow to start, cost resources and are graded; a simulation is for building the mental model in seconds, inside the reading flow. [Laboratories](0011-kubernetes-authorization-laboratory.md)

## Decision

A simulation is a small deterministic engine in the `learning_domain::simulation` module, one per kind (`rolling-update`, `network-policy`). An engine takes the scenario's parameters and returns the complete sequence of states with an explanation for each step, or the evaluated outcome for each source; it has no clock, randomness or I/O, so the same input always gives the same steps and unit tests pin the behaviour against the Kubernetes documentation.

Authors embed a simulation in a lesson with a fenced block whose language is `simulation` and whose first line names the kind, followed by the starting parameters as `key: value` lines. The lesson parser validates them against the engine; an unknown kind or invalid parameters render as a code block, like any other unrecognised fence.

The server renders the starting scenario completely, as a numbered list of steps (or the table of sources and outcomes), so the lesson is useful without JavaScript and the text can be highlighted. On the learner page, the lesson's WASM module mounts the same engine and replaces that list with controls (parameters, step forward and back, prediction before advancing) that recompute the steps locally. Nothing is stored and nothing is sent to the server; simulations are not graded and are not evidence for readiness.

## Alternatives

- JavaScript components per simulation, as in the design prototype. Rejected: the project keeps first-party interaction logic in Rust, and the server could not render or test the same behaviour.
- Running simulations against a kind cluster. Rejected for this purpose: start-up takes minutes and the model would be hidden behind real controller timing; laboratories keep that role.
- Generic scripting in content packages. Rejected: arbitrary author code in the browser needs a sandbox and review process the project does not have.

## Consequences

Each new kind of simulation is Rust code reviewed like any other module, so authors cannot add one by content alone. Engines simplify reality (for example, Pods become ready in one step), and each lesson must say what the simulation leaves out. The WASM bundle grows with each engine.

# ADR 0003 — Separate terminal transport from runtime authority

Accepted for the browser terminal implementation.

A learner needs a terminal in a laboratory whose owner, runtime and deadline the platform can verify. A socket handling browser input and terminal output has a different privilege profile from the execution host. Giving the public web or gateway process an engine socket would give it access beyond the learner's attempt.

Keep PostgreSQL as the authority for ticket consumption, ownership, runtime identity and the writer lease. The gateway handles the browser transport without an engine socket. A broker on the execution host redeems the opaque capability through a restricted authority and opens the fixed shell in the registered container. The broker validates the runtime and isolation profile before attaching. The lab worker retains responsibility for capture and evaluation. Gate the broker's input when the attempt enters capture. Grading reads the durable snapshot after capture, including after runtime cleanup.

The shared `terminal-protocol` crate defines Rust transport types for native and WebAssembly callers. It has no web framework, engine or database dependencies. Ticket, lease and runtime records live in the existing `simulation` schema. Separate gateway and broker processes add deployment and cross-process failure cases. Their acceptance drill must verify admission, revocation, reconnection, cleanup and delivery with real isolated runtimes.

The protocol and database authority are implemented. The HTTP and WebSocket adapters, broker, runtime registration path, and full browser acceptance are separate delivery steps. [Browser terminal architecture](../architecture/lab-terminal.md)

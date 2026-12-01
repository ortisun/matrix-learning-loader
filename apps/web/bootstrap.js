// Interoperability entry point for the generated wasm-bindgen module.
import init, { hydrate } from "/pkg/learning_web.js";
await init();
hydrate();
if (document.querySelector("#diagram-editor")) await import("/editor-bridge.js");

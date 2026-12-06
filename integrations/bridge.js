// Translate native editor messages to the existing revision-checked HTML form.
const frame = document.querySelector("#diagram-editor");
const form = document.querySelector("#diagram-form");
const native = form.elements.document;
const url = new URL(frame.dataset.editor);
const drawio = frame.dataset.provider === "drawio";
const command = value => frame.contentWindow.postMessage(JSON.stringify(value), url.origin);
const button = document.querySelector("#serialize-diagram");
let ready = false;
let exportRequested = false;
let serialized = false;
// Only the editor's own document is saved: submitting any other way (Enter in
// a notebook drawing's title) asks the editor for its document first.
form.addEventListener("submit", event => {
  if (serialized) return;
  event.preventDefault();
  if (!button.disabled) button.click();
});
window.addEventListener("message", event => {
  if (event.origin !== url.origin || event.source !== frame.contentWindow ||
      typeof event.data !== "string" || event.data.length > 12 * 1024 * 1024) return;
  let msg;
  try { msg = JSON.parse(event.data); } catch { return; }
  if (!msg || typeof msg !== "object") return;
  if (msg.event === "init") {
    ready = true;
    command(drawio ? {action:"load", xml:JSON.parse(native.value)} : {action:"load", document:JSON.parse(native.value)});
    if (drawio) button.disabled = false;
  } else if (ready && msg.event === "loaded" && button) {
    button.disabled = false;
  } else if (ready && (msg.event === "save" || (drawio && exportRequested && msg.event === "export" && msg.format === "xml"))) {
    const data = drawio ? msg.xml : msg.document;
    if (typeof data !== "string" || !data.length) return;
    exportRequested = false;
    native.value = JSON.stringify(data);
    serialized = true;
    form.requestSubmit();
  }
});
button.addEventListener("click", () => {
  exportRequested = true;
  command(drawio ? {action:"export", format:"xml"} : {action:"serialize"});
});
frame.src = url.href;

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

// Full screen (the drawing workspace): the bar and the editor fill the screen
// through the Fullscreen API, or the window where the API is missing (iOS).
// Saving reloads the page, so a workspace saved while expanded reopens
// expanded once: the browser only enters real full screen on a click, so it
// then fills the window.
const workspace = document.querySelector("#drawing-workspace");
const expand = document.querySelector("#drawing-expand");
if (workspace && expand) {
  const remembered = "drawing-expanded-on-save";
  const label = expand.querySelector("span");
  const show = expanded => {
    workspace.dataset.expanded = String(expanded);
    document.documentElement.classList.toggle("drawing-expanded", expanded);
    expand.setAttribute("aria-pressed", String(expanded));
    label.textContent = expanded ? expand.dataset.exit : expand.dataset.enter;
  };
  const leave = () => {
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    show(false);
    expand.focus();
  };
  expand.addEventListener("click", () => {
    if (workspace.dataset.expanded === "true") return leave();
    show(true);
    workspace.requestFullscreen?.({navigationUI: "hide"}).catch(() => {});
    frame.focus();
  });
  // Esc in the browser's full screen exits it; keep the workspace in step.
  document.addEventListener("fullscreenchange", () => {
    if (!document.fullscreenElement && workspace.dataset.expanded === "true") show(false);
  });
  // Esc while the focus is on the page (not inside the editor) also leaves.
  document.addEventListener("keydown", event => {
    if (event.key === "Escape" && workspace.dataset.expanded === "true") leave();
  });
  form.addEventListener("submit", () => {
    if (serialized && workspace.dataset.expanded === "true") sessionStorage.setItem(remembered, "1");
  });
  if (sessionStorage.getItem(remembered) === "1") {
    sessionStorage.removeItem(remembered);
    show(true);
  }
  expand.hidden = false;
}

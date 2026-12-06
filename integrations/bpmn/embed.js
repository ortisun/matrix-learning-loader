// BPMN 2.0 modeler (ADR 0031) inside the platform's sandboxed frame. It speaks
// the same messages as the Excalidraw wrapper: init, load, loaded, serialize
// and save, with the standard BPMN 2.0 XML as the document.
import BpmnModeler from "bpmn-js/lib/Modeler";
import {BpmnPropertiesPanelModule, BpmnPropertiesProviderModule} from "bpmn-js-properties-panel";
import "bpmn-js/dist/assets/diagram-js.css";
import "bpmn-js/dist/assets/bpmn-js.css";
import "bpmn-js/dist/assets/bpmn-font/css/bpmn-embedded.css";
import "@bpmn-io/properties-panel/dist/assets/properties-panel.css";
import "./embed.css";
import portuguese from "./pt-br.js";

const parentOrigin = new URL(document.referrer).origin;
const language = new URLSearchParams(location.search).get("lang") === "pt-BR" ? "pt-BR" : "en";
document.documentElement.lang = language;

// diagram-js asks this service for every label; unknown ones stay in English.
function translate(template, replacements = {}) {
  const text = (language === "pt-BR" && portuguese[template]) || template;
  return text.replace(/{([^}]+)}/g, (_, key) => replacements[key] ?? `{${key}}`);
}

const modeler = new BpmnModeler({
  container: "#canvas",
  propertiesPanel: {parent: "#properties"},
  additionalModules: [
    BpmnPropertiesPanelModule,
    BpmnPropertiesProviderModule,
    {translate: ["value", translate]},
  ],
});
let loaded = false;

function post(message) { parent.postMessage(JSON.stringify(message), parentOrigin); }

function problem(text) {
  const element = document.getElementById("problem");
  element.textContent = text;
  element.hidden = false;
}

window.addEventListener("message", async event => {
  if (event.source !== parent || event.origin !== parentOrigin || typeof event.data !== "string") return;
  let data;
  try { data = JSON.parse(event.data); } catch { return; }
  if (data.action === "load" && typeof data.document === "string" && !loaded) {
    loaded = true;
    try {
      await modeler.importXML(data.document);
      modeler.get("canvas").zoom("fit-viewport", "auto");
      post({event: "loaded"});
    } catch {
      // Saving stays off, so an unreadable document is never overwritten.
      problem(translate("This file is not a BPMN 2.0 diagram this editor can open."));
    }
  } else if (data.action === "serialize" && loaded) {
    try {
      const {xml} = await modeler.saveXML({format: true});
      post({event: "save", document: xml});
    } catch {
      problem(translate("The diagram could not be saved. Check the highlighted elements."));
    }
  }
});
post({event: "init"});

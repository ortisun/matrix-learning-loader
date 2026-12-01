import React from "react";
import {createRoot} from "react-dom/client";
import {Excalidraw, MainMenu, serializeAsJSON} from "@excalidraw/excalidraw";
import "@excalidraw/excalidraw/index.css";

window.EXCALIDRAW_ASSET_PATH = "/";
const parentOrigin = new URL(document.referrer).origin;
const language = new URLSearchParams(location.search).get("lang") === "pt-BR" ? "pt-BR" : "en";
const root = createRoot(document.getElementById("editor"));
let editor;
function post(message) { parent.postMessage(JSON.stringify(message), parentOrigin); }

window.addEventListener("message", event => {
  if (event.source !== parent || event.origin !== parentOrigin || typeof event.data !== "string") return;
  let data;
  try { data = JSON.parse(event.data); } catch { return; }
  if (data.action === "load" && typeof data.document === "string" && !editor) {
    const scene = JSON.parse(data.document);
    root.render(<Excalidraw initialData={scene} langCode={language} excalidrawAPI={api => { editor = api; post({event:"loaded"}); }}>
      <MainMenu><MainMenu.DefaultItems.ClearCanvas/><MainMenu.DefaultItems.ToggleTheme/></MainMenu>
    </Excalidraw>);
  } else if (data.action === "serialize" && editor) {
    const document = serializeAsJSON(editor.getSceneElements(), editor.getAppState(), editor.getFiles(), "local");
    post({event:"save", document});
  }
});
post({event:"init"});

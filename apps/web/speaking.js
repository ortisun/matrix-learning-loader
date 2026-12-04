// Progressive enhancement for the speaking coach (ADR 0026): record in the
// browser and place the recording in the upload form's file input. Without
// this script, or without MediaRecorder, the learner uploads a file instead.
const form = document.querySelector(".speak-form");
const panel = form?.querySelector("[data-recorder]");
const input = form?.querySelector('input[name="audio"]');
const supported = typeof window.MediaRecorder === "function"
  && typeof navigator.mediaDevices?.getUserMedia === "function"
  && typeof window.DataTransfer === "function";
if (form && panel && input && supported) {
  const button = panel.querySelector("[data-record]");
  const timer = panel.querySelector("[data-timer]");
  const preview = panel.querySelector("[data-preview]");
  const labels = {
    start: button.textContent,
    stop: document.documentElement.lang === "pt-BR" ? "Parar" : "Stop",
  };
  const limitSeconds = 600;
  let recorder = null;
  let tick = null;
  panel.hidden = false;
  button.addEventListener("click", async () => {
    if (recorder) {
      recorder.stop();
      return;
    }
    let stream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({audio: true});
    } catch {
      panel.hidden = true;
      return;
    }
    const type = ["audio/webm", "audio/ogg", "audio/mp4"].find(candidate => MediaRecorder.isTypeSupported(candidate)) ?? "";
    const chunks = [];
    recorder = new MediaRecorder(stream, type ? {mimeType: type} : undefined);
    recorder.addEventListener("dataavailable", event => { if (event.data.size) chunks.push(event.data); });
    recorder.addEventListener("stop", () => {
      stream.getTracks().forEach(track => track.stop());
      clearInterval(tick);
      const mime = (recorder.mimeType || type || "audio/webm").split(";")[0];
      const extension = {"audio/webm": "webm", "audio/ogg": "ogg", "audio/mp4": "mp4"}[mime] ?? "webm";
      const blob = new Blob(chunks, {type: mime});
      const transfer = new DataTransfer();
      transfer.items.add(new File([blob], `recording.${extension}`, {type: mime}));
      input.files = transfer.files;
      preview.src = URL.createObjectURL(blob);
      preview.hidden = false;
      recorder = null;
      button.textContent = labels.start;
    });
    recorder.start();
    const started = Date.now();
    button.textContent = labels.stop;
    tick = setInterval(() => {
      const elapsed = Math.floor((Date.now() - started) / 1000);
      timer.textContent = `${Math.floor(elapsed / 60)}:${String(elapsed % 60).padStart(2, "0")}`;
      if (elapsed >= limitSeconds) recorder?.stop();
    }, 500);
  });
}

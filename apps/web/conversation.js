// Progressive enhancement for the conversation partner (ADR 0027): record a
// spoken turn into the upload form, read partner lines aloud with the
// browser's speech synthesis, and refresh while a turn is being answered.
// Without this script the learner uploads a file or types, and nothing is
// read aloud.
const form = document.querySelector(".talk-voice");
const panel = form?.querySelector("[data-recorder]");
const input = form?.querySelector('input[name="audio"]');
const recording = typeof window.MediaRecorder === "function"
  && typeof navigator.mediaDevices?.getUserMedia === "function"
  && typeof window.DataTransfer === "function";
const portuguese = document.documentElement.lang === "pt-BR";

if (form && panel && input && recording) {
  const button = panel.querySelector("[data-record]");
  const timer = panel.querySelector("[data-timer]");
  const preview = panel.querySelector("[data-preview]");
  const labels = {start: button.textContent, stop: portuguese ? "Parar" : "Stop"};
  const limitSeconds = 180;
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
      transfer.items.add(new File([blob], `turn.${extension}`, {type: mime}));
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

const synthesis = window.speechSynthesis;
if (synthesis && typeof window.SpeechSynthesisUtterance === "function") {
  const rateButton = document.querySelector("[data-rate]");
  const key = "conversation-speech-rate";
  let slow = localStorage.getItem(key) === "slow";
  const showRate = () => {
    if (!rateButton) return;
    rateButton.setAttribute("aria-pressed", String(slow));
    rateButton.title = portuguese ? "Ler mais devagar" : "Read more slowly";
  };
  if (rateButton) {
    rateButton.hidden = false;
    showRate();
    rateButton.addEventListener("click", () => {
      slow = !slow;
      localStorage.setItem(key, slow ? "slow" : "normal");
      showRate();
    });
  }
  const voiceFor = lang => {
    const voices = synthesis.getVoices();
    return voices.find(voice => voice.lang === lang)
      ?? voices.find(voice => voice.lang.startsWith(lang.split("-")[0]));
  };
  for (const button of document.querySelectorAll("[data-say]")) {
    button.hidden = false;
    button.addEventListener("click", () => {
      synthesis.cancel();
      const utterance = new SpeechSynthesisUtterance(button.dataset.say);
      utterance.lang = button.dataset.lang;
      utterance.rate = slow ? 0.75 : 1;
      const voice = voiceFor(utterance.lang);
      if (voice) utterance.voice = voice;
      synthesis.speak(utterance);
    });
  }
}

// A queued turn is answered by a worker; reload until it is answered or
// fails. The pending notice is gone from the page once either happens.
if (document.querySelector("[data-pending]")) {
  setTimeout(() => window.location.reload(), 3000);
}

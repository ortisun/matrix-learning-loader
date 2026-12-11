// Keys of the guided study session: Space reveals a card's answer and then
// continues, 1–4 pick an answer or a rating, E opens the step's lesson, Esc
// leaves. The clock counts the planned time down. Every key has a button or
// a link on the page, so the session works without this script.
const session = document.querySelector(".session");
const click = selector => {
  const target = session?.querySelector(selector);
  if (!target) return false;
  target.click();
  return true;
};
document.addEventListener("keydown", event => {
  if (!session || event.altKey || event.ctrlKey || event.metaKey) return;
  if (event.target.closest("input[type=text], textarea, select")) return;
  const reveal = session.querySelector("details.session-reveal:not([open])");
  if (event.key === " ") {
    event.preventDefault();
    if (reveal) reveal.open = true;
    else click('[data-key="next"]');
  } else if (/^[1-9]$/.test(event.key)) {
    if (reveal) return;
    const option = session.querySelector(`[data-key="${event.key}"]`);
    if (!option) return;
    event.preventDefault();
    option.click();
    // A picked answer is sent at once, as a rating is.
    const form = option.closest("form.session-question");
    if (form && !form.querySelector("[role=status]")) form.requestSubmit();
  } else if (event.key === "e" || event.key === "E") {
    click('[data-key="e"]');
  } else if (event.key === "Escape") {
    click('[data-key="escape"]');
  }
});
const clock = session?.querySelector(".session-clock");
if (clock) {
  let remaining = Number(clock.dataset.remaining);
  const words = clock.textContent.replace(/^-?\d+:\d{2}/, "");
  const show = () => {
    const seconds = Math.max(0, remaining);
    clock.textContent = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}${words}`;
  };
  setInterval(() => { remaining -= 1; show(); }, 1000);
}

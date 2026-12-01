import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {typeCommand, waitForOutputLine} from "./lab-terminal.mjs";
import {
  begin, postNative, privateResponse, runWorker, state, workerUntil,
} from "./practical-examination.mjs";

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

async function locked(response) {
  privateResponse(response, 423);
  const html = await response.text();
  assert.match(html, /Indisponível durante esta prova/);
  return html;
}

// The fixture learner has two memberships and no earlier laboratories, so a
// closed-book start is admitted and its restriction cannot leak into the
// learners used by the other drills.
export async function verifyStrictPracticalExamination(owner, otherMembership, base, lessonUrl) {
  assert(process.env.TEST_TERMINAL_ORIGIN,
    "the strict practical drill requires the same-origin terminal gateway");
  const blueprint = process.env.TEST_STRICT_PRACTICAL_BLUEPRINT;
  assert.match(blueprint ?? "", UUID, "TEST_STRICT_PRACTICAL_BLUEPRINT must be a disposable fixture");
  const page = await owner.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  const mistakesUrl = new URL("/pt-BR/mistakes", base).href;
  try {
    privateResponse(await owner.request.get(mistakesUrl));
    privateResponse(await page.goto(new URL("/pt-BR/exams", base).href));
    const card = page.locator(`#practical-blueprints li:has(input[name="blueprint"][value="${blueprint}"])`);
    await card.getByText("Modo estrito", {exact: true}).waitFor();
    await card.getByText("Somente esta prova e o terminal dela ficam disponíveis", {exact: false}).waitFor();

    const started = await begin(page, base, blueprint);
    await page.getByText("Prova prática em modo estrito", {exact: true}).waitFor();
    await page.locator("#practical-exam .exam-policy").waitFor();

    // Study surfaces are locked. The notice links back through the generic
    // exam route, which forwards to the practical attempt.
    for (const url of [lessonUrl, mistakesUrl]) {
      const html = await locked(await owner.request.get(url));
      assert(html.includes(`/pt-BR/exams/${started.attempt}`),
        "the owner's lock notice must link to the active practical attempt");
      assert(html.includes("Voltar à prova"));
    }
    privateResponse(await page.goto(lessonUrl), 423);
    await page.getByRole("link", {name: "Voltar à prova", exact: true}).click();
    await page.waitForURL(url => url.pathname === new URL(started.attemptUrl).pathname);
    await page.locator("#practical-exam").waitFor();

    // The exam catalog still resumes the attempt and offers nothing else.
    privateResponse(await page.goto(started.listUrl));
    assert.equal(await page.locator(`#practical-blueprints a[href$="/${started.attempt}"]`).count(), 1);
    assert.equal(await page.locator("#practical-blueprints form").count(), 0,
      "no other practical exam can be started during the closed-book attempt");
    assert.equal(await page.locator(".exam-start-form").count(), 0);

    // Another membership of the same learner is restricted without learning the attempt.
    for (const url of [lessonUrl, mistakesUrl, started.attemptUrl]) {
      const html = await locked(await otherMembership.request.get(url));
      assert(!html.includes(started.attempt), "another membership must not learn the attempt identity");
    }

    // Terminal authority stays available for this attempt only.
    const otherTicket = new URL(
      `/api/lab-attempts/${crypto.randomUUID()}/terminal-tickets`, base).href;
    privateResponse(await owner.request.post(otherTicket, {
      headers: {Origin: process.env.TEST_TERMINAL_ORIGIN}, data: {csrf: "blocked"},
    }), 423);
    privateResponse(await page.goto(started.attemptUrl));
    await workerUntil(page, "ready");
    privateResponse(await page.goto(started.attemptUrl));
    const terminal = page.locator("#lab-terminal");
    await terminal.waitFor();
    await terminal.locator("[data-terminal-connect]").click();
    await page.locator('#lab-terminal[data-terminal-state="connected"]').waitFor();
    await typeCommand(page, "cat /input/candidate-b > /work/release");
    await typeCommand(page, "sha256sum /work/release | cut -d ' ' -f 1 > /work/checksum");
    await typeCommand(page, "printf '%s\\n' 'strict-practical-ready'");
    await waitForOutputLine(page, "strict-practical-ready", 5_000);
    await locked(await owner.request.get(lessonUrl));
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/strict-practical-active.png`,
        fullPage: true,
      });
    }

    // Submission ends the restriction while capture and grading continue.
    const submit = page.locator('#practical-exam-submit button[type="submit"]');
    await postNative(page, submit, started.attemptUrl);
    await state(page, "capturing").waitFor();
    assert.equal(await page.locator("#practical-exam .exam-policy").count(), 0);
    privateResponse(await owner.request.get(mistakesUrl));
    privateResponse(await otherMembership.request.get(mistakesUrl));
    privateResponse(await owner.request.get(lessonUrl));

    await workerUntil(page, "completed");
    assert.match(await page.locator(".practical-score").textContent(), /100\s*\/\s*100/);
    runWorker();
    assert.equal(execFileSync("docker", [
      "ps", "-aq", "--filter", `name=^/matrix-lab-${started.attempt}$`,
    ], {encoding: "utf8", timeout: 30_000}).trim(), "",
    "the completed closed-book runtime must be cleaned up");
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
  console.log("Closed-book practical lock, return link, membership isolation, terminal and release passed.");
}

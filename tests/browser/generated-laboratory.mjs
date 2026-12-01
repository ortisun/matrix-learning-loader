import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {readFileSync} from "node:fs";
import {qualifyFromQueue} from "./scenario-studio.mjs";

const LOCALE = "pt-BR";
const CURRICULUM = "1.37";
const PROGRAM_NAME = "Certified Kubernetes Security Specialist";
const LESSON_TITLE = "Synthetic reading fixture";

function privateResponse(response, status = 200) {
  assert(response, "the request must return an HTTP response");
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function runDraftWorker() {
  const worker = process.env.TEST_LABORATORY_DRAFT_BIN;
  assert(worker && process.env.TEST_LABORATORY_DRAFT_DATABASE_URL,
    "the generated laboratory drill needs the restricted draft worker login");
  return execFileSync(worker, ["--once"], {
    encoding: "utf8",
    timeout: 60_000,
    env: {
      ...process.env,
      DATABASE_URL: process.env.TEST_LABORATORY_DRAFT_DATABASE_URL,
      ...(process.env.TEST_LABORATORY_MODEL_ORIGIN
        ? {LABORATORY_GENERATION_OLLAMA_ORIGIN: process.env.TEST_LABORATORY_MODEL_ORIGIN}
        : {}),
    },
  }).trim();
}

export async function verifyGeneratedLaboratory(managerContext, learnerContext, base) {
  const manager = await managerContext.newPage();
  const learner = await learnerContext.newPage();
  const errors = [];
  manager.on("pageerror", error => errors.push(error.message));
  try {
    privateResponse(await manager.goto(new URL(`/${LOCALE}/admin/programs`, base).href));
    const programUrl = new URL(await manager.getByRole("link", {name: PROGRAM_NAME, exact: true})
      .getAttribute("href"), base).href;
    const program = new URL(programUrl).pathname.split("/").pop();
    assert.match(program, /^[0-9a-f-]{36}$/);
    const studio = new URL(`/${LOCALE}/admin/programs/${program}/scenarios`, base).href;

    // The studio offers the generation path only when a drafting model is configured.
    privateResponse(await manager.goto(`${studio}/new?curriculum=${CURRICULUM}`));
    await manager.getByRole("link", {
      name: "Gerar um rascunho a partir de uma aula aprovada com o modelo configurado", exact: true,
    }).click();
    await manager.locator("#scenario-generation").waitFor();
    const generateUrl = manager.url();
    privateResponse(await learner.goto(generateUrl), 403);

    const form = manager.locator("#scenario-generation form");
    const live = process.env.TEST_LABORATORY_MODEL_LIVE === "1";
    await form.getByText(`Enviar esta aula aprovada para ${process.env.TEST_LABORATORY_MODEL_LABEL}.`,
      {exact: true}).waitFor();
    const option = form.locator("select[name='edition'] option", {hasText: LESSON_TITLE})
      .filter({hasText: "pt-BR"});
    assert.equal(await option.count(), 1, "the approved pt-BR fixture lesson must be offered once");
    const edition = await option.getAttribute("value");
    await form.locator("select[name='edition']").selectOption(edition);

    const fields = Object.fromEntries(await Promise.all(["request", "csrf", "curriculum"]
      .map(async name => [name, await form.locator(`[name="${name}"]`).inputValue()])));
    const action = new URL(await form.getAttribute("action"), base).href;
    const withoutConsent = await managerContext.request.post(action, {
      form: {...fields, edition}, maxRedirects: 0,
    });
    privateResponse(withoutConsent, 422);
    assert.match(await withoutConsent.text(), /Confirme que a aula pode ser enviada/);
    privateResponse(await learnerContext.request.post(action, {
      form: {...fields, edition, consent: "true"}, maxRedirects: 0,
    }), 403);

    await form.locator("input[name='consent']").check();
    await Promise.all([
      manager.waitForURL(url => url.pathname.includes(`/scenarios/generate/${fields.request}`)),
      form.getByRole("button", {name: "Solicitar rascunho", exact: true}).click(),
    ]);
    const receipt = manager.locator("#scenario-generation-receipt");
    assert.equal(await receipt.getAttribute("data-generation-state"), "queued");
    privateResponse(await learner.goto(manager.url()), 403);

    assert.match(runDraftWorker(), /status=completed/);
    privateResponse(await manager.reload());
    assert.equal(await receipt.getAttribute("data-generation-state"), "completed");
    const title = (await receipt.locator("#generated-title").textContent()).trim();
    assert(title.length > 0);
    const candidates = await receipt.locator(".scenario-generated-files li").count();
    assert(candidates >= 2 && candidates <= 4, `unexpected candidate count ${candidates}`);
    assert.equal(await receipt.locator('li[data-approved="true"]').count(), 1);
    assert.match(await receipt.locator(".scenario-generated-instructions").textContent(),
      /\/work\/release[\s\S]*\/work\/checksum/);
    if (live) {
      console.log(`Live model proposed "${title}" with ${candidates} candidates.`);
    } else {
      assert.equal(title, "Confirme o pacote de política aprovado");
      assert.equal(candidates, 2);
      assert.equal(await receipt.locator('li[data-approved="true"] code').textContent(), "policy-b.yaml");
      // The lesson travels as data in the user message, never in the instructions.
      const calls = readFileSync(process.env.TEST_LABORATORY_MODEL_LOG, "utf8").trim().split("\n")
        .map(line => JSON.parse(line));
      assert.equal(calls.length, 1);
      assert.equal(JSON.parse(calls[0].user).lesson_title, LESSON_TITLE);
      assert(!calls[0].system.includes(LESSON_TITLE));
      assert.equal(calls[0].schema.additionalProperties, false);
    }

    // Saving goes through the existing studio path and queues the runtime test.
    const save = manager.locator("#scenario-generation-save");
    await Promise.all([
      manager.waitForURL(url => url.pathname.endsWith(`/scenarios/${fields.request}`)),
      save.getByRole("button", {name: "Salvar como rascunho de cenário", exact: true}).click(),
    ]);
    const state = manager.locator("#scenario-qualification-state");
    assert.notEqual(await state.getAttribute("data-state"), "passed");
    await qualifyFromQueue(process.env.TEST_SCENARIO_QUALIFICATION_BIN,
      process.env.TEST_SCENARIO_QUALIFICATION_DATABASE_URL, fields.request);
    privateResponse(await manager.reload());
    assert.equal(await state.getAttribute("data-state"), "passed");
    const labs = await learnerContext.request.get(new URL(`/${LOCALE}/lessons/${edition}/labs`, base).href);
    assert(!(await labs.text()).includes(title),
      "a qualified draft stays private until independent approval");
    assert.deepEqual(errors, []);
  } finally {
    await Promise.all([manager.close(), learner.close()]);
  }
  console.log("Generated laboratory draft, consent, worker, studio save and container qualification passed.");
}

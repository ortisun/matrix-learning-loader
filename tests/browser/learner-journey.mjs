import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {readFileSync, writeFileSync} from "node:fs";
import {chromium} from "playwright";
import {verifyEditors} from "./editors.mjs";
import {tick, typeCommand, waitForOutputLine, workerUntil} from "./lab-terminal.mjs";

const {TEST_BASE_URL: base, TEST_JOURNEY_SESSION: session, TEST_SECOND_SESSION: foreign} = process.env;
const lessonTitle = "Verifique binários do Kubernetes antes da instalação";
const programTitle = "Certified Kubernetes Security Specialist";
const officialReference = "https://kubernetes.io/releases/download/";
const note = "Comparar os bytes com uma referência SHA-256 obtida por um canal confiável.";
const mistakeNote = "Guardar o checksum verificado junto do artefato preparado.";
const cards = [
  {question: "O que deve acontecer antes de preparar um binário baixado?", answer: "Conferir o resumo completo com uma referência confiável."},
  {question: "Qual evidência faltou na entrega do laboratório?", answer: "O resumo SHA-256 verificado, registrado no arquivo checksum."},
];
const routes = Object.fromEntries(["catalog", "dashboard", "study-plan", "reviews", "reviews/history"]
  .map(name => [name, new URL(name === "catalog" ? "/pt-BR" : `/pt-BR/${name}`, base).href]));
const pathOf = value => new URL(value, base).pathname;
const uuid = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;
const lastSegment = value => pathOf(value).split("/").at(-1);
const findLink = (page, label) => page.getByRole("link", {name: label, exact: true});

function http(response, status = 200) {
  assert.equal(response.status(), status, new URL(response.url()).pathname);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

async function post(page, label, endpoint = page.url(), scope = page) {
  const [response] = await Promise.all([
    page.waitForResponse(r => pathOf(r.url()) === pathOf(endpoint) && r.request().method() === "POST"),
    scope.getByRole("button", {name: label, exact: true}).click(),
  ]);
  http(response, 303);
}

async function signIn(browser, token) {
  assert.match(token, /^[a-f0-9]{64}$/);
  const context = await browser.newContext();
  await context.addCookies([{name: "__Host-matrix", value: token, url: base.replace("http:", "https:") + "/",
    secure: true, httpOnly: true, sameSite: "Strict"}]);
  return context.newPage();
}

async function lessonFromCatalog(page) {
  assert.equal((await page.goto(routes.catalog)).status(), 200);
  const program = findLink(page, programTitle);
  if (!(await program.isVisible())) await page.locator("button[aria-expanded]").click();
  await program.click();
  const lesson = findLink(page, lessonTitle);
  const edition = lastSegment(await lesson.getAttribute("href"));
  assert.equal(edition, process.env.TEST_JOURNEY_EDITION);
  await lesson.click();
  await page.getByRole("heading", {name: lessonTitle, exact: true}).waitFor();
  await page.getByText(/O SHA-256 produz 256 bits/).waitFor();
  const figure = page.locator(".lesson-copy figure.lesson-flow");
  await figure.locator("figcaption").waitFor();
  assert.deepEqual(await figure.locator("ol li strong").allTextContents(), [
    "Vincule o artefato", "Prepare como dado", "Obtenha a referência confiável",
    "Compare os bytes exatos", "Decida antes de instalar",
  ]);
  assert.equal(await findLink(page, officialReference).getAttribute("href"), officialReference);
  return page.url();
}

async function reviewCard(page, index, source) {
  const {question, answer} = cards[index];
  const form = page.locator('form:has(textarea[name="question"])');
  const id = await form.locator('[name="id"]').inputValue();
  assert.match(id, uuid);
  await page.getByLabel("Pergunta", {exact: true}).fill(question);
  await page.getByLabel("Resposta", {exact: true}).fill(answer);
  await post(page, source ? "Adicionar às revisões" : "Criar cartão");
  await page.waitForURL(routes.reviews);
  await page.getByRole("heading", {name: question, exact: true}).waitFor();
  if (source) assert.equal(pathOf(await findLink(page, "Ver erro de origem").getAttribute("href")), pathOf(source));
  assert.equal(await page.getByText(answer, {exact: true}).isVisible(), false);
  await page.getByText("Revelar resposta", {exact: true}).click();
  await page.getByText(answer, {exact: true}).waitFor();
  await post(page, "Bom", `${routes.reviews}/${id}`);
  await page.getByText("Nenhum cartão pendente.", {exact: true}).waitFor();
  await page.getByText(/Próxima revisão agendada/).waitFor();
  return id;
}

async function submitLab(page, lesson) {
  await page.goto(lesson);
  await findLink(page, "Laboratórios").click();
  const scenario = page.locator("section").filter({
    has: page.getByRole("heading", {name: "Verify a release before staging it", exact: true}),
  });
  await post(page, "Iniciar laboratório", page.url(), scenario);
  await page.locator('.lab-state[data-state="queued"]').waitFor();
  const attempt = page.url();
  const id = lastSegment(attempt);
  assert.match(id, uuid);
  try {
    await workerUntil(page, "ready");
    await page.locator("#lab-terminal [data-terminal-connect]").click();
    await page.locator('#lab-terminal[data-terminal-state="connected"]').waitFor();
    await typeCommand(page, "cd /input && sha256sum candidate-* && cat reference.sha256 && echo");
    const expected = await page.waitForFunction(() => {
      const lines = document.querySelector("#lab-terminal [data-terminal-output]").textContent.split(/\r?\n/u);
      const candidates = lines.filter(line => /^[a-f0-9]{64}\s+candidate-[ab]\s*$/u.test(line.trim()));
      const reference = lines.find(line => /^[a-f0-9]{64}$/u.test(line.trim()))?.trim();
      if (candidates.length === 2 && reference) {
        return candidates.find(line => line.trim().startsWith(reference))?.trim().split(/\s+/u)[1];
      }
    });
    const matchingCandidate = await expected.jsonValue();
    assert.match(matchingCandidate, /^candidate-[ab]$/u);
    await typeCommand(page, `cp /input/${matchingCandidate} /work/release && printf '\\n%s\\n' staged-release`);
    await waitForOutputLine(page, "staged-release", 8_000);
    // Leave the checksum absent so the real evaluator produces remediation evidence.
    await post(page, "Entregar laboratório", attempt);
    await page.locator('.lab-state[data-state="capturing"]').waitFor();
    await workerUntil(page, "completed");
    tick();
    assert.equal(execFileSync("docker", ["ps", "-aq", "--filter", `name=^/matrix-lab-${id}$`],
      {encoding: "utf8", timeout: 10_000}).trim(), "");
    return attempt;
  } catch (error) {
    // The harness owns this exact runtime. Preserve existing diagnostics and clean up on failure.
    try {
      execFileSync("docker", ["rm", "-f", `matrix-lab-${id}`], {stdio: "ignore", timeout: 10_000});
    } catch { /* The runtime may already have been removed. */ }
    throw error;
  }
}

async function assertLab(page, attempt, lesson) {
  http(await page.goto(attempt));
  await page.locator('.lab-state[data-state="completed"]').waitFor();
  assert.equal(await page.locator(".lab-score").textContent(), "70/100");
  assert.deepEqual(await page.locator(".lab-criteria code").allTextContents(), ["release", "checksum"]);
  assert.deepEqual(await page.locator(".lab-criteria strong").allTextContents(), ["70/70", "0/30"]);
  await page.locator(".next-study").getByText("Na última entrega, o critério checksum recebeu 0/30 pontos.", {exact: true}).waitFor();
  assert.equal(pathOf(await findLink(page, "Revisar a aula").getAttribute("href")), pathOf(lesson));
}

async function assertMistake(page, entry, attempt) {
  http(await page.goto(entry));
  assert.equal(await page.locator(".mistake-practical-score").textContent(), "70/100");
  assert.deepEqual(await page.locator(".mistake-unmet-criteria code").allTextContents(), ["checksum"]);
  assert.equal(pathOf(await findLink(page, "Voltar à origem").getAttribute("href")), pathOf(attempt));
}

async function assertEvidence(page, attempt, dashboard) {
  http(await page.goto(dashboard));
  const metrics = page.locator(".dashboard-metrics");
  assert.equal(await metrics.locator('[data-kind="practical"] .dashboard-ratio').textContent(), "70/100");
  assert.equal(await metrics.locator('[data-kind="practical"] .dashboard-count').textContent(), "Tentativas: 1");
  assert.equal(await metrics.locator('[data-kind="recall"] .dashboard-ratio strong').textContent(), "2");
  const result = page.locator(`.dashboard-result-list a[href="${pathOf(attempt)}"]`);
  assert.equal(await result.count(), 1);
  const objective = page.getByTestId("dashboard-objective-list").locator('[data-objective-id="setup-5"][data-kind="lab"]');
  await objective.waitFor();
  assert.equal(await objective.getAttribute("data-version"), "1.37");
}

async function assertPlan(page, lesson, attempt) {
  http(await page.goto(routes["study-plan"]));
  const activity = page.locator(".study-plan-activity");
  await activity.waitFor();
  assert.match(await activity.locator(".study-plan-reason").textContent(), /abaixo da nota máxima/);
  assert.equal(pathOf(await activity.locator("h3 a").getAttribute("href")), pathOf(lesson));
  assert.equal(pathOf(await activity.locator(".study-plan-source").getAttribute("href")), pathOf(attempt));
}

async function assertHistory(page, entry) {
  http(await page.goto(routes.reviews));
  await page.getByText("Nenhum cartão pendente.", {exact: true}).waitFor();
  await page.getByText(/Próxima revisão agendada/).waitFor();
  http(await page.goto(routes["reviews/history"]));
  for (const {question} of cards) {
    const row = page.getByRole("row").filter({hasText: question});
    assert.equal(await row.count(), 1);
    await row.getByRole("cell", {name: "Bom", exact: true}).waitFor();
    await row.getByRole("cell", {name: "Primeira revisão", exact: true}).waitFor();
  }
  const remedial = page.getByRole("row").filter({hasText: cards[1].question});
  assert.equal(pathOf(await findLink(remedial, "Ver erro de origem").getAttribute("href")), pathOf(entry));
}

async function learn(page, other) {
  const lesson = await lessonFromCatalog(page);
  await findLink(page, "Nota pessoal").click();
  const noteUrl = page.url();
  await page.getByLabel("Sua nota").fill(note);
  await post(page, "Salvar nota");
  const diagrams = await verifyEditors(page, lesson, other);
  await page.goto(lesson);
  await findLink(page, "Criar cartão").click();
  const personalCard = await reviewCard(page, 0);

  const attempt = await submitLab(page, lesson);
  await assertLab(page, attempt, lesson);
  await post(page, "Salvar no caderno de erros", `/pt-BR/mistakes/lab/${lastSegment(attempt)}/1`);
  await page.waitForURL(url => /^\/pt-BR\/mistakes\/[a-f0-9-]{36}$/u.test(url.pathname));
  const entry = new URL(pathOf(page.url()), base).href;
  await assertMistake(page, entry, attempt);
  await page.locator('[name="category"]').selectOption("procedure");
  await page.locator('[name="note"]').fill(mistakeNote);
  await post(page, "Salvar anotação");
  await findLink(page, "Criar cartão de revisão").click();
  const remedialCard = await reviewCard(page, 1, entry);
  await assertHistory(page, entry);

  const plan = routes["study-plan"];
  http(await page.goto(plan));
  const scope = page.locator('select[name="scope"]');
  const cks = scope.locator("option").filter({hasText: programTitle});
  const choice = await cks.getAttribute("value");
  assert.match(choice, /^[a-f0-9-]{36}:1\.37$/u);
  await scope.selectOption(choice);
  await page.getByLabel("Minutos por dia", {exact: true}).fill("10");
  await post(page, "Gerar plano de hoje", plan);
  await page.waitForURL(url => url.searchParams.get("saved") === "true");
  await assertPlan(page, lesson, attempt);
  const dashboard = `${routes.dashboard}?days=7&scope=${encodeURIComponent(choice)}`;
  await assertEvidence(page, attempt, dashboard);
  return {lesson, noteUrl, diagrams, attempt, entry, dashboard, personalCard, remedialCard};
}

async function recover(page, other, state) {
  const {lesson, noteUrl, diagrams, attempt, entry, dashboard} = state;
  assert.equal(await lessonFromCatalog(page), lesson);
  await page.setViewportSize({width: 390, height: 844});
  const flowFits = await page.locator(".lesson-flow").evaluate(element =>
    element.scrollWidth <= element.clientWidth && element.getBoundingClientRect().right <= innerWidth);
  assert(flowFits, "the lesson flow must fit the mobile reading pane");
  if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
    await page.locator(".lesson-flow").screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/learner-flow-mobile.png`});
  }
  await page.setViewportSize({width: 1280, height: 720});
  http(await page.goto(noteUrl));
  assert.equal(await page.getByLabel("Sua nota").inputValue(), note);
  http(await other.goto(noteUrl));
  assert.equal(await other.getByLabel("Sua nota").inputValue(), "");
  for (const {url, native} of diagrams) {
    const restored = await page.request.get(`${url}/native`);
    http(restored);
    assert.equal(await restored.text(), native);
    assert.equal((await other.request.get(`${url}/native`)).status(), 404);
  }
  await assertLab(page, attempt, lesson);
  await assertMistake(page, entry, attempt);
  assert.equal(await page.locator('[name="note"]').inputValue(), mistakeNote);
  for (const url of [attempt, entry]) assert.equal((await other.request.get(url)).status(), 404);
  await assertHistory(page, entry);
  await assertEvidence(page, attempt, dashboard);
  await assertPlan(page, lesson, attempt);
}

const [phase, stateFile] = process.argv.slice(2);
assert(["learn", "recover"].includes(phase) && stateFile, "expected a phase and a temporary evidence file");
const browser = await chromium.launch({executablePath: process.env.CHROME_BINARY || undefined});
try {
  const page = await signIn(browser, session);
  const other = await signIn(browser, foreign);
  if (phase === "learn") {
    writeFileSync(stateFile, JSON.stringify(await learn(page, other)), {mode: 0o600});
    console.log("One CKS learner saved a note, two diagrams, a graded lab, a linked mistake, two FSRS reviews and a plan.");
  } else {
    await recover(page, other, JSON.parse(readFileSync(stateFile, "utf8")));
    console.log("A fresh browser recovered the same scoped CKS evidence and recommendation after process restart.");
  }
} finally {
  await browser.close();
}

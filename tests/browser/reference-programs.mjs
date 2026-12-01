import assert from "node:assert/strict";
import {mkdir, readdir, readFile} from "node:fs/promises";
import {join} from "node:path";
import {chromium} from "playwright";
import {clickPost, fixtureSql, forceDeadline, privateResponse, runDeadlineWorker} from "./examination.mjs";

const base = process.env.TEST_BASE_URL;
const screenshots = process.env.TEST_CATALOG_SCREENSHOT_DIR;
const uuid = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;
const programs = [
  {publicId: process.env.TEST_AWS_PROGRAM, path: "aws/cloud-practitioner", objective: false},
  {publicId: process.env.TEST_SETEC_PROGRAM,
    path: "public-examinations/setec-campinas-analista-informatica-2026", objective: true},
];

async function json(path) {
  return JSON.parse(await readFile(path, "utf8"));
}

async function checkProgram(program, locale, page, foreign) {
  assert.match(program.publicId, uuid);
  const folder = `content/programs/${program.path}`;
  const pt = locale === "pt-BR";
  const blueprint = await json(join(folder, "blueprints", `${locale}.json`));
  assert.match(blueprint.id, uuid);
  const questionFiles = await readdir(join(folder, "questions"));
  const firstItem = blueprint.items[0];
  const questions = await Promise.all(questionFiles.filter(file => file.endsWith(`.${locale}.json`))
    .map(file => json(join(folder, "questions", file))));
  const first = questions.find(item => item.prompt.id === firstItem.item_id && item.revision === firstItem.revision);
  assert(first);

  const lessonFiles = await readdir(join(folder, "lessons"));
  const lesson = await json(join(folder, "lessons", lessonFiles.find(file => file.endsWith(`.${locale}.json`))));
  assert.equal((await page.goto(`${base}/${locale}/programs/${program.publicId}`)).status(), 200);
  await page.getByRole("link", {name: lesson.title, exact: true}).click();
  await page.getByRole("heading", {name: lesson.title, exact: true}).waitFor();
  for (const source of lesson.sources) {
    await page.getByRole("link", {name: source, exact: true}).first().waitFor();
  }
  if (program.objective) {
    const examples = [...lesson.body.matchAll(/^```sql\n([\s\S]*?)\n```$/gm)].map(match => match[1]);
    assert.equal(examples.length, 2);
    assert.deepEqual(await page.locator(".lesson-copy pre > code").allTextContents(), examples);
  }

  const examList = `${base}/${locale}/exams`;
  privateResponse(await page.goto(examList));
  const start = page.locator(`form:has(input[name="blueprint"][value="${blueprint.id}"])`);
  await start.locator("xpath=ancestor::li").getByRole("heading", {name: blueprint.title, exact: true}).waitFor();
  const started = await clickPost(page, start, pt ? "Iniciar simulado" : "Start exam", `${examList}/start`);
  const attemptUrl = new URL(started.headers().location, base).href;
  const attempt = new URL(attemptUrl).pathname.split("/").at(-1);
  assert.match(attempt, uuid);
  privateResponse(await foreign.request.get(attemptUrl), 404);
  await page.getByText(first.prompt.stem, {exact: true}).waitFor();
  const html = await page.content();
  assert.doesNotMatch(html, /correct_option_id|correct_feedback|objective_minimum_bps/);
  assert(!html.includes(first.grading.correct_feedback));

  const right = pt || !program.objective;
  const chosen = right ? first.grading.correct_option_id
    : first.prompt.options.find(option => option.id !== first.grading.correct_option_id).id;
  const answer = page.locator('form[action$="/answer"]');
  await answer.locator(`[name="choice"][value="${chosen}"]`).check();
  await clickPost(page, answer, pt ? "Salvar resposta" : "Save answer", `${attemptUrl}/answer`);

  const automatic = program.objective && !pt;
  if (automatic) {
    forceDeadline(attempt, blueprint.id);
    privateResponse(await page.goto(attemptUrl));
    assert.equal(await page.locator(".exam-score-summary").count(), 0);
    runDeadlineWorker();
    privateResponse(await page.reload());
  } else {
    await clickPost(page, page.locator('form[action$="/submit"]'),
      pt ? "Finalizar simulado" : "Finish exam", `${attemptUrl}/submit`);
  }

  const summary = page.locator(".exam-score-summary");
  const expectedScore = program.objective ? (right ? "50/100" : "0/100") : "1/1";
  assert.equal((await summary.locator("strong").textContent()).replace(/\s/g, ""), expectedScore);
  await summary.locator(`[data-completion-source="${automatic ? "deadline" : "manual"}"]`).waitFor();
  if (program.objective) {
    await summary.locator(`[data-objective-qualified="${right}"]`).waitFor();
    const blank = page.locator(".exam-result li").nth(1);
    await blank.getByText(pt ? "Sem resposta" : "No answer", {exact: true}).waitFor();
    assert.equal(await blank.locator(".exam-result-heading strong").textContent(), pt ? "Em branco" : "Unanswered");
    assert.equal(await page.locator(".exam-result li").first().locator(".exam-result-heading strong").textContent(),
      right ? (pt ? "Correta" : "Correct") : (pt ? "Incorreta" : "Incorrect"));
  } else {
    assert.equal(await summary.locator(".exam-qualification").count(), 0);
  }
  privateResponse(await foreign.request.get(attemptUrl), 404);
  assert.equal(fixtureSql(`SELECT (result->>'score')||'/'||(result->>'maximum')||'|'||completion_source||'|'||
    (result ? 'objective_minimum_bps') FROM examination.attempt WHERE id='${attempt}'::uuid`),
  `${right ? 1 : 0}/${blueprint.items.length}|${automatic ? "deadline" : "manual"}|false`);
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
    "full exam result must fit the mobile viewport");
  if (screenshots && program.objective) {
    await page.screenshot({path: join(screenshots, `setec-objective-result-${locale}.png`), fullPage: true});
  }
}

assert(base?.startsWith("http://127.0.0.1:") || base?.startsWith("http://localhost:"));
if (screenshots) await mkdir(screenshots, {recursive: true});
const browser = await chromium.launch({executablePath: process.env.CHROME_BINARY || undefined});
try {
  async function signedIn(token) {
    assert.match(token, /^[0-9a-f]{64}$/);
    const context = await browser.newContext({javaScriptEnabled: false, viewport: {width: 390, height: 844}});
    await context.addCookies([{name: "__Host-matrix", value: token,
      url: base.replace("http:", "https:") + "/", secure: true, httpOnly: true, sameSite: "Strict"}]);
    return context;
  }
  const owner = await signedIn(process.env.TEST_SESSION);
  const foreign = await signedIn(process.env.TEST_SECOND_SESSION);
  const page = await owner.newPage();
  for (const program of programs) {
    for (const locale of ["en-US", "pt-BR"]) await checkProgram(program, locale, page, foreign);
  }
  console.log("Bilingual AWS raw-credit and SETEC objective-scale reference programs passed manual and deadline paths.");
} finally {
  await browser.close();
}

import assert from "node:assert/strict";
import {readdir, readFile} from "node:fs/promises";
import {join} from "node:path";
import {chromium} from "playwright";
import {openLesson} from "./courses.mjs";
import {clickPost, fixtureSql, privateResponse} from "./examination.mjs";

const base = process.env.TEST_BASE_URL;
const uuid = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;
const programs = [
  {publicId: process.env.TEST_AWS_PROGRAM, path: "aws/cloud-practitioner"},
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
  await openLesson(page, lesson.title);
  await page.getByRole("heading", {name: lesson.title, exact: true}).waitFor();
  for (const source of lesson.sources) {
    await page.getByRole("link", {name: source, exact: true}).first().waitFor();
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

  const answer = page.locator('form[action$="/answer"]');
  await answer.locator(`[name="choice"][value="${first.grading.correct_option_id}"]`).check();
  await clickPost(page, answer, pt ? "Salvar resposta" : "Save answer", `${attemptUrl}/answer`);
  await clickPost(page, page.locator('form[action$="/submit"]'),
    pt ? "Finalizar simulado" : "Finish exam", `${attemptUrl}/submit`);

  const summary = page.locator(".exam-score-summary");
  assert.equal((await summary.locator("strong").textContent()).replace(/\s/g, ""), "1/1");
  await summary.locator('[data-completion-source="manual"]').waitFor();
  assert.equal(await summary.locator(".exam-qualification").count(), 0);
  privateResponse(await foreign.request.get(attemptUrl), 404);
  assert.equal(fixtureSql(`SELECT (result->>'score')||'/'||(result->>'maximum')||'|'||completion_source||'|'||
    (result ? 'objective_minimum_bps') FROM examination.attempt WHERE id='${attempt}'::uuid`),
  `1/${blueprint.items.length}|manual|false`);
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
    "full exam result must fit the mobile viewport");
}

assert(base?.startsWith("http://127.0.0.1:") || base?.startsWith("http://localhost:"));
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
  console.log("Bilingual AWS raw-credit reference program passed the manual submission path.");
} finally {
  await browser.close();
}

import assert from "node:assert/strict";
import {execFileSync, spawnSync} from "node:child_process";
import {createHash} from "node:crypto";
import {mkdirSync, mkdtempSync, rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {fileURLToPath} from "node:url";
import {chromium} from "playwright";

const base = process.env.TEST_BASE_URL;
const ownerToken = process.env.TEST_SESSION;
const foreignToken = process.env.TEST_SECOND_SESSION;
const edition = process.env.TEST_KIND_EDITION?.toLowerCase();
const scenario = process.env.TEST_KIND_SCENARIO?.toLowerCase();
const database = process.env.LAB_TEST_DB;
const captureDatabase = process.env.KIND_CAPTURE_DB;
const gradeDatabase = process.env.KIND_GRADE_DB;
const screenshots = process.env.TEST_CATALOG_SCREENSHOT_DIR;
const uuid = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/u;
const session = /^[0-9a-f]{64}$/u;
const scenarioTitle = "Leitura de ConfigMaps em um namespace";
const invalidPolicy = '{"rules":[{"resources":["*"],"verbs":["get"]}]}';
const escapedNulPolicy = '{"rules":[{"resources":["\\u0000"],"verbs":["get"]}]}';
const assessedPolicy = '{"rules":[{"resources":["configmaps"],"verbs":["get","list","watch"]}]}';
const changedPolicy = '{"rules":[]}';
const worker = fileURLToPath(new URL("../../target/debug/lab-worker", import.meta.url));
const commandOptions = {encoding: "utf8", timeout: 30_000};

assert(base?.startsWith("http://127.0.0.1:") || base?.startsWith("http://localhost:"));
assert.match(ownerToken ?? "", session, "TEST_SESSION is required");
assert.match(foreignToken ?? "", session, "TEST_SECOND_SESSION is required");
assert.match(edition ?? "", uuid, "TEST_KIND_EDITION must be a UUID");
assert.match(scenario ?? "", uuid, "TEST_KIND_SCENARIO must be a UUID");
assert.match(database ?? "", /^matrix-web-[A-Za-z0-9_.-]+$/u,
  "LAB_TEST_DB must name the disposable web PostgreSQL container");
assert(captureDatabase, "KIND_CAPTURE_DB is required");
assert(gradeDatabase, "KIND_GRADE_DB is required");

const scratch = mkdtempSync(join(tmpdir(), "matrix-kind-browser-"));
const emptyPath = join(scratch, "empty-path");
const cleanupKubeconfig = join(scratch, "cleanup-kubeconfig");
mkdirSync(emptyPath);
let announcedCluster;

const sql = query => execFileSync("docker", [
  "exec", database, "psql", "-U", "postgres", "-XAtq", "-v", "ON_ERROR_STOP=1", "-c", query,
], commandOptions).trim();
const workerEnvironment = databaseUrl => {
  const environment = {...process.env, DATABASE_URL: databaseUrl};
  delete environment.WORKER_METRICS_DATABASE_URL;
  delete environment.WORKER_METRICS_INTERVAL_SECONDS;
  return environment;
};
const runGrade = () => execFileSync(worker, ["--kubernetes-grade-once"], {
  ...commandOptions, env: {...workerEnvironment(gradeDatabase), PATH: emptyPath},
});
const kindClusters = () => new Set(execFileSync("kind", ["get", "clusters"], commandOptions)
  .trim().split("\n").filter(Boolean));
const nodeExists = cluster => execFileSync("docker", [
  "ps", "-aq", "-f", `name=^/${cluster}-control-plane$`,
], commandOptions).trim() !== "";

function cleanupAnnouncedCluster() {
  if (!announcedCluster || !kindClusters().has(announcedCluster)) return;
  execFileSync("kind", [
    "delete", "cluster", "--name", announcedCluster, "--kubeconfig", cleanupKubeconfig,
  ], {...commandOptions, timeout: 60_000});
}

function runCapture() {
  const captured = spawnSync(worker, ["--kubernetes-capture-once"], {
    ...commandOptions,
    timeout: 300_000,
    killSignal: "SIGTERM",
    maxBuffer: 2 * 1024 * 1024,
    env: workerEnvironment(captureDatabase),
  });
  const clusters = [...(captured.stderr ?? "").matchAll(
    /^Capturing authorization on supervised cluster (matrix-lab-[0-9a-f]{32})$/gmu,
  )].map(match => match[1]);
  assert(clusters.length <= 1, "capture worker must announce at most one exact Kind cluster");
  announcedCluster = clusters[0];
  if (captured.error || captured.status !== 0) {
    cleanupAnnouncedCluster();
    const reason = captured.error?.message ?? `exit ${captured.status}: ${captured.stderr}`;
    assert.fail(`supervised Kubernetes capture failed: ${reason}`);
  }
  assert.match(announcedCluster ?? "", /^matrix-lab-[0-9a-f]{32}$/u,
    "capture worker must announce its exact Kind cluster");
  return announcedCluster;
}

function privateResponse(response, status = 200) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/u);
}

function formCsrf(token, request) {
  const scope = `kubernetes/submit/pt-BR/${edition}/${scenario}/${request}`;
  return createHash("sha256").update(`matrix.note.form.v1:${token}${scope}`).digest("hex");
}

async function contextFor(browser, token) {
  const context = await browser.newContext({
    javaScriptEnabled: false,
    viewport: {width: 390, height: 844},
  });
  await context.addCookies([{
    name: "__Host-matrix",
    value: token,
    url: `${base.replace("http:", "https:")}/`,
    secure: true,
    httpOnly: true,
    sameSite: "Strict",
  }]);
  return context;
}

async function nativePost(page, form, label, endpoint, status) {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST"
      && new URL(candidate.url()).pathname === new URL(endpoint).pathname),
    form.getByRole("button", {name: label, exact: true}).click(),
  ]);
  privateResponse(response, status);
  await page.waitForLoadState("domcontentloaded");
  return response;
}

let browser;
try {
  browser = await chromium.launch({executablePath: process.env.CHROME_BINARY || undefined});
  if (screenshots) mkdirSync(screenshots, {recursive: true});
  const owner = await contextFor(browser, ownerToken);
  const foreign = await contextFor(browser, foreignToken);
  const page = await owner.newPage();
  const lessonUrl = new URL(`/pt-BR/lessons/${edition}`, base).href;
  const labsUrl = `${lessonUrl}/labs`;
  const policyUrl = `${labsUrl}/kubernetes/${scenario}`;

  privateResponse(await page.goto(lessonUrl));
  await page.getByRole("link", {name: "Laboratórios", exact: true}).click();
  assert.equal(page.url(), labsUrl);
  const policyLink = page.getByRole("link", {name: scenarioTitle, exact: true});
  assert.equal(await policyLink.count(), 1);

  const foreignPage = await foreign.newPage();
  privateResponse(await foreignPage.goto(labsUrl));
  assert.equal(await foreignPage.getByRole("link", {name: scenarioTitle, exact: true}).count(), 0);
  privateResponse(await foreign.request.get(policyUrl), 404);

  await policyLink.click();
  assert.equal(page.url(), policyUrl);
  assert.equal(await page.locator("html").getAttribute("lang"), "pt-BR");
  await page.getByRole("heading", {name: scenarioTitle, exact: true, level: 1}).waitFor();
  const form = page.locator('form.lab-policy-editor');
  const policy = form.getByLabel("Política RBAC em JSON", {exact: true});
  const submitLabel = "Enviar política para avaliação";
  const request = await form.locator('[name="request"]').inputValue();
  const csrf = await form.locator('[name="csrf"]').inputValue();
  assert.match(request, uuid);
  assert.equal(csrf, formCsrf(ownerToken, request));
  assert.equal(await policy.inputValue(), "");
  const authoringHtml = await page.content();
  assert(!authoringHtml.includes("scoped-least-privilege"));
  assert(!authoringHtml.includes('"allowed"'));
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  if (screenshots) {
    await page.screenshot({path: join(screenshots, "kubernetes-policy-mobile.png"), fullPage: true});
  }

  privateResponse(await owner.request.post(policyUrl, {
    form: {request, csrf: "forged", policy: assessedPolicy}, maxRedirects: 0,
  }), 403);
  privateResponse(await foreign.request.post(policyUrl, {
    form: {request, csrf: formCsrf(foreignToken, request), policy: assessedPolicy}, maxRedirects: 0,
  }), 404);
  privateResponse(await foreign.request.post(policyUrl, {
    form: {request, csrf: formCsrf(foreignToken, request), policy: "x".repeat(8193)}, maxRedirects: 0,
  }), 404);
  privateResponse(await foreign.request.post(policyUrl, {
    form: {request, csrf: formCsrf(foreignToken, request), policy: escapedNulPolicy}, maxRedirects: 0,
  }), 404);
  privateResponse(await owner.request.post(policyUrl, {
    form: {request, csrf, policy: "x".repeat(8193)}, maxRedirects: 0,
  }), 413);
  const escapedNul = await owner.request.post(policyUrl, {
    form: {request, csrf, policy: escapedNulPolicy}, maxRedirects: 0,
  });
  privateResponse(escapedNul, 422);
  assert((await escapedNul.text()).includes("\\u0000"),
    "the invalid PostgreSQL Unicode escape must be retained as inert textarea text");
  assert.equal(sql(`SELECT count(*) FROM simulation.attempt WHERE id='${request}'::uuid`), "0");

  await policy.fill(invalidPolicy);
  await nativePost(page, form, submitLabel, policyUrl, 422);
  assert.equal(page.url(), policyUrl);
  assert.equal(await page.getByLabel("Política RBAC em JSON", {exact: true}).inputValue(), invalidPolicy);
  const validation = await page.getByRole("alert").textContent();
  assert.equal(validation, "Confira a sintaxe JSON e os recursos e verbos aceitos.");
  assert.equal(await page.locator('[name="request"]').inputValue(), request);
  assert.equal(await page.locator('[name="csrf"]').inputValue(), csrf);
  assert.equal(sql(`SELECT count(*) FROM simulation.attempt WHERE id='${request}'::uuid`), "0");

  const validForm = page.locator('form.lab-policy-editor');
  await validForm.getByLabel("Política RBAC em JSON", {exact: true}).fill(assessedPolicy);
  const created = await nativePost(page, validForm, submitLabel, policyUrl, 303);
  const attemptUrl = new URL(created.headers().location, policyUrl).href;
  assert.equal(attemptUrl, new URL(`/pt-BR/labs/${request}`, base).href);
  await page.waitForURL(attemptUrl);
  assert.equal(await page.locator(".lab-state").getAttribute("data-state"), "capturing");
  assert.equal(await page.locator(".lab-terminal").count(), 0);
  assert(!(await page.locator("body").textContent()).includes(assessedPolicy));

  const replay = await owner.request.post(policyUrl, {
    form: {request, csrf, policy: assessedPolicy}, maxRedirects: 0,
  });
  privateResponse(replay, 303);
  assert.equal(new URL(replay.headers().location, policyUrl).href, attemptUrl);
  privateResponse(await owner.request.post(policyUrl, {
    form: {request, csrf, policy: changedPolicy}, maxRedirects: 0,
  }), 409);
  assert.equal(sql(`SELECT state||'|'||execution_provider FROM simulation.attempt WHERE id='${request}'::uuid`),
    "capturing|kind-rbac");

  const clustersBefore = kindClusters();
  const capturedCluster = runCapture();
  const captured = sql(`SELECT a.state||'|'||a.execution_provider||'|'||s.execution_provider||'|'||
    (s.evidence ? 'score')::text||'|'||(a.result IS NULL)::text||'|'||(a.cleaned_at IS NOT NULL)::text||'|'||
    (s.evidence->>'cluster') FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id
    WHERE a.id='${request}'::uuid`);
  const [captureState, attemptProvider, submissionProvider, evidenceHasScore, resultIsNull, cleaned, cluster] =
    captured.split("|");
  assert.deepEqual([captureState, attemptProvider, submissionProvider, evidenceHasScore, resultIsNull, cleaned],
    ["assessing", "kind-rbac", "kind-rbac", "false", "true", "true"]);
  assert.match(cluster, /^matrix-lab-[0-9a-f]{32}$/u);
  assert.equal(cluster, capturedCluster, "sealed evidence must name the announced cluster");
  assert(!clustersBefore.has(cluster), "capture must not reuse an existing Kind cluster");
  assert(!kindClusters().has(cluster), "capture must synchronously remove its exact Kind cluster");
  assert(!nodeExists(cluster), "capture must remove its exact Kind node");
  privateResponse(await page.reload());
  assert.equal(await page.locator(".lab-state").getAttribute("data-state"), "assessing");

  // Grading owns only sealed PostgreSQL evidence: it must still complete after
  // the learner runtime deadline and without Kind, Docker, or kubectl on PATH.
  sql(`UPDATE simulation.attempt SET expires_at=clock_timestamp()
       WHERE id='${request}'::uuid AND state='assessing'`);
  runGrade();
  privateResponse(await page.reload());
  assert.equal(await page.locator(".lab-state").getAttribute("data-state"), "completed");
  assert.equal(await page.locator(".lab-score").textContent(), "80/100");
  assert.deepEqual(await page.locator(".lab-criteria code").allTextContents(),
    ["get-configmaps", "list-configmaps", "scoped-least-privilege"]);
  assert.deepEqual(await page.locator(".lab-criteria strong").allTextContents(),
    ["50/50", "30/30", "0/20"]);
  assert.equal(await page.locator(".lab-terminal").count(), 0);
  const resultHtml = await page.content();
  assert(!resultHtml.includes(assessedPolicy));
  for (const privateField of ["policy_fingerprint", "role_uid", "role_revision", "observations"]) {
    assert(!resultHtml.includes(privateField), `${privateField} must remain private`);
  }
  const next = page.locator(".next-study");
  await next.getByText(
    "Na última entrega, o critério scoped-least-privilege recebeu 0/20 pontos.", {exact: true},
  ).waitFor();
  assert.equal(new URL(await next.getByRole("link", {name: "Revisar a aula", exact: true})
    .getAttribute("href"), attemptUrl).href, lessonUrl);
  privateResponse(await foreign.request.get(attemptUrl), 404);

  const notebookForm = page.locator('form.lab-mistake-capture');
  const notebookEndpoint = new URL(await notebookForm.getAttribute("action"), attemptUrl).href;
  await nativePost(page, notebookForm, "Salvar no caderno de erros", notebookEndpoint, 303);
  await page.waitForURL(url => /^\/pt-BR\/mistakes\/[0-9a-f-]{36}$/u.test(url.pathname));
  const notebookUrl = page.url();
  await page.getByRole("heading", {name: "Revisar erro", exact: true, level: 1}).waitFor();
  assert.equal(await page.locator(".mistake-practical-score").textContent(), "80/100");
  assert.deepEqual(await page.locator(".mistake-unmet-criteria code").allTextContents(),
    ["scoped-least-privilege"]);
  assert.match(await page.locator(".mistake-unmet-criteria li").textContent(), /0\/20 pontos/u);
  privateResponse(await foreign.request.get(notebookUrl), 404);

  // Enrollment is an owner-operated opt-in fence. Revoking it stops every
  // new form and exact admission replay without erasing durable learner work.
  assert.equal(sql(`DELETE FROM simulation.browser_kubernetes_enrollment
    WHERE edition_id='${edition}'::uuid AND scenario_id='${scenario}'::uuid RETURNING 1`), "1");
  privateResponse(await owner.request.get(policyUrl), 404);
  privateResponse(await owner.request.post(policyUrl, {
    form: {request, csrf, policy: assessedPolicy}, maxRedirects: 0,
  }), 404);
  privateResponse(await page.goto(labsUrl));
  assert.equal(await page.locator(`a[href="${new URL(policyUrl).pathname}"]`).count(), 0);
  assert.equal(await page.locator(`a[href="${new URL(attemptUrl).pathname}"]`).count(), 1,
    "revocation must retain the completed attempt in Recent attempts");
  privateResponse(await page.goto(attemptUrl));
  assert.equal(await page.locator(".lab-score").textContent(), "80/100");
  privateResponse(await page.goto(new URL("/pt-BR/mistakes", base).href));
  assert.equal(await page.locator(`a[href="${new URL(notebookUrl).pathname}"]`).count(), 1);
  privateResponse(await page.goto(notebookUrl));
  assert.equal(await page.locator(".mistake-practical-score").textContent(), "80/100");

  assert.equal(sql(`SELECT state||'|'||(result->>'score')||'/'||(result->>'maximum')||'|'||
    (SELECT count(*) FROM simulation.submission WHERE attempt_id=a.id)::text
    FROM simulation.attempt a WHERE id='${request}'::uuid`), "completed|80/100|1");
  assert(!kindClusters().has(cluster));
  assert(!nodeExists(cluster));
  console.log("Enrolled native Kubernetes policy submission, isolated Kind capture, pure replay grade and scoped recovery passed.");
} finally {
  cleanupAnnouncedCluster();
  if (browser) await browser.close();
  rmSync(scratch, {recursive: true, force: true});
}

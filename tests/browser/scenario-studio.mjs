import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {createHash} from "node:crypto";
import {once} from "node:events";
import {createInterface} from "node:readline";

const LOCALE = "pt-BR";
const CURRICULUM = "1.37";
const OBJECTIVE = "cluster-hardening-1";
const PROGRAM_NAME = "Certified Kubernetes Security Specialist";
const LESSON_TITLE = "Synthetic reading fixture";
const PRIVATE_MATERIAL = [
  "release metadata browser v1",
  "release metadata browser v2",
  "candidate-a.txt",
  "candidate-b.txt",
  "reference_from",
  "matching_bytes",
  "recorded_digest",
];

function privateResponse(response, status = 200) {
  assert(response, "the browser navigation must return an HTTP response");
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function cleanUrl(address) {
  const url = new URL(address);
  url.search = "";
  url.hash = "";
  return url.href;
}

function noPrivateMaterial(html) {
  for (const value of PRIVATE_MATERIAL) {
    assert(!html.includes(value), `private scenario material leaked: ${value}`);
  }
  assert.doesNotMatch(html, /"(?:files|criteria|reference_file)"\s*:/);
}

export async function qualifyFromQueue(worker, database, scenario) {
  const child = spawn(worker, ["--qualification-loop"], {
    env: {...process.env, DATABASE_URL: database},
    stdio: ["ignore", "pipe", "inherit"],
  });
  const exited = once(child, "exit");
  const lines = createInterface({input: child.stdout});
  try {
    const [line] = await Promise.race([
      once(lines, "line", {signal: AbortSignal.timeout(180_000)}),
      exited.then(([code, signal]) => {
        throw new Error(`qualification loop exited before completing a job (${code ?? signal})`);
      }),
    ]);
    assert.equal(line, `Qualified ${scenario} under container-artifact-integrity/v1`);
  } finally {
    lines.close();
    child.kill("SIGTERM");
    const deadline = setTimeout(() => child.kill("SIGKILL"), 5_000);
    try {
      assert.deepEqual(await exited, [0, null], "qualification loop must shut down cleanly");
    } finally {
      clearTimeout(deadline);
    }
  }
}

async function setControl(form, name, value) {
  const control = form.locator(`[name="${name}"]`);
  assert.equal(await control.count(), 1, `expected one ${name} control`);
  if (await control.evaluate(element => element.tagName === "SELECT")) {
    await control.selectOption(value);
  } else {
    await control.fill(value);
  }
}

async function fields(form, names) {
  return Object.fromEntries(await Promise.all(names.map(async name => {
    const control = form.locator(`[name="${name}"]`);
    assert.equal(await control.count(), 1, `expected one ${name} field`);
    return [name, await control.inputValue()];
  })));
}

async function actionUrl(form, fallback) {
  return new URL(await form.getAttribute("action") || fallback, fallback).href;
}

async function nativePost(page, form, expected = 303, expectedFields) {
  const endpoint = await actionUrl(form, page.url());
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST"
      && new URL(candidate.url()).pathname === new URL(endpoint).pathname),
    form.locator('button, input[type="submit"]').first().click(),
  ]);
  if (expectedFields) {
    const submitted = new URLSearchParams(response.request().postData());
    for (const [name, value] of Object.entries(expectedFields)) {
      assert(submitted.get(name) === value, `native submission changed ${name}`);
    }
  }
  if (response.status() !== expected) {
    const html = await response.text();
    assert(!html.includes("Approval is locked") && !html.includes("A aprovação está bloqueada"),
      "the independent reviewer was incorrectly treated as the author");
  }
  privateResponse(response, expected);
  await page.waitForLoadState("domcontentloaded");
  return response;
}

async function authoringFormKey(context, action, program, target) {
  const session = (await context.cookies()).find(cookie => cookie.name === "__Host-matrix");
  assert.match(session?.value ?? "", /^[0-9a-f]{64}$/);
  const hash = createHash("sha256");
  for (const part of ["matrix.authoring.v1", action, program, target, session.value]) {
    const size = Buffer.alloc(8);
    size.writeBigUInt64BE(BigInt(Buffer.byteLength(part)));
    hash.update(size);
    hash.update(part);
  }
  return hash.digest("hex");
}

function scenarioDocument(request, title) {
  const code = `browser-passive-${request.slice(0, 8)}`;
  return {
    code,
    value: JSON.stringify({
      id: code,
      version: 1,
      objective: OBJECTIVE,
      title,
      instructions: "Compare os dois manifestos de texto com o resumo confiável. Copie o texto correspondente para /work/release e registre o SHA-256 em /work/checksum. Não execute nenhum candidato.",
      source: "https://kubernetes.io/docs/tasks/tools/install-kubectl-linux/#verify-the-binary",
      files: [
        {name: "candidate-a.txt", text: "release metadata browser v1\n"},
        {name: "candidate-b.txt", text: "release metadata browser v2\n"},
      ],
      reference_from: "candidate-b.txt",
      reference_file: "reference.sha256",
      criteria: [
        {path: "release", kind: "matching_bytes", points: 70},
        {path: "checksum", kind: "recorded_digest", points: 30},
      ],
    }, null, 2),
  };
}

export async function verifyScenarioStudio(
  adminContext, reviewerContext, learnerContext, base,
) {
  const browser = adminContext.browser();
  assert(browser, "scenario studio verification needs the running Chromium browser");
  const contexts = [];
  try {
    for (const original of [adminContext, reviewerContext, learnerContext]) {
      const context = await browser.newContext({
        javaScriptEnabled: false,
        viewport: {width: 1280, height: 900},
      });
      await context.addCookies(await original.cookies());
      contexts.push(context);
    }
    const [adminNoJs, reviewerNoJs, learnerNoJs] = contexts;
    const [author, reviewer, learner] = await Promise.all(
      contexts.map(context => context.newPage()),
    );

    const programsUrl = new URL(`/${LOCALE}/admin/programs`, base).href;
    privateResponse(await author.goto(programsUrl));
    const programUrl = new URL(await author.getByRole("link", {
      name: PROGRAM_NAME,
      exact: true,
    }).getAttribute("href"), base).href;
    const program = new URL(programUrl).pathname.split("/").pop();
    assert.match(program, /^[0-9a-f-]{36}$/);

    const studioUrl = new URL(`/${LOCALE}/admin/programs/${program}/scenarios`, base).href;
    const createUrl = new URL(`${studioUrl}/new?curriculum=${CURRICULUM}`).href;
    const queueUrl = new URL(`/${LOCALE}/review/scenarios`, base).href;
    privateResponse(await author.goto(studioUrl));
    await author.locator("#scenario-studio").waitFor();
    assert.doesNotMatch(await author.content(), /catalog-data|\/bootstrap\.js/);
    privateResponse(await reviewerNoJs.request.get(studioUrl), 403);
    privateResponse(await learnerNoJs.request.get(studioUrl), 403);
    privateResponse(await adminNoJs.request.get(queueUrl), 403);
    privateResponse(await learnerNoJs.request.get(queueUrl), 403);

    privateResponse(await author.goto(createUrl));
    const draft = author.locator("#scenario-draft");
    await draft.waitFor();
    const create = draft.locator('form[method="post"]');
    assert.equal(await create.locator('[name="curriculum"]').inputValue(), CURRICULUM);
    assert.equal(await create.locator('[name="document"]').inputValue(), "",
      "a new scenario must begin with a blank document");
    await setControl(create, "objective", OBJECTIVE);
    await setControl(create, "ttl_seconds", "120");
    const request = await create.locator('[name="request"]').inputValue();
    assert.match(request, /^[0-9a-f-]{36}$/);
    const title = `Integridade passiva do estúdio ${request.slice(0, 8)}`;
    const document = scenarioDocument(request, title);
    assert(!document.value.includes("#!"), "browser fixtures must remain plain text");
    await setControl(create, "document", document.value);
    const createValues = await fields(create, [
      "curriculum", "objective", "ttl_seconds", "document", "request", "csrf",
    ]);
    const createEndpoint = await actionUrl(create, createUrl);
    privateResponse(await adminNoJs.request.post(createEndpoint, {
      form: {...createValues, csrf: "forged"},
      maxRedirects: 0,
    }), 403);
    privateResponse(await reviewerNoJs.request.post(createEndpoint, {
      form: createValues,
      maxRedirects: 0,
    }), 403);
    privateResponse(await learnerNoJs.request.post(createEndpoint, {
      form: createValues,
      maxRedirects: 0,
    }), 403);

    const learnerProgramUrl = new URL(`/${LOCALE}/programs/${program}`, base).href;
    privateResponse(await learner.goto(learnerProgramUrl));
    const lessonUrl = new URL(await learner.getByRole("link", {
      name: LESSON_TITLE,
      exact: true,
    }).getAttribute("href"), base).href;
    const labsUrl = `${cleanUrl(lessonUrl)}/labs`;
    privateResponse(await learner.goto(labsUrl));
    let learnerHtml = await learner.content();
    assert(!learnerHtml.includes(title), "an unreviewed scenario must stay out of lesson labs");
    noPrivateMaterial(learnerHtml);

    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await author.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/scenario-studio-draft.png`,
        fullPage: true,
      });
    }
    await nativePost(author, create);
    await author.waitForURL(url => new RegExp(
      `/${LOCALE}/admin/programs/${program}/scenarios/[0-9a-f-]{36}`,
    ).test(url.pathname));
    const detailUrl = cleanUrl(author.url());
    const scenario = new URL(detailUrl).pathname.split("/").pop();
    assert.equal(scenario, request, "the requester UUID must become the scenario identity");
    const detail = author.locator("#scenario-detail");
    await detail.waitFor();
    assert((await detail.innerText()).includes(title));
    assert((await detail.innerText()).includes(document.code));
    assert((await detail.innerText()).includes("release metadata browser v2"));
    privateResponse(await reviewerNoJs.request.get(detailUrl), 403);
    privateResponse(await learnerNoJs.request.get(detailUrl), 403);

    privateResponse(await adminNoJs.request.post(createEndpoint, {
      form: createValues,
      maxRedirects: 0,
    }), 303);
    privateResponse(await adminNoJs.request.post(createEndpoint, {
      form: {...createValues, document: createValues.document.replace(title, `${title} alterada`)},
      maxRedirects: 0,
    }), 409);

    privateResponse(await reviewer.goto(queueUrl));
    const queue = reviewer.locator("#scenario-review-queue");
    await queue.waitFor();
    assert(!(await queue.innerText()).includes("release metadata browser v2"),
      "the review queue must not inline full scenario files");
    const reviewUrl = new URL(`/${LOCALE}/review/scenarios/${scenario}`, base).href;
    const reviewLink = queue.locator(`a[href="/${LOCALE}/review/scenarios/${scenario}"]`);
    assert.equal(await reviewLink.count(), 1);
    await reviewLink.click();
    assert.equal(cleanUrl(reviewer.url()), reviewUrl);
    const reviewDetail = reviewer.locator("#scenario-review-detail");
    await reviewDetail.waitFor();
    assert((await reviewDetail.innerText()).includes(title));
    assert((await reviewDetail.innerText()).includes("release metadata browser v2"));
    const approval = reviewDetail.locator("form#scenario-review-approval");
    assert.equal(await reviewDetail.locator("#scenario-qualification-state").getAttribute("data-state"), "pending");
    assert.equal(await approval.count(), 0);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await reviewer.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/scenario-qualification-pending.png`,
        fullPage: true,
      });
    }
    const digest = (await reviewDetail.locator(".scenario-digest code").innerText()).trim();
    assert.match(digest, /^[0-9a-f]{64}$/);
    const rationale = "Definição passiva, origem HTTPS e arquivos de texto conferidos.";
    const premature = await reviewerNoJs.request.post(reviewUrl, {
      form: {digest, rationale, csrf: await authoringFormKey(reviewerNoJs, "scenario-review", scenario, digest)},
      maxRedirects: 0,
    });
    privateResponse(premature, 409);
    assert.match(await premature.text(), /Teste de execução obrigatório/);

    const worker = process.env.TEST_SCENARIO_QUALIFICATION_BIN;
    const database = process.env.TEST_SCENARIO_QUALIFICATION_DATABASE_URL;
    assert(worker && database, "scenario studio verification needs the restricted worker login");
    await qualifyFromQueue(worker, database, scenario);
    privateResponse(await learner.goto(labsUrl));
    assert(!(await learner.content()).includes(title), "qualification alone must preserve draft privacy");
    privateResponse(await reviewer.reload());
    assert.equal(await reviewDetail.locator("#scenario-qualification-state").getAttribute("data-state"), "passed");
    const approvalValues = await fields(approval, ["digest", "csrf", "rationale"]);
    assert(approvalValues.csrf === await authoringFormKey(
      reviewerNoJs, "scenario-review", scenario, approvalValues.digest,
    ), "SSR review form key must match the reviewer session and digest");
    approvalValues.rationale = rationale;
    const approvalEndpoint = await actionUrl(approval, reviewUrl);

    privateResponse(await reviewerNoJs.request.post(approvalEndpoint, {
      form: {...approvalValues, csrf: "forged"},
      maxRedirects: 0,
    }), 403);
    privateResponse(await adminNoJs.request.post(approvalEndpoint, {
      form: approvalValues,
      maxRedirects: 0,
    }), 403);
    privateResponse(await learnerNoJs.request.post(approvalEndpoint, {
      form: approvalValues,
      maxRedirects: 0,
    }), 403);

    const staleDigest = `${approvalValues.digest[0] === "0" ? "1" : "0"}${approvalValues.digest.slice(1)}`;
    const staleCsrf = await authoringFormKey(
      reviewerNoJs, "scenario-review", scenario, staleDigest,
    );
    privateResponse(await reviewerNoJs.request.post(approvalEndpoint, {
      form: {...approvalValues, digest: staleDigest, csrf: staleCsrf},
      maxRedirects: 0,
    }), 409);

    await setControl(approval, "rationale", approvalValues.rationale);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await reviewer.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/scenario-studio-review.png`,
        fullPage: true,
      });
    }
    await reviewer.setViewportSize({width: 390, height: 844});
    assert(await reviewer.evaluate(() => (
      document.documentElement.scrollWidth <= window.innerWidth
    )), "the exact review document must fit a narrow viewport");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await reviewer.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/scenario-studio-mobile.png`,
        fullPage: true,
      });
    }
    await reviewer.setViewportSize({width: 1280, height: 900});
    await nativePost(reviewer, approval, 303, approvalValues);
    await reviewer.waitForURL(url => url.pathname === new URL(reviewUrl).pathname
      && url.searchParams.get("saved") === "approved");
    await reviewer.locator("#scenario-review-detail").waitFor();
    privateResponse(await reviewerNoJs.request.post(approvalEndpoint, {
      form: approvalValues,
      maxRedirects: 0,
    }), 303);
    privateResponse(await reviewerNoJs.request.post(approvalEndpoint, {
      form: {...approvalValues, rationale: "Justificativa diferente."},
      maxRedirects: 0,
    }), 409);

    privateResponse(await learner.goto(labsUrl));
    learnerHtml = await learner.content();
    assert(learnerHtml.includes(title),
      "an independently approved scenario must enter the existing lesson lab list");
    assert(learnerHtml.includes("Não execute nenhum candidato."));
    noPrivateMaterial(learnerHtml);
    assert.equal(await learner.locator(
      `form input[name="scenario"][value="${scenario}"]`,
    ).count(), 1);

    privateResponse(await author.goto(studioUrl));
    await author.locator("#scenario-studio").waitFor();
    assert((await author.locator("#scenario-studio").innerText()).includes(title));
    console.log("Scenario authoring, automatic Docker qualification, independent review, learner visibility and terminal separation passed.");
  } finally {
    await Promise.all(contexts.map(context => context.close()));
  }
}

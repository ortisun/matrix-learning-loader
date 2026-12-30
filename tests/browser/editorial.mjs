import assert from "node:assert/strict";
import {lessonExample} from "./authoring.mjs";

function privateResponse(response, status = 200) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

async function fields(page, names) {
  const values = {};
  for (const name of names) {
    values[name] = await page.locator(`input[name="${name}"]`).inputValue();
  }
  return values;
}

async function submit(page, endpoint, label) {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST"
      && new URL(response.url()).pathname === new URL(endpoint).pathname),
    page.getByRole("button", {name: label, exact: true}).click(),
  ]);
  privateResponse(response, 303);
  await page.waitForURL(url => url.pathname === new URL(endpoint).pathname
    && url.searchParams.get("saved") === "true");
}

export async function verifyEditorial(administrator, reviewer, learner, anonymousPage, base) {
  const browser = administrator.browser();
  assert(browser, "editorial verification needs the running browser");
  const contextOptions = {javaScriptEnabled: false, viewport: {width: 1280, height: 900}};
  const adminContext = await browser.newContext(contextOptions);
  const reviewContext = await browser.newContext(contextOptions);
  try {
    await adminContext.addCookies(await administrator.cookies());
    await reviewContext.addCookies(await reviewer.cookies());
    const admin = await adminContext.newPage();
    const editor = await reviewContext.newPage();
    const firstTitle = "Comparar duas quantidades";
    const secondTitle = "Comparar duas quantidades: revisão 2";
    privateResponse(await admin.goto(new URL("/pt-BR/admin/programs", base).href));
    const programUrl = new URL(await admin.getByRole("link", {
      name: "Fundamentos de Álgebra", exact: true,
    }).getAttribute("href"), base).href;
    const otherProgramUrl = new URL(await admin.getByRole("link", {
      name: "Introdução a Redes", exact: true,
    }).getAttribute("href"), base).href;
    privateResponse(await admin.goto(programUrl));
    const firstEdition = new URL(await admin.getByRole("link", {name: firstTitle, exact: true})
      .getAttribute("href"), base).pathname.split("/").pop();
    const secondEdition = new URL(await admin.getByRole("link", {name: secondTitle, exact: true})
      .getAttribute("href"), base).pathname.split("/").pop();
    assert.notEqual(firstEdition, secondEdition);
    const programId = new URL(programUrl).pathname.split("/").pop();
    const otherProgramId = new URL(otherProgramUrl).pathname.split("/").pop();
    const listingUrl = programUrl + "/listing";
    const queueUrl = new URL("/pt-BR/review", base).href;
    const reviewUrl = edition => new URL(`/pt-BR/review/programs/${programId}/lessons/${edition}`, base).href;
    const firstReview = reviewUrl(firstEdition);
    const secondReview = reviewUrl(secondEdition);
    const publicProgram = new URL(`/pt-BR/programs/${programId}`, base).href;
    const publicLesson = edition => new URL(`/pt-BR/lessons/${edition}`, base).href;
    const post = (context, url, form) => context.request.post(url, {form, maxRedirects: 0});
    async function publicSearch() {
      const result = await learner.request.post(new URL("/api/search", base).href, {data: {
        query: firstTitle, locale: "pt-BR", program: "algebra-foundations", limit: 5,
      }});
      privateResponse(result);
      return (await result.json()).hits.map(hit => new URL(hit.href, base).href);
    }

    for (const url of [queueUrl, firstReview, listingUrl]) {
      privateResponse(await anonymousPage.request.get(url), 401);
      privateResponse(await learner.request.get(url), 403);
    }
    privateResponse(await administrator.request.get(queueUrl), 403);
    privateResponse(await administrator.request.get(firstReview), 403);
    privateResponse(await reviewer.request.get(listingUrl), 403);
    privateResponse(await reviewer.request.get(new URL(
      `/pt-BR/review/programs/${otherProgramId}/lessons/${firstEdition}`, base,
    ).href), 404);

    await admin.getByRole("link", {name: "Visibilidade no catálogo", exact: true}).click();
    assert.equal(admin.url(), listingUrl);
    assert.doesNotMatch(await admin.content(), /catalog-data|\/bootstrap\.js/);
    const blockedListing = {...await fields(admin, ["version", "request_id", "csrf"]),
      listed: "true", rationale: "Disponibilizar o material após revisão editorial."};
    privateResponse(await post(administrator, listingUrl, blockedListing), 409);
    assert.equal((await anonymousPage.request.get(publicProgram)).status(), 404);

    privateResponse(await editor.goto(new URL("/pt-BR/courses", base).href));
    await editor.getByRole("link", {name: "Revisão editorial", exact: true}).click();
    assert.equal(editor.url(), queueUrl);
    await editor.getByRole("heading", {name: "Revisão editorial", exact: true}).waitFor();
    await editor.locator(`a[href="${new URL(firstReview).pathname}"]`).click();
    assert.equal(editor.url(), firstReview);
    assert.doesNotMatch(await editor.content(), /catalog-data|\/bootstrap\.js/);
    const firstApproval = {...await fields(editor, ["digest", "csrf"]),
      rationale: "Exemplo original, objetivo e referências conferidos para esta revisão."};
    assert.match(firstApproval.digest, /^[0-9a-f]{64}$/i);
    privateResponse(await post(reviewer, firstReview, {...firstApproval, csrf: "forged"}), 403);
    privateResponse(await post(administrator, firstReview, firstApproval), 403);
    privateResponse(await post(reviewer, secondReview, firstApproval), 403);
    const staleDigest = (firstApproval.digest[0] === "0" ? "1" : "0") + firstApproval.digest.slice(1);
    privateResponse(await post(reviewer, firstReview, {...firstApproval, digest: staleDigest}), 409);
    const forgedActor = await post(reviewer, firstReview, {...firstApproval,
      reviewer_user_id: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"});
    assert([400, 422].includes(forgedActor.status()), "the reviewer identity must not come from the form");
    assert.match(forgedActor.headers()["cache-control"] ?? "", /private, no-store/);
    await editor.locator('[name="rationale"]').fill(firstApproval.rationale);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      assert.equal(await editor.locator("body > header").count(), 1);
      await editor.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/editorial-review.png`});
    }
    await submit(editor, firstReview, "Aprovar revisão");
    privateResponse(await post(reviewer, firstReview, firstApproval), 303);
    privateResponse(await post(reviewer, firstReview, {...firstApproval,
      rationale: "Uma justificativa diferente não substitui a primeira decisão."}), 409);
    assert.equal((await anonymousPage.request.get(publicProgram)).status(), 404);
    assert.equal((await anonymousPage.request.get(publicLesson(firstEdition))).status(), 401);
    assert.equal((await learner.request.get(publicLesson(firstEdition))).status(), 404);
    assert.deepEqual(await publicSearch(), []);

    privateResponse(await admin.goto(listingUrl));
    const firstListing = {...await fields(admin, ["version", "request_id", "csrf"]),
      listed: "true", rationale: "Publicar a primeira aula aprovada, com cobertura ainda parcial."};
    privateResponse(await post(reviewer, listingUrl, firstListing), 403);
    privateResponse(await post(administrator, otherProgramUrl + "/listing", firstListing), 403);
    privateResponse(await post(administrator, listingUrl, {...firstListing, csrf: "forged"}), 403);
    await admin.locator('[name="rationale"]').fill(firstListing.rationale);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await admin.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/editorial-listing.png`});
    }
    await submit(admin, listingUrl, "Publicar no catálogo");
    privateResponse(await post(administrator, listingUrl, firstListing), 303);
    assert.equal((await anonymousPage.goto(publicProgram)).status(), 200);
    assert.equal(await anonymousPage.locator(`.syllabus a[href="/pt-BR/lessons/${firstEdition}"]`).count(), 1);
    assert.equal(await anonymousPage.locator(`a[href="/pt-BR/lessons/${secondEdition}"]`).count(), 0);
    assert.equal((await anonymousPage.request.get(publicLesson(secondEdition))).status(), 401);
    assert.equal((await learner.request.get(publicLesson(secondEdition))).status(), 404);
    assert.equal((await anonymousPage.request.get(publicLesson(firstEdition))).status(), 401);
    const firstPublic = await learner.request.get(publicLesson(firstEdition));
    assert.equal(firstPublic.status(), 200);
    assert((await firstPublic.text()).includes(firstTitle));
    assert.deepEqual(await publicSearch(), [publicLesson(firstEdition)]);

    privateResponse(await editor.goto(secondReview));
    assert.equal(await editor.locator(".editorial-copy pre > code").textContent(), lessonExample);
    assert.equal(await editor.locator("[data-lesson-example-probe]").count(), 0);
    const secondApproval = {...await fields(editor, ["digest", "csrf"]),
      rationale: "Revisão 2 conferida; o exemplo e o objetivo continuam consistentes."};
    const concurrentApprovals = await Promise.all([
      post(reviewer, secondReview, secondApproval),
      post(reviewer, secondReview, secondApproval),
    ]);
    for (const response of concurrentApprovals) privateResponse(response, 303);
    assert.equal(concurrentApprovals[0].headers().location, concurrentApprovals[1].headers().location);
    privateResponse(await editor.goto(secondReview));
    assert.equal(await editor.getByRole("button", {name: "Aprovar revisão", exact: true}).count(), 0);
    assert.equal((await anonymousPage.goto(publicProgram)).status(), 200);
    assert.equal(await anonymousPage.locator(`.syllabus a[href="/pt-BR/lessons/${secondEdition}"]`).count(), 1);
    assert.equal(await anonymousPage.locator(`a[href="/pt-BR/lessons/${firstEdition}"]`).count(), 0);
    assert.deepEqual(await publicSearch(), [publicLesson(secondEdition)]);
    for (const [edition, title] of [[firstEdition, firstTitle], [secondEdition, secondTitle]]) {
      assert.equal((await anonymousPage.request.get(publicLesson(edition))).status(), 401);
      const published = await learner.request.get(publicLesson(edition));
      assert.equal(published.status(), 200);
      assert((await published.text()).includes(title));
    }
    const publishedReader = await learner.newPage();
    try {
      await publishedReader.setViewportSize({width: 390, height: 844});
      const errors = [];
      publishedReader.on("pageerror", error => errors.push(error.message));
      assert.equal((await publishedReader.goto(publicLesson(secondEdition))).status(), 200);
      await publishedReader.waitForLoadState("networkidle");
      const example = publishedReader.locator(".lesson-copy pre");
      assert.equal(await example.locator("code").textContent(), lessonExample);
      assert.equal(await publishedReader.locator("[data-lesson-example-probe]").count(), 0);
      assert(await example.evaluate(element => element.scrollWidth > element.clientWidth
        && document.documentElement.scrollWidth <= window.innerWidth));
      await example.focus();
      assert(await example.evaluate(element => element === document.activeElement));
      assert.deepEqual(errors, []);
    } finally {
      await publishedReader.close();
    }

    privateResponse(await admin.goto(listingUrl));
    const unlisting = {...await fields(admin, ["version", "request_id", "csrf"]),
      listed: "false", rationale: "Retirada temporária do catálogo para a verificação do fluxo."};
    assert.notEqual(unlisting.version, firstListing.version);
    await admin.locator('[name="rationale"]').fill(unlisting.rationale);
    await submit(admin, listingUrl, "Retirar do catálogo");
    privateResponse(await post(administrator, listingUrl, firstListing), 303);
    privateResponse(await post(administrator, listingUrl, unlisting), 303);
    privateResponse(await post(administrator, listingUrl, {...firstListing,
      rationale: "Uma repetição alterada não republica o curso."}), 409);
    assert.equal((await anonymousPage.request.get(publicProgram)).status(), 404,
      "replaying the original publication must not undo a later unlisting");
    for (const url of [publicLesson(firstEdition), publicLesson(secondEdition)]) {
      assert.equal((await anonymousPage.request.get(url)).status(), 401);
      assert.equal((await learner.request.get(url)).status(), 404,
        "replaying the original publication must not undo a later unlisting");
    }
    assert.deepEqual(await publicSearch(), []);
    privateResponse(await reviewer.request.get(firstReview));
    privateResponse(await reviewer.request.get(secondReview));
    console.log("Separate editorial authority, no-script approval and listing, immutable decisions, canonical editions and publication replay passed.");
  } finally {
    await Promise.all([adminContext.close(), reviewContext.close()]);
  }
}

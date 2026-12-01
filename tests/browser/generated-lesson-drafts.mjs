import assert from "node:assert/strict";
import {randomUUID} from "node:crypto";
import {mkdir} from "node:fs/promises";
import {join} from "node:path";

const uuid = /^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/;

function privateResponse(response, status = 200, referrer = false) {
  assert(response, "expected an HTTP response");
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
  if (referrer) assert.equal(response.headers()["referrer-policy"], "no-referrer");
}

function pathOf(value, base) {
  const url = new URL(value, base);
  assert.equal(url.origin, new URL(base).origin);
  return url.pathname;
}

async function screenshot(page, filename) {
  const directory = process.env.TEST_GENERATION_SCREENSHOTS;
  if (!directory) return;
  await mkdir(directory, {recursive: true});
  await page.screenshot({path: join(directory, filename), fullPage: true});
}

async function draftFields(page) {
  const form = page.locator("form.generated-lesson-form");
  assert.equal((await form.getAttribute("method")).toLowerCase(), "post");
  const fields = {};
  for (const name of ["request_id", "csrf", "lesson_id", "title", "body"]) {
    fields[name] = await form.locator(`[name="${name}"]`).inputValue();
  }
  assert.match(fields.request_id, uuid);
  assert.match(fields.csrf, /^[a-f0-9]{64}$/);
  return {form, fields};
}

/**
 * Exercises the no-script generated-claim -> lesson -> independent review flow.
 *
 * Returns the created edition and stable lineage paths so the disposable shell
 * harness can verify the matching PostgreSQL records after Chromium exits.
 */
export async function verifyGeneratedLessonDrafts({
  owner, other, strict, anonymous, reviewer, link, claim, receiptPath, base, publishedProgram,
}) {
  assert(owner && other && strict && anonymous && reviewer);
  assert.match(claim.source_id, uuid);
  assert.equal(claim.quote, "Conteúdo sintético complementar.");
  const program = typeof publishedProgram === "string"
    ? publishedProgram
    : publishedProgram?.id ?? publishedProgram?.program_id;
  assert.match(program ?? "", uuid, "publishedProgram must be the source program public UUID");

  const previewPath = receiptPath + "/lesson-drafts/1";
  const previewUrl = new URL(previewPath, base).href;
  assert.equal(await link.getAttribute("href"), previewPath);
  const foreignReceipt = await other.request.get(new URL(receiptPath, base).href);
  privateResponse(foreignReceipt, 404, true);
  assert.doesNotMatch(await foreignReceipt.text(), /Criar rascunho de aula/,
    "a non-manager outside the evidence scope must not receive the authoring action");
  for (const [context, status] of [[anonymous, 401], [other, 403], [strict, 423]]) {
    privateResponse(await context.request.get(previewUrl), status, true);
  }

  const page = await owner.newPage();
  const reviewPage = await reviewer.newPage();
  const authorReview = await owner.newPage();
  try {
    privateResponse(await page.goto(previewUrl), 200, true);
    assert.equal(await page.locator("script").count(), 0,
      "the editorial intake must work without client-side script");
    await page.getByRole("heading", {name: "Criar rascunho de aula", exact: true, level: 1}).waitFor();
    const source = page.locator(".generated-lesson-source");
    const sourceEditionPath = `/pt-BR/lessons/${claim.source_id}`;
    assert.equal((await other.request.get(new URL(sourceEditionPath, base).href)).status(), 200,
      "the cited source edition must already belong to a listed program");
    assert.equal(await source.locator(".generated-lesson-evidence > p").textContent(), claim.text);
    assert.equal(await source.locator("blockquote > p").textContent(), claim.quote);
    assert.equal(await source.locator(`a[href="${sourceEditionPath}"]`).count(), 1);
    assert.equal(await page.locator('[name="source_id"], [name="source_locale"], [name="quote"]').count(), 0,
      "source authority must not be accepted from the browser form");

    await page.getByRole("link", {name: "English", exact: true}).click();
    assert.equal(pathOf(page.url(), base), previewPath.replace("/pt-BR/", "/en-US/"));
    assert.equal(await page.locator("html").getAttribute("lang"), "en-US");
    assert.equal(await page.locator(`a[href="${sourceEditionPath}"]`).count(), 1,
      "changing UI language must keep the Portuguese source edition pinned");
    assert.equal(await page.locator(".generated-lesson-evidence blockquote > p").textContent(), claim.quote);
    await page.getByRole("link", {name: "Português", exact: true}).click();
    assert.equal(pathOf(page.url(), base), previewPath);

    const initial = await draftFields(page);
    const lessonId = `generated-${initial.fields.request_id.slice(0, 12)}`;
    const editedTitle = "Aula revisada sobre conteúdo complementar";
    const editedBody = [
      "Esta aula foi editada para apresentar o conteúdo complementar de forma clara aos estudantes.",
      "O manuscrito editorial é independente da afirmação original e mantém a fonte verificada como prova.",
    ].join("\n\n");
    assert.notEqual(editedBody, claim.text);
    await initial.form.locator('[name="lesson_id"]').fill(lessonId);
    await initial.form.locator('[name="title"]').fill(editedTitle);
    await initial.form.locator('[name="body"]').fill(editedBody);
    const confirmation = initial.form.getByRole("checkbox", {
      name: "Revisei e editei esta aula e confirmei que o trecho verificado a fundamenta.", exact: true,
    });
    assert.equal(await confirmation.isChecked(), false);
    assert.equal(await confirmation.getAttribute("required"), "");
    await confirmation.check();
    const {fields: edited} = await draftFields(page);
    const fields = {...edited, confirmed: "on"};
    const post = form => owner.request.post(previewUrl, {form, maxRedirects: 0});

    privateResponse(await post({...edited}), 422, true);
    privateResponse(await post({...fields, csrf: "invalid"}), 403, true);
    privateResponse(await post({...fields, request_id: randomUUID()}), 403, true);
    privateResponse(await post({...fields, source_id: claim.source_id}), 422, true);

    await screenshot(page, "generated-lesson-draft-desktop.png");
    await page.setViewportSize({width: 390, height: 844});
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1));
    await screenshot(page, "generated-lesson-draft-mobile.png");
    await page.setViewportSize({width: 1280, height: 840});

    const [created, concurrent] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "POST"
        && new URL(response.url()).pathname === previewPath),
      post(fields),
      initial.form.getByRole("button", {name: "Salvar rascunho para revisão", exact: true}).click(),
    ]);
    privateResponse(created, 303, true);
    privateResponse(concurrent, 303, true);
    assert.equal(created.headers().location, concurrent.headers().location,
      "concurrent identical confirmations must converge on one edition");
    const savedUrl = new URL(created.headers().location, previewUrl);
    assert.equal(savedUrl.search, "?saved=true");
    const savedPattern = new RegExp(`^/pt-BR/admin/programs/${program}/lessons/([a-f0-9-]{36})$`);
    const savedMatch = savedUrl.pathname.match(savedPattern);
    assert(savedMatch, `unexpected generated lesson redirect ${savedUrl.href}`);
    const edition = savedMatch[1];
    assert.match(edition, uuid);
    await page.waitForURL(savedUrl.href);

    const replay = await post(fields);
    privateResponse(replay, 303, true);
    assert.equal(new URL(replay.headers().location, previewUrl).href, savedUrl.href);
    const conflict = await post({...fields, body: editedBody + "\n\nAlteração posterior."});
    privateResponse(conflict, 409, true);
    assert((await conflict.text()).includes("Alteração posterior."));

    await page.getByRole("heading", {name: editedTitle, exact: true, level: 2}).waitFor();
    assert.deepEqual(await page.locator(".authoring-copy > p").allTextContents(), editedBody.split("\n\n"));
    const authorProof = page.locator(".generated-lesson-provenance");
    assert.equal(await authorProof.locator(".generated-lesson-provenance-claim").textContent(), claim.text);
    assert.equal(await authorProof.locator("blockquote > p").textContent(), claim.quote);
    const sourcePath = await authorProof.locator(".generated-lesson-provenance-source").getAttribute("href");
    assert.equal(sourcePath, sourceEditionPath);

    const reviewPath = `/pt-BR/review/programs/${program}/lessons/${edition}`;
    const reviewUrl = new URL(reviewPath, base).href;
    const publicPath = `/pt-BR/lessons/${edition}`;
    const publicUrl = new URL(publicPath, base).href;
    assert.equal((await anonymous.request.get(publicUrl)).status(), 401);
    assert.equal((await other.request.get(publicUrl)).status(), 404,
      "the generated edition must remain unpublished until independent review");

    privateResponse(await authorReview.goto(reviewUrl));
    assert(await authorReview.getByText("Revisor independente necessário", {exact: true}).isVisible());
    assert.equal(await authorReview.getByRole("button", {name: "Aprovar revisão", exact: true}).count(), 0,
      "the generated lesson author must not approve the same edition");

    privateResponse(await reviewPage.goto(reviewUrl));
    await reviewPage.getByRole("heading", {name: editedTitle, exact: true, level: 1}).waitFor();
    assert.deepEqual(await reviewPage.locator(".editorial-copy > p").allTextContents(),
      editedBody.split("\n\n"),
      "the reviewer must inspect the edited manuscript");
    const reviewProof = reviewPage.locator(".generated-lesson-provenance");
    assert.equal(await reviewProof.locator(".generated-lesson-provenance-claim").textContent(), claim.text,
      "the reviewer must see the immutable original generated claim separately");
    assert.equal(await reviewProof.locator("blockquote > p").textContent(), claim.quote,
      "the reviewer must see the immutable verified quote separately");
    assert.equal(await reviewProof.locator(".generated-lesson-provenance-source").getAttribute("href"),
      sourceEditionPath);
    await screenshot(reviewPage, "generated-lesson-review.png");

    const reviewForm = reviewPage.locator("form.editorial-form");
    assert.match(await reviewForm.locator('[name="digest"]').inputValue(), /^[a-f0-9]{64}$/);
    assert.match(await reviewForm.locator('[name="csrf"]').inputValue(), /^[a-f0-9]{64}$/);
    await reviewPage.locator("#review-rationale").fill(
      "O manuscrito editado, a afirmação original e o trecho verificado foram conferidos separadamente.",
    );
    const [approved] = await Promise.all([
      reviewPage.waitForResponse(response => response.request().method() === "POST"
        && new URL(response.url()).pathname === reviewPath),
      reviewPage.getByRole("button", {name: "Aprovar revisão", exact: true}).click(),
    ]);
    privateResponse(approved, 303);
    await reviewPage.waitForURL(url => url.pathname === reviewPath
      && url.searchParams.get("saved") === "true");

    const published = await other.request.get(publicUrl);
    assert.equal(published.status(), 200,
      "the already-listed source program should expose the edition after approval");
    assert.equal((await anonymous.request.get(publicUrl)).status(), 401,
      "public catalog lessons still require an authenticated reader");
    const publicHtml = await published.text();
    assert(publicHtml.includes(editedTitle));
    assert(publicHtml.includes("Esta aula foi editada"));

    // Start revision 2 only after revision 1 is independently approved and public.
    privateResponse(await page.goto(savedUrl.href));
    const nextRevision = page.getByRole("link", {name: "Criar próxima revisão", exact: true});
    const revisionFormUrl = new URL(await nextRevision.getAttribute("href"), savedUrl).href;
    assert.equal(new URL(revisionFormUrl).pathname,
      `/pt-BR/admin/programs/${program}/lessons/new`);
    assert.equal(new URL(revisionFormUrl).searchParams.get("from"), edition);
    await nextRevision.click();
    assert.equal(page.url(), revisionFormUrl);
    await page.getByRole("heading", {name: "Nova revisão", exact: true, level: 1}).waitFor();

    const revisionForm = page.locator("form.authoring-form");
    assert.equal((await revisionForm.getAttribute("method")).toLowerCase(), "post");
    const revisionAction = new URL(await revisionForm.getAttribute("action"), base).href;
    assert.equal(new URL(revisionAction).pathname,
      `/pt-BR/admin/programs/${program}/lessons/new`);
    const revisionFields = {};
    for (const name of [
      "origin", "csrf", "curriculum", "revision", "objective", "lesson_id", "language",
      "title", "body", "sources",
    ]) {
      revisionFields[name] = await revisionForm.locator(`[name="${name}"]`).inputValue();
    }
    assert.equal(revisionFields.origin, edition,
      "the generated parent edition must be submitted as the revision origin");
    assert.match(revisionFields.csrf, /^[a-f0-9]{64}$/);
    assert.equal(revisionFields.revision, "2");
    assert.equal(revisionFields.lesson_id, lessonId);
    assert.equal(revisionFields.language, "pt-BR");
    assert.equal(revisionFields.title, editedTitle);
    assert.equal(revisionFields.body, editedBody);
    assert.equal(await page.locator("#lesson-id").getAttribute("readonly"), "");
    assert(await page.locator("#lesson-language").isDisabled());
    assert.equal(await revisionForm.locator('input[type="hidden"][name="language"]').count(), 1);

    const revise = form => owner.request.post(revisionAction, {form, maxRedirects: 0});
    const {origin: _removedOrigin, ...withoutOrigin} = revisionFields;
    privateResponse(await revise(withoutOrigin), 403);
    privateResponse(await revise({...revisionFields, lesson_id: lessonId + "-forged"}), 422);
    privateResponse(await revise({...revisionFields, language: "en-US"}), 422);

    const revisionTitle = editedTitle + ": revisão 2";
    const revisionBody = editedBody
      + "\n\nA segunda revisão esclarece que a prova de origem continua vinculada à família da aula.";
    await revisionForm.locator('[name="title"]').fill(revisionTitle);
    await revisionForm.locator('[name="body"]').fill(revisionBody);
    const [revisionSaved] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "POST"
        && new URL(response.url()).pathname === new URL(revisionAction).pathname),
      revisionForm.getByRole("button", {name: "Salvar rascunho", exact: true}).click(),
    ]);
    privateResponse(revisionSaved, 303);
    const revisionSavedUrl = new URL(revisionSaved.headers().location, revisionAction);
    const revisionMatch = revisionSavedUrl.pathname.match(savedPattern);
    assert(revisionMatch, `unexpected generated revision redirect ${revisionSavedUrl.href}`);
    const revisionEdition = revisionMatch[1];
    assert.match(revisionEdition, uuid);
    assert.notEqual(revisionEdition, edition);
    assert.equal(revisionSavedUrl.search, "?saved=true");
    await page.waitForURL(revisionSavedUrl.href);

    await page.getByRole("heading", {name: revisionTitle, exact: true, level: 2}).waitFor();
    assert.deepEqual(await page.locator(".authoring-copy > p").allTextContents(),
      revisionBody.split("\n\n"));
    assert.match(await page.locator(".authoring-preview header p").textContent(), /revisão 2/);
    const revisionProof = page.locator(".generated-lesson-provenance");
    assert.equal(await revisionProof.locator(".generated-lesson-provenance-claim").textContent(), claim.text);
    assert.equal(await revisionProof.locator("blockquote > p").textContent(), claim.quote);
    assert.equal(await revisionProof.locator(".generated-lesson-provenance-source").getAttribute("href"),
      sourceEditionPath);

    const revisionReviewPath = `/pt-BR/review/programs/${program}/lessons/${revisionEdition}`;
    privateResponse(await authorReview.goto(new URL(revisionReviewPath, base).href));
    assert(await authorReview.getByText("Revisor independente necessário", {exact: true}).isVisible());
    assert.equal(await authorReview.getByRole("button", {name: "Aprovar revisão", exact: true}).count(), 0);
    privateResponse(await reviewPage.goto(new URL(revisionReviewPath, base).href));
    await reviewPage.getByRole("heading", {name: revisionTitle, exact: true, level: 1}).waitFor();
    assert(await reviewPage.getByRole("button", {name: "Aprovar revisão", exact: true}).isVisible(),
      "revision 2 must require a fresh independent decision");
    assert.equal(await reviewPage.locator(".generated-lesson-provenance-claim").textContent(), claim.text);
    assert.equal(await reviewPage.locator(".generated-lesson-provenance blockquote > p").textContent(), claim.quote);

    assert.equal((await other.request.get(publicUrl)).status(), 200,
      "the approved first edition must remain visible while revision 2 awaits review");
    const revisionPublicPath = `/pt-BR/lessons/${revisionEdition}`;
    assert.equal((await anonymous.request.get(new URL(revisionPublicPath, base).href)).status(), 401);
    assert.equal((await other.request.get(new URL(revisionPublicPath, base).href)).status(), 404,
      "the unreviewed second edition must not be public");

    console.log("A generated claim became one reviewed public lesson; its sealed native revision inherited provenance and remained pending independent review.");
    return {
      edition,
      revisionEdition,
      lessonId,
      sourceId: claim.source_id,
      proofPath: reviewPath,
      sourcePath,
      previewPath,
      reviewPath,
      publicPath,
      revisionReviewPath,
      revisionPublicPath,
    };
  } finally {
    await Promise.all([page.close(), reviewPage.close(), authorReview.close()]);
  }
}

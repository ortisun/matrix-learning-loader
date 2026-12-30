import assert from "node:assert/strict";
import { chromium } from "playwright";
import { verifyReadiness, verifyReadinessBeforePractice, verifyReadinessItemHistory } from "./readiness.mjs";

const base = process.env.TEST_BASE_URL;
assert(base, "TEST_BASE_URL is required");
const browser = await chromium.launch({ executablePath: process.env.CHROME_BINARY || undefined });
try {
  const page = await browser.newPage();
  const errors = [];
  const lessonByLocale = new Map();
  async function signedIn(token) {
    const context = await browser.newContext();
    await context.addCookies([{name:"__Host-matrix", value:token, url:base.replace("http:", "https:") + "/", secure:true, httpOnly:true, sameSite:"Strict"}]);
    return context;
  }
  const first = await signedIn(process.env.TEST_SESSION);
  const lessonPage = await first.newPage();
  page.on("pageerror", error => errors.push(error.message));
  lessonPage.on("pageerror", error => errors.push(error.message));
  for (const [locale, heading] of [["en-US", "Courses"], ["pt-BR", "Cursos"]]) {
    // Without a session the home is the list of courses, and so is its tab.
    const raw = await page.request.get(base + "/" + locale);
    assert.equal(raw.status(), 200);
    const html = await raw.text();
    assert(html.includes("<h1>" + heading + "</h1>"));
    assert(html.includes("<title>" + heading + " · Matrix Learning Loader</title>"));
    await page.goto(base + "/" + locale);
    await page.waitForLoadState("networkidle");
    assert.equal(await page.locator("html").getAttribute("lang"), locale);
    // Light is the default theme whatever the system preference.
    const canvas = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    const light = await canvas();
    await page.emulateMedia({colorScheme: "dark"});
    assert.equal(await canvas(), light);
    await page.emulateMedia({colorScheme: null});
    // The skip link comes first and takes keyboard users past the top bar.
    await page.keyboard.press("Tab");
    assert(await page.locator(".skip-link").evaluate(element => element === document.activeElement));
    assert(await page.locator(".skip-link").isVisible(), "the focused skip link is visible");
    await page.keyboard.press("Enter");
    await page.keyboard.press("Tab");
    assert(await page.locator("main a").first().evaluate(element => element === document.activeElement));
    await page.getByRole("link", {name: "Certified Kubernetes Security Specialist"}).click();
    await page.getByRole("heading", {level: 1, name: "Certified Kubernetes Security Specialist"}).waitFor();
    assert.equal(await page.locator("main form").count(), 0, "a visitor has no goal to set");
    // Only the first module with lessons left is open; the others open by keyboard.
    const modules = page.locator(".syllabus-module details");
    assert.equal(await page.locator(".syllabus-module details[open]").count(), 1);
    const closed = page.locator(".syllabus-module details:not([open])").first();
    if (await closed.count()) {
      const open = await modules.evaluateAll(all => all.findIndex(details => !details.open));
      await closed.locator("summary").press("Enter");
      assert(await modules.nth(open).evaluate(details => details.open));
    }
    const lessonUrl = new URL(await page.locator(".syllabus a", {hasText: "Synthetic reading fixture"})
      .first().getAttribute("href"), base).href;
    assert.equal((await page.request.get(lessonUrl)).status(), 401);
    // An address without a page explains itself and leads back to the product.
    const missing = lessonUrl.replace(/[^/]+$/, "00000000-0000-4000-8000-000000000000");
    assert.equal((await lessonPage.goto(missing)).status(), 404);
    assert.equal(await lessonPage.locator("main h1").innerText(), lessonUrl.includes("/pt-BR/") ? "Página não encontrada" : "Page not found");
    assert.match(await lessonPage.locator("main .exam-primary-link").getAttribute("href"), /^\/(pt-BR|en-US)$/);
    assert.equal((await lessonPage.goto(lessonUrl)).status(), 200);
    await lessonPage.waitForLoadState("networkidle");
    await lessonPage.getByRole("heading", {name: "Synthetic reading fixture"}).waitFor();
    assert(await lessonPage.getByText("Synthetic paragraph.").isVisible());
    lessonByLocale.set(locale, lessonPage.url());
    assert.equal(await lessonPage.locator('.lesson-sources a[href="https://kubernetes.io/docs/"]').count(), 1);
    await verifyLessonLayout(lessonPage, locale);
    // The study counter renders on the server and advances locally while active.
    const timer = lessonPage.locator("#study-timer");
    await timer.waitFor();
    const before = await timer.locator('[data-part="lesson"]').textContent();
    await lessonPage.mouse.move(200, 300);
    await lessonPage.waitForFunction(initial => {
      const node = document.querySelector('#study-timer [data-part="lesson"]');
      return node && node.textContent !== initial;
    }, before, {timeout: 5_000});
    const edition = await timer.getAttribute("data-edition");
    const csrf = await timer.getAttribute("data-csrf");
    const beat = await lessonPage.request.post(new URL(`/api/lessons/${edition}/study-time`, base).href, {
      data: {seconds: 5, csrf},
    });
    assert.equal(beat.status(), 200);
    assert.equal((await beat.json()).status, "recorded");
    assert.equal((await lessonPage.request.post(new URL(`/api/lessons/${edition}/study-time`, base).href, {
      data: {seconds: 5, csrf: "forged"},
    })).status(), 403);
    if (locale === "en-US") await verifyHighlights(lessonPage, base, edition);
    if (locale === "en-US") await verifyCodeBlocks(first, lessonPage, base);
    await verifyHome(first, base, locale);
    await verifyCompletion(lessonPage, lessonByLocale.get(locale), locale);
  }
  await verifyReadinessBeforePractice(first, page, base);
  const noteUrl = lessonByLocale.get("pt-BR") + "/note";
  assert.equal((await page.request.get(noteUrl)).status(), 401);
  const author = await first.newPage();
  const stale = await first.newPage();
  const reader = await (await signedIn(process.env.TEST_SECOND_SESSION)).newPage();
  if (process.env.TEST_CATALOG_SESSION) {
    const administrator = await signedIn(process.env.TEST_CATALOG_SESSION);
    const reviewer = await signedIn(process.env.TEST_REVIEW_SESSION);
    assert.match(process.env.TEST_STRICT_SECOND_TENANT_SESSION ?? "", /^[a-f0-9]{64}$/,
      "TEST_STRICT_SECOND_TENANT_SESSION is required for strict exam isolation");
    const strictSecondTenant = await signedIn(process.env.TEST_STRICT_SECOND_TENANT_SESSION);
    try {
      await (await import("./catalog-admin.mjs")).verifyCatalogAdmin(browser, administrator, first, reader.context(), page, base);
      await (await import("./authoring.mjs")).verifyAuthoring(administrator, reader.context(), page, base);
      await (await import("./question-studio.mjs")).verifyQuestionStudio(administrator, reviewer, reader.context(), page, base);
      await (await import("./editorial.mjs")).verifyEditorial(administrator, reviewer, reader.context(), page, base);
      await (await import("./examination.mjs")).verifyExamination(administrator, reader.context(), page, base);
      await (await import("./strict-examination.mjs")).verifyStrictExamination(
        administrator, first, strictSecondTenant, reader.context(), page, base,
        lessonByLocale.get("pt-BR"),
      );
      await (await import("./examination.mjs")).verifyAutomaticExamination(reader.context(), base);
      if (process.env.VERIFY_EXAM_AUTOSAVE === "1") {
        await (await import("./exam-autosave.mjs")).verifyExamAutosave(browser, base);
      }
      if (process.env.VERIFY_BLUEPRINT_STUDIO === "1") {
        await (await import("./blueprint-studio.mjs")).verifyBlueprintStudio(administrator, reader.context(), page, base);
      }
    } finally {
      await administrator.close();
      await reviewer.close();
      await strictSecondTenant.close();
    }
  }
  for (const tab of [author, stale, reader]) {
    assert.equal((await tab.goto(noteUrl)).status(), 200);
  }
  const save = async (tab, body) => {
    await tab.getByLabel("Sua nota").fill(body);
    const [response] = await Promise.all([
      tab.waitForResponse(r => r.url() === noteUrl && r.request().method() === "POST"),
      tab.getByRole("button", {name:"Salvar nota"}).click()
    ]);
    return response.status();
  };
  assert.equal(await save(author, "First revision"), 303);
  await author.reload();
  assert.equal(await author.getByLabel("Sua nota").inputValue(), "First revision");
  assert.equal(await save(author, "Second revision"), 303);
  assert.equal(await save(stale, "My concurrent draft"), 409);
  assert.equal(await stale.getByLabel("Sua nota").inputValue(), "My concurrent draft");
  assert(await stale.getByRole("alert").getByText("Second revision").isVisible());
  assert.equal(await save(stale, "Merged revision"), 303);
  await author.reload();
  assert.equal(await author.getByLabel("Sua nota").inputValue(), "Merged revision");
  await author.waitForLoadState("networkidle");
  await author.context().setOffline(true);
  await author.getByLabel("Sua nota").fill("Offline draft");
  await author.context().setOffline(false);
  await author.reload();
  await author.getByRole("button", {name:"Recuperar rascunho"}).click();
  assert.equal(await author.getByLabel("Sua nota").inputValue(), "Offline draft");
  await author.getByText("Revisões recentes", {exact: true}).click();
  await author.getByText("1", {exact:true}).click();
  await author.getByRole("button", {name:"Usar esta revisão"}).click();
  assert.equal(await author.getByLabel("Sua nota").inputValue(), "First revision");
  assert.equal(await save(author,"First revision"),303);
  await reader.reload();
  assert.equal(await reader.getByLabel("Sua nota").inputValue(), "");
  assert.equal((await reader.request.post(noteUrl, {form:{body:"Forged", revision:"0", csrf:"invalid"}})).status(),403);
  const search = new URL("/api/search", base);
  const semanticEnabled = process.env.VERIFY_RETRIEVAL_SEMANTIC === "1";
  const searchBody = {data: {query: "First revision", locale: "pt-BR", limit: semanticEnabled ? 20 : 1}};
  assert.equal((await page.request.post(search.href, searchBody)).status(), 401);
  const found = await author.request.post(search.href, searchBody);
  assert.equal(found.status(), 200);
  assert.match(found.headers()["cache-control"], /private, no-store/);
  const results = await found.json();
  const graphEnabled = process.env.RETRIEVAL_GRAPH_ENABLED === "true";
  assert.deepEqual(results.channels, {lexical:true, semantic:semanticEnabled, graph:graphEnabled});
  const notes = results.hits.filter(hit => hit.kind === "note");
  assert.equal(notes.length, 1);
  assert.equal(notes[0].excerpt, "First revision");
  assert.equal(new URL(notes[0].href, base).href, noteUrl);
  assert((await (await reader.request.post(search.href, searchBody)).json()).hits.every(hit => hit.kind !== "note"));
  if (graphEnabled && !semanticEnabled) {
    const related = await author.request.post(search.href, {data: {...searchBody.data, limit: 2}});
    assert.equal(related.status(), 200);
    const hits = (await related.json()).hits;
    assert.deepEqual(hits.map(hit => hit.matched_via), [["lexical"], ["graph"]]);
    assert.equal(hits[0].graph_path, undefined);
    assert.deepEqual(hits[1].graph_path.objectives, ["cluster-hardening-1"]);
    assert.equal(hits[1].graph_path.prerequisite_release, null);
    assert.equal(hits[1].title, "Synthetic related fixture");
    assert.equal((await author.request.get(new URL(hits[1].href, base).href)).status(), 200);
    console.log("Graph expansion returned an approved related lesson from the owned note anchor.");
  }
  console.log("Private note revisions and authenticated lexical search passed.");
  if (semanticEnabled && graphEnabled) {
    const related = results.hits.find(hit => hit.title === "Synthetic related fixture");
    assert(related);
    assert(related.matched_via.includes("graph") && related.matched_via.includes("semantic"));
  }
  if (semanticEnabled) await (await import("./search-semantic.mjs")).verifySemantic(author, reader, page, base);
  await (await import("./memory.mjs")).verifyMemory(author,reader,noteUrl.slice(0,-5));
  await (await import("./courses.mjs")).verifyCourses(author, reader);
  await (await import("./knowledge-map.mjs")).verifyKnowledgeMap(author);
  await (await import("./explanation.mjs")).verifyExplanation(author, reader);
  await (await import("./questions.mjs")).verifyQuestions(author, reader);
  await (await import("./essays.mjs")).verifyEssays(author, reader);
  await (await import("./speaking.mjs")).verifySpeaking(author, reader);
  await (await import("./conversation.mjs")).verifyConversation(author, reader);
  await (await import("./agents.mjs")).verifyAgents(author);
  if (process.env.TEST_SCREENS_DIR) {
    await (await import("./screens.mjs")).captureScreens(author, process.env.TEST_SCREENS_DIR);
  }
  await (await import("./assessments.mjs")).verifyAssessments(author, reader, lessonByLocale.get("pt-BR"), lessonByLocale.get("en-US"));
  await (await import("./mistakes.mjs")).verifyMistakes(first, reader.context(), page, base, lessonByLocale.get("pt-BR"));
  if (process.env.VERIFY_LABS === "1") {
    await (await import("./labs.mjs")).verifyLabs(author, reader, noteUrl.slice(0, -5));
    await (await import("./lab-layout.mjs")).verifyLabLayout(author);
  }
  await (await import("./learner-dashboard.mjs")).verifyLearnerDashboard(
    first, reader.context(), page, base, lessonByLocale.get("pt-BR"),
  );
  if (process.env.TEST_RECALL_CALIBRATION_SESSION) {
    await (await import("./learner-dashboard.mjs")).verifyRecallCalibration(
      browser, base, process.env.TEST_RECALL_CALIBRATION_SESSION,
      process.env.TEST_RECALL_CALIBRATION_OTHER_SESSION,
    );
  }
  await verifyReadiness(first, base);
  if (process.env.TEST_STRICT_ITEM_HISTORY_SESSION) {
    await verifyReadinessItemHistory(browser, base, process.env.TEST_STRICT_ITEM_HISTORY_SESSION,
      process.env.TEST_STRICT_ITEM_HISTORY_OTHER_SESSION);
  }
  await (await import("./study-plan.mjs")).verifyStudyPlan(
    first, reader.context(), page, base, lessonByLocale.get("pt-BR"),
  );
  await (await import("./study-calendar.mjs")).verifyStudyCalendar(first, reader.context(), page, base);
  if (process.env.VERIFY_EDITORS === "1") {
    const editors = await import("./editors.mjs");
    await editors.verifyEditors(author,noteUrl.slice(0,-5),reader);
    await editors.verifyNotebookDrawing(author,reader);
  }
  await (await import("./retrieval-passages.mjs")).verifyRetrievalPassages(
    first, reader.context(), page, base, lessonByLocale.get("pt-BR"),
  );
  await (await import("./mcp-connections.mjs")).verifyMcpConnections(first, reader.context(), base);
  if (process.env.VERIFY_LAB_TERMINAL === "1") {
    await (await import("./lab-terminal.mjs")).verifyLabTerminal(author, reader, lessonByLocale.get("pt-BR"));
  }
  if (process.env.VERIFY_PRACTICAL_EXAM === "1") {
    await (await import("./practical-examination.mjs")).verifyPracticalExamination(first, reader.context(), base);
    const strictOwner = await signedIn(process.env.TEST_STRICT_PRACTICAL_SESSION);
    const strictOtherMembership = await signedIn(process.env.TEST_STRICT_PRACTICAL_OTHER_SESSION);
    try {
      await (await import("./strict-practical-examination.mjs")).verifyStrictPracticalExamination(
        strictOwner, strictOtherMembership, base, lessonByLocale.get("pt-BR"),
      );
    } finally {
      await Promise.all([strictOwner.close(), strictOtherMembership.close()]);
    }
  }
  if (process.env.VERIFY_PRACTICAL_BLUEPRINT_STUDIO === "1") {
    const practicalStudioAdmin = await signedIn(process.env.TEST_CATALOG_SESSION);
    const practicalStudioReviewer = await signedIn(process.env.TEST_REVIEW_SESSION);
    try {
      await (await import("./practical-blueprint-studio.mjs")).verifyPracticalBlueprintStudio(
        practicalStudioAdmin, reader.context(), practicalStudioReviewer, base,
      );
    } finally {
      await Promise.all([practicalStudioAdmin.close(), practicalStudioReviewer.close()]);
    }
  }
  if (process.env.VERIFY_SCENARIO_STUDIO === "1") {
    const scenarioAuthor = await signedIn(process.env.TEST_CATALOG_SESSION);
    const scenarioReviewer = await signedIn(process.env.TEST_REVIEW_SESSION);
    try {
      await (await import("./scenario-studio.mjs")).verifyScenarioStudio(
        scenarioAuthor, scenarioReviewer, reader.context(), base,
      );
      if (process.env.VERIFY_GENERATED_LABS === "1") {
        await (await import("./generated-laboratory.mjs")).verifyGeneratedLaboratory(
          scenarioAuthor, reader.context(), base,
        );
      }
    } finally {
      await Promise.all([scenarioAuthor.close(), scenarioReviewer.close()]);
    }
  }
  await (await import("./visual-memory.mjs")).verifyVisualMemory(
    first, reader.context(), page, base, lessonByLocale,
  );
  await (await import("./personal-graph.mjs")).verifyPersonalGraph(
    first, reader.context(), page, base, lessonByLocale,
  );
  await verifyHighlightCards(first, lessonByLocale.get("en-US"), base);
  await verifyNotebook(first, base);
  await (await import("./connections.mjs")).verifyConnections(first, base);
  await verifyCuratedDeck(first, lessonByLocale.get("en-US"));
  await verifyLessonQuestions(first, lessonByLocale.get("en-US"));
  // After the lesson questions: the session records practice answers too.
  await (await import("./session.mjs")).verifyStudySession(first, base, "pt-BR");
  assert.deepEqual(errors, []);
  console.log("SSR, hydration and keyboard interaction passed in both locales.");
} finally {
  await browser.close();
}

// A signed-in learner's home is Today: the session for the time they have,
// built from their own work (the lesson they just studied), with a swap for
// each block, and their courses. Every choice is a link.
async function verifyHome(context, base, locale) {
  const english = locale === "en-US";
  const home = await context.newPage();
  const errors = [];
  home.on("pageerror", error => errors.push(error.message));
  try {
    const response = await home.goto(base + "/" + locale);
    assert.equal(response.status(), 200);
    assert.match(response.headers()["cache-control"] ?? "", /no-store/);
    await home.getByRole("heading", {level: 1, name: english ? "Today" : "Hoje"}).waitFor();
    assert.equal(await home.locator('.today-length[aria-current="true"]').textContent(), "25 min");
    const session = home.getByRole("region", {name: english ? /^Your session of/ : /^Sua sessão de/});
    const title = `${english ? "Continue the lesson" : "Continuar a aula"} · Synthetic reading fixture`;
    await session.getByRole("link", {name: title, exact: true}).waitFor();
    // Swapping the lesson leaves the session without it.
    await session.getByRole("link", {name: `${english ? "Swap" : "Trocar"}: ${title}`, exact: true}).click();
    await home.waitForURL(/skip=lesson%3A|skip=lesson:/);
    assert.equal(await session.getByRole("link", {name: title, exact: true}).count(), 0);
    // Ten minutes are only the essentials.
    await home.getByRole("link", {name: "10 min", exact: true}).click();
    await home.waitForURL(/minutes=10/);
    assert(await session.locator(".today-block").count() <= 1);
    const courses = home.getByRole("region", {name: english ? "Your courses" : "Seus cursos"});
    // Opening a lesson is enough for its course to be one of theirs.
    await courses.getByRole("link", {name: "Certified Kubernetes Security Specialist", exact: true}).waitFor();
    assert.equal(await home.locator("nav.app-nav a[aria-current]").getAttribute("data-nav"), "home");
    assert.deepEqual(errors, []);
  } finally {
    await home.close();
  }
}

// Highlights become flashcards in bulk: a note becomes the question, and the
// lesson and the highlights page then show the linked card as due.
async function verifyHighlightCards(context, lessonUrl, base) {
  const page = await context.newPage();
  try {
    await page.goto(lessonUrl);
    const rail = page.locator("#lesson-highlights");
    await page.waitForSelector('#lesson-highlights[data-ready="true"]');
    const edition = await rail.getAttribute("data-edition");
    const created = await page.request.post(new URL(`/api/lessons/${edition}/highlights`, base).href, {
      data: {csrf: await rail.getAttribute("data-csrf"), quote: "Synthetic paragraph", category: "concept",
        note: "Which paragraph is synthetic?"},
    });
    assert.equal(created.status(), 200);
    await page.reload();
    await page.getByRole("button", {name: "Make flashcards from highlights (1)"}).click();
    await page.waitForURL(/#notes-highlights$/);
    await page.waitForSelector('#lesson-highlights[data-ready="true"]');
    await rail.locator(".hl-card-state.due").filter({hasText: "Flashcard · due now"}).waitFor();
    assert.equal(await page.getByRole("button", {name: /Make flashcards from highlights/}).count(), 0);
    await page.goto(new URL("/en-US/highlights", base).href);
    const card = page.locator(".hl-card").filter({hasText: "Which paragraph is synthetic?"});
    await card.getByRole("link", {name: "Flashcard · due now"}).waitFor();
    assert.equal(await card.getByRole("link", {name: "Turn into flashcard"}).count(), 0);
  } finally {
    await page.close();
  }
}

// The notebook lists lesson notes and drawings and holds standalone notes with
// titles and tags, searchable and filterable, with conflict-safe edits.
async function verifyNotebook(context, base) {
  const page = await context.newPage();
  try {
    await page.goto(new URL("/pt-BR/notebook", base).href);
    await page.getByRole("heading", {name: "Caderno", level: 1}).waitFor();
    assert.equal(await page.locator('nav.app-nav a[aria-current]').getAttribute("data-nav"), "notebook");
    assert(await page.locator('.notebook-item[data-kind="lesson-note"]').count() > 0, "lesson notes are listed");
    await page.getByRole("link", {name: "Nova nota"}).click();
    await page.waitForURL(/\/notebook\/new$/);
    await page.waitForLoadState("networkidle");
    await page.getByLabel("Título").fill("Control plane");
    await page.getByLabel("Tags").fill("#etcd Control-Plane");
    // The preview follows the text, and the toolbar inserts markup as a block.
    const body = page.getByLabel("Nota (Markdown)");
    const preview = page.locator(".note-preview");
    await body.fill("Only the apiserver talks to etcd.");
    await preview.getByText("Only the apiserver talks to etcd.").waitFor();
    await page.locator(".note-words").filter({hasText: "6 palavras"}).waitFor();
    await page.getByRole("toolbar", {name: "Inserir marcação"}).getByRole("button", {name: "Tabela"}).click();
    await preview.locator("table").waitFor();
    assert.match(await body.inputValue(), /^Only the apiserver talks to etcd\.\n\n\| Coluna \| Coluna \|/);
    await body.fill("Only the apiserver talks to etcd.");
    await page.getByRole("button", {name: "Salvar nota"}).click();
    await page.getByRole("heading", {name: "Editar nota"}).waitFor();
    await page.getByText("Salva · revisão 1").waitFor();
    assert.equal(await page.getByLabel("Tags").inputValue(), "etcd control-plane");
    const editUrl = page.url();
    const stale = await context.newPage();
    await stale.goto(editUrl);
    await body.fill("Only the kube-apiserver talks to etcd.");
    await page.getByText("Alterações não salvas").waitFor();
    await body.press("Control+s");
    await page.getByText("Salva · revisão 2").waitFor();
    await stale.getByLabel("Nota (Markdown)").fill("A stale edit");
    await stale.getByRole("button", {name: "Salvar nota"}).click();
    await stale.getByRole("alert").filter({hasText: "Outra revisão foi salva."}).waitFor();
    assert.equal(await stale.getByLabel("Nota (Markdown)").inputValue(), "A stale edit", "the learner's text is kept");
    await stale.close();
    await page.goto(new URL("/pt-BR/notebook?q=kube-apiserver", base).href);
    const item = page.locator(".notebook-item").filter({hasText: "Control plane"});
    await item.waitFor();
    assert.match(await item.textContent(), /#etcd #control-plane/);
    await page.getByRole("link", {name: /#etcd/}).click();
    assert.match(page.url(), /tag=etcd/);
    await page.goto(new URL("/pt-BR/notebook?kind=drawio&q=kube-apiserver", base).href);
    await page.getByText("Nenhum documento encontrado.", {exact: false}).waitFor();
    await page.getByRole("button", {name: "Buscar"}).waitFor();
    const bad = await page.request.post(new URL("/pt-BR/notebook", base).href, {
      form: {id: "00000000-0000-4000-8000-000000000000", revision: "0", title: "", tags: "", body: "x", csrf: "forged"},
      maxRedirects: 0,
    });
    assert.equal(bad.status(), 403);

    // A CSV opens as a chart note to review; saved, it previews the chart and
    // exports as Markdown. Other files are refused.
    await page.goto(new URL("/pt-BR/notebook", base).href);
    await page.getByText("Importar arquivo").click();
    await page.getByLabel("Arquivo Markdown, texto ou CSV").setInputFiles({
      name: "pesos-cka.csv", mimeType: "text/csv", buffer: Buffer.from("Domínio,Peso\nTroubleshooting,30\nArquitetura,25\nRedes,20\n"),
    });
    await page.getByLabel("Um CSV vira um gráfico:").selectOption("pie");
    await page.getByRole("button", {name: "Abrir como nova nota"}).click();
    await page.getByRole("heading", {name: "Nova nota"}).waitFor();
    assert.equal(await page.getByLabel("Título").inputValue(), "pesos cka");
    assert.match(await page.getByLabel("Nota (Markdown)").inputValue(), /^```chart\npie\ntitle: pesos cka\nunit: Peso\n/);
    await page.getByRole("button", {name: "Salvar nota"}).click();
    await page.getByRole("heading", {name: "Editar nota"}).waitFor();
    const chart = page.locator('.note-preview figure[data-chart="pie"]');
    await chart.waitFor();
    assert.equal(await chart.locator(".chart-slice").count(), 3);
    await (await import("./screens.mjs")).captureScreen(page, "note-chart", page.url());
    const exported = await page.request.get(new URL(await page.getByRole("link", {name: "Exportar .md"}).getAttribute("href"), base).href);
    assert.equal(exported.status(), 200);
    assert.match(exported.headers()["content-disposition"], /filename="pesos-cka\.md"/);
    assert.match(await exported.text(), /^# pesos cka\n\n```chart\npie/);
    await page.goto(new URL("/pt-BR/notebook", base).href);
    await page.getByText("Importar arquivo").click();
    await page.getByLabel("Arquivo Markdown, texto ou CSV").setInputFiles({
      name: "diagram.drawio", mimeType: "application/xml", buffer: Buffer.from("<mxfile/>"),
    });
    await page.getByRole("button", {name: "Abrir como nova nota"}).click();
    await page.getByRole("alert").filter({hasText: "Não foi possível importar o arquivo."}).waitFor();
  } finally {
    await page.close();
  }
}

// A curated deck on the lesson page copies its cards into the learner's
// reviews once; adding again changes nothing.
async function verifyCuratedDeck(context, lessonUrl) {
  const page = await context.newPage();
  try {
    await page.goto(lessonUrl);
    const decks = page.getByRole("region", {name: "Flashcard decks"});
    assert.match(await decks.textContent(), /Synthetic RBAC deck.*2 cards/);
    await decks.getByRole("button", {name: "Add to my reviews"}).click();
    await page.waitForURL(/#lesson-decks$/);
    await decks.getByText("In your reviews").waitFor();
    assert.equal(await decks.getByRole("button").count(), 0);
    const queue = await page.request.get(new URL("/en-US/reviews", lessonUrl).href);
    assert.match(await queue.text(), /\d+ cards? left today/);
  } finally {
    await page.close();
  }
}

// Questions inside the lesson are plain forms: a wrong answer shows the
// feedback, and answering again records a new attempt. Runs last so earlier
// readiness checks see no practice evidence.
async function verifyLessonQuestions(context, lessonUrl) {
  const page = await context.newPage();
  try {
    await page.goto(lessonUrl);
    const quiz = page.getByRole("region", {name: "Check what you learned"});
    // Earlier steps may publish a newer revision of the fixture item; the
    // lesson always shows the latest approved revision.
    // With every question answered the check shows the score and a way back
    // to the first question (the practice page may have answered it).
    const back = quiz.getByRole("link", {name: "Review from question 1"});
    if (await back.count()) {
      assert.match(await quiz.textContent(), /You answered every question\./);
      await back.click();
    }
    const question = quiz.getByRole("group", {name: /^Question 1 of 1/});
    await question.getByLabel("Node").check();
    // The learner may have answered this item on the practice page already.
    await quiz.getByRole("button", {name: /^Answer( again)?$/}).click();
    // The page reopens on the answered question, named in the address.
    await page.waitForURL(/\?question=[^#]+#lesson-questions$/);
    const result = quiz.getByRole("status");
    await result.waitFor();
    assert.match(await result.textContent(), /^(Correct\.|Not yet\.) /);
    assert.equal(await quiz.locator('li[data-state="right"]').count(), 1);
    await quiz.getByRole("group", {name: /^Question 1 of 1/}).getByLabel("Role").check();
    await quiz.getByRole("button", {name: "Answer again"}).click();
    await page.waitForURL(/#lesson-questions$/);
    const second = await quiz.getByRole("status").textContent();
    const roleRight = await quiz.locator('li[data-state="right"] label').textContent();
    assert.equal(second.startsWith("Correct."), roleRight.endsWith("Role"),
      "the result follows the second answer");
  } finally {
    await page.close();
  }
}

// The learner marks the lesson as completed in English; the Portuguese edition
// shows the same record and undoes it. Both are plain form posts.
async function verifyCompletion(page, lessonUrl, locale) {
  const english = locale === "en-US";
  await page.goto(lessonUrl);
  const section = page.getByRole("region", {name: english ? /Finished this lesson\?|Lesson completed/ : /Terminou esta aula\?|Aula concluída/});
  if (english) {
    await page.getByRole("button", {name: "Mark as completed"}).click();
    await page.getByRole("heading", {name: "Lesson completed"}).waitFor();
    assert.match(new URL(page.url()).hash, /#lesson-pager/, "a finished lesson leads to the next one");
    assert.match(await section.textContent(), /Marked as completed on \d{4}-\d{2}-\d{2}\./);
    assert.equal(await page.locator('nav.lesson-outline li[data-state="current"] a[aria-current="page"]').count(), 1);
  } else {
    await page.getByRole("heading", {name: "Aula concluída"}).waitFor();
    await page.getByRole("button", {name: "Desfazer conclusão"}).click();
    await page.getByRole("heading", {name: "Terminou esta aula?"}).waitFor();
  }
}

// Named code fences become file tabs; the copy button copies the visible file
// without line numbers or markers, and the marker list follows the block. A
// terminal block is copied as the commands alone.
async function verifyCodeBlocks(context, lessonPage, base) {
  await context.grantPermissions(["clipboard-read", "clipboard-write"], {origin: new URL(base).origin});
  const page = await context.newPage();
  try {
    const program = await lessonPage.locator(".lesson-trail a").first().getAttribute("href");
    await page.goto(new URL(program, base).href);
    await page.getByRole("link", {name: "Synthetic code fixture"}).click();
    await page.getByRole("heading", {level: 1, name: "Synthetic code fixture"}).waitFor();
    assert.equal(await page.locator(".lesson-lead").textContent(), "Opening lead for the code fixture.");
    const files = page.getByRole("tablist", {name: "Files"});
    await files.waitFor();
    const tabs = files.getByRole("tab");
    assert.deepEqual(await tabs.allTextContents(), ["allow.yaml", "deny.yaml"]);
    assert.equal(await page.getByRole("img", {name: "Marker 1"}).count(), 1);
    assert.equal(await page.getByRole("list", {name: "Markers"}).getByRole("listitem").count(), 1);
    const group = page.locator(".code-group");
    await group.getByRole("button", {name: "Copy"}).click();
    await group.getByRole("button", {name: "Copied"}).waitFor();
    assert.equal(await page.evaluate(() => navigator.clipboard.readText()), "kind: NetworkPolicy\nmetadata:\n  name: allow");
    await tabs.nth(1).click();
    assert.equal(await tabs.nth(1).getAttribute("aria-selected"), "true");
    assert(await page.getByRole("tabpanel").filter({hasText: "kind: NetworkPolicy"}).isVisible());
    assert.equal(await page.locator(".code-panel:not([hidden])").count(), 1);
    await group.getByRole("button", {name: /^Cop(y|ied)$/}).click();
    await page.waitForFunction(async () => (await navigator.clipboard.readText()) === "kind: NetworkPolicy");
    // A transcript is copied as what the reader types: no prompt, output or comment.
    await page.locator('.lesson-code[data-language="console"]').getByRole("button", {name: "Copy"}).click();
    await page.waitForFunction(async () => (await navigator.clipboard.readText()) === "kubectl get pods");
    await (await import("./screens.mjs")).captureScreen(page, "simulation", page.url());
    await verifySimulation(page);
    await verifyNetworkSimulation(page);
  } finally {
    await page.close();
  }
}

// The rolling-update simulation shows one step at a time, recomputes when
// the parameters change and explains invalid limits and failing readiness.
async function verifySimulation(page) {
  const simulation = page.locator("figure.lesson-simulation");
  const position = simulation.getByRole("status");
  await position.waitFor();
  const total = Number((await position.textContent()).match(/of (\d+)$/)[1]);
  assert.equal(await position.textContent(), `Step 1 of ${total}`);
  assert.equal(await simulation.locator(".sim-step[data-current]").count(), 1);
  assert(await simulation.getByRole("button", {name: "Previous step"}).isDisabled());
  await simulation.getByRole("button", {name: "Next step"}).click();
  assert.equal(await position.textContent(), `Step 2 of ${total}`);
  assert.match(await simulation.locator(".sim-step[data-current]").textContent(), /Scaling/);
  await simulation.getByLabel("maxSurge").fill("0");
  await simulation.getByLabel("maxUnavailable").fill("0");
  await simulation.getByRole("alert").waitFor();
  await simulation.getByLabel("maxSurge").fill("1");
  await simulation.getByLabel("maxUnavailable").fill("0");
  assert(await simulation.getByRole("alert").isHidden());
  await simulation.getByLabel("Readiness probe fails").check();
  assert.equal(await position.textContent().then(text => text.startsWith("Step 1 of")), true);
  const steps = simulation.locator(".sim-step");
  assert.match(await steps.last().textContent(), /Rollout stalled/);
  assert.match(await steps.last().textContent(), /Available in the Service: 4 \/ min\. 4/);
}

// The NetworkPolicy simulation explains each source's verdict and
// re-evaluates every source when a policy is switched on or off.
async function verifyNetworkSimulation(page) {
  const simulation = page.locator('figure[data-simulation="network-policy"]');
  const table = simulation.getByRole("table", {name: "Requests to payments:8443"});
  const row = name => table.getByRole("row", {name: new RegExp(`^${name}`)});
  assert.match(await row("checkout").textContent(), /Allowed.*Allowed by allow-checkout\./);
  assert.match(await row("reports").textContent(), /Blocked.*payments is isolated by allow-checkout/);
  assert.match(await row("prometheus").textContent(), /Blocked/);
  await simulation.getByRole("checkbox", {name: /allow-observability/}).check();
  await row("prometheus").filter({hasText: "Allowed by allow-observability."}).waitFor();
  await simulation.getByRole("checkbox", {name: /allow-checkout/}).uncheck();
  await simulation.getByRole("checkbox", {name: /allow-observability/}).uncheck();
  await row("reports").filter({hasText: "No policy selects payments"}).waitFor();
}

// The course outline marks the open lesson, the notes column switches tabs by
// pointer and keyboard, and focus mode hides both side columns.
async function verifyLessonLayout(lessonPage, locale) {
  const english = locale === "en-US";
  const outline = lessonPage.getByRole("navigation", {name: english ? "Course contents" : "Conteúdo do curso"});
  const current = outline.locator('a[aria-current="page"]');
  assert.match(await current.textContent(), /^\d+\.\d+Synthetic reading fixture/);
  assert.equal(await outline.locator("details[open]").count(), 1);
  const tabs = lessonPage.getByRole("tablist", {name: english ? "Kind of note" : "Tipo de anotação"});
  await tabs.waitFor();
  const noteTab = tabs.getByRole("tab", {name: english ? /^Note/ : /^Nota/});
  await noteTab.click();
  assert.equal(await noteTab.getAttribute("aria-selected"), "true");
  assert(await lessonPage.locator("#notes-note").isVisible());
  assert(await lessonPage.locator("#notes-highlights").isHidden());
  await lessonPage.keyboard.press("ArrowLeft");
  const first = tabs.getByRole("tab").first();
  assert.equal(await first.getAttribute("aria-selected"), "true");
  assert(await lessonPage.evaluate(element => element === document.activeElement, await first.elementHandle()));
  assert(await lessonPage.locator("#notes-highlights").isVisible());
  const focus = lessonPage.getByRole("button", {name: english ? "Focus mode" : "Modo foco"});
  await focus.click();
  assert.equal(await focus.getAttribute("aria-pressed"), "true");
  assert(await outline.isHidden());
  await focus.click();
  assert(await outline.isVisible());
}

// Select a passage, highlight it with a meaning, change it to an underlined
// exam trap with a note, and find it again after a reload, on "Highlights and
// notes", in the resurfacing card, the flashcard prefill and the export.
async function verifyHighlights(lessonPage, base, edition) {
  const rail = lessonPage.locator("#lesson-highlights");
  await lessonPage.waitForSelector('#lesson-highlights[data-ready="true"]');
  await lessonPage.evaluate(target => {
    const copy = document.querySelector(".lesson-copy");
    const walker = document.createTreeWalker(copy, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const at = walker.currentNode.data.indexOf(target);
      if (at < 0) continue;
      const range = document.createRange();
      range.setStart(walker.currentNode, at);
      range.setEnd(walker.currentNode, at + target.length);
      const selection = getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
      copy.dispatchEvent(new MouseEvent("mouseup", {bubbles: true}));
      return;
    }
    throw new Error("passage not found: " + target);
  }, "Synthetic paragraph");
  const toolbar = lessonPage.getByRole("toolbar", {name: "Highlight selection"});
  await toolbar.waitFor();
  for (const name of ["Underline", "Note", "Flashcard", "Copy"]) {
    assert.equal(await toolbar.getByRole("button", {name, exact: true}).count(), 1, name);
  }
  await toolbar.getByRole("button", {name: "Command and syntax"}).click();
  await lessonPage.locator('mark.hl[data-category="command"]').waitFor();
  assert.equal(await lessonPage.locator("mark.hl").textContent(), "Synthetic paragraph");
  assert.equal(await rail.getAttribute("data-count"), "1");
  assert.match(await rail.locator(".hl-kind").textContent(), /\d+% · Command and syntax$/);
  await lessonPage.getByRole("status").filter({hasText: "Highlight saved."}).waitFor();

  await rail.getByRole("button", {name: /Synthetic paragraph/}).click();
  const editor = lessonPage.getByRole("dialog", {name: "Highlight"});
  await editor.waitFor();
  await editor.getByRole("button", {name: "Exam trap"}).click();
  await editor.getByRole("button", {name: "Underline"}).click();
  await editor.getByLabel("Note").fill("Fixture note for review");
  await editor.getByRole("button", {name: "Save"}).click();
  await lessonPage.locator('mark.hl[data-category="trap"][data-style="underline"][data-note-end]').waitFor();
  assert(await editor.isHidden());

  // Forged writes are refused; anchoring survives a reload.
  assert.equal((await lessonPage.request.post(new URL(`/api/lessons/${edition}/highlights`, base).href, {
    data: {csrf: "forged", quote: "x", category: "concept"},
  })).status(), 403);
  await lessonPage.reload();
  await lessonPage.waitForSelector('#lesson-highlights[data-ready="true"]');
  assert.equal(await lessonPage.locator('mark.hl[data-category="trap"]').textContent(), "Synthetic paragraph");

  await lessonPage.goto(new URL("/en-US/highlights", base).href);
  await lessonPage.getByRole("heading", {name: "Highlights and notes", level: 1}).waitFor();
  const card = lessonPage.locator(".hl-card");
  assert.equal(await card.locator(".hl-card-note").textContent(), "Fixture note for review");
  assert.match(await card.locator(".hl-card-kind").textContent(), /Exam trap · underlined/);
  const open = await card.getByRole("link", {name: "Go to passage"}).getAttribute("href");
  assert.match(open, new RegExp(`/en-US/lessons/${edition}#hl-`));
  const cardPage = await lessonPage.request.get(
    new URL(await card.getByRole("link", {name: "Turn into flashcard"}).getAttribute("href"), base).href);
  assert.equal(cardPage.status(), 200);
  const cardHtml = await cardPage.text();
  assert(cardHtml.includes(">Fixture note for review</textarea>"), "note prefills the question");
  assert(cardHtml.includes(">Synthetic paragraph</textarea>"), "passage prefills the answer");

  // Filters: an unchecked meaning hides it; "only with a note" keeps it.
  await lessonPage.getByRole("checkbox", {name: /Key concept/}).check();
  await lessonPage.getByRole("button", {name: "Apply filters"}).click();
  await lessonPage.getByText("No highlights match these filters.").waitFor();
  await lessonPage.goto(new URL("/en-US/highlights?category=trap&note=1&order=lesson", base).href);
  assert.equal(await lessonPage.locator(".hl-card").count(), 1);

  const exported = await lessonPage.request.get(new URL("/en-US/highlights/export.md", base).href);
  assert.equal(exported.status(), 200);
  assert.match(exported.headers()["content-type"], /text\/markdown/);
  assert((await exported.text()).includes("> Synthetic paragraph"));

  const remember = lessonPage.getByRole("region", {name: /Remember · highlighted/});
  await remember.waitFor();
  await remember.getByRole("button", {name: "I still remember"}).click();
  await lessonPage.getByRole("heading", {name: "Highlights and notes", level: 1}).waitFor();
  assert.equal(await lessonPage.locator(".hl-remember").count(), 0, "a reviewed highlight stops resurfacing");

  await lessonPage.locator(".hl-card-edit summary").click();
  await lessonPage.getByRole("button", {name: "Delete highlight"}).click();
  await lessonPage.getByText("No highlights yet.", {exact: false}).waitFor();
  await lessonPage.goto(new URL(open, base).href);
}

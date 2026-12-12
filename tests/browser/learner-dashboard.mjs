import assert from "node:assert/strict";
import {practiceResult} from "./mistakes.mjs";

function privateResponse(response, status = 200) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function parameters(address) {
  return [...new URL(address).searchParams].sort(([left], [right]) => left.localeCompare(right));
}

async function dailyTimeline(page, days) {
  const daily = page.getByTestId("dashboard-daily");
  const series = await daily.locator("li[data-date]").evaluateAll(rows => rows.map(row => ({
    date: row.dataset.date,
    counts: Object.fromEntries([...row.querySelectorAll("[data-kind][data-attempts]")]
      .map(item => [item.dataset.kind, Number(item.dataset.attempts)])),
  })));
  assert.equal(series.length, days + 1, "UTC buckets include the partial days at both ends");
  for (let index = 0; index < series.length; index++) {
    const {date, counts} = series[index];
    assert.match(date, /^\d{4}-\d{2}-\d{2}$/);
    assert.deepEqual(Object.keys(counts).sort(), ["again", "exam", "lab", "practice", "review"]);
    assert(Object.values(counts).every(count => Number.isSafeInteger(count) && count >= 0));
    assert(counts.again <= counts.review);
    if (index) assert.equal(Date.parse(date) - Date.parse(series[index - 1].date), 86_400_000);
  }
  return series;
}

function totalActivity(series, kind) {
  return series.reduce((total, day) => total + day.counts[kind], 0);
}

async function resultRows(page, selector) {
  const rows = page.locator(selector);
  const result = [];
  for (let index = 0; index < await rows.count(); index++) {
    const row = rows.nth(index);
    const links = row.locator("a[href]");
    assert.equal(await links.count(), 1);
    const url = new URL(await links.getAttribute("href"), page.url());
    assert.equal(url.origin, new URL(page.url()).origin);
    const path = url.pathname.match(/^\/(en-US|pt-BR)\/(assessments|exams|labs)\/([a-f0-9-]{36})$/);
    assert(path, "dashboard results must link to an owned saved attempt");
    result.push({url: url.href, kind: path[2], id: path[3], text: await row.textContent()});
  }
  return result;
}

async function inspectOwnerResults(context, rows) {
  const page = await context.newPage();
  try {
    for (const row of rows) {
      privateResponse(await page.goto(row.url));
      const score = row.kind === "exams"
        ? page.locator(".exam-score-summary strong")
        : row.kind === "assessments"
          ? page.locator('.score-report[role="status"] .lab-score')
          : page.locator(".lab-score");
      const value = (await score.textContent()).replace(/\s/g, "");
      assert.match(value, /^\d+\/\d+$/);
      assert(row.text.replace(/\s/g, "").includes(value), "dashboard score must match its persisted result");
    }
  } finally {
    await page.close();
  }
}

async function assertForeignResults(reader, rows) {
  for (const url of new Set(rows.map(row => row.url))) {
    assert.equal((await reader.request.get(url)).status(), 404, "a result must remain owner-scoped");
  }
}

export async function verifyLearnerDashboard(owner, other, anonymousPage, base, lesson) {
  const browser = owner.browser();
  assert(browser, "dashboard verification requires the running browser");
  const context = await browser.newContext({javaScriptEnabled: false});
  const otherContext = await browser.newContext({javaScriptEnabled: false});
  try {
    await context.addCookies(await owner.cookies());
    await otherContext.addCookies(await other.cookies());
    const page = await context.newPage();
    const otherPage = await otherContext.newPage();
    const missedResult = await practiceResult(page, lesson, "node", "incorrect-feedback-sentinel");
    const url = new URL("/pt-BR/dashboard", base).href;
    privateResponse(await anonymousPage.request.get(url), 401);
    privateResponse(await owner.request.get(`${url}?days=0`), 422);
    const missing = new URL(url);
    missing.searchParams.set("scope", "00000000-0000-4000-8000-000000000001:1.37");
    missing.searchParams.set("days", "30");
    privateResponse(await owner.request.get(missing.href), 404);

    const initial = await page.goto(url);
    privateResponse(initial);
    await page.getByRole("heading", {name: "Estatísticas", exact: true, level: 1}).waitFor();
    await page.getByRole("heading", {name: "Erros recorrentes", exact: true}).waitFor();
    await page.getByRole("heading", {name: "Resultados recentes", exact: true}).waitFor();
    const initialHtml = await initial.text();
    for (const secret of ["correct_option_id", "incorrect-feedback-sentinel", "timed-exam-private-correct-1"]) {
      assert(!initialHtml.includes(secret), "aggregate evidence must not include grading keys or feedback");
    }
    // Programs and periods are links: the learner's evidence lists the exact
    // curriculum, and choosing it keeps the period, and the other way round.
    const programs = page.getByRole("navigation", {name: "Programa e currículo", exact: true});
    const periods = page.getByRole("navigation", {name: "Período", exact: true});
    assert.equal(await periods.locator('[aria-current="true"]').textContent(), "30 dias");
    const options = await programs.locator("a").evaluateAll(links => links.map(link => ({
      value: new URL(link.href).searchParams.get("scope"), title: link.textContent,
    })));
    const selected = options.filter(option => option.value.endsWith(":1.37")
      && option.title.includes("Certified Kubernetes Security Specialist"));
    assert.equal(selected.length, 1, "the exact CKS curriculum must come from the learner's evidence");
    assert.match(selected[0].value, /^[a-f0-9-]{36}:1\.37$/);
    assert(selected[0].title.includes("1.37"), "curriculum versions must be distinguishable in the filter");
    await Promise.all([page.waitForNavigation(), programs.getByRole("link", {name: selected[0].title, exact: true}).click()]);
    const [filtered] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "GET"
        && new URL(response.url()).pathname === "/pt-BR/dashboard"
        && new URL(response.url()).searchParams.get("scope") === selected[0].value
        && new URL(response.url()).searchParams.get("days") === "7"),
      periods.getByRole("link", {name: "7 dias", exact: true}).click(),
    ]);
    privateResponse(filtered);
    await page.waitForLoadState("domcontentloaded");
    assert.equal(await programs.locator('[aria-current="true"]').textContent(), selected[0].title);
    assert.equal(await periods.locator('[aria-current="true"]').textContent(), "7 dias");
    await page.getByRole("heading", {name: "Atividade diária observada", exact: true}).waitFor();
    await page.getByRole("heading", {name: "Resultados observados por objetivo", exact: true}).waitFor();
    // One program selected: its statistics, the domain matrix and a CSV export.
    const statistics = page.getByRole("region", {name: "Indicadores do programa", exact: true});
    await statistics.waitFor();
    assert.match(await statistics.locator(".stat-tile").first().textContent(), /Tarefas resolvidas\s*\d+/);
    await statistics.getByRole("table").filter({has: page.getByRole("columnheader", {name: "Situação"})}).waitFor();
    assert.equal(await statistics.locator(".stat-forecast li").count(), 14);
    const exportHref = await statistics.getByRole("link", {name: "Exportar CSV"}).getAttribute("href");
    assert(exportHref.startsWith("/pt-BR/dashboard/export.csv?"), exportHref);
    const csv = await page.request.get(new URL(exportHref, page.url()).href);
    assert.equal(csv.status(), 200);
    assert.match(csv.headers()["content-type"], /^text\/csv/);
    assert.match(csv.headers()["cache-control"] ?? "", /no-store/);
    const csvText = await csv.text();
    assert(csvText.startsWith("section,item,metric,value\r\n") && csvText.includes("summary,7,tasks_solved,"));
    assert.equal(await page.locator("script").count(), 0, "statistics stay server-rendered");
    const series = await dailyTimeline(page, 7);
    assert(totalActivity(series, "practice") >= 2, "daily series includes both recorded misses");
    assert(totalActivity(series, "exam") > 0, "a completed examination contributes to its UTC day");
    assert(series.some(day => Object.values(day.counts).every(count => count === 0)),
      "days without events retain an empty position in the chart");
    if (process.env.VERIFY_LABS === "1") assert.equal(totalActivity(series, "lab"), 2);
    const exactDates = await page.getByTestId("dashboard-daily-table").locator("tr[data-date]").evaluateAll(
      rows => rows.map(row => row.dataset.date),
    );
    assert.deepEqual(exactDates, series.map(day => day.date));
    const dailyDetails = page.getByTestId("dashboard-daily").locator("details");
    const dailySummary = dailyDetails.locator("summary");
    await dailySummary.focus();
    await page.keyboard.press("Enter");
    assert.equal(await dailyDetails.getAttribute("open"), "");
    assert(await page.getByTestId("dashboard-daily-table").isVisible());
    assert.equal(await dailyDetails.locator(".dashboard-table-scroll").getAttribute("tabindex"), "0");
    await page.keyboard.press("Enter");
    assert.equal(await dailyDetails.getAttribute("open"), null);
    const objectives = await page.getByTestId("dashboard-objective-list")
      .locator("li[data-objective-id][data-kind]").evaluateAll(
        rows => rows.map(row => ({
          id: row.dataset.objectiveId, kind: row.dataset.kind,
          program: row.dataset.programId, version: row.dataset.version,
        })),
      );
    assert(objectives.length > 1 && objectives.length <= 24);
    assert(objectives.some(row => row.kind === "practice"));
    assert(objectives.some(row => row.kind === "exam"));
    if (process.env.VERIFY_LABS === "1") assert(objectives.some(row => row.kind === "lab"));
    assert(objectives.every(row => `${row.program}:${row.version}` === selected[0].value));
    assert.equal(new Set(objectives.map(row => `${row.id}:${row.kind}`)).size, objectives.length);
    const selectedParameters = parameters(page.url());
    const dates = await page.locator(".dashboard-result-list time").evaluateAll(
      times => times.map(time => time.getAttribute("datetime")),
    );
    assert(dates.length > 0);
    assert(dates.every(date => /^\d{4}-\d{2}-\d{2}$/.test(date ?? "")));
    const english = page.getByRole("link", {name: "English", exact: true});
    assert.deepEqual(parameters(new URL(await english.getAttribute("href"), page.url()).href), selectedParameters);
    await english.click();
    assert.equal(await page.locator("html").getAttribute("lang"), "en-US");
    assert.deepEqual(parameters(page.url()), selectedParameters);
    assert.equal(await page.getByRole("navigation", {name: "Program and curriculum", exact: true})
      .locator('[aria-current="true"]').textContent(), selected[0].title);
    assert.equal(await page.getByRole("navigation", {name: "Period", exact: true})
      .locator('[aria-current="true"]').textContent(), "7 days");
    await page.getByRole("heading", {name: "Daily observed activity", exact: true}).waitFor();
    await page.getByRole("heading", {name: "Observed objective results", exact: true}).waitFor();
    assert.deepEqual(await dailyTimeline(page, 7), series);
    assert.deepEqual(await page.locator(".dashboard-result-list time").evaluateAll(
      times => times.map(time => time.getAttribute("datetime")),
    ), dates);
    await page.getByRole("link", {name: "Português", exact: true}).click();
    assert.equal(await page.locator("html").getAttribute("lang"), "pt-BR");
    assert.deepEqual(parameters(page.url()), selectedParameters);
    privateResponse(await page.reload());

    const recent = await resultRows(page, ".dashboard-result-list > li");
    const recurrent = await resultRows(page, ".dashboard-recurring-list > li");
    const repeated = recurrent.find(row => row.url === missedResult);
    assert(repeated, "the second wrong answer must appear without saving it in the notebook");
    assert.match(repeated.text, /2 de [2-9]/);
    assert(recent.some(row => row.kind === "assessments"), "existing graded theory attempts must be visible");
    assert(recent.some(row => row.kind === "exams"), "the existing submitted examination must be visible");
    if (process.env.VERIFY_LABS === "1") {
      const practical = recent.filter(row => row.kind === "labs");
      assert.equal(practical.length, 2, "only the owner's two completed sealed lab results belong here");
      assert(practical.some(row => row.text.replace(/\s/g, "").includes("70/100")));
      assert(practical.some(row => row.text.replace(/\s/g, "").includes("100/100")));
    }
    await inspectOwnerResults(context, recent);
    await assertForeignResults(other, [...recent, ...recurrent]);
    const otherResponse = await otherPage.goto(`${url}?days=7`);
    privateResponse(otherResponse);
    const others = [
      ...await resultRows(otherPage, ".dashboard-result-list > li"),
      ...await resultRows(otherPage, ".dashboard-recurring-list > li"),
    ];
    if (process.env.VERIFY_LABS === "1") {
      assert(others.some(row => row.kind === "labs"), "the second learner's lab history exercises isolation in both directions");
    }
    await assertForeignResults(owner, others);
    const ownerHtml = await page.content();
    const otherHtml = await otherPage.content();
    for (const row of [...recent, ...recurrent]) assert(!otherHtml.includes(row.id), "foreign result identifier leaked");
    for (const row of others) assert(!ownerHtml.includes(row.id), "foreign result identifier leaked");

    const recall = page.locator('.dashboard-metric[data-kind="recall"]');
    await recall.waitFor();
    const queue = recall.locator('a[href="/pt-BR/reviews"]');
    assert.equal(await queue.count(), 1);
    const historyPage = await context.newPage();
    try {
      privateResponse(await historyPage.goto(new URL(await queue.getAttribute("href"), page.url()).href));
      await historyPage.getByText("Nenhum cartão pendente.", {exact: true}).waitFor();
      await historyPage.getByRole("link", {name: "Histórico de revisões", exact: true}).click();
      const origin = historyPage.getByRole("link", {name: "Ver erro de origem", exact: true});
      assert.equal(await origin.count(), process.env.VERIFY_LABS === "1" ? 2 : 1,
        "existing theoretical and practical remedial cards must retain their notebook sources");
      assert.equal(Number(await recall.locator(".dashboard-ratio strong").textContent()),
        await historyPage.locator("tbody tr").count(), "the FSRS summary must match the fixture's persisted reviews");
      assert.equal(totalActivity(series, "review"), await historyPage.locator("tbody tr").count(),
        "the daily series must preserve the same FSRS review count as the history");
      for (let index = 0; index < await origin.count(); index++) {
        const source = new URL(await origin.nth(index).getAttribute("href"), historyPage.url()).href;
        privateResponse(await owner.request.get(source));
        assert.equal((await other.request.get(source)).status(), 404);
      }
    } finally {
      await historyPage.close();
    }

    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/dashboard.png`, fullPage: true});
      await page.getByTestId("dashboard-daily").screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/dashboard-daily.png`,
      });
      await page.getByTestId("dashboard-objectives").screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/dashboard-objectives.png`,
      });
    }
    await page.setViewportSize({width: 390, height: 844});
    privateResponse(await page.reload());
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    assert.equal(await programs.locator('[aria-current="true"]').textContent(), selected[0].title);
    assert.equal(await periods.locator('[aria-current="true"]').textContent(), "7 dias");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/dashboard-mobile.png`, fullPage: true});
    }
    const extended = new URL(page.url());
    extended.searchParams.set("days", "90");
    await page.emulateMedia({colorScheme: "dark"});
    privateResponse(await page.goto(extended.href));
    await dailyTimeline(page, 90);
    assert(await page.locator(".dashboard-timeline-scroll").evaluate(scroller => {
      const latest = scroller.querySelector("li:last-child")?.getBoundingClientRect();
      const view = scroller.getBoundingClientRect();
      return latest && latest.right <= view.right + 1 && latest.left >= view.left - 1;
    }), "the last day should be visible initially in the narrow timeline");
    assert.equal(await page.locator('.dashboard-day-signal[data-active="false"]').first()
      .evaluate(signal => getComputedStyle(signal).opacity), "1");
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.getByTestId("dashboard-daily").screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/dashboard-daily-mobile-dark.png`,
      });
    }
    console.log("Private dashboard, daily UTC history, separated objective results, saved scores, source isolation and FSRS access passed without JavaScript.");
  } finally {
    await context.close();
    await otherContext.close();
  }
}

export async function verifyRecallCalibration(browser, base, ownerToken, otherToken) {
  assert.match(ownerToken, /^[0-9a-f]{64}$/);
  assert.match(otherToken, /^[0-9a-f]{64}$/);
  const contexts = await Promise.all([ownerToken, otherToken].map(async token => {
    const context = await browser.newContext({javaScriptEnabled: false, viewport: {width: 1280, height: 900}});
    await context.addCookies([{
      name: "__Host-matrix", value: token, url: base.replace("http:", "https:") + "/",
      secure: true, httpOnly: true, sameSite: "Strict",
    }]);
    return context;
  }));
  const [owner, other] = contexts;
  try {
    const page = await owner.newPage();
    const address = new URL("/pt-BR/dashboard?days=7", base);
    privateResponse(await page.goto(address.href));
    const scopes = await page.locator('nav[aria-label="Programa e currículo"] a').evaluateAll(links =>
      links.map(link => new URL(link.href).searchParams.get("scope")).filter(value => value.endsWith(":calibration-v1")));
    assert.equal(scopes.length, 1);
    address.searchParams.set("scope", scopes[0]);
    const response = await page.goto(address.href);
    privateResponse(response);
    const section = page.getByTestId("dashboard-recall-calibration");
    assert(await section.isVisible());
    const cohorts = section.getByTestId("dashboard-calibration-cohort");
    assert.equal(await cohorts.count(), 2);
    const complete = section.locator('[data-testid="dashboard-calibration-cohort"][data-reviews="30"]');
    assert.equal(await complete.getAttribute("data-cards"), "10");
    assert.equal(await complete.getAttribute("data-predicted-bps"), "7000");
    assert.equal(await complete.getAttribute("data-observed-bps"), "6667");
    assert.equal(await complete.getAttribute("data-brier-milli"), "233");
    assert(await complete.getByText("0,233", {exact: true}).isVisible());
    const bands = complete.getByTestId("dashboard-calibration-band-table");
    assert.deepEqual(await bands.locator("tr[data-decile]").evaluateAll(rows =>
      rows.map(row => [row.dataset.decile, row.dataset.reviews,
        row.dataset.predictedBps, row.dataset.observedBps])),
    [["6", "15", "6000", "6667"], ["8", "15", "8000", "6667"]]);
    const limited = section.locator('[data-testid="dashboard-calibration-cohort"][data-reviews="1"]');
    assert.equal(await limited.getAttribute("data-scheduler"), await complete.getAttribute("data-scheduler"));
    assert.notEqual(await limited.getAttribute("data-parameters-sha256"),
      await complete.getAttribute("data-parameters-sha256"));
    assert.equal(await limited.getAttribute("data-brier-milli"), null);
    assert(await limited.locator(".dashboard-calibration-limited").isVisible());
    assert.equal(await limited.locator(".dashboard-calibration-counts").textContent(), "1 revisão · 1 cartão");
    assert(!/(recall_calibration_input|prediction_square_sum_ppm2|recalled_prediction_sum_ppm)/u.test(await response.text()));
    privateResponse(await other.request.get(address.href), 404);
    const foreignPage = await other.newPage();
    privateResponse(await foreignPage.goto(new URL("/pt-BR/dashboard?days=7", base).href));
    assert.equal(await foreignPage.getByTestId("dashboard-calibration-cohort").count(), 0);
    assert(await foreignPage.locator(".dashboard-calibration-empty").isVisible());

    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await section.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/recall-calibration.png`});
    }
    await page.getByRole("link", {name: "English", exact: true}).click();
    assert.equal(await page.locator("html").getAttribute("lang"), "en-US");
    assert.deepEqual(parameters(page.url()), parameters(address.href));
    assert.equal(await complete.getAttribute("data-brier-milli"), "233");
    assert(await complete.getByText("0.233", {exact: true}).isVisible());
    assert.equal(await limited.locator(".dashboard-calibration-counts").textContent(), "1 review · 1 card");
    await page.setViewportSize({width: 390, height: 844});
    await page.emulateMedia({colorScheme: "dark"});
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    assert(await bands.evaluate(table => {
      const guidance = document.getElementById(table.getAttribute("aria-describedby"));
      return guidance && !table.closest(".dashboard-calibration-table-scroll").contains(guidance) &&
        guidance.scrollWidth <= guidance.clientWidth && guidance.getBoundingClientRect().right <= innerWidth;
    }), "band guidance should remain readable at mobile width and describe the table");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await section.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/recall-calibration-mobile.png`});
    }
    console.log("Private FSRS calibration, separated model parameters, low-sample gate, bilingual SSR and mobile layout passed.");
  } finally {
    await Promise.all(contexts.map(context => context.close()));
  }
}

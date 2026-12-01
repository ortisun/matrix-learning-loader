import assert from "node:assert/strict";
import {createHash} from "node:crypto";

const ZONE = "America/Sao_Paulo";
const WEEKDAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const MINUTES = Object.fromEntries(WEEKDAYS.map((day, index) => [day, String(30 + index * 10)]));

function privateResponse(response, status = 200) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function localDay(response, timeZone = ZONE) {
  const timestamp = response?.headers().date;
  const now = timestamp ? new Date(timestamp) : new Date();
  assert(Number.isFinite(now.getTime()));
  const parts = Object.fromEntries(new Intl.DateTimeFormat("en-US", {
    timeZone, weekday: "short", year: "numeric", month: "2-digit", day: "2-digit",
  }).formatToParts(now).map(part => [part.type, part.value]));
  const weekday = parts.weekday.toLowerCase();
  assert(WEEKDAYS.includes(weekday));
  return {weekday, date: `${parts.year}-${parts.month}-${parts.day}`};
}

function futureDate(today, offset) {
  const date = new Date(`${today}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + offset);
  return date.toISOString().slice(0, 10);
}

function weekdayOf(date) {
  return new Intl.DateTimeFormat("en-US", {timeZone: "UTC", weekday: "short"})
    .format(new Date(`${date}T12:00:00Z`)).toLowerCase();
}

async function csrfFor(context, revision) {
  const cookie = (await context.cookies()).find(cookie => cookie.name === "__Host-matrix");
  assert.match(cookie?.value ?? "", /^[a-f0-9]{64}$/);
  return createHash("sha256")
    .update(`matrix.note.form.v1:${cookie.value}study-calendar/${revision}`).digest("hex");
}

async function fields(form, names) {
  const values = {};
  for (const name of names) values[name] = await form.locator(`[name="${name}"]`).inputValue();
  return values;
}

async function nativePost(page, form, label, endpoint, status = 303) {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST"
      && new URL(response.url()).pathname === new URL(endpoint).pathname),
    form.getByRole("button", {name: label, exact: true}).click(),
  ]);
  privateResponse(response, status);
  await page.waitForLoadState("domcontentloaded");
  return response;
}

async function assertCalendar(form, zone, minutes) {
  assert.equal(await form.locator('[name="time_zone"]').inputValue(), zone);
  for (const day of WEEKDAYS) assert.equal(await form.locator(`[name="${day}"]`).inputValue(), minutes[day]);
}

async function verifyForecast(page, owner, today, minutes, horizon, requireLesson = false) {
  const forecast = page.locator(".study-plan-upcoming");
  assert.equal(await forecast.count(), 1);
  const rows = forecast.locator(":scope > ol > li");
  assert.equal(await rows.count(), horizon);
  const lessons = new Set();
  const objectives = new Set();
  for (let index = 0; index < horizon; index++) {
    const row = rows.nth(index);
    const expectedDate = futureDate(today, index + 1);
    assert.equal(await row.getAttribute("data-date"), expectedDate);
    assert.equal(await row.locator("time").getAttribute("datetime"), expectedDate);
    const budget = Number(minutes[weekdayOf(expectedDate)]);
    assert.equal(Number(await row.getAttribute("data-minutes")), budget);
    const rawReviews = await row.getAttribute("data-reviews");
    assert.match(rawReviews, /^\d+$/);
    const reviews = Number(rawReviews);
    assert(Number.isSafeInteger(reviews));
    assert.equal(await row.locator(".study-plan-upcoming-budget > span").textContent(),
      `${reviews} ${reviews === 1 ? "revisão" : "revisões"}`);
    const activity = row.locator(".study-plan-upcoming-activity");
    let activityMinutes = 0;
    if (budget === 0) {
      await row.getByText("Dia de descanso", {exact: true}).waitFor();
      assert.equal(reviews, 0);
      assert.equal(await activity.count(), 0);
    } else {
      assert.equal(await row.locator(".study-plan-upcoming-budget > strong").textContent(), `${budget} min`);
      assert(await activity.count() <= 1);
      if (await activity.count()) {
        const objective = await activity.getAttribute("data-objective");
        assert(objective && !objectives.has(objective), "forecast activities must use distinct recorded objectives");
        objectives.add(objective);
        const allocation = await activity.locator(":scope > span").textContent();
        assert.match(allocation, /^\d+ min$/);
        activityMinutes = Number(allocation.split(" ")[0]);
        const link = activity.locator("h3 a");
        assert.equal(await link.count(), 1);
        const url = new URL(await link.getAttribute("href"), page.url());
        assert.equal(url.origin, new URL(page.url()).origin);
        assert.match(url.pathname, /^\/(en-US|pt-BR)\/lessons\/[a-f0-9-]{36}$/);
        lessons.add(url.href);
      }
    }
    assert(activityMinutes + reviews * 2 <= budget, "forecast work must fit the declared day budget");
  }
  if (requireLesson) assert(lessons.size > 0, "available published study content must appear in the configured forecast");
  for (const url of lessons) privateResponse(await owner.request.get(url));

  const snapshot = await forecast.innerHTML();
  const form = page.locator('form:has(input[name="request_id"])');
  const stableNames = ["scope", "minutes", "target_date", "revision", "calendar_revision"];
  const preferences = await form.count() ? await fields(form, stableNames) : null;
  if (preferences) assert.match(preferences.scope, /^[a-f0-9-]{36}:1\.37$/);
  const activePlans = await page.locator(".study-plan-day").count();
  const reads = [];
  const record = request => {
    if (new URL(request.url()).pathname === "/pt-BR/study-plan") reads.push(request.method());
  };
  page.on("request", record);
  try {
    privateResponse(await page.reload());
  } finally {
    page.off("request", record);
  }
  assert(reads.length > 0 && reads.every(method => method === "GET"), "reading a forecast must not submit another plan");
  assert.equal(await forecast.innerHTML(), snapshot);
  assert.equal(await page.locator(".study-plan-day").count(), activePlans);
  if (preferences) assert.deepEqual(await fields(form, stableNames), preferences);
}

export async function verifyStudyCalendar(owner, other, anonymousPage, base) {
  const browser = owner.browser();
  assert(browser, "study calendar verification requires the running browser");
  const context = await browser.newContext({javaScriptEnabled: false});
  const foreignContext = await browser.newContext({javaScriptEnabled: false});
  try {
    await context.addCookies(await owner.cookies());
    await foreignContext.addCookies(await other.cookies());
    const page = await context.newPage();
    const stale = await context.newPage();
    const plan = await context.newPage();
    const foreign = await foreignContext.newPage();
    const planUrl = new URL("/pt-BR/study-plan", base).href;
    const calendarUrl = `${planUrl}/calendar`;
    privateResponse(await anonymousPage.request.get(calendarUrl), 401);
    const anonymousPlan = await anonymousPage.request.get(planUrl);
    privateResponse(anonymousPlan, 401);
    assert(!(await anonymousPlan.text()).includes('class="study-plan-upcoming"'));
    const legacy = await plan.goto(planUrl);
    privateResponse(legacy);
    const planForm = plan.locator('form:has(input[name="request_id"])');
    const planFields = ["scope", "minutes", "target_date", "revision", "calendar_revision", "request_id", "csrf"];
    const priorPlan = await fields(planForm, planFields);
    assert.equal(await plan.locator(".study-plan-day").count(), 1, "the previous slice left a persisted plan");
    await verifyForecast(plan, owner, localDay(legacy, "UTC").date,
      Object.fromEntries(WEEKDAYS.map(day => [day, priorPlan.minutes])), 7);
    privateResponse(await foreign.goto(planUrl));
    assert.equal(await foreign.locator(".study-plan-upcoming").count(), 0,
      "another learner without saved preferences must not receive the owner's forecast");

    privateResponse(await page.goto(calendarUrl));
    privateResponse(await stale.goto(calendarUrl));
    privateResponse(await foreign.goto(calendarUrl));
    const form = page.locator("form.study-calendar-form");
    const staleForm = stale.locator("form.study-calendar-form");
    const foreignForm = foreign.locator("form.study-calendar-form");
    const names = ["revision", "csrf", "time_zone", ...WEEKDAYS];
    const initial = await fields(form, names);
    const otherInitial = await fields(foreignForm, names);
    assert.equal(initial.csrf, await csrfFor(owner, initial.revision));
    assert.equal(await form.locator('[name="request_id"]').count(), 0);
    for (const day of WEEKDAYS) {
      assert.equal(initial[day], "30");
      assert.equal(otherInitial[day], "30");
      assert.equal(await form.locator(`[name="${day}"]`).getAttribute("min"), "0");
    }
    privateResponse(await owner.request.post(calendarUrl, {
      form: {...initial, csrf: "forged"}, maxRedirects: 0,
    }), 403);
    privateResponse(await anonymousPage.request.post(calendarUrl, {form: initial, maxRedirects: 0}), 401);
    privateResponse(await owner.request.post(calendarUrl, {
      form: {...initial, time_zone: "Mars/Olympus_Mons"}, maxRedirects: 0,
    }), 422);
    privateResponse(await owner.request.post(calendarUrl, {
      form: {...initial, mon: "-1"}, maxRedirects: 0,
    }), 422);
    const configurationClock = await page.reload();
    privateResponse(configurationClock);
    assert.equal(await form.locator('[name="revision"]').inputValue(), initial.revision);
    await assertCalendar(form, initial.time_zone, initial);

    const tomorrow = futureDate(localDay(configurationClock).date, 1);
    const minutes = {...MINUTES, [weekdayOf(tomorrow)]: "0"};
    await form.getByLabel("Fuso horário", {exact: true}).fill(ZONE);
    for (const day of WEEKDAYS) await form.locator(`[name="${day}"]`).fill(minutes[day]);
    await nativePost(page, form, "Salvar disponibilidade", calendarUrl);
    await page.waitForURL(url => url.pathname === "/pt-BR/study-plan/calendar" && url.searchParams.get("saved") === "true");
    privateResponse(await page.reload());
    await assertCalendar(form, ZONE, minutes);
    const saved = await fields(form, names);
    assert.equal(Number(saved.revision), Number(initial.revision) + 1);
    assert.equal(saved.csrf, await csrfFor(owner, saved.revision));

    // Calendars have no caller-supplied owner ID: the other session retains its
    // independent revision even when presenting a valid key for this revision.
    assert.notEqual(saved.revision, otherInitial.revision);
    privateResponse(await other.request.post(calendarUrl, {form: {
      ...saved, csrf: await csrfFor(other, saved.revision),
    }, maxRedirects: 0}), 409);
    privateResponse(await foreign.reload());
    await assertCalendar(foreignForm, otherInitial.time_zone, otherInitial);
    assert.equal(await foreignForm.locator('[name="revision"]').inputValue(), otherInitial.revision);
    await staleForm.getByLabel("Fuso horário", {exact: true}).fill("UTC");
    await staleForm.locator('[name="mon"]').fill("100");
    await nativePost(stale, staleForm, "Salvar disponibilidade", calendarUrl, 409);
    assert.equal(await staleForm.locator('[name="time_zone"]').inputValue(), "UTC");
    assert.equal(await staleForm.locator('[name="mon"]').inputValue(), "100");
    privateResponse(await page.reload());
    await assertCalendar(form, ZONE, minutes);
    assert.equal(await form.locator('[name="revision"]').inputValue(), saved.revision);
    privateResponse(await owner.request.post(planUrl, {form: priorPlan, maxRedirects: 0}), 409);

    const current = await plan.goto(planUrl);
    privateResponse(current);
    const today = localDay(current);
    await plan.getByRole("heading", {name: "Disponibilidade semanal", exact: true}).waitFor();
    assert((await plan.locator(".study-plan-zone").textContent()).includes(ZONE));
    const availability = plan.getByRole("link", {name: "Editar disponibilidade", exact: true});
    assert.equal(new URL(await availability.getAttribute("href"), plan.url()).href, calendarUrl);
    assert.equal(await plan.locator(".study-plan-week li").count(), 7);
    const currentDay = plan.locator('.study-plan-week li[aria-current="date"]');
    assert.equal(await currentDay.count(), 1);
    assert.equal(await currentDay.locator("time").getAttribute("datetime"), today.date);
    assert((await currentDay.textContent()).includes(`${minutes[today.weekday]} min`));
    const week = plan.locator(".study-plan-week li");
    for (let index = 0; index < await week.count(); index++) {
      const day = week.nth(index);
      const date = await day.locator("time").getAttribute("datetime");
      assert.match(date, /^\d{4}-\d{2}-\d{2}$/);
      const weekday = weekdayOf(date);
      if (minutes[weekday] === "0") await day.getByText("Descanso", {exact: true}).waitFor();
      else assert((await day.textContent()).includes(`${minutes[weekday]} min`));
    }
    assert.equal(await plan.locator(".study-plan-day").count(), 0, "calendar changes invalidate the prior active plan");
    assert.equal(await planForm.locator('[name="calendar_revision"]').inputValue(), saved.revision);
    assert.equal(await planForm.locator('[name="minutes"]').inputValue(), minutes[today.weekday]);
    assert.notEqual(await planForm.locator('[name="minutes"]').getAttribute("readonly"), null);
    await verifyForecast(plan, owner, today.date, minutes, 7, true);
    assert(await plan.locator('.study-plan-upcoming li[data-reviews]:not([data-reviews="0"])').count() > 0,
      "the account's existing FSRS schedule must yield work within the forecast");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await plan.locator(".study-plan-upcoming").screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/study-upcoming.png`,
      });
    }
    const targetDate = futureDate(today.date, 3);
    await planForm.getByLabel("Data-alvo", {exact: true}).fill(targetDate);
    const generated = await nativePost(plan, planForm, "Gerar plano de hoje", planUrl);
    const generatedDay = localDay(generated);
    await plan.waitForURL(url => url.pathname === "/pt-BR/study-plan" && url.searchParams.get("saved") === "true");
    assert.equal(await plan.locator(".study-plan-day > header > strong").textContent(), `${minutes[generatedDay.weekday]} min`);
    assert((await plan.locator(".study-plan-day > header").textContent()).includes(generatedDay.date));
    privateResponse(await plan.reload());
    await verifyForecast(plan, owner, generatedDay.date, minutes, 3);
    assert.equal(await plan.locator(".study-plan-upcoming > ol > li").last().getAttribute("data-date"), targetDate);
    const beforeDayOff = await fields(planForm, planFields);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/study-calendar.png`, fullPage: true});
      await plan.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/study-week.png`, fullPage: true});
    }
    for (const surface of [page, plan]) {
      await surface.setViewportSize({width: 390, height: 844});
      assert(await surface.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    }
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/study-calendar-mobile.png`, fullPage: true});
      await plan.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/study-week-mobile.png`, fullPage: true});
      await plan.locator(".study-plan-upcoming").screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/study-upcoming-mobile.png`,
      });
    }

    const clockResponse = await page.goto(calendarUrl);
    privateResponse(clockResponse);
    const offDay = localDay(clockResponse);
    await form.locator(`[name="${offDay.weekday}"]`).fill("0");
    await nativePost(page, form, "Salvar disponibilidade", calendarUrl);
    privateResponse(await page.reload());
    const finalMinutes = {...minutes, [offDay.weekday]: "0"};
    await assertCalendar(form, ZONE, finalMinutes);
    assert.equal(Number(await form.locator('[name="revision"]').inputValue()), Number(saved.revision) + 1);
    privateResponse(await owner.request.post(planUrl, {form: beforeDayOff, maxRedirects: 0}), 409);
    privateResponse(await plan.goto(planUrl));
    await plan.locator(".study-plan-off-day").getByText("Dia sem tempo de estudo", {exact: true}).waitFor();
    assert.equal(await plan.getByRole("button", {name: "Gerar plano de hoje", exact: true}).count(), 0);
    assert.equal(await plan.locator(".study-plan-day").count(), 0);
    privateResponse(await plan.reload());
    await plan.getByText("Dia sem tempo de estudo", {exact: true}).waitFor();
    await verifyForecast(plan, owner, offDay.date, finalMinutes, 3);
    privateResponse(await foreign.reload());
    await assertCalendar(foreignForm, otherInitial.time_zone, otherInitial);
    privateResponse(await foreign.goto(planUrl));
    assert.equal(await foreign.locator(".study-plan-upcoming").count(), 0);
    console.log("Private weekly availability, local-date budgets, read-only forecasts, inclusive target horizon and rest days passed without JavaScript.");
  } finally {
    await context.close();
    await foreignContext.close();
  }
}

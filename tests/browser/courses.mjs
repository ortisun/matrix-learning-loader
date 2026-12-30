import assert from "node:assert/strict";

const daysAhead = days => new Date(Date.now() + days * 86400000).toISOString().slice(0, 10);

// Opens the course of the browser fixture from the index and takes it, with an
// exam `days` ahead when given. Returns the address of the course page.
export async function takeCourse(page, {days, hours} = {}) {
  const base = new URL(page.url()).origin;
  await page.goto(new URL("/pt-BR/courses", base).href);
  await page.locator(".course-index h3 a", {hasText: "Kubernetes Security Specialist"}).first().click();
  await page.waitForURL(/\/pt-BR\/programs\/[0-9a-f-]{36}$/);
  const goal = page.getByRole("region", {name: "Sua meta"});
  if (days) await goal.getByLabel(/^(Data da prova|Terminar até)$/).fill(daysAhead(days));
  if (hours) await goal.getByLabel("Horas por semana").fill(String(hours));
  await goal.getByRole("button", {name: "Fazer este curso"}).click();
  await goal.getByRole("button", {name: "Salvar meta"}).waitFor();
  return page.url();
}

export async function leaveCourse(page, course) {
  await page.goto(course);
  await page.getByRole("button", {name: "Deixar de fazer este curso"}).click();
  await page.waitForURL(/\/pt-BR\/courses$/);
  assert.equal(await page.locator(".taking-shelf").count(), 0, "the course left the shelf");
}

// The link to a lesson in the syllabus of the course on the page. Its module
// may be folded.
export const lessonLink = (page, title) =>
  page.locator(".syllabus-module a").filter({has: page.getByText(title, {exact: true})}).first();

// Unfolds the module, follows the link and returns its address.
export async function openLesson(page, title) {
  const link = lessonLink(page, title);
  const href = await link.getAttribute("href");
  if (!(await link.isVisible())) await page.locator(".syllabus-module").filter({has: link}).locator("summary").click();
  await Promise.all([page.waitForURL(new URL(href, page.url()).href), link.click()]);
  return href;
}

// ADR 0035: every subject is a course and a track only groups courses. A
// learner takes a course with an exam date, finds it first in the index, and
// nobody else sees it. Leaving the course takes it off that shelf.
export async function verifyCourses(author, reader) {
  const base = new URL(author.url()).origin;
  await author.goto(new URL("/pt-BR/courses", base).href);
  await author.getByRole("heading", {level: 1, name: "Cursos", exact: true}).waitFor();
  assert.equal(await author.locator("script").count(), 0, "courses stay server-rendered");
  assert.equal(await author.locator('[data-nav="study"][aria-current="true"]').count(), 1);
  assert.equal(await author.locator('[data-nav="courses"][aria-current="page"]').count(), 1);
  const main = author.getByRole("navigation", {name: "Navegação principal"});
  assert.deepEqual(await main.getByRole("link").allTextContents(),
    ["Hoje", "Cursos", "Trilhas", "Caderno", "Tutores"], "languages and speaking have no menu of their own");
  assert.equal(await author.locator(".taking-shelf").count(), 0);

  const course = await takeCourse(author, {days: 23, hours: 8});
  const goal = author.getByRole("region", {name: "Sua meta"});
  assert.match(await goal.locator(".course-when").textContent(), /^(prova|terminar) em 2[23] dias$/);
  assert(await author.locator(".syllabus-module").count() > 0, "the lessons are listed by module");
  assert.equal(await author.locator(".syllabus-module details[open]").count(), 1, "only the current module is open");

  // Saving again changes the goal; the course is still taken once.
  await goal.getByLabel("Horas por semana").fill("10");
  await Promise.all([author.waitForNavigation(), goal.getByRole("button", {name: "Salvar meta"}).click()]);
  assert.equal(await goal.getByLabel("Horas por semana").inputValue(), "10");
  await author.goto(new URL("/pt-BR/courses", base).href);
  const taking = author.locator(".taking-shelf .course-row");
  assert.equal(await taking.count(), 1);
  assert.match(await taking.textContent(), /(prova|terminar) em 2[23] dias/);
  assert.match(await taking.locator(".course-next").getAttribute("href"), /^\/pt-BR\/lessons\//);

  await reader.goto(new URL("/pt-BR/courses", base).href);
  assert.equal(await reader.locator(".taking-shelf").count(), 0, "the courses a learner takes are private");

  // Tracks have no form: they list published courses in study order.
  await author.goto(new URL("/pt-BR/tracks", base).href);
  await author.getByRole("heading", {level: 1, name: "Trilhas", exact: true}).waitFor();
  assert.equal(await author.locator('[data-nav="tracks"][aria-current="true"]').count(), 1);
  assert.equal(await author.locator("main form").count(), 0);
  const tracks = author.locator("section.track");
  if (await tracks.count()) {
    for (const track of await tracks.all()) {
      assert(await track.locator(".track-courses > li").count() > 1, "a track groups at least two courses");
    }
  } else {
    await author.getByText("Nenhuma trilha tem dois cursos publicados ainda.").waitFor();
  }
  await leaveCourse(author, course);
}

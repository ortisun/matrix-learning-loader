import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";

export async function verifyAssessments(author, reader, lesson, englishLesson) {
  const list = lesson + "/assessments";
  assert.equal((await author.goto(list)).status(), 200);
  const form = author.locator('form:has(input[name=item][value="qa-practice"])');
  const start = {};
  for (const name of ["item", "revision", "request", "csrf"]) {
    start[name] = await form.locator(`input[name=${name}]`).inputValue();
  }
  assert.equal(start.item, "qa-practice");
  assert.equal(await form.count(), 1);
  const draft = { ...start, item: "qa-draft" };
  const edition = lesson.split("/").pop();
  draft.csrf = createHash("sha256")
    .update(`matrix.note.form.v1:${process.env.TEST_SESSION}practice-start/${edition}/${draft.item}/${draft.revision}/${draft.request}`)
    .digest("hex");
  assert.equal((await author.request.post(list, { form: draft, maxRedirects: 0 })).status(), 404);
  const initiated = await author.request.post(list, { form: start, maxRedirects: 0 });
  assert.equal(initiated.status(), 303);
  const attempt = new URL(initiated.headers().location, list).href;
  const replay = await author.request.post(list, { form: start, maxRedirects: 0 });
  assert.equal(replay.headers().location, initiated.headers().location);

  const initial = await author.goto(attempt);
  assert.equal(initial.status(), 200);
  assert.match(initial.headers()["cache-control"], /no-store/);
  const initialHtml = await initial.text();
  assert(!initialHtml.includes("reviewed-answer-sentinel"));
  assert(!initialHtml.includes("correct_option_id"));
  assert(!initialHtml.includes("draft-question-sentinel"));

  assert.equal((await reader.request.get(attempt)).status(), 404);
  const attemptId = attempt.split("/").pop();
  const foreignCsrf = createHash("sha256")
    .update(`matrix.note.form.v1:${process.env.TEST_SECOND_SESSION}practice-submit/${attemptId}`)
    .digest("hex");
  const foreignSubmit = await reader.request.post(attempt, {
    form: { csrf: foreignCsrf, choice_id: "role" },
    maxRedirects: 0,
  });
  assert.equal(foreignSubmit.status(), 404);

  const csrf = await author.locator("form input[name=csrf]").inputValue();
  const invalid = await author.request.post(attempt, { form: { csrf, choice_id: "missing" } });
  assert.equal(invalid.status(), 422);

  const choices = author.getByRole("radio");
  assert.equal(await choices.count(), 2);
  await choices.first().focus();
  await author.keyboard.press("Space");
  assert(await choices.first().isChecked());
  const selected = await choices.first().inputValue();
  assert.equal(selected, "role");
  const [keyboardResponse] = await Promise.all([
    author.waitForResponse(response => response.url() === attempt && response.request().method() === "POST"),
    author.getByRole("button").press("Enter"),
  ]);
  assert.equal(keyboardResponse.status(), 303);
  await author.getByText("reviewed-answer-sentinel", { exact: true }).waitFor();

  const repeated = await author.request.post(attempt, { form: { csrf, choice_id: selected }, maxRedirects: 0 });
  assert.equal(repeated.status(), 303);
  const conflict = await author.request.post(attempt, { form: { csrf, choice_id: "node" }, maxRedirects: 0 });
  assert.equal(conflict.status(), 409);
  assert.equal((await reader.request.get(attempt)).status(), 404);
  assert.equal((await author.reload()).status(), 200);
  assert(await author.getByText("reviewed-answer-sentinel", { exact: true }).isVisible());
  await author.locator('a[href$="/assessments"]').click();
  assert.equal(author.url(), list);
  await author.goto(list);
  const secondForm = form;
  for (const name of ["item", "revision", "request", "csrf"]) {
    start[name] = await secondForm.locator(`input[name=${name}]`).inputValue();
  }
  const secondStart = await author.request.post(list, { form: start, maxRedirects: 0 });
  assert.equal(secondStart.status(), 303);
  const secondAttempt = new URL(secondStart.headers().location, list).href;
  assert.notEqual(secondAttempt, attempt);
  await author.goto(secondAttempt);
  const secondCsrf = await author.locator("form input[name=csrf]").inputValue();
  const answer = { form: { csrf: secondCsrf, choice_id: "role" }, maxRedirects: 0 };
  const concurrent = await Promise.all([
    author.request.post(secondAttempt, answer),
    author.request.post(secondAttempt, answer),
  ]);
  assert.deepEqual(concurrent.map(response => response.status()), [303, 303]);
  const englishList = englishLesson + "/assessments";
  await author.goto(englishList);
  await author.getByText("Which resource declares permissions in a namespace?", { exact: true }).waitFor();
  await author.locator("form button").first().click();
  execFileSync("docker", ["exec", process.env.ASSESSMENT_TEST_DB, "psql", "-U", "postgres", "-Xq", "-v", "ON_ERROR_STOP=1", "-c", `
    INSERT INTO assessment.item_version (
        program_id,curriculum_version,objective_id,item_id,revision,locale,stem,options,policy,authoritative_references
    ) SELECT program_id,curriculum_version,objective_id,item_id,2,locale,'Updated test question',options,policy,authoritative_references
      FROM assessment.item_version WHERE item_id='qa-practice' AND locale='en-US' AND revision=1;
    INSERT INTO assessment.item_key (
        program_id,curriculum_version,objective_id,item_id,revision,locale,correct_option_id,correct_feedback,incorrect_feedback
    ) SELECT program_id,curriculum_version,objective_id,item_id,2,locale,'node','new-key-sentinel','new-wrong-sentinel'
      FROM assessment.item_version WHERE item_id='qa-practice' AND locale='en-US' AND revision=1;
    INSERT INTO assessment.approval (program_id,curriculum_version,objective_id,item_id,revision,locale,rationale)
      SELECT program_id,curriculum_version,objective_id,item_id,2,locale,'Synthetic revision test'
      FROM assessment.item_version WHERE item_id='qa-practice' AND locale='en-US' AND revision=1;
  `], { timeout: 30000, stdio: "pipe" });
  const node = author.getByRole("radio", { name: "Node" });
  await node.check();
  await author.locator("form button").click();
  await author.getByText("incorrect-feedback-sentinel", { exact: true }).waitFor();
  assert.match(await author.getByRole("status").textContent(), /0\s*\/1/);
  await author.goto(englishList);
  await author.getByText("Updated test question", { exact: true }).waitFor();
  await author.locator("form button").first().click();
  const newAttempt = author.url();
  const newCsrf = await author.locator("form input[name=csrf]").inputValue();
  const conflictRace = await Promise.all(["node", "role"].map(choice_id =>
    author.request.post(newAttempt, { form: { csrf: newCsrf, choice_id }, maxRedirects: 0 })
  ));
  assert.deepEqual(conflictRace.map(response => response.status()).sort(), [303, 409]);
  await author.reload();
  await author.getByText(conflictRace[0].status() === 303 ? "new-key-sentinel" : "new-wrong-sentinel", { exact: true }).waitFor();
  console.log("Theoretical practice in both locales, private answer keys, owner isolation, conflicting retries and pinned revision replay passed.");
}

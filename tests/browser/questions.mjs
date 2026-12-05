import assert from "node:assert/strict";

// ADR 0021: a learner builds a notebook of concurso items, answers true/false
// and lettered items with a confidence mark or leaves one blank, sees the key
// after each answer and a net score where each wrong answer cancels a right
// one. Other learners cannot open the notebook.
export async function verifyQuestions(author, reader) {
  const base = new URL(author.url()).origin;
  await author.goto(new URL("/pt-BR/questions", base).href);
  await author.getByRole("heading", {name: "Questões", exact: true}).waitFor();
  assert.equal(await author.locator("script").count(), 0, "the question bank stays server-rendered");
  assert.equal(await author.locator('[data-nav="questions"][aria-current="page"]').count(), 1);
  assert.match(await author.locator(".qb-board").textContent(), /banca Cebraspe$/);
  assert.match(await author.locator(".qb-rule").textContent(), /Cada item errado anula um certo/);

  const form = author.getByRole("region", {name: "Novo caderno"});
  await form.getByLabel("Assunto").selectOption("objective:licitacoes");
  await form.getByLabel("Questões").selectOption("10");
  await form.getByRole("button", {name: "Gerar caderno"}).click();
  await author.getByRole("heading", {name: /^Caderno: Licitações/}).waitFor();
  const notebookUrl = author.url().split("?")[0];
  const total = await author.locator(".qb-dots a").count();
  assert.equal(total, 10, "the topic has more items than the notebook asks for");

  let blanks = 0;
  for (let index = 0; index < total; index += 1) {
    await author.getByText(`Questão ${index + 1} de ${total}`, {exact: true}).waitFor();
    const answer = author.locator("form.qb-answer");
    if (index === 1) {
      await answer.getByRole("button", {name: "Deixar em branco"}).click();
      blanks += 1;
      await author.getByRole("heading", {name: "Em branco: nota líquida inalterada"}).waitFor();
    } else {
      await answer.getByLabel("Com dúvida").check();
      if (await answer.getByRole("button", {name: "Certo", exact: true}).count()) {
        await answer.getByRole("button", {name: "Certo", exact: true}).click();
      } else {
        // Striking out an option only changes how it reads; it is not submitted.
        await answer.getByLabel("Riscar alternativa B").check();
        assert.equal(await answer.locator(".qb-option").nth(1).locator(".qb-option-text")
          .evaluate(text => getComputedStyle(text).textDecorationLine), "line-through");
        await answer.locator('input[name="choice"]').first().check();
        await answer.getByRole("button", {name: "Responder"}).click();
      }
      await author.getByRole("heading", {name: /^Você (acertou|errou)$/}).waitFor();
      assert.match(await author.locator(".qb-key").textContent(), /^Gabarito: .+/);
      assert.match(await author.locator(".qb-feedback").textContent(), /com dúvida/);
      assert(await author.locator(".qb-references a").count() > 0, "the key cites its source");
    }
    if (index + 1 < total) await author.getByRole("link", {name: "Próxima questão"}).click();
  }
  await author.getByText("Caderno concluído.", {exact: false}).waitFor();
  const right = await author.locator('.qb-dots a[data-state="right"]').count();
  const wrong = await author.locator('.qb-dots a[data-state="wrong"]').count();
  assert.equal(await author.locator('.qb-dots a[data-state="blank"]').count(), blanks);
  assert.equal(right + wrong + blanks, total);
  assert.equal(await author.locator(".qb-net-value").textContent(), String(right - wrong));

  // ADR 0024: a wrong answer can be saved to the error notebook, once.
  await author.locator('.qb-dots a[data-state="wrong"]').first().click();
  await author.getByRole("button", {name: "Salvar no caderno de erros"}).click();
  await author.waitForURL(/\/pt-BR\/mistakes\/[0-9a-f-]{36}$/);
  const entryUrl = author.url();
  await author.getByText("Caderno de questões", {exact: false}).first().waitFor();
  await author.goBack();
  await author.reload();
  await author.getByRole("link", {name: "Salva no caderno de erros"}).click();
  assert.equal(author.url(), entryUrl, "the item links to its saved entry");
  await author.goto(notebookUrl);

  // Answers need the form key of the item.
  const replay = await author.request.post(`${notebookUrl}/items/2`, {
    form: {csrf: "stale", blank: "1"}, maxRedirects: 0, failOnStatusCode: false});
  assert.equal(replay.status(), 403, "answers need the item's form key");

  assert.equal((await reader.request.get(notebookUrl, {failOnStatusCode: false})).status(), 404,
    "notebooks are private");

  await author.getByRole("link", {name: "Voltar ao banco de questões"}).click();
  await author.getByRole("heading", {name: "Questões", exact: true}).waitFor();
  assert.equal(await author.locator(".qb-net-value").textContent(), String(right - wrong));
  assert.equal(await author.locator(".qb-notebooks li").count(), 1);
  assert.match(await author.locator(".qb-coverage").textContent(), /Licitações \(Lei 14\.133\/2021\): modalidades/);
}

import assert from "node:assert/strict";

export async function verifyMemory(author, reader, lesson) {
  await author.goto(lesson);
  await author.getByRole("link", {name:"Criar cartão",exact:true}).click();
  await author.getByLabel("Pergunta").fill("What is the scope of this fixture?");
  await author.getByLabel("Resposta", {exact:true}).fill("A synthetic recall check.");
  await author.getByLabel("Retenção desejada (%)").fill("93");
  await author.getByRole("button", {name:"Criar cartão"}).click();
  await author.getByRole("heading", {name:"What is the scope of this fixture?"}).waitFor();
  assert.equal(await author.getByText("A synthetic recall check.").isVisible(),false);
  assert(await author.getByText("Pergunta e resposta",{exact:true}).isVisible());
  assert.equal(await author.getByRole("list",{name:"Para hoje"}).getByRole("listitem").count(),2);
  // Each rating shows the interval it would schedule.
  await author.getByText("Revelar resposta").click();
  await author.getByText("A synthetic recall check.").waitFor();
  assert.match(await author.locator("#interval-3").textContent(), /^\d+ (dia|dias|meses|anos)$/);
  const form = author.locator("form");
  const action = new URL(await form.getAttribute("action"),author.url()).href;
  const fields = {sequence:await form.locator("[name=sequence]").inputValue(),csrf:await form.locator("[name=csrf]").inputValue(),rating:"3"};
  const [posted] = await Promise.all([
    author.waitForResponse(r=>r.url()===action && r.request().method()==="POST"),
    author.getByRole("button",{name:"Bom",exact:true}).click()
  ]);
  assert.equal(posted.status(),303);
  await author.getByText("Nenhum cartão pendente.").waitFor();
  await author.reload();
  assert(await author.getByText(/Próxima revisão agendada/).isVisible());
  const retries = await Promise.all([1,2].map(()=>author.request.post(action,{form:fields,maxRedirects:0})));
  assert(retries.every(r=>r.status()===303));
  assert.equal((await author.request.post(action,{form:{...fields,rating:"1"},maxRedirects:0})).status(),409);
  await author.getByRole("link",{name:"Histórico de revisões"}).click();
  assert(await author.getByRole("cell",{name:"Primeira revisão"}).isVisible());
  assert(await author.getByRole("cell",{name:"Bom",exact:true}).isVisible());
  await reader.goto(author.url());
  assert(await reader.getByText("Nenhuma revisão registrada.").isVisible());
  await reader.getByRole("link",{name:"Revisões diárias"}).click();
  assert(await reader.getByText("Nenhum cartão pendente.").isVisible());
  assert.equal(await reader.getByText(/Próxima revisão agendada/).count(),0);

  // A command card is typed during review: the server compares it with the
  // answer (whitespace and prompt do not matter) without any page script.
  await author.goto(lesson);
  await author.getByRole("link", {name:"Criar cartão",exact:true}).click();
  await author.getByLabel("Pergunta").fill("Scale the fixture deployment to five replicas.");
  await author.getByLabel("Resposta", {exact:true}).fill("kubectl scale deploy/web --replicas=5");
  await author.getByLabel("A resposta é um comando para digitar na revisão").check();
  await author.getByRole("button", {name:"Criar cartão"}).click();
  await author.getByText("Comando digitado",{exact:true}).waitFor();
  const decks = author.getByRole("navigation",{name:"Baralhos"});
  assert(await decks.getByRole("link",{name:/Certified Kubernetes Security Specialist/}).first().isVisible());
  await author.getByLabel("Digite o comando como faria no terminal").fill("kubectl scale deploy/web --replicas=3");
  await author.getByRole("button",{name:"Verificar"}).click();
  await author.getByRole("status").filter({hasText:"Diferente da resposta esperada."}).waitFor();
  await author.getByLabel("Digite o comando como faria no terminal").fill("$ kubectl  scale deploy/web --replicas=5");
  await author.getByRole("button",{name:"Verificar"}).click();
  await author.getByRole("status").filter({hasText:"Confere com a resposta."}).waitFor();
  assert(await author.getByText("kubectl scale deploy/web --replicas=5",{exact:true}).isVisible(),"the answer is revealed");
  await author.getByRole("button",{name:"Bom",exact:true}).click();
  await author.getByText("Nenhum cartão pendente.").waitFor();
}

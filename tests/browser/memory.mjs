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
  assert.equal(await author.getByRole("list",{name:"Para hoje"}).getByRole("listitem").count(),3);
  await (await import("./screens.mjs")).captureScreen(author, "review-card", author.url());
  // Each rating shows the interval it would schedule.
  await author.getByText("Revelar resposta").click();
  await author.getByText("A synthetic recall check.").waitFor();
  assert.match(await author.locator("#interval-3").textContent(), /^\d+ (dia|dias|meses|anos)$/);
  const form = author.locator(".review-answer form");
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
  await verifyTechniques(author);
  await author.getByLabel("Digite o comando como faria no terminal").fill("kubectl scale deploy/web --replicas=5");
  await author.getByRole("button",{name:"Verificar"}).click();
  await author.getByRole("button",{name:"Bom",exact:true}).click();
  await author.getByText("Nenhum cartão pendente.").waitFor();
}

// Study techniques beside the session, all without page script: the desired
// retention changes the scheduled intervals, elaboration adds a prompt, the
// Pomodoro clock survives page loads and a Feynman explanation becomes a note.
async function verifyTechniques(author) {
  const queue = author.url();
  const techniques = author.getByRole("complementary",{name:"Técnicas ativas"});
  const goodInterval = async () => Number((await author.locator("#interval-3").textContent()).match(/\d+/)[0])
    * ((await author.locator("#interval-3").textContent()).includes("mes") ? 30 : 1);
  const choose = async retention => {
    await techniques.getByLabel(retention).check();
    await techniques.getByRole("button",{name:"Salvar técnicas"}).click();
    await author.getByRole("complementary",{name:"Técnicas ativas"}).waitFor();
  };
  await choose("85%");
  assert(await techniques.getByLabel("85%").isChecked());
  const relaxed = await goodInterval();
  await choose("95%");
  const strict = await goodInterval();
  assert(relaxed > strict, `85% retention schedules later than 95% (${relaxed} > ${strict})`);

  await techniques.getByLabel(/Elaboração/).check();
  await techniques.getByRole("button",{name:"Salvar técnicas"}).click();
  await author.getByText("Revelar resposta").click();
  await author.getByText(/^Elabore: por que isso é verdade/).waitFor();

  const timer = author.getByRole("timer");
  assert.match(await timer.getAttribute("aria-label"), /^25:00 restantes$/);
  await techniques.getByRole("button",{name:"Iniciar foco"}).click();
  await techniques.getByRole("button",{name:"Pausar"}).waitFor();
  assert.match(await techniques.locator(".pomodoro-cycle").textContent(), /^ciclo 1 de 4 · Foco$/);
  await author.reload();
  assert(await techniques.getByRole("button",{name:"Pausar"}).isVisible(), "the clock keeps running across page loads");
  await techniques.getByRole("button",{name:"Pausar"}).click();
  await techniques.getByRole("button",{name:"Retomar"}).waitFor();
  await techniques.getByRole("button",{name:"Zerar"}).click();
  await techniques.getByRole("button",{name:"Iniciar foco"}).waitFor();

  const feynman = techniques.getByRole("region",{name:"Técnica Feynman"});
  const lessonTitle = (await feynman.getByRole("textbox").getAttribute("id")) && (await feynman.locator("label").textContent()).match(/«(.+)»/)[1];
  await feynman.getByRole("textbox").fill("A deployment keeps copies of a program running; scaling changes how many copies there are.");
  await feynman.getByRole("button",{name:"Salvar no caderno"}).click();
  await author.waitForURL(url => /\/pt-BR\/notebook\/[0-9a-f-]{36}$/.test(url.pathname));
  assert(await author.getByText("A deployment keeps copies of a program running", {exact:false}).first().isVisible()
    || (await author.content()).includes("A deployment keeps copies of a program running"));
  assert((await author.content()).includes(`Feynman · ${lessonTitle}`), "the note is titled after the lesson");
  await author.goto(queue);
  assert(await author.getByRole("link",{name:"Comparar com a aula"}).isVisible());

  // Back to each card's own target, so later reviews keep their fixture targets.
  const restored = author.getByRole("complementary",{name:"Técnicas ativas"});
  await restored.getByLabel("Alvo de cada cartão").check();
  await restored.getByLabel(/Elaboração/).uncheck();
  await restored.getByRole("button",{name:"Salvar técnicas"}).click();
  await author.getByRole("complementary",{name:"Técnicas ativas"}).waitFor();
  assert(await author.getByRole("complementary",{name:"Técnicas ativas"}).getByLabel("Alvo de cada cartão").isChecked());
}

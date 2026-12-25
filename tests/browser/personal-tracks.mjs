import assert from "node:assert/strict";
import { chromium } from "playwright";
import { randomUUID } from "node:crypto";

const base = process.env.TEST_BASE_URL;
const browser = await chromium.launch({ executablePath: process.env.CHROME_BINARY || undefined });

async function learner(token, persona) {
  const context = await browser.newContext({javaScriptEnabled:false, viewport:{width:390, height:844}});
  if (process.env.TEST_DEV_PERSONAS === "1") {
    await context.request.post(base + "/dev/login", {form:{persona}});
  } else {
    await context.addCookies([{name:"__Host-matrix", value:token, url:base.replace("http:", "https:") + "/", secure:true, httpOnly:true, sameSite:"Strict"}]);
  }
  context.setDefaultTimeout(8000);
  return context.newPage();
}
try {
  const author = await learner(process.env.TEST_SESSION, "aluno");
  const other = await learner(process.env.TEST_SECOND_SESSION, "gestor");
  const title = "Ecologia " + randomUUID().slice(0,8);
  const question = "Como se formam os recifes?";
  const ask = async text => {
    await author.locator("#topic-question").fill(text);
    await author.getByRole("button", {name:"Buscar resposta"}).click();
  };
  const upload = async (name, mimeType, buffer) => {
    await author.locator("#topic-file").setInputFiles({name,mimeType,buffer});
    await author.getByRole("button", {name:"Importar fonte"}).click();
  };
  assert.equal((await author.goto(base+"/pt-BR/tracks?kind=any")).status(),200);
  await author.locator("#topic-title").fill(title);
  await author.locator("#topic-goal").fill("Entender corais e recifes");
  await author.getByRole("button",{name:"Criar trilha pessoal"}).click();
  const topic = author.url();
  assert.match(topic,/\/topics\/[a-f0-9-]+$/);
  assert.equal((await other.request.get(topic)).status(),404);
  assert(!(await (await other.request.get(base+"/pt-BR/tracks")).text()).includes(title));
  assert.match((await author.request.get(topic)).headers()["cache-control"],/no-store/);
  await upload("inválido.pdf","application/pdf", Buffer.from("No PDF"));
  await author.getByText(/Não foi possível ler/).waitFor();
  await upload("corais.md","text/markdown", Buffer.from("# Corais marinhos\nA água é salgada. Os recifes crescem lentamente."));
  await ask("xilogravura");
  await author.getByText(/Nenhum trecho encontrado/).waitFor();
  await ask(question);
  const quote = author.locator("blockquote").first();
  assert.match(await quote.textContent(), /recifes crescem lentamente/);
  assert(!author.url().includes("recifes"));
  const form = author.locator('form[action$="/cards"]').first();
  const payload=await form.evaluate(f=>Object.fromEntries(new FormData(f)));
  const save = data => author.request.post(topic+"/cards",{form:data});
  assert.equal((await save({...payload,end:String(Number(payload.end)+1)})).status(),403);
  const edit = await author.context().newPage();
  await edit.goto(base + "/pt-BR/notebook/" + payload.note);
  await edit.locator("#note-body").fill("Os recifes são formados por colônias de corais.");
  await edit.getByRole("button",{name:"Salvar nota"}).click();
  assert.equal((await save(payload)).status(),409);
  await author.goto(topic);
  await ask(question);
  assert.match(await quote.textContent(), /colônias de corais/);
  await author.getByRole("link",{name:/Corais marinhos · v2 ·/}).first().waitFor();
  const current=await form.evaluate(f=>Object.fromEntries(new FormData(f)));
  await form.getByRole("button").click();
  await author.getByText("Cartão salvo nesta trilha.").waitFor();
  assert.equal((await save(current)).status(),200);
  assert.equal(await author.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),true);
  await author.getByRole("link",{name:"Revisar cartões",exact:true}).click();
  assert.equal(await author.locator("#review-question").textContent(),question);
  await author.locator(".review-answer summary").click();
  assert.match(await author.locator(".review-answer").textContent(), /colônias de corais/);
  await author.locator('[data-rating="3"]').click();
  await author.goto(base+"/pt-BR/tracks");
  const summary=author.locator(".topic-summary").filter({hasText:title});
  assert.match(await summary.textContent(),/1 fonte · 1 cartão · 0 para revisar/);
  await summary.getByRole("link").click();
  assert.equal(await author.locator("#topic-source").count(),0);
  await upload("marés.md","text/markdown",Buffer.from("# Marés\nA lua influencia as marés."));
  const sources = author.getByRole("combobox",{name:"Pesquisar em"});
  assert.equal(await sources.inputValue(),"");
  await sources.selectOption(payload.note);
  await sources.press("Tab");
  assert.equal(await author.locator("#topic-question").evaluate(el=>document.activeElement===el), true);
  await ask("marés");
  await author.getByText(/Nenhum trecho encontrado/).waitFor();
  assert.equal(await sources.inputValue(),payload.note);
  assert.equal(await quote.count(),0);
  await ask("recifes");
  assert.match(await quote.textContent(),/colônias de corais/);
  const tides = await sources.getByRole("option",{name:/Marés/}).getAttribute("value");
  assert(tides && tides !== payload.note);
  await sources.selectOption("");
  await ask("marés");
  assert.match(await quote.textContent(),/A lua influencia/);
  for (const width of [320,768,1024,1440]) {
    await author.setViewportSize({width,height:844});
    assert.equal(await author.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),true);
  }
  await author.setViewportSize({width:390,height:844});
  if (process.env.TEST_PDF_TEXT === "1") {
    await edit.setContent("<p>Oceanografia estuda oceanos e correntes.</p>");
    await upload("oceanos.pdf","application/pdf",await edit.pdf());
    await ask("Oceanografia");
    assert.match(await quote.textContent(), /Oceanografia estuda oceanos/);
  }
  await author.locator(".topic details summary").click();
  await author.getByRole("button",{name:"Arquivar trilha"}).click();
  assert.equal(await summary.count(),0);
  assert.equal((await author.request.get(topic)).status(),404);
  assert.equal((await author.request.get(base+"/pt-BR/notebook/"+payload.note)).status(),200);
  await author.goto(base+"/en-US/tracks?kind=any");
  await author.locator("#topic-title").fill("Ocean science");
  await author.locator("#topic-goal").fill("Understand coral growth");
  await author.getByRole("button",{name:"Create personal track"}).click();
  await author.locator("#topic-note").selectOption(payload.note);
  await author.getByRole("button",{name:"Link note"}).click();
  await author.getByRole("link",{name:"Corais marinhos · v2",exact:true}).waitFor();
  // This learner owns the tides note, but it belongs to the first track only.
  const search = await author.locator('form[action$="/ask"]').evaluate(f=>Object.fromEntries(new FormData(f)));
  const unlinked = await author.request.post(author.url()+"/ask", {form:{...search,question:"marés",source:tides}});
  assert.equal(unlinked.status(),404);
  await author.locator("#topic-question").fill("recifes");
  await author.getByRole("button",{name:"Find answer"}).click();
  assert.match(await quote.textContent(), /colônias de corais/);
  await author.locator(".topic details summary").click();
  await author.getByRole("button",{name:"Archive track"}).click();
  console.log("Personal tracks, private sources, citations, stale evidence and scheduled review passed.");
} finally {
  await browser.close();
}

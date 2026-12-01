import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {createHash} from "node:crypto";
import {fileURLToPath} from "node:url";

const binary = name => fileURLToPath(new URL("../../target/debug/" + name, import.meta.url));
const options = {encoding:"utf8", timeout:30000};
const tick = () => execFileSync(binary("lab-worker"),["--once"],{...options,env:{...process.env,DATABASE_URL:process.env.LAB_WORKER_DB}});
const sql = query => execFileSync("docker",["exec",process.env.LAB_TEST_DB,"psql","-U","postgres","-XAtq","-v","ON_ERROR_STOP=1","-c",query],options).trim();
const scope = value => {
  const parts=value.split("|");
  assert.equal(parts.length,2);
  for(const part of parts) assert.match(part,/^[a-f0-9-]{36}$/);
  return parts;
};
const scoped = (value,query) => {
  const [tenant,learner]=scope(value);
  return sql("BEGIN; SET LOCAL \"learning.tenant\"='"+tenant+"'; SET LOCAL \"learning.user\"='"+learner+"'; "+query+"; ROLLBACK");
};
const captureLabel = "Salvar no caderno de erros";
const captureUrl = (attempt,id) => new URL("/pt-BR/mistakes/lab/"+id+"/1",attempt).href;
const captureCsrf = (session,id) => createHash("sha256")
  .update("matrix.note.form.v1:"+session+"mistake-capture/lab/"+id+"/1").digest("hex");
const privateResponse = (response,status=200) => {
  assert.equal(response.status(),status);
  assert.match(response.headers()["cache-control"]??"",/private, no-store/);
};

async function captureUnavailable(page,id) {
  assert.equal(await page.getByRole("button",{name:captureLabel,exact:true}).count(),0);
  privateResponse(await page.request.post(captureUrl(page.url(),id),{
    form:{csrf:captureCsrf(process.env.TEST_SESSION,id)},maxRedirects:0,
  }),404);
}

async function capturePartialLab(author,reader,attempt,id) {
  const page=await author.context().newPage();
  try {
    await page.goto(attempt);
    const endpoint=captureUrl(attempt,id);
    const form=page.locator('form[action="'+new URL(endpoint).pathname+'"]');
    assert.equal(await form.count(),1);
    const csrf=await form.locator('[name="csrf"]').inputValue();
    assert.equal(csrf,captureCsrf(process.env.TEST_SESSION,id));
    const [captured]=await Promise.all([
      page.waitForResponse(response=>response.url()===endpoint&&response.request().method()==="POST"),
      form.getByRole("button",{name:captureLabel,exact:true}).click(),
    ]);
    privateResponse(captured,303);
    await page.waitForURL(url=>/^\/pt-BR\/mistakes\/[a-f0-9-]{36}$/.test(url.pathname));
    const entry=new URL(page.url());
    entry.search="";
    const replay=await author.request.post(endpoint,{form:{csrf},maxRedirects:0});
    privateResponse(replay,303);
    assert.equal(new URL(replay.headers().location,endpoint).pathname,entry.pathname);
    privateResponse(await reader.request.post(endpoint,{
      form:{csrf:captureCsrf(process.env.TEST_SECOND_SESSION,id)},maxRedirects:0,
    }),404);
    privateResponse(await reader.request.get(entry.href),404);
    return entry.href;
  } finally {
    await page.close();
  }
}

async function reviewSavedLab(author,entry,attempt) {
  const page=await author.context().newPage();
  try {
    privateResponse(await page.goto(entry));
    await page.getByRole("heading",{name:"Revisar erro",exact:true,level:1}).waitFor();
    assert.equal(await page.locator(".mistake-practical-score").textContent(),"70/100");
    const unmet=page.locator(".mistake-unmet-criteria");
    await unmet.getByRole("heading",{name:"Critérios não atendidos",exact:true}).waitFor();
    assert.equal(await unmet.locator("li").count(),1);
    assert.deepEqual(await unmet.locator("code").allTextContents(),["checksum"]);
    assert.match(await unmet.locator("li").textContent(),/0\/30 pontos/);
    const source=page.getByRole("link",{name:"Voltar à origem",exact:true});
    assert.equal(new URL(await source.getAttribute("href"),entry).href,attempt);
    const evidence=await page.locator(".mistake-evidence").textContent();
    const note="Conferir o checksum publicado antes de entregar o artefato.";
    const form=page.locator('form:has(textarea[name="note"])');
    await form.locator('[name="category"]').selectOption("procedure");
    await form.locator('[name="note"]').fill(note);
    const [saved]=await Promise.all([
      page.waitForResponse(response=>response.request().method()==="POST"
        &&new URL(response.url()).pathname===new URL(entry).pathname),
      form.getByRole("button",{name:"Salvar anotação",exact:true}).click(),
    ]);
    privateResponse(saved,303);
    await page.waitForURL(url=>url.searchParams.get("saved")==="true");
    privateResponse(await page.reload());
    assert.equal(await form.locator('[name="category"]').inputValue(),"procedure");
    assert.equal(await form.locator('[name="note"]').inputValue(),note);
    assert.equal(await page.locator(".mistake-evidence").textContent(),evidence);
    if(process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path:process.env.TEST_CATALOG_SCREENSHOT_DIR+"/mistakes-lab-detail.png",fullPage:true});
    }
    await source.click();
    assert.equal(page.url(),attempt);
    assert.equal(await page.locator(".lab-score").textContent(),"70/100");
    assert.deepEqual(await page.locator(".lab-criteria strong").allTextContents(),["70/70","0/30"]);
    privateResponse(await page.goto(new URL("/pt-BR/mistakes",entry).href));
    const link=page.locator('a[href="'+new URL(entry).pathname+'"]');
    assert.equal(await link.count(),1);
    const row=page.locator(".mistake-list li").filter({has:link});
    await row.getByText("Laboratório",{exact:true}).waitFor();
    await link.click();
    assert.equal(await form.locator('[name="note"]').inputValue(),note);
    assert.equal(await page.locator(".mistake-practical-score").textContent(),"70/100");
    await page.getByRole("link",{name:"Criar cartão de revisão",exact:true}).click();
    const question=page.getByRole("textbox",{name:"Pergunta",exact:true});
    const answer=page.getByRole("textbox",{name:"Resposta",exact:true});
    assert.equal(await question.inputValue(),"");
    assert.equal(await answer.inputValue(),"");
    const prompt="Que evidência confirma a integridade do arquivo?";
    const expected="O checksum registrado coincide com o valor publicado.";
    await question.fill(prompt);
    await answer.fill(expected);
    await page.getByRole("button",{name:"Adicionar às revisões",exact:true}).click();
    await page.waitForURL(url=>url.pathname==="/pt-BR/reviews");
    await page.getByText(prompt,{exact:true}).waitFor();
    const origin=page.getByRole("link",{name:"Ver erro de origem",exact:true});
    assert.equal(new URL(await origin.getAttribute("href"),entry).href,entry);
    await page.getByText("Revelar resposta",{exact:true}).click();
    await page.getByText(expected,{exact:true}).waitFor();
    await page.getByRole("button",{name:"Bom",exact:true}).click();
    await page.getByRole("link",{name:"Histórico de revisões",exact:true}).click();
    await page.getByRole("row").filter({hasText:prompt}).getByText("Bom",{exact:true}).waitFor();
  } finally {
    await page.close();
  }
}

export async function verifyLabs(author,reader,lesson) {
  await author.goto(lesson);
  await author.getByRole("link",{name:"Laboratórios"}).click();
  const form = author.locator("form");
  const fields = Object.fromEntries(await Promise.all(["request","scenario","csrf"].map(async k=>[k,await form.locator('[name="'+k+'"]').inputValue()])));
  const list = author.url();
  await author.getByRole("button",{name:"Iniciar laboratório"}).click();
  await author.locator(".lab-state").getByText("Na fila",{exact:true}).waitFor();
  const attempt=author.url();
  const id=attempt.split("/").pop();
  assert.match(id,/^[a-f0-9-]{36}$/);
  await captureUnavailable(author,id);
  assert.equal((await author.request.post(list,{form:fields,maxRedirects:0})).status(),303);
  assert.equal(sql("SELECT count(*) FROM simulation.attempt"),"1");
  assert.equal((await reader.request.get(attempt)).status(),404);
  try {
    tick();
    await author.reload();
    assert.equal(await author.locator(".lab-state").textContent(),"Pronto");
    const original=sql("SELECT learner_id::text||'|'||state||'|'||coalesce(result::text,'') FROM simulation.attempt WHERE id='"+id+"'");
    assert.match(original,/^[a-f0-9-]{36}\|ready\|$/);
    const foreignCsrf=createHash("sha256").update("matrix.note.form.v1:"+process.env.TEST_SECOND_SESSION+"submit/"+id).digest("hex");
    assert.equal((await reader.request.post(attempt,{form:{csrf:foreignCsrf},maxRedirects:0})).status(),409);
    assert.equal(sql("SELECT learner_id::text||'|'||state||'|'||coalesce(result::text,'') FROM simulation.attempt WHERE id='"+id+"'"),original);
    const containerId=()=>execFileSync("docker",["inspect","-f","{{.Id}}","matrix-lab-"+id],options).trim();
    const first=containerId();
    const registered = () => sql(`SELECT container_id||'|'||generation::text FROM simulation.terminal_runtime WHERE attempt_id='${id}'`);
    const originalRegistration = registered();
    if (process.env.TEST_TERMINAL_ORIGIN) assert(originalRegistration.startsWith(first + "|"));
    // Reproduce the durable checkpoint left by a crash between Docker creation and DB acknowledgement.
    sql("UPDATE simulation.attempt SET state='provisioning' WHERE state='ready'");
    await author.reload();
    await captureUnavailable(author,id);
    tick();
    await author.reload();
    assert.equal(containerId(),first);
    assert.equal(registered(), originalRegistration);
    await (await import("./terminal-tickets.mjs")).verifyTerminalTicket(author, reader, attempt, id, first, sql);

    execFileSync(binary("learning-lab"),["connect",id],{...options,input:"cat /input/candidate-b > release\n"});
    const submitCsrf=await author.locator('form [name="csrf"]').inputValue();
    const submitted=await Promise.all([1,2].map(()=>author.request.post(attempt,{form:{csrf:submitCsrf},maxRedirects:0})));
    assert.deepEqual(submitted.map(response=>response.status()),[303,303]);
    assert.equal(sql("SELECT count(*) FROM simulation.attempt"),"1");
    assert.equal(sql("SELECT state||'|'||(submission_requested_at IS NOT NULL)::text FROM simulation.attempt"),"capturing|true");
    assert.equal(sql("SELECT count(*) FROM simulation.submission"),"0");
    tick();
    assert.equal(sql(`SELECT count(*) FROM simulation.terminal_lease WHERE attempt_id='${id}'`), "0");
    assert.equal(sql("SELECT state||'|'||coalesce(result->>'score','') FROM simulation.attempt"),"assessing|");
    assert.equal(sql("SELECT jsonb_typeof(evidence)||'|'||(sealed_at<=accepted_at)::text FROM simulation.submission"),"object|true");
    const evidence=sql("SELECT evidence::text FROM simulation.submission");
    execFileSync(binary("learning-lab"),["destroy",id],options);
    sql("UPDATE simulation.attempt SET expires_at=now()-interval '1 second'");
    tick();
    assert.equal(sql("SELECT count(*) FROM simulation.attempt"),"1");
    assert.equal(sql("SELECT state||'|'||coalesce(result->>'score','') FROM simulation.attempt"),"completed|70");
    assert.equal(sql("SELECT evidence::text FROM simulation.submission"),evidence);
    tick();
    await author.reload();
    assert.equal(await author.locator(".lab-state").textContent(),"Concluído");
    assert(await author.getByRole("heading",{name:"Pontuação prática"}).isVisible());
    assert.equal(await author.locator(".lab-score").textContent(),"70/100");
    const criteria=author.locator(".lab-criteria li");
    assert.equal(await criteria.count(),2);
    assert.deepEqual(await criteria.locator("code").allTextContents(),["release","checksum"]);
    assert.deepEqual(await criteria.locator("strong").allTextContents(),["70/70","0/30"]);
    const notebookEntry=await capturePartialLab(author,reader,attempt,id);
    const next=author.locator(".next-study");
    assert(await next.getByText("Na última entrega, o critério checksum recebeu 0/30 pontos.",{exact:true}).isVisible());
    const review=next.getByRole("link",{name:"Revisar a aula"});
    assert.equal(new URL(await review.getAttribute("href"),author.url()).href,lesson);
    assert.equal(await review.getAttribute("hreflang"),"pt-BR");
    const ownerScope=sql("SELECT tenant_id::text||'|'||learner_id::text FROM simulation.attempt WHERE id='"+id+"'");
    assert.match(process.env.TEST_SECOND_SESSION,/^[a-f0-9]{64}$/);
    const otherScope=sql("SELECT tenant_id::text||'|'||user_id::text FROM identity.resolve_session('"+process.env.TEST_SECOND_SESSION+"')");
    assert.notEqual(scope(ownerScope)[0],scope(otherScope)[0]);
    assert.equal(scoped(ownerScope,"SELECT count(*) FROM simulation.my_practical_evidence"),"1");
    assert.equal(scoped(otherScope,"SELECT count(*) FROM simulation.my_practical_evidence"),"0");
    assert.equal(sql("SELECT count(*) FROM information_schema.columns WHERE table_schema='simulation' AND table_name='my_practical_evidence' AND column_name IN ('evidence','artifacts','bytes')"),"0");
    assert.equal(scoped(ownerScope,"SELECT count(*) FROM simulation.my_practical_evidence v WHERE to_jsonb(v) ?| ARRAY['evidence','artifacts','bytes']"),"0");
    const reference=sql("SELECT evidence->'artifacts'->0->'state'->>'sha256' FROM simulation.submission WHERE attempt_id='"+id+"'");
    assert.match(reference,/^[a-f0-9]{64}$/);
    const checksumState=JSON.stringify({status:"captured",sha256:createHash("sha256").update(reference).digest("hex"),bytes:[...Buffer.from(reference)]});
    const insertFullScore=(targetScope,minutes)=>{
      const [tenant,learner]=scope(targetScope);
      return sql("WITH source AS (SELECT a.edition_id,a.scenario_id,a.specification,a.result,s.evidence,s.sealed_at FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id WHERE a.id='"+id+"'), created AS (INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at,result,cleaned_at) SELECT gen_random_uuid(),'"+tenant+"'::uuid,'"+learner+"'::uuid,edition_id,scenario_id,specification,'completed',now()-interval '1 second',jsonb_set(jsonb_set(result,'{score}','100'::jsonb),'{criteria,1,earned}','30'::jsonb),now() FROM source RETURNING id), sealed AS (INSERT INTO simulation.submission(attempt_id,evidence,sealed_at) SELECT created.id,jsonb_set(source.evidence,'{artifacts,1,state}','"+checksumState+"'::jsonb),source.sealed_at+interval '1 microsecond' * "+minutes+" FROM created CROSS JOIN source RETURNING attempt_id) SELECT attempt_id::text FROM sealed");
    };
    const verifySynthetic=synthetic=>assert.equal(sql("SELECT (later.evidence->>'fingerprint'=original.evidence->>'fingerprint')::text||'|'||(later_attempt.result->>'evaluator'=original_attempt.result->>'evaluator')::text||'|'||(later_attempt.result->>'score')||'|'||(later.sealed_at<=later.accepted_at)::text FROM simulation.submission later JOIN simulation.attempt later_attempt ON later_attempt.id=later.attempt_id CROSS JOIN simulation.submission original JOIN simulation.attempt original_attempt ON original_attempt.id=original.attempt_id WHERE later.attempt_id='"+synthetic+"' AND original.attempt_id='"+id+"'"),"true|true|100|true");
    const otherLater=insertFullScore(otherScope,1);
    assert.match(otherLater,/^[a-f0-9-]{36}$/);
    verifySynthetic(otherLater);
    assert.equal(scoped(ownerScope,"SELECT count(*) FROM simulation.my_practical_evidence"),"1");
    assert.equal(scoped(otherScope,"SELECT count(*) FROM simulation.my_practical_evidence"),"1");
    await author.reload();
    assert.equal(author.url(),attempt);
    assert(await author.getByText("Na última entrega, o critério checksum recebeu 0/30 pontos.",{exact:true}).isVisible());
    assert.equal((await author.getByRole("link",{name:"Última entrega"}).getAttribute("href")).split("/").pop(),id);
    const ownerLater=insertFullScore(ownerScope,2);
    assert.match(ownerLater,/^[a-f0-9-]{36}$/);
    verifySynthetic(ownerLater);
    assert.equal(scoped(ownerScope,"SELECT count(*) FROM simulation.my_practical_evidence"),"2");
    assert.equal(scoped(otherScope,"SELECT count(*) FROM simulation.my_practical_evidence"),"1");
    assert.equal(sql("SELECT count(*) FROM simulation.scenario WHERE approved AND objective_id=(SELECT l.objective_id FROM simulation.attempt a JOIN content.lesson l USING(edition_id) WHERE a.id='"+id+"')"),"1");
    await author.reload();
    assert.equal(author.url(),attempt);
    assert.equal(await author.locator(".lab-score").textContent(),"70/100");
    assert(await author.getByText("Ainda não há outra atividade aprovada para este objetivo.",{exact:true}).isVisible());
    assert.equal(await author.getByText(/critério checksum recebeu/).count(),0);
    assert.equal((await author.getByRole("link",{name:"Última entrega"}).getAttribute("href")).split("/").pop(),ownerLater);
    const fullPage=await author.context().newPage();
    try {
      await fullPage.goto(new URL("/pt-BR/labs/"+ownerLater,attempt).href);
      assert.equal(await fullPage.locator(".lab-score").textContent(),"100/100");
      await captureUnavailable(fullPage,ownerLater);
    } finally {
      await fullPage.close();
    }
    await reviewSavedLab(author,notebookEntry,attempt);
    const alternateScenario=sql("INSERT INTO simulation.scenario(program_id,curriculum_version,objective_id,specification,ttl_seconds,approved) SELECT program_id,curriculum_version,objective_id,jsonb_set(jsonb_set(specification,'{id}','\"qa-followup\"'::jsonb),'{title}','\"Synthetic follow-up\"'::jsonb),ttl_seconds,true FROM simulation.scenario WHERE id=(SELECT scenario_id FROM simulation.attempt WHERE id='"+id+"') RETURNING id::text");
    assert.match(alternateScenario,/^[a-f0-9-]{36}$/);
    const followup=sql("WITH source AS (SELECT tenant_id,learner_id,edition_id FROM simulation.attempt WHERE id='"+id+"'), candidate AS (SELECT specification FROM simulation.scenario WHERE id='"+alternateScenario+"') INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at,submission_requested_at) SELECT gen_random_uuid(),tenant_id,learner_id,edition_id,'"+alternateScenario+"'::uuid,specification,'capturing',now()+interval '1 hour',clock_timestamp() FROM source CROSS JOIN candidate RETURNING id::text");
    assert.match(followup,/^[a-f0-9-]{36}$/);
    await author.reload();
    const resume=author.getByRole("link",{name:"Abrir a tentativa em andamento"});
    assert.equal((await resume.getAttribute("href")).split("/").pop(),followup);
    assert.equal(await author.getByText("Outro exercício para este objetivo",{exact:true}).count(),0);
    await resume.click();
    assert.equal(author.url().split("/").pop(),followup);
    assert.equal(await author.locator(".lab-state").textContent(),"Preparando entrega");
    await captureUnavailable(author,followup);
    await author.goto(attempt);
    await author.getByRole("heading",{name:"Detalhes da avaliação"}).waitFor();
    sql("UPDATE simulation.attempt SET state='failed',expires_at=now()-interval '1 second',cleaned_at=now() WHERE id='"+followup+"'");
    assert.equal(sql("SELECT cleaned_at IS NOT NULL FROM simulation.attempt WHERE id='"+id+"'"),"t");
    assert.equal(execFileSync("docker",["ps","-aq","-f","name=^/matrix-lab-"+id+"$"],options).trim(),"");
    console.log("Lab capture replay, scoped evidence, practical recommendations and retained notebook evidence passed.");
  } finally {
    if(execFileSync("docker",["ps","-aq","-f","name=^/matrix-lab-"+id+"$"],options).trim()){
      execFileSync(binary("learning-lab"),["destroy",id],options);
    }
  }
}

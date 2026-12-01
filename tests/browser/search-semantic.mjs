import assert from "node:assert/strict";

export async function verifySemantic(author, reader, anonymous, base) {
  const endpoint = new URL("/api/search", base).href;
  const payload = { data: {query: "Como conferir a integridade de um arquivo recebido?", locale: "pt-BR", program: "cks", curriculum: "1.37", limit: 20 } };
  assert.equal((await anonymous.request.post(endpoint, payload)).status(), 401);
  const response = await author.request.post(endpoint, payload);
  assert.equal(response.status(), 200);
  const result = await response.json();
  assert(result.channels.semantic);
  const semantic = result.hits.filter(hit => hit.matched_via.includes("semantic"));
  assert(semantic.length >= 2);
  assert(semantic.every(hit => hit.kind === "lesson"));
  const relevant = semantic.findIndex(hit => hit.title === "Verificação de origem");
  const unrelated = semantic.findIndex(hit => hit.title === "Horta urbana");
  assert(relevant >= 0 && unrelated >= 0 && relevant < unrelated);
  assert.deepEqual(semantic[relevant].matched_via, ["semantic"]);
  assert.equal((await author.request.get(new URL(semantic[relevant].href, base).href)).status(), 200);
  const otherResult = await (await reader.request.post(endpoint, payload)).json();
  assert(otherResult.hits.filter(hit => hit.matched_via.includes("semantic")).every(hit => hit.kind === "lesson"));
  const otherLocale = await (await author.request.post(endpoint,{data:{ ...payload.data, locale:"en-US" }})).json();
  assert(otherLocale.hits.every(hit => hit.href.startsWith("/en-US/")));
  for (const filters of [{program: "unregistered"}, {curriculum: "0.0"}]) {
    const filtered = await author.request.post(endpoint, { data: { ...payload.data, ...filters } });
    assert.equal(filtered.status(), 200);
    const filteredResult = await filtered.json();
    assert(filteredResult.channels.semantic);
    assert.deepEqual(filteredResult.hits, []);
  }
  const extendedQuery = "horta " + "! ".repeat(900);
  const fallback = await author.request.post(endpoint, { data: { ...payload.data, query: extendedQuery } });
  assert.equal(fallback.status(), 200);
  const fallbackResult = await fallback.json();
  assert.equal(fallbackResult.channels.semantic, false);
  assert(fallbackResult.hits.some(hit => hit.title === "Horta urbana" && hit.matched_via.includes("lexical")));
  console.log("Pinned local model, pgvector ranking, catalog filters and lexical fallback passed.");
}

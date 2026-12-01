import assert from "node:assert/strict";
import {deflateSync} from "node:zlib";

const QUESTION = "Qual região confirma a fronteira visual da carga?";
const ANSWER = "O retângulo coral identifica a fronteira visual privada.";
const DESCRIPTION = "Diagrama sintético colorido para uma revisão visual.";
const MASK = {x: 2, y: 1, width: 3, height: 3};

function privateResponse(response, status = 200) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function crc32(buffer) {
  let crc = 0xffffffff;
  for (const byte of buffer) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) {
      crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data = Buffer.alloc(0)) {
  const name = Buffer.from(type, "ascii");
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const checksum = Buffer.alloc(4);
  checksum.writeUInt32BE(crc32(Buffer.concat([name, data])));
  return Buffer.concat([length, name, data, checksum]);
}

export function syntheticPng(width = 8, height = 6) {
  const pixels = Buffer.alloc(width * height * 4);
  const scanlines = Buffer.alloc(height * (1 + width * 4));
  for (let y = 0; y < height; y++) {
    scanlines[y * (1 + width * 4)] = 0;
    for (let x = 0; x < width; x++) {
      const rgba = [20 + x * 21, 30 + y * 29, 40 + (x + y) * 13, 255];
      const pixel = (y * width + x) * 4;
      const scan = y * (1 + width * 4) + 1 + x * 4;
      for (let channel = 0; channel < 4; channel++) {
        pixels[pixel + channel] = rgba[channel];
        scanlines[scan + channel] = rgba[channel];
      }
    }
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 6, 0, 0, 0], 8);
  const bytes = Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    pngChunk("IHDR", header),
    pngChunk("IDAT", deflateSync(scanlines)),
    pngChunk("IEND"),
  ]);
  return {bytes, pixels: [...pixels], width, height};
}

function pngWithOversizedHeader() {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(1601, 0);
  header.writeUInt32BE(1, 4);
  header.set([8, 6, 0, 0, 0], 8);
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    pngChunk("IHDR", header),
    pngChunk("IDAT", deflateSync(Buffer.from([0, 0, 0, 0, 0]))),
    pngChunk("IEND"),
  ]);
}

function assertServerRenderedOnly(html, route) {
  assert.doesNotMatch(html, /id=["']catalog-data["']/,
    `${route} must omit the Leptos hydration payload`);
  assert.doesNotMatch(html, /\/bootstrap\.js|\/pkg\/learning_web(?:_bg\.wasm|\.js)/,
    `${route} must not load the shared hydration runtime`);
}

function isHydrationRuntime(url) {
  const path = new URL(url).pathname;
  return path === "/bootstrap.js"
    || path === "/pkg/learning_web.js"
    || path === "/pkg/learning_web_bg.wasm";
}

function multipart(fields, bytes) {
  return {
    ...fields,
    image: {name: "visual-source.png", mimeType: "image/png", buffer: bytes},
  };
}

async function imagePixels(page, documentUrl, imagePath) {
  privateResponse(await page.goto(documentUrl));
  return page.evaluate(async path => {
    const image = new Image();
    image.src = path;
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = image.naturalWidth;
    canvas.height = image.naturalHeight;
    const context = canvas.getContext("2d", {willReadFrequently: true});
    context.drawImage(image, 0, 0);
    return {
      width: canvas.width,
      height: canvas.height,
      pixels: [...context.getImageData(0, 0, canvas.width, canvas.height).data],
    };
  }, imagePath);
}

function assertMaskPixels(prompt, original) {
  assert.equal(prompt.width, original.width);
  assert.equal(prompt.height, original.height);
  let obscuredPixels = 0;
  for (let y = 0; y < original.height; y++) {
    for (let x = 0; x < original.width; x++) {
      const offset = (y * original.width + x) * 4;
      const actual = prompt.pixels.slice(offset, offset + 4);
      const expected = original.pixels.slice(offset, offset + 4);
      const inside = x >= MASK.x && x < MASK.x + MASK.width
        && y >= MASK.y && y < MASK.y + MASK.height;
      if (inside) {
        assert(!actual.every((channel, index) => channel === expected[index]),
          `prompt left the selected source pixel visible at ${x},${y}`);
        assert.equal(actual[3], 255, `prompt mask pixel must be opaque at ${x},${y}`);
        obscuredPixels++;
      } else {
        assert.deepEqual(actual, expected, `prompt changed the source pixel at ${x},${y}`);
      }
    }
  }
  assert.equal(obscuredPixels, MASK.width * MASK.height,
    "the prompt must replace every pixel inside the selected rectangle");
}

async function exactOtherTenant(browser, base) {
  const token = process.env.TEST_STRICT_SECOND_TENANT_SESSION;
  assert.match(token ?? "", /^[a-f0-9]{64}$/,
    "TEST_STRICT_SECOND_TENANT_SESSION is required for visual-image tenant isolation");
  const context = await browser.newContext({javaScriptEnabled: false});
  const cookieUrl = new URL(base);
  cookieUrl.protocol = "https:";
  cookieUrl.pathname = "/";
  await context.addCookies([{
    name: "__Host-matrix", value: token, url: cookieUrl.href,
    secure: true, httpOnly: true, sameSite: "Strict",
  }]);
  return context;
}

export async function verifyVisualMemory(owner, other, anonymousPage, base, lessonByLocale) {
  const browser = owner.browser();
  assert(browser, "visual-memory verification requires the running browser");
  const context = await browser.newContext({javaScriptEnabled: false});
  const previewContext = await browser.newContext();
  const otherTenant = await exactOtherTenant(browser, base);
  await context.addCookies(await owner.cookies());
  await previewContext.addCookies(await owner.cookies());
  const page = await context.newPage();
  const inspector = await previewContext.newPage();
  try {
    for (const [locale, label] of [
      ["pt-BR", "Criar cartão visual"],
      ["en-US", "Create visual flashcard"],
    ]) {
      const lesson = lessonByLocale.get(locale);
      assert(lesson, `the ${locale} lesson fixture is required`);
      assert.equal((await page.goto(lesson)).status(), 200);
      const link = page.getByRole("link", {name: label, exact: true});
      assert.equal(new URL(await link.getAttribute("href"), lesson).href,
        `${lesson}/cards/visual/new`);
    }

    const lesson = lessonByLocale.get("pt-BR");
    const createUrl = `${lesson}/cards/visual/new`;
    const queueUrl = new URL("/pt-BR/reviews", base).href;
    const planUrl = new URL("/pt-BR/study-plan", base).href;
    privateResponse(await anonymousPage.request.get(createUrl), 401);
    privateResponse(await page.goto(createUrl));
    const authorHtml = await page.content();
    assert.doesNotMatch(authorHtml, /id=["']catalog-data["']/,
      "the visual author form must not copy its native fields into a hydration payload");
    assert.match(authorHtml, /<script type="module" src="\/bootstrap\.js"><\/script>/,
      "the visual author form must load the shared bootstrap entry point");
    const form = page.locator('form[enctype="multipart/form-data"]');
    assert.equal(await form.count(), 1);
    assert.equal((await form.getAttribute("method"))?.toLowerCase(), "post");
    for (const name of [
      "id", "csrf", "question", "answer", "target", "description", "image",
      "x", "y", "mask_width", "mask_height",
    ]) assert.equal(await form.locator(`[name="${name}"]`).count(), 1, `${name} is a native form field`);

    const id = await form.locator('[name="id"]').inputValue();
    const csrf = await form.locator('[name="csrf"]').inputValue();
    assert.match(id, /^[a-f0-9-]{36}$/);
    assert.match(csrf, /^[a-f0-9]{64}$/);

    for (const route of [queueUrl, planUrl]) {
      const response = await owner.request.get(route);
      privateResponse(response);
      assertServerRenderedOnly(await response.text(), new URL(route).pathname);
    }

    const original = syntheticPng();
    assert(original.bytes.length < 1024 * 1024);
    const authorRuntime = [];
    const authorPosts = [];
    inspector.on("response", response => {
      if (isHydrationRuntime(response.url())) {
        authorRuntime.push({path: new URL(response.url()).pathname, status: response.status()});
      }
    });
    inspector.on("request", request => {
      if (request.method() === "POST") authorPosts.push(new URL(request.url()).pathname);
    });
    privateResponse(await inspector.goto(createUrl));
    await inspector.waitForLoadState("networkidle");
    for (const path of ["/bootstrap.js", "/pkg/learning_web.js", "/pkg/learning_web_bg.wasm"]) {
      assert(authorRuntime.some(resource => resource.path === path && resource.status === 200),
        `the visual author form must load ${path} successfully`);
    }
    assert.equal(await inspector.locator("#catalog-data").count(), 0,
      "the hydrated author form must start directly from its server-rendered native fields");
    const previewForm = inspector.locator('form[enctype="multipart/form-data"]');
    await inspector.evaluate(() => {
      window.__visualPreviewBlobSources = [];
      const preview = document.querySelector(".visual-local-preview");
      new MutationObserver(() => {
        for (const image of document.querySelectorAll(".visual-preview-stage img")) {
          const source = image.getAttribute("src");
          if (source?.startsWith("blob:") && !window.__visualPreviewBlobSources.includes(source)) {
            window.__visualPreviewBlobSources.push(source);
          }
        }
      }).observe(preview, {subtree: true, childList: true, attributes: true, attributeFilter: ["src"]});
    });
    const oversized = pngWithOversizedHeader();
    assert(oversized.length < 1024,
      "the oversized-dimension fixture must remain a tiny header-level regression");
    await previewForm.getByLabel("Imagem PNG", {exact: true}).setInputFiles({
      name: "visual-oversized-header.png", mimeType: "image/png", buffer: oversized,
    });
    const previewError = inspector.getByRole("alert").filter({
      hasText: "Prévia indisponível: as dimensões da imagem excedem os limites informados.",
    });
    await previewError.waitFor();
    assert.equal(await inspector.getByRole("img", {
      name: "Prévia local da imagem original selecionada", exact: true,
    }).count(), 0, "an oversized PNG header must be rejected before rendering an image");
    assert.deepEqual(await inspector.evaluate(() => window.__visualPreviewBlobSources), [],
      "an oversized PNG header must be rejected before exposing a blob URL");
    assert.deepEqual(authorPosts, [], "local preview validation must not upload the selected body");

    await previewForm.getByLabel("Imagem PNG", {exact: true}).setInputFiles({
      name: "visual-preview.png", mimeType: "image/png", buffer: original.bytes,
    });
    const preview = inspector.getByRole("img", {
      name: "Prévia local da imagem original selecionada", exact: true,
    });
    await preview.waitFor();
    assert.match(await preview.getAttribute("src"), /^blob:/,
      "the hydrated preview must use a browser-local object URL");
    assert.deepEqual(await inspector.evaluate(() => window.__visualPreviewBlobSources), [
      await preview.getAttribute("src"),
    ], "a valid replacement must expose one new browser-local blob URL");
    await inspector.getByText(`${original.width} × ${original.height} px`, {exact: true}).waitFor();
    for (const [label, value] of [
      ["Borda esquerda — X (px)", String(MASK.x)],
      ["Borda superior — Y (px)", String(MASK.y)],
      ["Largura da máscara (px)", String(MASK.width)],
      ["Altura da máscara (px)", String(MASK.height)],
    ]) await previewForm.getByLabel(label, {exact: true}).fill(value);
    const overlay = inspector.locator(".visual-mask-overlay rect");
    assert.deepEqual(await Promise.all(["x", "y", "width", "height"].map(attribute =>
      overlay.getAttribute(attribute))),
    [String(MASK.x), String(MASK.y), String(MASK.width), String(MASK.height)]);
    await previewForm.getByLabel("Borda esquerda — X (px)", {exact: true}).fill("1");
    assert.equal(await overlay.getAttribute("x"), "1",
      "editing a rectangle field must update the mounted SVG preview");
    await previewForm.getByLabel("Borda esquerda — X (px)", {exact: true}).fill(String(MASK.x));
    assert.equal(await overlay.getAttribute("x"), String(MASK.x));
    assert.deepEqual(authorPosts, [],
      "editing the local rectangle must not upload a request body before native submit");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await inspector.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/visual-card-authoring.png`,
        fullPage: true,
      });
    }
    const fields = {
      id, csrf, question: QUESTION, answer: ANSWER, target: "91", description: DESCRIPTION,
      x: String(MASK.x), y: String(MASK.y),
      mask_width: String(MASK.width), mask_height: String(MASK.height),
    };

    const notPng = await owner.request.post(createUrl, {
      multipart: {...fields, image: {
        name: "visual-source.jpg", mimeType: "image/jpeg",
        buffer: Buffer.from([0xff, 0xd8, 0xff, 0xdb, 0, 1, 2, 3]),
      }},
      maxRedirects: 0,
    });
    privateResponse(notPng, 422);
    const malformed = await owner.request.post(createUrl, {
      multipart: {...fields, image: {
        name: "broken.png", mimeType: "image/png",
        buffer: Buffer.from([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0]),
      }},
      maxRedirects: 0,
    });
    privateResponse(malformed, 422);
    const badGeometry = await owner.request.post(createUrl, {
      multipart: multipart({...fields, x: String(original.width - 1), mask_width: "2"}, original.bytes),
      maxRedirects: 0,
    });
    privateResponse(badGeometry, 422);

    for (const [name, value] of Object.entries(fields)) {
      if (name !== "id" && name !== "csrf") await form.locator(`[name="${name}"]`).fill(value);
    }
    await form.locator('[name="image"]').setInputFiles({
      name: "visual-source.png", mimeType: "image/png", buffer: original.bytes,
    });
    const [created] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "POST"
        && new URL(response.url()).pathname === new URL(createUrl).pathname),
      form.getByRole("button", {name: "Criar cartão visual", exact: true}).click(),
    ]);
    privateResponse(created, 303);
    assert.equal(new URL(created.headers().location, createUrl).href, queueUrl);
    await page.waitForURL(url => url.pathname === "/pt-BR/reviews");

    const replay = await owner.request.post(createUrl, {
      multipart: multipart(fields, original.bytes), maxRedirects: 0,
    });
    privateResponse(replay, 303);
    assert.equal(new URL(replay.headers().location, createUrl).href, queueUrl);
    privateResponse(await owner.request.post(createUrl, {
      multipart: multipart({...fields, answer: `${ANSWER} alterada`}, original.bytes),
      maxRedirects: 0,
    }), 409);

    const promptPath = `/pt-BR/reviews/${id}/image/prompt`;
    const answerPath = `/pt-BR/reviews/${id}/image/answer`;
    const hidden = await owner.request.get(queueUrl);
    privateResponse(hidden);
    const hiddenHtml = await hidden.text();
    assertServerRenderedOnly(hiddenHtml, "/pt-BR/reviews visual prompt");
    assert(hiddenHtml.includes(promptPath));
    assert(!hiddenHtml.includes(ANSWER), "the daily queue must not render the textual answer before reveal");
    assert(!hiddenHtml.includes(answerPath), "the daily queue must not render the answer image URL before reveal");
    const otherQueue = await other.request.get(queueUrl);
    privateResponse(otherQueue);
    assert(!(await otherQueue.text()).includes(QUESTION), "another learner must not discover the owner's card");

    for (const path of [promptPath, answerPath]) {
      privateResponse(await other.request.get(new URL(path, base).href), 404);
      privateResponse(await otherTenant.request.get(new URL(path, base).href), 404);
      privateResponse(await anonymousPage.request.get(new URL(path, base).href), 401);
    }
    const promptResponse = await owner.request.get(new URL(promptPath, base).href);
    privateResponse(promptResponse);
    assert.match(promptResponse.headers()["content-type"] ?? "", /^image\/png(?:;|$)/);
    assert.deepEqual([...Buffer.from(await promptResponse.body()).subarray(0, 8)],
      [137, 80, 78, 71, 13, 10, 26, 10]);

    const revealedRoute = await owner.request.get(`${queueUrl}?reveal=${id}`);
    privateResponse(revealedRoute);
    assertServerRenderedOnly(await revealedRoute.text(), "/pt-BR/reviews visual reveal");

    const dailyRuntimeRequests = [];
    const recordDailyRuntime = request => {
      if (isHydrationRuntime(request.url())) {
        dailyRuntimeRequests.push(new URL(request.url()).pathname);
      }
    };
    inspector.on("request", recordDailyRuntime);
    privateResponse(await inspector.goto(queueUrl));
    await inspector.getByRole("heading", {name: QUESTION, exact: true}).waitFor();
    await inspector.getByRole("link", {name: "Revelar resposta", exact: true}).click();
    await inspector.waitForURL(url => url.pathname === "/pt-BR/reviews"
      && url.searchParams.get("reveal") === id);
    await inspector.getByText(ANSWER, {exact: true}).waitFor();
    inspector.off("request", recordDailyRuntime);
    assert.deepEqual(dailyRuntimeRequests, [],
      "a JavaScript-capable browser must not request hydration for visual prompt or reveal routes");

    await page.getByRole("heading", {name: QUESTION, exact: true}).waitFor();
    assert.equal(await page.getByText(ANSWER, {exact: true}).isVisible(), false);
    assert.equal(await page.locator(`img[src="${promptPath}"]`).count(), 1);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/visual-card-review-prompt.png`,
        fullPage: true,
      });
    }
    await page.getByRole("link", {name: "Revelar resposta", exact: true}).click();
    await page.waitForURL(url => url.pathname === "/pt-BR/reviews"
      && url.searchParams.get("reveal") === id);
    await page.getByText(ANSWER, {exact: true}).waitFor();
    assert.equal(await page.locator(`img[src="${answerPath}"]`).count(), 1);
    for (const rating of ["Errei", "Difícil", "Bom", "Fácil"]) {
      assert.equal(await page.getByRole("button", {name: rating, exact: true}).count(), 1);
    }
    const answerResponse = await owner.request.get(new URL(answerPath, base).href);
    privateResponse(answerResponse);
    assert.match(answerResponse.headers()["content-type"] ?? "", /^image\/png(?:;|$)/);
    assert.deepEqual([...Buffer.from(await answerResponse.body()).subarray(0, 8)],
      [137, 80, 78, 71, 13, 10, 26, 10]);

    const prompt = await imagePixels(inspector, queueUrl, promptPath);
    assertMaskPixels(prompt, original);
    const answer = await imagePixels(inspector, `${queueUrl}?reveal=${id}`, answerPath);
    assert.equal(answer.width, original.width);
    assert.equal(answer.height, original.height);
    assert.deepEqual(answer.pixels, original.pixels, "the revealed answer must retain every source pixel");

    await inspector.setViewportSize({width: 390, height: 844});
    privateResponse(await inspector.goto(`${queueUrl}?reveal=${id}`));
    const mobileLayout = await inspector.evaluate(path => {
      const image = document.querySelector(`img[src="${path}"]`);
      return {
        scrollWidth: document.documentElement.scrollWidth,
        viewportWidth: innerWidth,
        imageWidth: image?.getBoundingClientRect().width ?? 0,
      };
    }, answerPath);
    assert(mobileLayout.imageWidth > 0 && mobileLayout.imageWidth <= mobileLayout.viewportWidth);
    assert(mobileLayout.scrollWidth <= mobileLayout.viewportWidth,
      "the revealed visual card must not cause horizontal scrolling on a narrow viewport");

    const ratingForm = page.locator(`form[action="/pt-BR/reviews/${id}"]`);
    const record = {
      sequence: await ratingForm.locator('[name="sequence"]').inputValue(),
      csrf: await ratingForm.locator('[name="csrf"]').inputValue(),
      rating: "3",
    };
    assert.equal(record.sequence, "1");
    const ratingUrl = new URL(await ratingForm.getAttribute("action"), page.url()).href;
    const [recorded] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "POST"
        && response.url() === ratingUrl),
      ratingForm.getByRole("button", {name: "Bom", exact: true}).click(),
    ]);
    privateResponse(recorded, 303);
    await page.waitForLoadState("domcontentloaded");
    assert.equal(await page.getByRole("heading", {name: QUESTION, exact: true}).count(), 0);
    privateResponse(await owner.request.post(ratingUrl, {form: record, maxRedirects: 0}), 303);
    privateResponse(await owner.request.post(ratingUrl, {
      form: {...record, rating: "1"}, maxRedirects: 0,
    }), 409);

    const historyUrl = `${queueUrl}/history`;
    privateResponse(await page.goto(historyUrl));
    const row = page.getByRole("row").filter({hasText: QUESTION}).last();
    await row.getByRole("cell", {name: "Bom", exact: true}).waitFor();
    await row.getByRole("cell", {name: "Primeira revisão", exact: true}).waitFor();
    const otherHistory = await other.request.get(historyUrl);
    privateResponse(otherHistory);
    assert(!(await otherHistory.text()).includes(QUESTION));
    console.log("Private visual-card upload, masking, reveal, FSRS history and tenant isolation passed without JavaScript.");
  } finally {
    await Promise.all([page.close(), inspector.close()]);
    await Promise.all([context.close(), previewContext.close()]);
    await otherTenant.close();
  }
}

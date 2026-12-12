// Opt-in screenshots of the screens under visual review (TEST_SCREENS_DIR),
// at the design's 1440 px width (the light theme applies whatever the system
// preference). It leaves no state behind.
export async function captureScreens(author, dir) {
  const page = await author.context().newPage();
  try {
    await page.setViewportSize({width: 1440, height: 900});
    await page.emulateMedia({colorScheme: "dark"});
    const base = new URL(author.url()).origin;
    const shot = async (name, path) => {
      await page.goto(new URL(path, base).href);
      await page.screenshot({path: `${dir}/${name}.png`, fullPage: true});
    };
    await page.goto(new URL("/pt-BR/tracks", base).href);
    const form = page.getByRole("region", {name: "Criar uma trilha"});
    const choices = form.getByLabel("Certificação").locator("option");
    for (let index = 0; index < Math.min(await choices.count(), 2); index += 1) {
      await form.getByLabel("Certificação").selectOption(await choices.nth(index).getAttribute("value"));
      await form.getByLabel("Data da prova").fill(new Date(Date.now() + (23 + index * 40) * 86400000).toISOString().slice(0, 10));
      await form.getByLabel("Horas por semana").fill(String(8 + index * 4));
      await form.getByRole("button", {name: "Criar trilha de certificação"}).click();
      await page.locator(".track-card").nth(index).waitFor();
    }
    await page.screenshot({path: `${dir}/tracks.png`, fullPage: true});
    await shot("agents", "/pt-BR/agents");
    await shot("questions", "/pt-BR/questions");
    const notebook = await page.locator(".qb-notebooks a").first().getAttribute("href");
    if (notebook) await shot("notebook", notebook);
    await shot("essays", "/pt-BR/essays");
    const essay = await page.locator(".essay-card a").first().getAttribute("href");
    if (essay) await shot("essay", essay);
    await shot("dashboard", "/pt-BR/dashboard");
    const chip = await page.locator('nav[aria-label="Programa e currículo"] a').nth(1).getAttribute("href");
    const scope = chip && new URL(chip, "http://local").searchParams.get("scope");
    if (scope) await shot("statistics", `/pt-BR/dashboard?scope=${encodeURIComponent(scope)}&days=30`);
    await shot("exams", "/pt-BR/exams");
    await shot("reviews", "/pt-BR/reviews");
    await shot("notebook-documents", "/pt-BR/notebook");
    await shot("highlights", "/pt-BR/highlights");
    await page.goto(new URL("/pt-BR/tracks", base).href);
    while (await page.locator(".track-card").count()) {
      await page.locator(".track-card").first().getByRole("button", {name: "Arquivar"}).click();
      await page.waitForLoadState();
    }
  } finally {
    await page.close();
  }
}

// One screenshot of a page that a drill is about to clean up.
export async function captureScreen(author, name, url) {
  const dir = process.env.TEST_SCREENS_DIR;
  if (!dir) return;
  const page = await author.context().newPage();
  try {
    await page.setViewportSize({width: 1440, height: 900});
    await page.emulateMedia({colorScheme: "dark"});
    await page.goto(url);
    await page.screenshot({path: `${dir}/${name}.png`, fullPage: true});
  } finally {
    await page.close();
  }
}

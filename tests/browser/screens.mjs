import {leaveCourse, takeCourse} from "./courses.mjs";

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
    await page.goto(new URL("/pt-BR/courses", base).href);
    const course = await takeCourse(page, {days: 23, hours: 8});
    await page.screenshot({path: `${dir}/course.png`, fullPage: true});
    await shot("courses", "/pt-BR/courses");
    await shot("tracks", "/pt-BR/tracks");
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
    await leaveCourse(page, course);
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

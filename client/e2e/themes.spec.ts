import { expect, test, type Page } from "@playwright/test";

// The scroll and layout cases depend on a phone viewport.
const PHONE_HEIGHT = 812;
test.use({ viewport: { width: 375, height: PHONE_HEIGHT } });

const THEMES = [
  { value: "mykonos", label: "Mykonos" },
  { value: "terminal-mocha", label: "Terminal Mocha" },
  { value: "terminal-latte", label: "Terminal Latte" },
];

async function backend(page: Page, state: "asleep" | "reachable") {
  await page.request.post(`/__dev/backend/${state}`);
}

async function send(page: Page, text: string) {
  await page.getByPlaceholder("Say the thing").fill(text);
  await page.getByRole("button", { name: "Send" }).click();
}

/** Mykonos keeps its chrome in the header; Terminal in the status line along the bottom. */
function chrome(page: Page) {
  return page.getByRole("banner").or(page.getByRole("contentinfo"));
}

async function pickTheme(page: Page, label: string) {
  await chrome(page).getByRole("button", { name: /^Theme/ }).click();
  await page.getByRole("group", { name: "Theme" }).getByRole("button", { name: label, exact: true }).click();
}

/** The dev build's no-UI hook (App.tsx) that seeds a session long enough to scroll. */
async function seedLongSession(page: Page) {
  // The seed goes in after the Session is open, whose messages would replace it.
  await expect(page.getByText(/^Reachable \d\d:\d\d$/)).toBeVisible();
  await page.waitForFunction(() => "__seedLongSession" in window);
  await page.evaluate(() => (window as Window & { __seedLongSession?: () => void }).__seedLongSession?.());
}

async function composerBox(page: Page) {
  const box = await page.getByRole("form", { name: "Composer" }).boundingBox();
  if (!box) throw new Error("Composer is not visible");
  return box;
}

/** The dock: the composer, and in Mykonos the notices under it. */
async function dockBottom(page: Page) {
  return page
    .getByRole("form", { name: "Composer" })
    .evaluate((form) => form.parentElement!.parentElement!.getBoundingClientRect().bottom);
}

async function composerBottom(page: Page) {
  const box = await composerBox(page);
  return box.y + box.height;
}

function theme(page: Page) {
  return page.locator("html").getAttribute("data-theme");
}

test.afterEach(async ({ page }) => {
  await backend(page, "reachable");
});

test("opens in Mykonos on the first open", async ({ page }) => {
  await page.goto("/");
  expect(await theme(page)).toBe("mykonos");
});

test("keeps a chosen theme after a reload", async ({ page }) => {
  await page.goto("/");
  for (const { value, label } of THEMES.slice(1)) {
    await pickTheme(page, label);
    expect(await theme(page)).toBe(value);
    await page.reload();
    expect(await theme(page)).toBe(value);
    await chrome(page).getByRole("button", { name: /^Theme/ }).click();
    await expect(
      page.getByRole("group", { name: "Theme" }).getByRole("button", { name: label, exact: true }),
    ).toHaveAttribute("aria-pressed", "true");
    await page.keyboard.press("Escape");
  }
});

test("opens in Mykonos when the stored theme is unknown", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("theme", "whitewash"));
  await page.goto("/");
  expect(await theme(page)).toBe("mykonos");
});

for (const { value, label } of THEMES) {
  test(`${label}: a capture is Pending while the backend sleeps and Stored after it wakes`, async ({ page }) => {
    await page.addInitScript((stored) => localStorage.setItem("theme", stored), value);
    await page.goto("/");
    await backend(page, "asleep");
    await send(page, "while asleep");

    await expect(chrome(page).getByText(/unreachable/i)).toBeVisible();
    await expect(page.getByRole("main").getByText("Pending", { exact: true })).toBeVisible();

    await backend(page, "reachable");
    await send(page, "after waking");
    await expect(page.getByText(/^Stored\W+\d\d:\d\d$/)).toHaveCount(2, { timeout: 10_000 });
  });
}

test("the document never scrolls and the composer sits on the bottom edge", async ({ page }) => {
  await page.goto("/");
  await seedLongSession(page);

  await page.evaluate(() => window.scrollTo(0, 1000));
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
  // The composer moves down from mid-height with a transition.
  await expect.poll(() => dockBottom(page)).toBe(PHONE_HEIGHT);
});

for (const { value, label } of THEMES.slice(0, 1)) {
  test(`${label}: the composer starts at mid-height and moves to the bottom edge after the first utterance`, async ({ page }) => {
    await page.addInitScript((stored) => localStorage.setItem("theme", stored), value);
    await page.goto("/");

    const cold = await composerBox(page);
    const middle = cold.y + cold.height / 2;
    expect(middle).toBeGreaterThan(PHONE_HEIGHT * 0.45);
    expect(middle).toBeLessThan(PHONE_HEIGHT * 0.6);

    await send(page, "first utterance");
    await expect.poll(() => dockBottom(page)).toBe(PHONE_HEIGHT);
    await expect(page.getByPlaceholder("Say the thing")).toBeFocused();
  });
}

for (const { value, label } of THEMES.slice(1)) {
  test(`${label}: the composer sits above the status line from the cold open on`, async ({ page }) => {
    await page.addInitScript((stored) => localStorage.setItem("theme", stored), value);
    await page.goto("/");
    const status = await page.getByRole("contentinfo").boundingBox();
    if (!status) throw new Error("Status line is not visible");
    expect(status.y + status.height).toBe(PHONE_HEIGHT);
    expect(await composerBottom(page)).toBeCloseTo(status.y, 0);
  });
}

test("on a short viewport the cold-open scene keeps its height and the composer stays on screen", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  const scene = await page.getByRole("img", { name: /sitting on a wall/ }).boundingBox();
  const main = await page.getByRole("main").boundingBox();
  if (!scene || !main) throw new Error("Scene or transcript is not visible");
  // The spacer takes almost all of the shrink; the transcript's share is under a pixel.
  expect(scene.y).toBeGreaterThanOrEqual(main.y - 1);

  // A phone with its keyboard open leaves about this much height.
  await page.setViewportSize({ width: 375, height: 420 });
  // App.tsx writes --vvh on the visualViewport resize event, after the resize itself.
  await expect.poll(() => composerBottom(page)).toBeLessThanOrEqual(420);
  expect((await composerBox(page)).y).toBeGreaterThanOrEqual(0);
});

test("the transcript opens at the newest item", async ({ page }) => {
  await page.goto("/");
  await seedLongSession(page);

  await expect(page.getByText("Dev seed message 17,")).toBeInViewport();
  await expect(page.getByText("Dev seed message 1,")).not.toBeInViewport();
});

test("the Sessions view marks the current session by its title and says closed ones are in the Notebook", async ({ page }) => {
  await page.goto("/");
  await send(page, "first capture");
  await page.getByRole("banner").getByRole("button", { name: "Sessions" }).click();

  const sessions = page.getByRole("navigation", { name: "Sessions" }).last();
  await expect(sessions.locator("[aria-current=true]")).toHaveText("first capture");
  await expect(sessions.getByText("Closed sessions are in the Notebook.", { exact: false })).toBeVisible();
});

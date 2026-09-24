import { expect, test, type Page } from "@playwright/test";

// The scroll and layout cases depend on a phone viewport.
test.use({ viewport: { width: 375, height: 812 } });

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

async function pickTheme(page: Page, label: string) {
  await page.getByRole("banner").getByRole("button", { name: /^Theme/ }).click();
  await page.getByRole("group", { name: "Theme" }).getByRole("button", { name: label, exact: true }).click();
}

/** The dev build's no-UI hook (App.tsx) that seeds a session long enough to scroll. */
async function seedLongSession(page: Page) {
  // The seed goes in after the Session is open, whose messages would replace it.
  await expect(page.getByText(/^Reachable \d\d:\d\d$/)).toBeVisible();
  await page.waitForFunction(() => "__seedLongSession" in window);
  await page.evaluate(() => (window as Window & { __seedLongSession?: () => void }).__seedLongSession?.());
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
    await page.getByRole("banner").getByRole("button", { name: /^Theme/ }).click();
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

    await expect(page.getByRole("banner").getByText(/unreachable/i)).toBeVisible();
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
  const composer = await page.getByRole("form", { name: "Composer" }).boundingBox();
  expect(composer && composer.y + composer.height).toBe(812);
});

test("the transcript opens at the newest item", async ({ page }) => {
  await page.goto("/");
  await seedLongSession(page);

  await expect(page.getByText("Dev seed message 17,")).toBeInViewport();
  await expect(page.getByText("Dev seed message 1,")).not.toBeInViewport();
});

test("the Sessions view shows the current session and says earlier ones are not listed", async ({ page }) => {
  await page.goto("/");
  await send(page, "first capture");
  await page.getByRole("banner").getByRole("button", { name: "Sessions" }).click();

  const sessions = page.getByRole("navigation", { name: "Sessions" }).last();
  await expect(sessions.getByText(/^Session \d\d:\d\d$/)).toBeVisible();
  await expect(sessions.getByText("Earlier sessions are in the Notebook.", { exact: false })).toBeVisible();
});

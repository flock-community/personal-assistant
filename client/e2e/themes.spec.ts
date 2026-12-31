import { expect, test, type Page } from "@playwright/test";

// The scroll and layout cases depend on a phone viewport.
const PHONE_HEIGHT = 812;
test.use({ viewport: { width: 375, height: PHONE_HEIGHT } });

const THEMES = [
  { value: "jarvis", label: "Jarvis" },
  { value: "gilded", label: "Gilded" },
  { value: "catppuccin-mocha", label: "Catppuccin Mocha" },
  { value: "charcoal", label: "Charcoal" },
];

async function backend(page: Page, state: "asleep" | "reachable") {
  await page.request.post(`/__dev/backend/${state}`);
}

async function send(page: Page, text: string) {
  await page.getByPlaceholder(/^Message/).fill(text);
  await page.getByRole("button", { name: "Send" }).click();
}

const mod = process.platform === "darwin" ? "Meta" : "Control";

/** The theme's row in the ⌘K palette: a phone has no theme button in the header. */
async function themeOption(page: Page, label: string) {
  // Mounted, so the key listener is there.
  await expect(page.getByRole("form", { name: "Composer" })).toBeVisible();
  await page.keyboard.press(`${mod}+KeyK`);
  return page.getByRole("dialog", { name: "Command palette" }).getByRole("option", { name: new RegExp(`^Theme: ${label}`) });
}

async function pickTheme(page: Page, label: string) {
  await (await themeOption(page, label)).click();
}

/** The dev build's no-UI hook (App.tsx) that seeds a session long enough to scroll. */
async function seedLongSession(page: Page) {
  // The seed goes in after the Session is open, whose messages would replace it.
  await expect(page.getByRole("banner").getByRole("img", { name: "Connected" })).toBeVisible();
  await page.waitForFunction(() => "__seedLongSession" in window);
  await page.evaluate(() => (window as Window & { __seedLongSession?: () => void }).__seedLongSession?.());
}

async function composerBox(page: Page) {
  const box = await page.getByRole("form", { name: "Composer" }).boundingBox();
  if (!box) throw new Error("Composer is not visible");
  return box;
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

test("opens in Jarvis on the first open", async ({ page }) => {
  await page.goto("/");
  expect(await theme(page)).toBe("jarvis");
  // The themes are in the palette on a phone, where the header leaves the room to the title.
  await expect(page.getByRole("banner").getByRole("button", { name: /^Theme/ })).toBeHidden();
});

test("keeps a chosen theme after a reload", async ({ page }) => {
  await page.goto("/");
  for (const { value, label } of THEMES.slice(1)) {
    await pickTheme(page, label);
    expect(await theme(page)).toBe(value);
    await page.reload();
    expect(await theme(page)).toBe(value);
    // The browser's bar has the page colour of the chosen theme from the first paint.
    const page_ = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    const bar = await page.locator('meta[name="theme-color"]').getAttribute("content");
    expect(page_).toBe(`rgb(${[1, 3, 5].map((i) => parseInt(bar!.slice(i, i + 2), 16)).join(", ")})`);
    const option = await themeOption(page, label);
    await expect(option).toContainText("Current");
    await expect(option).toHaveAttribute("aria-disabled", "true");
    await page.keyboard.press("Escape");
  }
});

for (const stored of ["whitewash", "mykonos", "terminal-mocha"]) {
  test(`opens in Jarvis when the stored theme is unknown: ${stored}`, async ({ page }) => {
    await page.addInitScript((value) => localStorage.setItem("theme", value), stored);
    await page.goto("/");
    expect(await theme(page)).toBe("jarvis");
  });
}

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
    await expect(page.getByText(/^Sent\W+\d\d:\d\d$/)).toHaveCount(2, { timeout: 10_000 });
  });
}

test("the document never scrolls and the composer sits on the bottom edge", async ({ page }) => {
  await page.goto("/");
  await seedLongSession(page);

  await page.evaluate(() => window.scrollTo(0, 1000));
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
  // The composer moves down from mid-height with a transition.
  await expect.poll(() => composerBottom(page)).toBe(PHONE_HEIGHT);
});

for (const { value, label } of THEMES) {
  test(`${label}: the composer starts at mid-height and moves to the bottom edge after the first utterance`, async ({ page }) => {
    await page.addInitScript((stored) => localStorage.setItem("theme", stored), value);
    await page.goto("/");

    const cold = await composerBox(page);
    const middle = cold.y + cold.height / 2;
    expect(middle).toBeGreaterThan(PHONE_HEIGHT * 0.45);
    expect(middle).toBeLessThan(PHONE_HEIGHT * 0.6);

    await send(page, "first utterance");
    await expect.poll(() => composerBottom(page)).toBe(PHONE_HEIGHT);
    await expect(page.getByPlaceholder(/^Message/)).toBeFocused();
  });
}

test("on a short viewport the cold-open core keeps its height and the composer stays on screen", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  const scene = await page.getByRole("img", { name: /Milo's core/ }).boundingBox();
  const main = await page.getByRole("main").boundingBox();
  if (!scene || !main) throw new Error("Core or transcript is not visible");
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

test("the Sessions view marks the current session by its title and says closed ones are in the Audit", async ({ page }) => {
  await page.goto("/");
  await send(page, "first capture");
  await page.getByRole("banner").getByRole("button", { name: "Sessions" }).click();

  const sessions = page.getByRole("navigation", { name: "Sessions" }).last();
  await expect(sessions.locator("[aria-current=true]")).toContainText("first capture");
  await expect(sessions.getByText("Deleted sessions stay in the Audit.", { exact: false })).toBeVisible();
});

test("nothing scrolls sideways on a phone, in the cold open or a conversation", async ({ page }) => {
  await page.goto("/");
  const overflow = () => page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  expect(await overflow()).toBeLessThanOrEqual(0);
  await seedLongSession(page);
  expect(await overflow()).toBeLessThanOrEqual(0);
  const main = page.getByRole("main");
  expect(await main.evaluate((element) => element.scrollWidth - element.clientWidth)).toBeLessThanOrEqual(0);
});

test("the Telemetry drawer opens from the header on a phone and closes on Escape", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("complementary", { name: "Telemetry" })).toHaveCount(0);
  await page.getByRole("banner").getByRole("button", { name: "Telemetry" }).click();

  const rail = page.getByRole("complementary", { name: "Telemetry" });
  await expect(rail).toBeVisible();
  await expect(rail.getByRole("region", { name: "Systems" })).toContainText("Connected");
  await page.keyboard.press("Escape");
  await expect(rail).toHaveCount(0);
});

test("the core turns red when the backend stops answering", async ({ page }) => {
  await page.goto("/");
  await send(page, "first");
  await backend(page, "asleep");
  await send(page, "second");

  await expect(page.getByRole("banner").locator("[data-reactor]")).toHaveAttribute("data-state", "offline");
});

test("on a phone a view row closes the Sessions drawer, and the header leads back to the Session", async ({ page }) => {
  await page.goto("/");
  const toggle = page.getByRole("banner").getByRole("button", { name: "Sessions" });
  const drawer = page.getByRole("navigation", { name: "Sessions" }).last();
  for (const view of ["Notebook", "Audit", "Privacy"]) {
    await toggle.click();
    if (view !== "Notebook" && (await drawer.getByRole("button", { name: "Records" }).getAttribute("aria-expanded")) === "false")
      await drawer.getByRole("button", { name: "Records" }).click();
    await drawer.getByRole("button", { name: view, exact: true }).click();
    await expect(page.getByRole("banner").getByRole("heading", { level: 1 })).toHaveText(view);
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
  }

  await page.getByRole("banner").getByRole("button", { name: /^Back to / }).click();
  await expect(page.getByRole("banner").getByRole("heading", { level: 1 })).toHaveText("New session");
  await expect(page.locator(".app")).not.toHaveAttribute("data-view-open");
});

test("the theme list closes on Escape and on a press outside, also when its button never took focus (WebKit)", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  const button = page.getByRole("banner").getByRole("button", { name: /^Theme/ });
  const list = page.getByRole("group", { name: "Theme" });
  // WebKit does not focus a button on click: a click event alone, focus left where it was.
  const openWithoutFocus = () => button.evaluate((element) => element.dispatchEvent(new MouseEvent("click", { bubbles: true })));
  await openWithoutFocus();
  await expect(list).toBeVisible();
  expect(await button.evaluate((element) => element === document.activeElement)).toBe(false);
  await page.keyboard.press("Escape");
  await expect(list).toHaveCount(0);
  await openWithoutFocus();
  await expect(list).toBeVisible();
  await page.mouse.click(700, 500);
  await expect(list).toHaveCount(0);
});

test("a closed theme button leaves Escape to the view, and a press inside the open list keeps it open", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/#/mail/m1");
  // The view takes the focus once its effects ran, which also start Mail's keys.
  await expect(page.getByRole("region", { name: "Mail" })).toBeFocused();
  const button = page.getByRole("banner").getByRole("button", { name: /^Theme/ });
  await button.focus();
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL(/#\/mail$/);
  await button.click();
  const list = page.getByRole("group", { name: "Theme" });
  const box = (await list.boundingBox())!;
  await page.mouse.click(box.x + 3, box.y + 3);
  await expect(list).toBeVisible();
});

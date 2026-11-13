import { expect, test, type Page } from "@playwright/test";

async function backend(page: Page, state: "asleep" | "reachable") {
  await page.request.post(`/__dev/backend/${state}`);
}

async function send(page: Page, text: string) {
  await page.getByPlaceholder("Say the thing").fill(text);
  await page.getByRole("button", { name: "Send" }).click();
}

/** The Audit is in the Sessions view's Records group, which starts collapsed; the Notebook is not. */
async function showRecords(page: Page, name: string) {
  if (name === "Audit") await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
}

async function hideAndShow(page: Page) {
  for (const state of ["hidden", "visible"]) {
    await page.evaluate((value) => {
      Object.defineProperty(document, "visibilityState", { value, configurable: true });
      document.dispatchEvent(new Event("visibilitychange"));
    }, state);
  }
}

async function replyDelay(page: Page, ms: number) {
  await page.request.post(`/__dev/backend/reply-delay/${ms}`);
}

test.afterEach(async ({ page }) => {
  await backend(page, "reachable");
  await replyDelay(page, 1500);
});

test("a capture is stored and answered once", async ({ page }) => {
  await page.goto("/");
  await send(page, "walk the dog");

  await expect(page.getByText("walk the dog")).toBeVisible();
  await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 20_000 });
  await expect(page.getByRole("banner").getByText(/^Reachable \d\d:\d\d$/)).toBeVisible();
});

test("claims no reachability before a request has succeeded", async ({ page }) => {
  // Asleep before the page opens, or opening the Session on cold open would already be the evidence.
  await backend(page, "asleep");
  await page.goto("/");
  // A fixed wait for the buffer to open and the listener to attach; the page exposes no ready signal.
  await page.waitForTimeout(1000);
  await hideAndShow(page);
  await page.waitForTimeout(500);

  await expect(page.getByRole("banner").getByText(/Reachable/)).toHaveCount(0);
});

test("shows the backend as unreachable and keeps the capture pending while it sleeps", async ({ page }) => {
  await page.goto("/");
  await backend(page, "asleep");
  await send(page, "while asleep");

  await expect(page.getByRole("banner").getByText("Unreachable")).toBeVisible();
  await expect(page.getByRole("main").getByText("Pending", { exact: true })).toBeVisible();
});

test("after a reload, shows a leftover capture as pending and sends it", async ({ page }) => {
  await page.goto("/");
  await backend(page, "asleep");
  // Unreachable can come from another request, before the capture is sent. Its own failed send proves it is left behind.
  const sendFailed = page.waitForEvent("requestfailed", (request) => request.url().endsWith("/messages"));
  await send(page, "left behind");
  await sendFailed;
  await expect(page.getByRole("banner").getByText("Unreachable")).toBeVisible();
  await expect(page.getByRole("main").getByText("Pending", { exact: true })).toBeVisible();

  await backend(page, "reachable");
  await page.reload();

  await expect(page.getByRole("main").getByText("left behind")).toBeVisible();
  await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 20_000 });
});

test("keeps the text in the field when the buffer is full", async ({ page }) => {
  await page.goto("/");
  await backend(page, "asleep");
  await page.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        const open = indexedDB.open("capture-buffer", 1);
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
          const tx = open.result.transaction("pending", "readwrite");
          for (let i = 0; i < 1000; i++) {
            tx.objectStore("pending").put({
              messageId: crypto.randomUUID(),
              authoredAt: "2026-09-23T08:00:00Z",
              text: `seed ${i}`,
              clientGroupRef: "seed",
            });
          }
          tx.oncomplete = () => resolve();
          tx.onerror = () => reject(tx.error);
        };
      }),
  );

  await send(page, "one too many");

  await expect(page.getByText("Buffer full")).toBeVisible();
  await expect(page.getByPlaceholder("Say the thing")).toHaveValue("one too many");
});

test("shows the assistant is replying until the reply renders", async ({ page }) => {
  await page.goto("/");
  await send(page, "are you there");

  const indicator = page.getByRole("status").filter({ hasText: "Assistant is replying" });
  await expect(indicator).toBeVisible();
  await expect(page.locator("[data-reply-indicator]")).toBeVisible();
  await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 20_000 });
  await expect(indicator).toHaveCount(0);
  await expect(page.locator("[data-reply-indicator]")).toHaveCount(0);
});

test("the core spins up while the reply is owed and settles once it renders", async ({ page }) => {
  await page.goto("/");
  await replyDelay(page, 4000);
  await send(page, "take your time");

  const core = page.getByRole("banner").locator("[data-reactor]");
  await expect(core).toHaveAttribute("data-state", "thinking");
  await expect(page.getByRole("complementary", { name: "Telemetry" }).getByText("Processing")).toBeVisible();
  await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 15_000 });
  await expect(core).toHaveAttribute("data-state", "attending");
});

test("the reply is not held back: it shows as soon as it is stored", async ({ page }) => {
  await page.goto("/");
  await replyDelay(page, 0);
  await send(page, "quick one");

  await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 5000 });
});

for (const name of ["Notebook", "Audit"] as const) {
  test(`the ${name} has no composer, and a draft is still there after it closes`, async ({ page }) => {
    await page.goto("/");
    const composer = page.getByPlaceholder("Say the thing");
    await composer.fill("a draft");
    await showRecords(page, name);
    const toggle = page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name, exact: true });
    await toggle.click();
    await expect(page.getByRole("article", { name })).toBeVisible();
    await expect(composer).toBeHidden();
    await expect(page.getByRole("button", { name: "Send" })).toBeHidden();

    await toggle.click();
    await expect(composer).toBeVisible();
    await expect(composer).toHaveValue("a draft");
  });

  test(`the current session in the Sessions view leaves the ${name}, and the next message goes to it`, async ({ page }) => {
    await page.goto("/");
    await send(page, "in this session");
    await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 15_000 });
    const sessions = page.getByRole("navigation", { name: "Sessions" });
    await showRecords(page, name);
    await sessions.getByRole("button", { name, exact: true }).click();
    await expect(page.getByRole("article", { name })).toBeVisible();

    await sessions.locator("[aria-current=true]").getByRole("button").first().click();
    await expect(page.getByRole("article", { name })).toHaveCount(0);
    await expect(page.getByRole("main").getByText("in this session")).toBeVisible();

    const posted = page.waitForRequest((request) => request.method() === "POST" && request.url().endsWith("/messages"));
    await send(page, "still this session");
    const body = (await posted).postDataJSON();
    expect(body.sessionId).toBeDefined();
    await expect(page.getByRole("main").getByText("in this session")).toBeVisible();
  });

  test(`after Close session, the New session entry leaves the ${name}, and the next message starts a new session`, async ({ page }) => {
    await page.goto("/");
    await send(page, "in the closed session");
    await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 15_000 });
    const sessions = page.getByRole("navigation", { name: "Sessions" });
    await sessions.getByRole("button", { name: "Close session" }).click();
    await expect(sessions.locator("[aria-current=true]")).toContainText("New session");
    await showRecords(page, name);
    await sessions.getByRole("button", { name, exact: true }).click();
    await expect(page.getByRole("article", { name })).toBeVisible();

    await sessions.locator("[aria-current=true]").getByRole("button", { name: "New session" }).click();
    await expect(page.getByRole("article", { name })).toHaveCount(0);

    const posted = page.waitForRequest((request) => request.method() === "POST" && request.url().endsWith("/messages"));
    await send(page, "a fresh start");
    const body = (await posted).postDataJSON();
    expect(body.sessionId).toBeUndefined();
    expect(body.clientGroupRef).toBeDefined();
    await expect(page.getByRole("main").getByText("a fresh start")).toBeVisible();
    await expect(page.getByRole("main").getByText("in the closed session")).toHaveCount(0);
  });

  test(`a reply still owed when the ${name} opened shows its indicator again once it closes`, async ({ page }) => {
    await page.goto("/");
    await replyDelay(page, 6000);
    const stored = page.waitForResponse((response) => response.request().method() === "POST" && response.url().endsWith("/messages"));
    await send(page, "before reading");
    await stored;
    await showRecords(page, name);
    const toggle = page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name, exact: true });
    await toggle.click();
    await expect(page.getByRole("article", { name })).toBeVisible();
    await expect(page.locator("[data-reply-indicator]")).toHaveCount(0);

    await toggle.click();
    await expect(page.locator("[data-reply-indicator]")).toBeVisible();
    await expect(page.getByRole("banner").locator("[data-reactor]")).toHaveAttribute("data-state", "thinking");
  });
}

test("under reduced motion the core stands still and the reply is not held", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await send(page, "keep still");

  await expect(page.locator("[data-reply-indicator]")).toBeVisible();
  const core = page.getByRole("banner").locator("[data-reactor]");
  expect(await core.evaluate((svg) => svg.getAnimations({ subtree: true }).length)).toBe(0);
  await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 20_000 });
  await expect(page.locator("[data-reply-indicator]")).toHaveCount(0);
});

test("the reply shows the facts it recalled behind an info dot", async ({ page }) => {
  await page.route(/\/sessions\/[^/]+$/, async (route) => {
    const session = await (await route.fetch()).json();
    for (const message of session.messages) {
      if (message.role === "ASSISTANT") message.recalled = [{ validFrom: "2026-09-18T09:00:00Z", statement: "The user works at Akme." }];
    }
    await route.fulfill({ json: session });
  });
  await page.goto("/");
  await send(page, "e-bike?");
  await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 20_000 });

  // The Telemetry rail lists the same Facts as its recall feed; this is about the reply's own dot.
  const main = page.getByRole("main");
  const dot = main.getByRole("button", { name: "Used 1 earlier fact" });
  await expect(main.getByText("The user works at Akme.")).toBeHidden();
  await dot.click();
  await expect(dot).toHaveAttribute("aria-expanded", "true");
  await expect(main.getByRole("list", { name: "Earlier facts used" }).getByText("2026-09-18 · The user works at Akme.")).toBeVisible();
  await dot.click();
  await expect(main.getByText("The user works at Akme.")).toBeHidden();
});

test("the Telemetry rail shows the Facts the last reply recalled", async ({ page }) => {
  await page.route(/\/sessions\/[^/]+$/, async (route) => {
    const session = await (await route.fetch()).json();
    for (const message of session.messages) {
      if (message.role === "ASSISTANT") message.recalled = [{ validFrom: "2026-09-18T09:00:00Z", statement: "The user works at Akme." }];
    }
    await route.fulfill({ json: session });
  });
  await page.goto("/");
  await send(page, "e-bike?");
  await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 20_000 });

  const feed = page.getByRole("complementary", { name: "Telemetry" }).getByRole("list", { name: "Facts recalled for the last reply" });
  await expect(feed).toContainText("The user works at Akme.");
});

test("sending from far up the transcript scrolls down to the new message and the reply indicator", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 700 });
  await page.goto("/");
  // The seed goes in after the Session is open, whose messages would replace it.
  await expect(page.getByRole("banner").getByText(/^Reachable \d\d:\d\d$/)).toBeVisible();
  await page.waitForFunction(() => "__seedLongSession" in window);
  await page.evaluate(() => (window as Window & { __seedLongSession?: () => void }).__seedLongSession?.());
  await page.getByRole("main").evaluate((main) => main.scrollTo(0, 0));
  await expect(page.getByText("Dev seed message 1,")).toBeInViewport();

  await replyDelay(page, 6000);
  await send(page, "back down here");

  await expect(page.getByText("back down here")).toBeInViewport();
  await expect(page.locator("[data-reply-indicator]")).toBeInViewport();
});

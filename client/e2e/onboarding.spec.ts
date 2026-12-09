import { expect, test } from "@playwright/test";

/** Start onboarding is a palette command (and a starter on the cold open), not a link in the Sessions rail. */
async function startOnboarding(page: import("@playwright/test").Page) {
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Search" }).click();
  await page.getByRole("dialog", { name: "Command palette" }).getByRole("option", { name: "Start onboarding" }).click();
}

test("a cold open is an ordinary empty session", async ({ page }) => {
  await page.goto("/");

  await expect(page.getByRole("banner").getByRole("img", { name: "Connected" })).toBeVisible();
  await expect(page.getByText("Ask, or tell it something to remember.")).toBeVisible();
  await expect(page.getByText("Hi, I'm Milo.")).toHaveCount(0);
});

/** The Sessions list the app reads at start, in place of the fake backend's, which keeps the Sessions of earlier specs. */
async function sessionsOpened(page: import("@playwright/test").Page, openedAt: string[]) {
  await page.route("**/sessions", (route) =>
    route.request().method() === "GET"
      ? route.fulfill({ json: openedAt.map((at, i) => ({ sessionId: `old-${i}`, openedAt: at, lastActivityAt: at, title: "Earlier" })) })
      : route.continue(),
  );
}

test("a starter on the cold open puts its words in the composer, and Start onboarding there opens Onboarding", async ({ page }) => {
  await sessionsOpened(page, []);
  await page.goto("/");
  const starters = page.getByRole("group", { name: "Starters" });
  await starters.getByRole("button", { name: "Plan my week" }).click();
  await expect(page.getByPlaceholder(/^Message/)).toHaveValue("Plan my week");
  await expect(page.getByPlaceholder(/^Message/)).toBeFocused();

  await starters.getByRole("button", { name: "Start onboarding" }).click();
  await expect(page.getByText("Hi, I'm Milo.")).toBeVisible();
});

test("a user with Sessions from before today finds Start onboarding in the palette, not on the cold open", async ({ page }) => {
  await sessionsOpened(page, ["2020-01-06T09:00:00Z"]);
  await page.goto("/");
  const starters = page.getByRole("group", { name: "Starters" });
  await expect(starters.getByRole("button", { name: "Plan my week" })).toBeVisible();
  await expect(starters.getByRole("button", { name: "Start onboarding" })).toHaveCount(0);

  await startOnboarding(page);
  await expect(page.getByText("Hi, I'm Milo.")).toBeVisible();
});

test("Start onboarding opens a session in which the assistant speaks first", async ({ page }) => {
  await page.goto("/");
  await startOnboarding(page);

  await expect(page.getByText("Hi, I'm Milo.")).toBeVisible();
});

test("a reply in the Onboarding session answers the user, and the opening message stays", async ({ page }) => {
  await page.goto("/");
  await startOnboarding(page);
  await expect(page.getByText("Hi, I'm Milo.")).toBeVisible();
  await page.getByPlaceholder(/^Message/).fill("I'm Julius");
  await page.getByRole("button", { name: "Send" }).click();

  await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 20_000 });
  await expect(page.getByText("Hi, I'm Milo.")).toHaveCount(1);
});

test("the opening message shows its four limitations as a list", async ({ page }) => {
  await page.goto("/");
  await startOnboarding(page);

  const limitations = page.getByRole("list").filter({ hasText: "I can't delete what you tell me myself." });
  await expect(limitations.getByRole("listitem")).toHaveCount(4);
});

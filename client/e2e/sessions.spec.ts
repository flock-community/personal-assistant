import { expect, test, type Page } from "@playwright/test";

async function send(page: Page, text: string) {
  await page.getByPlaceholder("Say the thing").fill(text);
  await page.getByRole("button", { name: "Send" }).click();
}

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/0");
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/1500");
});

test("lists the open Sessions by title and returns to an earlier one", async ({ page }) => {
  // Reduced motion: the reply renders without the cat's trip.
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });

  await send(page, "Help me choose a bike");
  await expect(page.getByText("Stored.")).toHaveCount(1);
  await sessions.getByRole("button", { name: "New session", exact: true }).click();
  await expect(page.getByRole("main").getByText("Help me choose a bike")).toHaveCount(0);
  await send(page, "Plan the garden");
  await expect(page.getByText("Stored.")).toHaveCount(1);

  await expect(sessions.locator("[aria-current=true]")).toHaveText("Plan the garden");
  await sessions.getByRole("button", { name: "Help me choose a bike" }).click();

  await expect(page.getByRole("main").getByText("Help me choose a bike")).toBeVisible();
  await expect(page.getByRole("main").getByText("Plan the garden")).toHaveCount(0);
  await expect(sessions.locator("[aria-current=true]")).toHaveText("Help me choose a bike");
  await expect(page.getByRole("banner").getByText("Help me choose a bike")).toBeVisible();

  // The next capture goes to the Session on screen.
  await send(page, "Something light");
  await expect(page.getByText("Stored.")).toHaveCount(2);
  await expect(sessions.locator("[aria-current=true]")).toHaveText("Help me choose a bike");
  await expect(sessions.getByRole("button", { name: "Plan the garden" })).toBeVisible();
});

test("a closed Session leaves the list", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });

  await send(page, "Sort out the attic");
  await expect(page.getByText("Stored.")).toHaveCount(1);
  await expect(sessions.getByText("Sort out the attic")).toBeVisible();
  await sessions.getByRole("button", { name: "Close session", exact: true }).click();

  await expect(sessions.getByText("Sort out the attic")).toHaveCount(0);
  await expect(sessions.locator("[aria-current=true]")).toHaveText("New session");
});

test("a pending capture keeps the user in its Session", async ({ page }) => {
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  await page.request.post("/__dev/backend/asleep");
  try {
    await send(page, "still pending");
    await expect(page.getByRole("main").getByText("Pending", { exact: true })).toBeVisible();

    // The first is the current Session's entry, not yet named; the last starts a new one.
    await expect(sessions.getByRole("button", { name: "New session", exact: true }).last()).toBeDisabled();
  } finally {
    await page.request.post("/__dev/backend/reachable");
  }
});

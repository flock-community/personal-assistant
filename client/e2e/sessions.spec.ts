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
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });

  await send(page, "Help me choose a bike");
  await expect(page.getByText("Stored.")).toHaveCount(1);
  await sessions.getByRole("button", { name: "New session", exact: true }).click();
  await expect(page.getByRole("main").getByText("Help me choose a bike")).toHaveCount(0);
  await send(page, "Plan the garden");
  await expect(page.getByText("Stored.")).toHaveCount(1);

  await expect(sessions.locator("[aria-current=true]")).toContainText("Plan the garden");
  await sessions.getByRole("button", { name: "Help me choose a bike" }).click();

  await expect(page.getByRole("main").getByText("Help me choose a bike")).toBeVisible();
  await expect(page.getByRole("main").getByText("Plan the garden")).toHaveCount(0);
  await expect(sessions.locator("[aria-current=true]")).toContainText("Help me choose a bike");
  await expect(page.getByRole("banner").getByText("Help me choose a bike")).toBeVisible();

  // The next capture goes to the Session on screen.
  await send(page, "Something light");
  await expect(page.getByText("Stored.")).toHaveCount(2);
  await expect(sessions.locator("[aria-current=true]")).toContainText("Help me choose a bike");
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
  await expect(sessions.locator("[aria-current=true]")).toContainText("New session");
});

test("a pending capture keeps the user in its Session", async ({ page }) => {
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  await page.request.post("/__dev/backend/asleep");
  try {
    await send(page, "still pending");
    await expect(page.getByRole("main").getByText("Pending", { exact: true })).toBeVisible();

    // The first starts a new one; the last is the current Session's entry, not yet named.
    await expect(sessions.getByRole("button", { name: "New session", exact: true }).first()).toBeDisabled();
  } finally {
    await page.request.post("/__dev/backend/reachable");
  }
});

test("a new Session closes the open view", async ({ page }) => {
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  await send(page, "Water the plants");
  await expect(page.getByText("Stored.")).toHaveCount(1);
  await sessions.getByRole("button", { name: "Tasks" }).click();
  await expect(page.getByRole("article", { name: "Tasks" })).toBeVisible();

  await sessions.getByRole("button", { name: "New session", exact: true }).first().click();

  await expect(page.getByRole("article", { name: "Tasks" })).toHaveCount(0);
  await expect(sessions.getByRole("button", { name: "Tasks" })).toHaveAttribute("aria-pressed", "false");
});

test("a settled Session moves into the Settled group, which remembers whether it is open", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });

  await send(page, "Fix the shed door");
  await expect(page.getByText("Stored.")).toHaveCount(1);
  await sessions.getByRole("button", { name: "New session", exact: true }).click();
  await send(page, "Book the dentist");
  await expect(page.getByText("Stored.")).toHaveCount(1);

  const shed = sessions.getByRole("listitem").filter({ hasText: "Fix the shed door" });
  await shed.getByRole("button", { name: "Settle", exact: true }).click();
  const settled = sessions.getByRole("button", { name: /^Settled/ });
  await expect(settled).toHaveAttribute("aria-expanded", "false");
  await expect(sessions.getByRole("button", { name: /^Fix the shed door/ })).toHaveCount(0);

  await settled.click();
  await expect(sessions.getByRole("button", { name: /^Fix the shed door/ })).toBeVisible();
  await page.reload();
  await expect(sessions.getByRole("button", { name: /^Fix the shed door/ })).toBeVisible();

  await shed.getByRole("button", { name: "Unsettle" }).click();
  await expect(sessions.getByRole("button", { name: /^Settled/ })).toHaveCount(0);
  await expect(sessions.getByRole("button", { name: /^Fix the shed door/ })).toBeVisible();
});

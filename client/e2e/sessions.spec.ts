import { expect, test, type Page } from "@playwright/test";

async function send(page: Page, text: string) {
  await page.getByPlaceholder(/^Message/).fill(text);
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
  await sessions.getByRole("button", { name: /^Help me choose a bike/ }).click();

  await expect(page.getByRole("main").getByText("Help me choose a bike")).toBeVisible();
  await expect(page.getByRole("main").getByText("Plan the garden")).toHaveCount(0);
  await expect(sessions.locator("[aria-current=true]")).toContainText("Help me choose a bike");
  await expect(page.getByRole("banner").getByText("Help me choose a bike")).toBeVisible();

  // The next capture goes to the Session on screen.
  await send(page, "Something light");
  await expect(page.getByText("Stored.")).toHaveCount(2);
  await expect(sessions.locator("[aria-current=true]")).toContainText("Help me choose a bike");
  await expect(sessions.getByRole("button", { name: /^Plan the garden/ })).toBeVisible();
});

// PER-239: a Session is settled first; only a settled one is deleted, on a second press.
test("a settled Session is deleted on a second press and leaves the list", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });

  const title = `Sort out the attic ${Date.now()}`;
  await send(page, title);
  await expect(page.getByText("Stored.")).toHaveCount(1);
  const current = sessions.locator('li[aria-current="true"]');
  await expect(current.getByRole("button", { name: /^Delete/ })).toHaveCount(0);
  await current.getByRole("button", { name: `Move to Settled: ${title}`, exact: true }).click();

  await current.getByRole("button", { name: `Delete: ${title}`, exact: true }).click();
  await current.getByRole("button", { name: `Confirm delete: ${title}`, exact: true }).click();

  await expect(sessions.getByText(title)).toHaveCount(0);
  await expect(sessions.locator("[aria-current=true]")).toContainText("New session");
  await expect(page.getByRole("status").filter({ hasText: "Session deleted." })).toBeAttached();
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
  await expect(sessions.getByRole("button", { name: "Tasks" })).not.toHaveAttribute("aria-current");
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
  await shed.getByRole("button", { name: "Move to Settled: Fix the shed door", exact: true }).click();
  const settled = sessions.getByRole("button", { name: /^Settled/ });
  await expect(settled).toHaveAttribute("aria-expanded", "false");
  await expect(sessions.getByRole("button", { name: /^Fix the shed door/ })).toHaveCount(0);

  await settled.click();
  await expect(sessions.getByRole("button", { name: /^Fix the shed door/ })).toBeVisible();
  await page.reload();
  await expect(sessions.getByRole("button", { name: /^Fix the shed door/ })).toBeVisible();

  await shed.getByRole("button", { name: "Move out of Settled: Fix the shed door", exact: true }).click();
  await expect(sessions.getByRole("button", { name: /^Settled/ })).toHaveCount(0);
  await expect(sessions.getByRole("button", { name: /^Fix the shed door/ })).toBeVisible();
});

test("the Session on screen settles too, and stays on screen in the Settled group", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });

  // A new Session nothing has been said in has nothing to settle.
  await expect(sessions.locator('li[aria-current="true"]').getByRole("button", { name: /^Move to Settled/ })).toHaveCount(0);

  const title = `Renew the passport ${Date.now()}`;
  await send(page, title);
  await expect(page.getByText("Stored.")).toHaveCount(1);
  const current = sessions.locator('li[aria-current="true"]');
  await expect(current).toContainText(title);
  await current.getByRole("button", { name: `Move to Settled: ${title}`, exact: true }).click();

  await expect(sessions.getByRole("button", { name: /^Settled/ })).toBeVisible();
  await expect(current).toContainText(title);
  await expect(current.getByRole("button", { name: `Move out of Settled: ${title}`, exact: true })).toBeVisible();
  await expect(current.getByRole("button", { name: `Delete: ${title}`, exact: true })).toBeVisible();
});

test("Unsettle puts a settled Session back in the list, with no toast", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });

  // The fake backend keeps the Sessions of earlier tests: a title of this run only.
  const title = `Water the plants ${Date.now()}`;
  await send(page, title);
  await expect(page.getByText("Stored.")).toHaveCount(1);
  await sessions.getByRole("button", { name: "New session", exact: true }).click();
  await send(page, "Call the bank");
  await expect(page.getByText("Stored.")).toHaveCount(1);

  const plants = sessions.getByRole("listitem").filter({ hasText: title });
  await plants.getByRole("button", { name: `Move to Settled: ${title}`, exact: true }).click();
  await expect(sessions.getByRole("button", { name: title })).toHaveCount(0);
  await expect(page.getByRole("status").filter({ hasText: "Session settled." })).toBeAttached();
  await expect(page.getByRole("button", { name: "Undo", exact: true })).toHaveCount(0);
  await sessions.getByRole("button", { name: /^Settled/ }).click();
  await plants.getByRole("button", { name: `Move out of Settled: ${title}`, exact: true }).click();
  await expect(sessions.getByRole("button", { name: new RegExp(`^${title}`) })).toBeVisible();
});

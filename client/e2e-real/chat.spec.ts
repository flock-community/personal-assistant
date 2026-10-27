import { expect, test } from "@playwright/test";

test("a message reaches the Kotlin backend and the model's reply shows", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Start onboarding" }).click();
  await expect(page.getByText("Hi, I'm Milo.")).toBeVisible({ timeout: 15_000 });
  await page.getByPlaceholder("Say the thing").fill("walk the dog");
  await page.getByRole("button", { name: "Send" }).click();

  await expect(page.getByText("heard: walk the dog")).toBeVisible({ timeout: 15_000 });
});

test("the session list shows the title Extraction gave the Session, and returns to it", async ({ page }) => {
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  await page.getByPlaceholder("Say the thing").fill("plan the garden");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.getByText("heard: plan the garden")).toBeVisible({ timeout: 15_000 });
  // The list refreshes every 15 seconds; Extraction runs after the reply.
  await expect(sessions.locator("[aria-current=true]")).toHaveText("Titled: plan the garden", { timeout: 30_000 });

  await sessions.getByRole("button", { name: "New session", exact: true }).click();
  await sessions.getByRole("button", { name: "Titled: plan the garden" }).click();

  await expect(page.getByText("heard: plan the garden")).toBeVisible();
  await expect(page.getByRole("banner").getByText("Titled: plan the garden")).toBeVisible();
});

test("the reply shows while the model writes it, with the context bar and tok/s", async ({ page }) => {
  await page.goto("/");
  await page.getByPlaceholder("Say the thing").fill("stream this reply to me word by word please");
  await page.getByRole("button", { name: "Send" }).click();

  // The stub sends a word every 150 ms: the draft shows part of the reply before the stored reply exists.
  const draft = page.locator("[data-draft-reply]");
  await expect(draft).toContainText("heard:", { timeout: 15_000 });
  await expect(draft.locator("[data-streaming]")).toBeVisible();
  await expect(page.locator("[data-meters]")).toContainText(/context \d+%/);

  await expect(page.getByText("heard: stream this reply to me word by word please")).toBeVisible({ timeout: 15_000 });
  // The stub reports 1200 prompt tokens of the 16000-token window.
  await expect(page.locator("[data-meters]")).toContainText("context 8%");
  await expect(page.locator("[data-meters]")).toContainText("tok/s");
  // The stored reply replaces the draft: the text shows once.
  await expect(page.getByText("heard: stream this reply to me word by word please")).toHaveCount(1, { timeout: 15_000 });
});

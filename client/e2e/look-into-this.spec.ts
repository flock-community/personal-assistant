import { expect, test, type Page } from "@playwright/test";

// Look into this (ADR 0100), against the fake backend: it reads three notes and mails, one per poll.
test.use({ viewport: { width: 1280, height: 800 } });

test.beforeEach(async ({ page }) => {
  await page.request.put("/harness", { data: { chore: { enabled: true } } });
});
test.afterEach(async ({ page }) => {
  await page.request.delete("/harness");
});

async function ask(page: Page, question: string) {
  await page.getByRole("textbox", { name: "Message" }).fill(question);
  await page.getByRole("button", { name: "Look into this", exact: true }).click();
  return page.getByRole("dialog", { name: "Look into this" });
}

test("a question is looked into in the background and answered with a quote that opens the mail in place", async ({ page }) => {
  await page.goto("/");
  const panel = await ask(page, "Which worktop did we choose?");
  await expect(panel.getByRole("checkbox", { name: "Notes" })).toBeChecked();
  await expect(panel.getByRole("checkbox", { name: "Mail: Gmail" })).not.toBeChecked();
  await panel.getByRole("checkbox", { name: "Mail: Gmail" }).check();
  await panel.getByRole("button", { name: "Start" }).click();

  const card = page.getByRole("region", { name: "Looking into: Which worktop did we choose?" });
  await expect(card).toContainText("Searches: kitchen, worktop", { timeout: 10_000 });
  await expect(panel).toHaveCount(0);
  await expect(page.getByRole("textbox", { name: "Message" })).toHaveValue("");

  const reply = page.getByRole("article", { name: "Reply" });
  await expect(reply).toContainText("we go for the oak one", { timeout: 20_000 });
  await expect(card).toContainText("Finished. Read 3 of 3.");
  await expect(card.getByRole("button", { name: "Stop" })).toHaveCount(0);
  const link = reply.getByRole("link", { name: /mail from Peter/ });
  await expect(link).toHaveAttribute("href", "#/mail/kitchen-quote");
  await expect(link).not.toHaveAttribute("target", "_blank");
});

test("Stop ends it, and a reload still shows the card with its answer", async ({ page }) => {
  await page.goto("/");
  await (await ask(page, "What is still open?")).getByRole("button", { name: "Start" }).click();
  const card = page.getByRole("region", { name: "Looking into: What is still open?" });
  await card.getByRole("button", { name: "Stop" }).click();
  await expect(card).toContainText("Stopped.");
  await page.reload();
  await expect(card).toContainText("Stopped.");
  await expect(page.getByRole("article", { name: "Reply" })).toContainText("You stopped this");
});

test("without a question or a ticked place nothing starts, and the button is gone while the Feature is off", async ({ page }) => {
  await page.goto("/");
  const panel = await ask(page, "");
  await expect(panel.getByRole("button", { name: "Start" })).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
  await ask(page, "Anything?");
  await panel.getByRole("checkbox", { name: "Notes" }).uncheck();
  await expect(panel.getByRole("button", { name: "Start" })).toBeDisabled();

  await page.request.delete("/harness");
  await page.reload();
  await expect(page.getByRole("textbox", { name: "Message" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Look into this", exact: true })).toHaveCount(0);
});

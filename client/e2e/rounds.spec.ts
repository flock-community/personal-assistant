import { expect, test } from "@playwright/test";

test.use({ viewport: { width: 1280, height: 800 } });

test.afterEach(async ({ page }) => {
  await page.request.delete("/harness");
});

test("the Rounds settings have the mail source off, no brief yet, and a Round run now says why it did not start", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });

  await expect(settings.getByRole("switch", { name: "Rounds", exact: true })).not.toBeChecked();
  await expect(settings.getByRole("switch", { name: "Read the newest inbox mails" })).not.toBeChecked();
  const line = settings.locator('[aria-label="Last round"]');
  await expect(line).toContainText("No round yet");

  await line.getByRole("button", { name: "View brief" }).click();
  await expect(line.getByRole("button", { name: "View brief" })).toHaveAttribute("aria-expanded", "true");
  await expect(line).toContainText("No brief yet.");
  await line.getByRole("button", { name: "Run now" }).click();

  await expect(line).toContainText("No Round ran: there is nothing to read: no Vault, calendar or mail.");
  await expect(page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Suggestions" })).toHaveCount(0);
});

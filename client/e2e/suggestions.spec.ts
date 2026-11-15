import { expect, test } from "@playwright/test";

test.use({ viewport: { width: 1280, height: 800 } });

test("the suggestions page says Rounds are off, lists none, and a Round run now says why it did not start", async ({ page }) => {
  await page.goto("/");
  const nav = page.getByRole("navigation", { name: "Sessions" });
  await nav.getByRole("button", { name: "Suggestions" }).click();
  const view = page.getByRole("article", { name: "Suggestions" });

  await expect(view.getByText(/^Rounds are off/)).toBeVisible();
  await expect(view.getByText("No open suggestions.")).toBeVisible();
  await view.getByRole("button", { name: "Run now" }).click();

  await expect(view.getByRole("status")).toHaveText(/No Vault is chosen/);
});

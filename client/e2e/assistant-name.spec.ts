import { expect, test } from "@playwright/test";

test.afterEach(async ({ page }) => {
  await page.request.put("/assistant/name", { data: { name: "Milo" } });
});

test("the user renames the assistant in Settings and the app and the next onboarding use the name", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const settingsButton = page.getByRole("banner").getByRole("button", { name: "Settings" });
  await settingsButton.click();
  const assistant = page.getByRole("article", { name: "Settings" }).getByRole("region", { name: "Assistant" });

  await assistant.getByLabel("Assistant name").fill(" ");
  await assistant.getByRole("button", { name: "Rename" }).click();
  await expect(assistant.getByRole("alert")).toHaveText("A name is 1 to 40 characters on one line.");

  await assistant.getByLabel("Assistant name").fill("Sam");
  await assistant.getByRole("button", { name: "Rename" }).click();
  await expect(assistant.getByRole("alert")).toHaveCount(0);
  await settingsButton.click();

  await expect(page.getByRole("img", { name: /^Sam's core/ })).toBeVisible();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Start onboarding" }).click();
  await expect(page.getByText("Hi, I'm Sam.")).toBeVisible();
});

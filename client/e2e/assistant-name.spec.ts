import { expect, test } from "@playwright/test";

test.afterEach(async ({ page }) => {
  await page.request.put("/assistant/name", { data: { name: "Milo" } });
});

test("the user renames the assistant in Settings and the app and the next onboarding use the name", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  await sessions.getByRole("button", { name: "Settings" }).click();
  const assistant = page.getByRole("article", { name: "Settings" }).getByRole("region", { name: "Assistant" });

  await assistant.getByLabel("Assistant name").fill(" ");
  await assistant.getByRole("button", { name: "Rename" }).click();
  await expect(assistant.getByRole("alert")).toHaveText("A name is 1 to 40 characters on one line.");

  await assistant.getByLabel("Assistant name").fill("Sam");
  await assistant.getByRole("button", { name: "Rename" }).click();
  await expect(assistant.getByRole("alert")).toHaveCount(0);
  await sessions.locator("[aria-current=true]").getByRole("button").first().click();

  await expect(page.getByRole("img", { name: /^Sam's core/ })).toBeVisible();
  await sessions.getByRole("button", { name: "Search" }).click();
  await page.getByRole("dialog", { name: "Command palette" }).getByRole("option", { name: "Start onboarding" }).click();
  await expect(page.getByText("Hi, I'm Sam.")).toBeVisible();
});

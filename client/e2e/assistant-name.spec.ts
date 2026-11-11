import { expect, test } from "@playwright/test";

test.afterEach(async ({ page }) => {
  await page.request.put("/assistant/name", { data: { name: "Milo" } });
});

test("the user renames the assistant in the Sessions view and the app and the next onboarding use the name", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });

  await sessions.getByLabel("Assistant name").fill("Sam");
  await sessions.getByRole("button", { name: "Rename" }).click();

  await expect(page.getByRole("img", { name: /^Sam's core/ })).toBeVisible();
  await sessions.getByRole("button", { name: "Start onboarding" }).click();
  await expect(page.getByText("Hi, I'm Sam.")).toBeVisible();

  await sessions.getByLabel("Assistant name").fill(" ");
  await sessions.getByRole("button", { name: "Rename" }).click();
  await expect(sessions.getByRole("alert")).toHaveText("A name is 1 to 40 characters on one line.");
});

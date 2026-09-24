import { expect, test } from "@playwright/test";

test("a message reaches the Kotlin backend and the model's reply shows", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Start onboarding" }).click();
  await expect(page.getByText("Hi, I'm Milo.")).toBeVisible({ timeout: 15_000 });
  await page.getByPlaceholder("Say the thing").fill("walk the dog");
  await page.getByRole("button", { name: "Send" }).click();

  await expect(page.getByText("heard: walk the dog")).toBeVisible({ timeout: 15_000 });
});

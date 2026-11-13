import { expect, test } from "@playwright/test";

// The People list comes from /relations on the real backend, through the Vite proxy (ADR 0033).
test.use({ viewport: { width: 1280, height: 800 } });

test("People loads from the backend", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Erase", exact: true }).click();
  const people = page.getByRole("article", { name: "People" });
  await expect(people.getByText("No people yet.")).toBeVisible({ timeout: 15_000 });
});

import { expect, test, type Page } from "@playwright/test";

const openModels = (page: Page) =>
  page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Models", exact: true }).click();

test("the Models page shows the machine, the recommended model and the model that runs", async ({ page }) => {
  await page.goto("/");

  await openModels(page);

  const models = page.getByRole("article", { name: "Models" });
  await expect(models.getByRole("heading", { name: "Models", level: 1 })).toBeVisible();
  await expect(models).toContainText("Apple M4 Max");
  await expect(models).toContainText("Running: Qwen3.6-35B-A3B-4bit");
  await expect(models).not.toContainText("(not in the catalog)");
  const running = models.getByRole("row", { name: /Qwen3\.6-35B-A3B/ });
  await expect(running).toContainText("Running");
  await expect(running).toContainText("On disk");
  const recommended = models.getByRole("row", { name: /Qwen3\.8-27B/ });
  await expect(recommended).toContainText("Recommended");
  await expect(recommended).toContainText("Fits easily");
  await expect(recommended.locator("code")).toHaveText("make forget-model && make serve MODEL=Qwen3.8-27B-4bit");
});

test("says so when the backend does not return the Models", async ({ page }) => {
  await page.route(
    (url) => url.pathname === "/models",
    (route) =>
      route.fulfill({
        status: 409,
        contentType: "application/json",
        body: JSON.stringify({ code: "hardware-unknown", description: "sysctl failed" }),
      }),
  );
  await page.goto("/");

  await openModels(page);

  await expect(page.getByRole("alert")).toContainText("The backend did not return the Models");
  await expect(page.getByRole("article", { name: "Models" })).toHaveCount(0);
});

test("the cold-open overhang is hidden while the Models page is open", async ({ page }) => {
  await page.goto("/");
  const overhang = page.locator('img[src="/scene/overhang.png"]');
  await expect(overhang).toHaveCount(1);

  await openModels(page);

  await expect(page.getByRole("article", { name: "Models" })).toBeVisible();
  await expect(overhang).toHaveCount(0);
});

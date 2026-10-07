import { expect, test, type Page } from "@playwright/test";

test.afterEach(async ({ page }) => {
  await page.request.post("/models/running", { data: { serveName: "Qwen3.6-35B-A3B-4bit" } });
});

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
  await expect(models.getByRole("row", { name: /Running/ })).toContainText("On disk");
  const recommended = models.getByRole("row", { name: /Qwen3\.8-27B/ });
  await expect(recommended).toContainText("Recommended");
  await expect(recommended).toContainText("Fits easily");
  await expect(recommended.locator("code")).toHaveText("make forget-model && make serve MODEL=Qwen3.8-27B-4bit");
});

test("Use switches the model and the page shows the new one running", async ({ page }) => {
  await page.goto("/");
  await openModels(page);
  const models = page.getByRole("article", { name: "Models" });
  const gemma = models.getByRole("row", { name: /Gemma 4 12B/ });
  const previousName = (await models.getByRole("row", { name: /Running/ }).locator("th div").textContent()) ?? "";
  expect(previousName).not.toBe("");
  const previousRow = models.getByRole("row", { name: previousName });

  await gemma.getByRole("button", { name: "Use" }).click();

  await expect(gemma).toContainText("Running");
  await expect(models).toContainText("Running: gemma-4-12B-it-4bit");
  await expect(gemma.getByRole("button", { name: "Use" })).toHaveCount(0);
  await expect(previousRow.getByRole("button", { name: "Use" })).toBeVisible();
  await expect(models.getByRole("row", { name: /Qwen3\.8-27B/ }).getByRole("button")).toHaveCount(0);
  await expect(models.getByRole("row", { name: /Qwen3\.8-Flash-Next/ }).getByRole("button")).toHaveCount(0);
  await expect(models.getByRole("heading", { name: "Models", level: 1 })).toBeFocused();
});

/** Holds POST /models/running until released, to act while the switch is in flight. */
async function holdSwitch(page: Page): Promise<() => void> {
  let release = () => {};
  const gate = new Promise<void>((resolve) => (release = resolve));
  await page.route(
    (url) => url.pathname === "/models/running",
    async (route) => {
      await gate;
      await route.continue();
    },
  );
  return release;
}

test("Use is disabled while the switch is in flight", async ({ page }) => {
  const release = await holdSwitch(page);
  await page.goto("/");
  await openModels(page);
  const models = page.getByRole("article", { name: "Models" });

  await models.getByRole("button", { name: "Use Gemma 4 12B" }).click();

  await expect(models.getByRole("button", { name: "Use Gemma 4 12B" })).toBeDisabled();
  release();
  await expect(models).toContainText("Running: gemma-4-12B-it-4bit");
  await expect(models.getByRole("button", { name: "Use Qwen3.6-35B-A3B" })).toBeEnabled();
});

test("a switch that finishes after the user left the page does not reopen it", async ({ page }) => {
  const release = await holdSwitch(page);
  await page.goto("/");
  await openModels(page);
  await page.getByRole("article", { name: "Models" }).getByRole("button", { name: "Use Gemma 4 12B" }).click();

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Notebook", exact: true }).click();
  await expect(page.getByRole("article", { name: "Notebook" })).toBeVisible();
  release();

  await expect(page.getByRole("article", { name: "Notebook" })).toBeVisible();
  await expect(page.getByRole("article", { name: "Models" })).toHaveCount(0);
});

test("says so when the backend does not switch the model", async ({ page }) => {
  await page.route(
    (url) => url.pathname === "/models/running",
    (route) =>
      route.fulfill({
        status: 409,
        contentType: "application/json",
        body: JSON.stringify({ code: "not-on-disk", description: "not downloaded" }),
      }),
  );
  await page.goto("/");
  await openModels(page);
  const models = page.getByRole("article", { name: "Models" });

  await models.getByRole("button", { name: "Use" }).first().click();

  await expect(page.getByRole("alert")).toContainText("The backend did not switch the model: not downloaded");
  await expect(models).toBeVisible();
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

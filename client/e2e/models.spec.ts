import { expect, test, type Page } from "@playwright/test";

test.use({ viewport: { width: 1280, height: 800 } });

/** The Model section of the Settings page, opened from the header. */
async function modelSection(page: Page) {
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  return page.getByRole("article", { name: "Settings" }).getByRole("region", { name: "Model" });
}

const QWEN = "Qwen3.8-27B-4bit";
const GEMMA = "gemma-4-26b-a4b-it-4bit";

test.afterEach(async ({ page }) => {
  await page.request.put("/models/current", { data: { name: QWEN } });
});

test("switches the model on the Settings page and shows the new one", async ({ page }) => {
  await page.goto("/");
  const panel = await modelSection(page);
  const control = panel.getByRole("button", { name: /^Model:/ });
  await expect(control).toContainText(QWEN);

  await control.click();
  const list = panel.getByRole("group", { name: "Model" });
  await expect(list.getByRole("button", { name: QWEN })).toHaveAttribute("aria-pressed", "true");
  await list.getByRole("button", { name: GEMMA }).click();

  await expect(list).toBeHidden();
  await expect(control).toContainText(GEMMA);
  // The address keeps Settings open across the reload.
  await page.reload();
  await expect(page.getByRole("article", { name: "Settings" }).getByRole("region", { name: "Model" }).getByRole("button", { name: /^Model:/ })).toContainText(GEMMA);
});

test("choosing the current model closes the list and switches nothing", async ({ page }) => {
  await page.goto("/");
  const panel = await modelSection(page);
  await panel.getByRole("button", { name: /^Model:/ }).click();
  await panel.getByRole("group", { name: "Model" }).getByRole("button", { name: QWEN }).click();

  await expect(panel.getByRole("group", { name: "Model" })).toBeHidden();
  expect(await (await page.request.get("/models")).json()).toMatchObject({ current: QWEN });
});

test("a switch the model server refuses keeps the list open and says why", async ({ page }) => {
  await page.route("**/models/current", (route) =>
    route.fulfill({ status: 409, contentType: "application/json", body: JSON.stringify({ code: "model-fixed" }) }),
  );
  await page.goto("/");
  const panel = await modelSection(page);
  await panel.getByRole("button", { name: /^Model:/ }).click();
  const list = panel.getByRole("group", { name: "Model" });
  await list.getByRole("button", { name: GEMMA }).click();

  await expect(list.getByRole("alert")).toContainText("serves only the model it started with");
  await expect(list.getByRole("button", { name: GEMMA })).toBeFocused();
  await expect(panel.getByRole("button", { name: /^Model:/ })).toContainText(QWEN);
});

test("a model name longer than the Settings page is wide stays inside it", async ({ page }) => {
  const long = "mlx-community/Very-Long-Model-Name-Instruct-2607-128k-context-8bit-DWQ-with-an-extra-long-quantisation-suffix";
  await page.route("**/models", (route) =>
    route.fulfill({ contentType: "application/json", body: JSON.stringify({ current: long, available: [long, QWEN] }) }),
  );
  await page.goto("/");
  const panel = await modelSection(page);
  const control = panel.getByRole("button", { name: /^Model:/ });
  await control.click();
  const option = panel.getByRole("group", { name: "Model" }).getByRole("button", { name: long });
  await expect(option).toBeVisible();

  const edge = (await panel.boundingBox())!;
  for (const box of [await control.boundingBox(), await option.boundingBox()]) {
    expect(box!.x + box!.width).toBeLessThanOrEqual(edge.x + edge.width);
  }
  for (const name of [control.getByText(long), option.getByText(long)]) {
    expect(await name.evaluate((span) => span.scrollWidth > span.clientWidth)).toBe(true);
  }
});

test("downloads a model from the Settings page, shows the progress, and says how to use it", async ({ page }) => {
  await page.goto("/");
  const panel = await modelSection(page);
  const downloads = panel.getByRole("group", { name: "Downloads" });
  await downloads.getByRole("button", { name: "Download Qwen3.6-35B-A3B-4bit" }).click();

  await expect(downloads.getByRole("status")).toContainText(/Downloading: \d+%/);
  await expect(downloads.getByRole("status")).toHaveCount(0, { timeout: 10_000 });
  await expect(downloads.getByText("On disk. Restart the model server to use it.")).toHaveCount(2);
  await expect(downloads.getByRole("button", { name: /^Download/ })).toHaveCount(0);
});

test("logs in to Hugging Face with a code, and says so once the user entered it", async ({ page }) => {
  await page.goto("/");
  const downloads = (await modelSection(page)).getByRole("group", { name: "Downloads" });
  await downloads.getByRole("button", { name: "Log in to Hugging Face" }).click();

  await expect(downloads.getByRole("status")).toContainText("ABCD-1234");
  await expect(downloads.getByRole("link", { name: "Enter it at Hugging Face" })).toHaveAttribute("href", "https://hf.co/oauth/device");
  await expect(downloads).toContainText("Logged in to Hugging Face.", { timeout: 10_000 });
});

test("the Sessions panel no longer holds the model switcher", async ({ page }) => {
  await page.goto("/");
  const panel = page.getByRole("navigation", { name: "Sessions" });
  await expect(panel.getByRole("button", { name: "Search" })).toBeVisible();
  await expect(panel.getByRole("button", { name: /^Model:/ })).toHaveCount(0);
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test("the model button shares the name field's right edge", async ({ page }) => {
    await page.goto("/#/settings");
    const settings = page.getByRole("article", { name: "Settings" });
    const control = (await settings.getByRole("button", { name: /^Model:/ }).boundingBox())!;
    const name = (await settings.getByLabel("Assistant name").boundingBox())!;
    expect(Math.abs(control.x + control.width - (name.x + name.width))).toBeLessThan(1);
  });
});

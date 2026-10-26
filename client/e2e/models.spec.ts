import { expect, test } from "@playwright/test";

// The Sessions panel is beside the transcript from md up.
test.use({ viewport: { width: 1280, height: 800 } });

const QWEN = "Qwen3.8-27B-4bit";
const GEMMA = "gemma-4-26b-a4b-it-4bit";

test.afterEach(async ({ page }) => {
  await page.request.put("/models/current", { data: { name: QWEN } });
});

test("switches the model from the Sessions panel and shows the new one", async ({ page }) => {
  await page.goto("/");
  const panel = page.getByRole("navigation", { name: "Sessions" });
  const control = panel.getByRole("button", { name: /^Model:/ });
  await expect(control).toHaveText(`Model: ${QWEN}`);

  await control.click();
  const list = panel.getByRole("group", { name: "Model" });
  await expect(list.getByRole("button", { name: QWEN })).toHaveAttribute("aria-pressed", "true");
  await list.getByRole("button", { name: GEMMA }).click();

  await expect(list).toBeHidden();
  await expect(control).toHaveText(`Model: ${GEMMA}`);
  await page.reload();
  await expect(page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Model:/ })).toHaveText(
    `Model: ${GEMMA}`,
  );
});

test("choosing the current model closes the list and switches nothing", async ({ page }) => {
  await page.goto("/");
  const panel = page.getByRole("navigation", { name: "Sessions" });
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
  const panel = page.getByRole("navigation", { name: "Sessions" });
  await panel.getByRole("button", { name: /^Model:/ }).click();
  const list = panel.getByRole("group", { name: "Model" });
  await list.getByRole("button", { name: GEMMA }).click();

  await expect(list.getByRole("alert")).toContainText("serves only the model it started with");
  await expect(list.getByRole("button", { name: GEMMA })).toBeFocused();
  await expect(panel.getByRole("button", { name: /^Model:/ })).toHaveText(`Model: ${QWEN}`);
});

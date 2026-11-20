import { expect, test } from "@playwright/test";

test.use({ viewport: { width: 1280, height: 800 } });

test.afterEach(async ({ page }) => {
  await page.request.delete("/harness");
});

test("opens the settings with the gear, saves a change and keeps it after a reload", async ({ page }) => {
  await page.goto("/");
  const gear = page.getByRole("button", { name: "Settings" });
  await gear.click();
  await expect(gear).toHaveAttribute("aria-pressed", "true");
  const settings = page.getByRole("article", { name: "Settings" });

  const window = settings.getByLabel("Window", { exact: true });
  await expect(window).toBeHidden();
  await settings.getByText("Advanced settings").click();
  await expect(window).toHaveValue("16000");
  await window.fill("24000");
  await settings.getByRole("switch", { name: "Backstory" }).uncheck();
  await settings.getByRole("button", { name: "Save 2 changes" }).click();

  await expect(settings.getByRole("form", { name: "Harness Settings" }).getByRole("status")).toHaveText("Saved. They apply from the next reply.");
  await expect(settings.getByRole("button", { name: "Use the default for Window" })).toBeVisible();
  await expect(settings.getByLabel("Secrets")).toBeHidden();
  await settings.getByText("Diagnostics").click();
  await expect(settings.getByLabel("Secrets")).toContainText("OMLX_API_KEY");

  await page.reload();
  await page.getByRole("button", { name: "Settings" }).click();
  const reloaded = page.getByRole("article", { name: "Settings" });
  await expect(reloaded.getByText("· 2 changed")).toBeVisible();
  await expect(reloaded.getByLabel("Window", { exact: true })).toBeVisible();
  await expect(reloaded.getByLabel("Window", { exact: true })).toHaveValue("24000");
  await expect(reloaded.getByRole("switch", { name: "Backstory" })).not.toBeChecked();
});

test("a value the backend refuses is named next to its field and nothing is saved", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });

  await settings.getByText("Advanced settings").click();
  await settings.getByLabel("Maximum vector distance").fill("1.5");
  await page.route("**/harness", (route) =>
    route.request().method() === "PUT"
      ? route.fulfill({ status: 400, body: JSON.stringify({ code: "invalid-setting", description: "context.recall.max_distance: must be from 0 to 2" }) })
      : route.continue(),
  );
  await settings.getByRole("button", { name: "Save", exact: true }).click();

  await expect(settings.getByRole("alert")).toHaveText("must be from 0 to 2");
  expect((await (await page.request.get("/harness")).json()).overridden).toEqual([]);
});

test("a setting that applies at a restart says so, and the gear closes the page", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });

  await settings.getByRole("switch", { name: "Web search" }).check();
  await settings.getByRole("button", { name: "Save", exact: true }).click();

  await expect(settings.getByText("Saved; applies when the backend restarts.")).toBeVisible();
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(settings).toBeHidden();
});

test("the settings page renames the assistant through the assistant's own route", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const assistant = page.getByRole("article", { name: "Settings" }).getByRole("region", { name: "Assistant" });

  await assistant.getByLabel("Assistant name").fill("Juno");
  await assistant.getByRole("button", { name: "Rename" }).click();

  // Rename is disabled once the field holds the current name.
  await expect(assistant.getByRole("button", { name: "Rename" })).toBeDisabled();
  expect(await (await page.request.get("/assistant")).json()).toMatchObject({ name: "Juno" });
  await page.request.put("/assistant/name", { data: { name: "Milo" } });
});

test("the prefetch's own settings appear when its switch is turned on and go when it is turned off, before any save", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });
  const every = settings.getByLabel("Prefetch every", { exact: true });
  const mails = settings.getByLabel("Mails per prefetch", { exact: true });
  await expect(every).toHaveCount(0);
  await expect(mails).toHaveCount(0);

  await settings.getByRole("switch", { name: "Prefetch", exact: true }).check();
  await expect(every).toHaveValue("1");
  await expect(mails).toHaveValue("25");
  await expect(settings.getByRole("button", { name: "Save", exact: true })).toBeEnabled();

  await settings.getByText("Advanced settings").click();
  await mails.fill("");
  await settings.getByRole("switch", { name: "Prefetch", exact: true }).uncheck();
  await expect(every).toHaveCount(0);
  await expect(mails).toHaveCount(0);
  await expect(settings.getByRole("button", { name: "Save", exact: true })).toBeDisabled();
});

test("an invalid advanced value is counted on Advanced settings, also while it is closed", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });
  const summary = settings.getByText("Advanced settings");

  await summary.click();
  await settings.getByLabel("Window", { exact: true }).fill("");
  await expect(settings.getByText("· 1 to fix")).toBeVisible();
  await summary.click();
  await expect(settings.getByLabel("Window", { exact: true })).toBeHidden();
  await expect(settings.getByText("· 1 to fix")).toBeVisible();
  await expect(settings.getByRole("button", { name: "Save", exact: true })).toBeDisabled();
  await settings.getByRole("form", { name: "Harness Settings" }).getByRole("button", { name: "Discard changes" }).click();
  await expect(settings.getByText("· 1 to fix")).toHaveCount(0);
});

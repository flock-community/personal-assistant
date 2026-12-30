import { expect, test } from "@playwright/test";

test.use({ viewport: { width: 1280, height: 800 } });

test.afterEach(async ({ page }) => {
  await page.request.delete("/harness");
});

test("opens the settings from the rail, saves a change and keeps it after a reload", async ({
  page,
}) => {
  await page.goto("/");
  const row = page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" });
  await row.click();
  await expect(row).toHaveAttribute("aria-current", "page");
  const settings = page.getByRole("article", { name: "Settings" });

  const window = settings.getByLabel("Window", { exact: true });
  await expect(window).toBeHidden();
  await settings.getByText("Advanced settings").click();
  await expect(window).toHaveValue("16000");
  await window.fill("24000");
  await settings.getByRole("switch", { name: "Backstory" }).uncheck();
  await settings.getByRole("button", { name: "Save 2 changes" }).click();

  await expect(
    settings
      .getByRole("form", { name: "Settings", exact: true })
      .getByRole("status"),
  ).toHaveText("Saved. They apply from the next reply.");
  await expect(
    settings.getByRole("button", { name: "Use the default for Window" }),
  ).toBeVisible();
  await expect(settings.getByLabel("Secrets")).toBeHidden();
  await settings.getByText("Diagnostics").click();
  await expect(settings.getByLabel("Secrets")).toContainText("OMLX_API_KEY");

  // The address keeps the open view, so Settings shows again after the reload.
  await page.reload();
  const reloaded = page.getByRole("article", { name: "Settings" });
  await expect(reloaded.getByText("· 2 changed")).toBeVisible();
  await expect(reloaded.getByLabel("Window", { exact: true })).toBeVisible();
  await expect(reloaded.getByLabel("Window", { exact: true })).toHaveValue(
    "24000",
  );
  await expect(
    reloaded.getByRole("switch", { name: "Backstory" }),
  ).not.toBeChecked();
});

test("a value the backend refuses is named next to its field and nothing is saved", async ({
  page,
}) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });

  await settings.getByText("Advanced settings").click();
  await settings.getByLabel("Maximum vector distance").fill("1.5");
  await page.route("**/harness", (route) =>
    route.request().method() === "PUT"
      ? route.fulfill({
          status: 400,
          body: JSON.stringify({
            code: "invalid-setting",
            description: "context.recall.max_distance: must be from 0 to 2",
          }),
        })
      : route.continue(),
  );
  await settings.getByRole("button", { name: "Save", exact: true }).click();

  await expect(settings.getByRole("alert")).toHaveText("must be from 0 to 2");
  expect(
    (await (await page.request.get("/harness")).json()).overridden,
  ).toEqual([]);
});

test("a setting that applies at a restart says so, and the Session row closes the page", async ({
  page,
}) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });

  await settings
    .getByLabel("Time zone", { exact: true })
    .fill("Europe/Amsterdam");
  await settings.getByRole("button", { name: "Save", exact: true }).click();

  await expect(
    settings.getByText("Saved; applies when the backend restarts."),
  ).toBeVisible();
  await page.getByRole("navigation", { name: "Sessions" }).locator("[aria-current=true]").getByRole("button").first().click();
  await expect(settings).toBeHidden();
});

test("the settings page renames the assistant through the assistant's own route", async ({
  page,
}) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  const assistant = page
    .getByRole("article", { name: "Settings" })
    .getByRole("region", { name: "Assistant" });

  await assistant.getByLabel("Assistant name").fill("Juno");
  await assistant.getByRole("button", { name: "Rename" }).click();

  // Rename goes away once the field holds the current name, and the focus stays in the field.
  await expect(assistant.getByRole("button", { name: "Rename" })).toHaveCount(0);
  await expect(assistant.getByLabel("Assistant name")).toBeFocused();
  expect(await (await page.request.get("/assistant")).json()).toMatchObject({
    name: "Juno",
  });
  await page.request.put("/assistant/name", { data: { name: "Milo" } });
});

test("an invalid advanced value is counted on Advanced settings, also while it is closed", async ({
  page,
}) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });
  const summary = settings.getByText("Advanced settings");

  await summary.click();
  await settings.getByLabel("Window", { exact: true }).fill("");
  await expect(settings.getByText("· 1 to fix")).toBeVisible();
  await summary.click();
  await expect(settings.getByLabel("Window", { exact: true })).toBeHidden();
  await expect(settings.getByText("· 1 to fix")).toBeVisible();
  await expect(
    settings.getByRole("button", { name: "Save", exact: true }),
  ).toBeDisabled();
  await settings
    .getByRole("form", { name: "Settings", exact: true })
    .getByRole("button", { name: "Discard changes" })
    .click();
  await expect(settings.getByText("· 1 to fix")).toHaveCount(0);
});

test("an unsaved change is named by the Save bar, and Reset to defaults asks once more in the button itself", async ({ page }) => {
  await page.goto("/#/settings");
  const settings = page.getByRole("article", { name: "Settings" });
  const form = settings.getByRole("form", { name: "Settings", exact: true });
  const location = settings.getByRole("textbox", { name: "Location" });
  const configured = await location.inputValue();

  await location.fill("Somewhere else");
  await expect(form.getByText("Unsaved changes")).toBeVisible();
  await form.getByRole("button", { name: "Save" }).click();
  await expect(form.getByText("Unsaved changes")).toBeHidden();

  await form.getByRole("button", { name: "Reset to defaults" }).click();
  await expect(location).toHaveValue("Somewhere else");
  await form.getByRole("button", { name: "Reset? Confirm" }).click();
  await expect(form.getByRole("status")).toHaveText("Every setting is back to the configuration.");
  await expect(location).toHaveValue(configured);
});

test("a view opened by its address starts at its top, not where the transcript would pin it", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/#/settings");
  await expect(page.getByRole("article", { name: "Settings" })).toBeVisible();
  // The Session's messages load after the view: they must not scroll #main, which the view shares.
  await page.waitForTimeout(800);
  expect(await page.locator("#main").evaluate((main) => main.scrollTop)).toBe(0);
});

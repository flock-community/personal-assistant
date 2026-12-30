import { expect, test } from "@playwright/test";

test("the view tabs switch the Calendar, and Next moves it on", async ({ page }) => {
  await page.goto("/#/calendar");
  const calendar = page.getByRole("region", { name: "Calendar" });
  const views = calendar.getByRole("tablist", { name: "Calendar view" });
  await expect(views.getByRole("tab", { name: "Week" })).toHaveAttribute("aria-selected", "true");

  await views.getByRole("tab", { name: "Month" }).click();
  await expect(views.getByRole("tab", { name: "Month" })).toHaveAttribute("aria-selected", "true");
  const month = calendar.getByRole("heading", { level: 2 });
  const shown = await month.textContent();
  await calendar.getByRole("button", { name: "Next" }).click();
  await expect(month).not.toHaveText(shown!);
});

test("a phone opens the Calendar on the week as a list", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/#/calendar");
  await expect(page.getByRole("tab", { name: "List" })).toHaveAttribute("aria-selected", "true");
});

test("the Calendar says it is loading, and a failed read offers Retry, which reads it again", async ({ page }) => {
  let fail = true;
  let release!: () => void;
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route(/\/calendar\?from=/, async (route) => {
    await held;
    if (fail) await route.fulfill({ status: 500, body: "" });
    else await route.fallback();
  });
  await page.goto("/#/calendar");
  const calendar = page.getByRole("region", { name: "Calendar" });
  await expect(calendar.getByRole("status")).toHaveText("Loading the calendar…");
  await expect(calendar).toHaveAttribute("aria-busy", "true");

  release();
  await expect(calendar.getByRole("alert")).toContainText("The calendar could not be read.");
  fail = false;
  await calendar.getByRole("button", { name: "Retry" }).click();
  await expect(calendar.getByRole("alert")).toHaveCount(0);
  await expect(calendar.getByRole("tabpanel")).toHaveAccessibleName("Week");
});

test("opening the Calendar from the rail shows its events, not a loading line that stays", async ({ page }) => {
  const warnings: string[] = [];
  page.on("console", (message) => warnings.push(message.text()));
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Calendar", exact: true }).click();
  const calendar = page.getByRole("region", { name: "Calendar" });
  await expect(calendar.getByText("Standup").first()).toBeVisible({ timeout: 2000 });
  await expect(calendar.getByText("Loading the calendar…")).toHaveCount(0, { timeout: 2000 });
  await expect(calendar).toHaveAttribute("aria-busy", "false");
  expect(warnings.filter((text) => text.includes("before mount") || text.includes("hasn't mounted"))).toEqual([]);
});

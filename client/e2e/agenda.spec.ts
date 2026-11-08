import { expect, test } from "@playwright/test";

test.use({ viewport: { width: 1600, height: 1000 } });

test("shows more of the agenda on request, and less again", async ({ page }) => {
  await page.goto("/");
  const agenda = page.getByRole("region", { name: "Agenda" });
  const rows = agenda.getByRole("listitem");
  await expect(rows).toHaveCount(6);

  await agenda.getByRole("button", { name: "show more" }).click();
  await expect(rows).toHaveCount(8);
  await expect(agenda.getByRole("button", { name: "show less" })).toHaveAttribute("aria-expanded", "true");

  await agenda.getByRole("button", { name: "show less" }).click();
  await expect(rows).toHaveCount(6);
});

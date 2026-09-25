import { expect, test } from "@playwright/test";

test("the Audit opens at the index, follows a link to a Session page and goes back", async ({ page }) => {
  const text = `audit ${crypto.randomUUID()}`;
  await page.goto("/");
  await page.getByPlaceholder("Say the thing").fill(text);
  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 10_000 });

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Audit" }).click();
  const audit = page.getByRole("article", { name: "Audit" });
  await expect(audit.getByRole("heading", { name: "Index", level: 1 })).toBeVisible();
  await expect(audit.getByRole("button", { name: "Back" })).toBeDisabled();

  // The fake backend keeps Sessions across tests; the one this test opened is listed last.
  const sessionLink = audit.getByRole("link", { name: /^Session / }).last();
  const title = await sessionLink.textContent();
  await sessionLink.click();
  await expect(audit.getByRole("heading", { name: title ?? "", level: 1 })).toBeVisible();
  await expect(audit.getByText(text)).toBeVisible();

  await audit.getByRole("button", { name: "Back" }).click();
  await expect(audit.getByRole("heading", { name: "Index", level: 1 })).toBeVisible();
});

import { expect, test } from "@playwright/test";

test("the Audit opens at the index, follows a link to a Session page and goes back", async ({ page }) => {
  const text = `audit ${crypto.randomUUID()}`;
  await page.goto("/");
  const stored = page.waitForResponse((response) => response.request().method() === "POST" && response.url().endsWith("/messages"));
  await page.getByPlaceholder("Say the thing").fill(text);
  await page.getByRole("button", { name: "Send" }).click();
  await stored;

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Audit", exact: true }).click();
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

test("says so when the backend does not return the Audit", async ({ page }) => {
  await page.route(
    (url) => url.pathname === "/audit",
    (route) => route.fulfill({ status: 404, contentType: "application/json", body: '{"status":404}' }),
  );
  await page.goto("/");

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Audit", exact: true }).click();

  await expect(page.getByRole("alert")).toContainText("The backend did not return the Audit");
  await expect(page.getByRole("article", { name: "Audit" })).toHaveCount(0);
});

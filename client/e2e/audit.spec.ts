import { expect, test } from "@playwright/test";

test("the Audit opens at the index, follows a link to a Session page and goes back", async ({ page }) => {
  const text = `audit ${crypto.randomUUID()}`;
  await page.goto("/");
  const stored = page.waitForResponse((response) => response.request().method() === "POST" && response.url().endsWith("/messages"));
  await page.getByPlaceholder(/^Message/).fill(text);
  await page.getByRole("button", { name: "Send" }).click();
  await stored;

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Audit", exact: true }).click();
  const audit = page.getByRole("article", { name: "Audit" });
  // The header's h1 names the view: the index has no title of its own, and nothing to go back to.
  await expect(audit.getByRole("heading", { name: /^Sessions · / })).toBeVisible();
  await expect(audit.getByRole("heading", { name: "Index" })).toHaveCount(0);
  await expect(audit.getByRole("button", { name: "Back" })).toHaveCount(0);

  // A Session's link reads as its title (the fake backend's: the first words of its first message).
  const sessionLink = audit.getByRole("link", { name: text, exact: true });
  await sessionLink.click();
  await expect(audit.getByRole("heading", { name: /^Session \d{4}-\d{2}-\d{2} /, level: 2 })).toBeVisible();
  await expect(audit.getByText(text)).toBeVisible();

  await audit.getByRole("button", { name: "Back" }).click();
  await expect(audit.getByRole("heading", { name: /^Sessions · / })).toBeVisible();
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
  // The view opens at once and says so in its own frame, with Retry (PER-239).
  await expect(page.getByRole("article", { name: "Audit" }).getByRole("button", { name: "Retry" })).toBeVisible();
});

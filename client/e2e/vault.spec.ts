import { expect, test } from "@playwright/test";

// The fake backend has no vault, so these routes stand in for one that is open and then sealed.
test("Lock seals the vault and shows the unlock screen", async ({ page }) => {
  let locked = false;
  await page.route("**/vault/status", (route) =>
    route.fulfill({ contentType: "application/json", body: JSON.stringify(locked ? { state: "locked" } : { state: "unlocked", idleSeconds: 900 }) }),
  );
  await page.route("**/vault/lock", (route) => {
    locked = true;
    return route.fulfill({ status: 202, body: "" });
  });

  await page.goto("/");
  await page.getByRole("button", { name: "Lock", exact: true }).click();

  await expect(page.getByRole("heading", { name: "Unlock" })).toBeVisible();
  await expect(page.getByPlaceholder("Say the thing")).toHaveCount(0);
});

test("a backend without a vault shows no Lock button", async ({ page }) => {
  await page.goto("/");

  await expect(page.getByPlaceholder("Say the thing")).toBeVisible();
  await expect(page.getByRole("button", { name: "Lock", exact: true })).toHaveCount(0);
});

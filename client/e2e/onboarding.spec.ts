import { expect, test } from "@playwright/test";

function startOnboarding(page: import("@playwright/test").Page) {
  return page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Start onboarding", exact: true }).click();
}

test("a cold open is an ordinary empty session", async ({ page }) => {
  await page.goto("/");

  await expect(page.getByRole("banner").getByText(/^Reachable \d\d:\d\d$/)).toBeVisible();
  await expect(page.getByText("Say the thing.")).toBeVisible();
  await expect(page.getByText("Hi, I'm Milo.")).toHaveCount(0);
});

test("Start onboarding opens a session in which the assistant speaks first", async ({ page }) => {
  await page.goto("/");
  await startOnboarding(page);

  await expect(page.getByText("Hi, I'm Milo.")).toBeVisible();
});

test("a reply in the Onboarding session answers the user, and the opening message stays", async ({ page }) => {
  await page.goto("/");
  await startOnboarding(page);
  await expect(page.getByText("Hi, I'm Milo.")).toBeVisible();
  await page.getByPlaceholder("Say the thing").fill("I'm Julius");
  await page.getByRole("button", { name: "Send" }).click();

  await expect(page.getByText("Stored.")).toHaveCount(1, { timeout: 20_000 });
  await expect(page.getByText("Hi, I'm Milo.")).toHaveCount(1);
});

test("the opening message shows its four limitations as a list", async ({ page }) => {
  await page.goto("/");
  await startOnboarding(page);

  const limitations = page.getByRole("list").filter({ hasText: "I can't delete what you tell me myself." });
  await expect(limitations.getByRole("listitem")).toHaveCount(4);
});

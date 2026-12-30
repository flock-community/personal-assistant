import { expect, test } from "@playwright/test";

// Scheduled tasks on the Features page (ADR 0040, ADR 0069), against the fake backend.
test.use({ viewport: { width: 1280, height: 800 } });

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/features-reset");
});

test("Scheduled tasks are off with the mail source off and no Latest developments yet, and Run now says why it did not start", async ({
  page,
}) => {
  await page.request.post("/__dev/backend/features-reset");
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Features/ }).click();
  const features = page.getByRole("article", { name: "Features" });
  const installed = features.getByRole("navigation", {
    name: "Installed Features",
  });

  await expect(
    installed.getByRole("switch", { name: "Scheduled tasks", exact: true }),
  ).not.toBeChecked();
  await installed.getByRole("button", { name: /^Scheduled tasks/ }).click();
  const detail = features.getByRole("region", { name: "Scheduled tasks" });
  await expect(detail).toContainText("No Latest developments yet.");

  await detail.getByRole("tab", { name: "Settings", exact: true }).click();
  await detail.getByRole("button", { name: "Edit: Latest developments" }).click();
  await expect(
    detail.getByRole("switch", { name: "Read the newest inbox mails" }),
  ).not.toBeChecked();
  await detail.getByRole("button", { name: "Run now: Latest developments" }).click();

  await expect(detail).toContainText(
    "Latest developments did not run: there is nothing to read, no Vault, calendar or mail.",
  );
  await expect(
    page
      .getByRole("navigation", { name: "Sessions" })
      .getByRole("button", { name: "Suggestions" }),
  ).toHaveCount(0);
});

test("Scheduled tasks joins the menu while it is on, and its address says when it is off", async ({ page }) => {
  await page.request.post("/__dev/backend/features-reset");
  await page.goto("/#/scheduled");
  const menu = page.getByRole("navigation", { name: "Sessions" });
  const view = page.getByRole("article", { name: "Scheduled tasks" });

  await expect(view).toContainText("Scheduled tasks are off");
  await expect(menu.getByRole("button", { name: /^Scheduled tasks/ })).toHaveCount(0);

  await view.getByRole("button", { name: "Turn on" }).click();
  await expect(view.getByRole("heading", { name: /^Your tasks/ })).toBeVisible();
  await expect(menu.getByRole("button", { name: /^Scheduled tasks/ })).toHaveAttribute("aria-current", "page");
  expect(page.url()).toContain("#/scheduled");

  await menu.getByRole("button", { name: /^Calendar/ }).click();
  await page.locator("body").press("g");
  await page.locator("body").press("r");
  await expect(view).toBeVisible();

  await view.getByRole("button", { name: "Open in Features" }).click();
  const detail = page.getByRole("article", { name: "Features" }).getByRole("region", { name: "Scheduled tasks" });
  await detail.getByRole("button", { name: "Disable" }).click();
  await expect(menu.getByRole("button", { name: /^Scheduled tasks/ })).toHaveCount(0);
});

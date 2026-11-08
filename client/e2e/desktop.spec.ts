import { expect, test, type Page } from "@playwright/test";

type Fake = { calls: string[]; updateAvailable: boolean };

async function asDesktopApp(page: Page, updateAvailable: boolean) {
  await page.addInitScript((updateAvailable) => {
    const fake: Fake = { calls: [], updateAvailable };
    Object.assign(window, {
      __fake: fake,
      __TAURI__: {
        core: {
          invoke: async (command: string) => {
            fake.calls.push(command);
            return command === "update_available" ? fake.updateAvailable : null;
          },
        },
      },
    });
  }, updateAvailable);
}

const calls = (page: Page) => page.evaluate(() => (window as unknown as { __fake: Fake }).__fake.calls);

test("the browser shows neither Update nor Restart", async ({ page }) => {
  await page.goto("/");
  const banner = page.getByRole("banner");
  await expect(banner.getByRole("button", { name: /Theme/ })).toBeVisible();
  await expect(banner.getByRole("button", { name: /^(Update|Restart)$/ })).toHaveCount(0);
});

test("the desktop app offers Restart when there is nothing to pull", async ({ page }) => {
  await asDesktopApp(page, false);
  await page.goto("/");
  await page.getByRole("banner").getByRole("button", { name: "Restart" }).click();
  await expect.poll(() => calls(page)).toContain("relaunch");
});

test("the desktop app offers Update in the same place when its upstream has new commits", async ({ page }) => {
  await asDesktopApp(page, true);
  await page.goto("/");
  const banner = page.getByRole("banner");
  await banner.getByRole("button", { name: "Update" }).click();
  await expect.poll(() => calls(page)).toContain("update");
  await expect(banner.getByRole("button", { name: "Restart" })).toHaveCount(0);
});

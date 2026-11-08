import { expect, test, type Page } from "@playwright/test";

type Fake = { calls: string[]; updateAvailable: boolean; upstreamAhead: boolean; relaunchPending: boolean; checkFails: boolean };
type Options = Partial<Omit<Fake, "calls">>;

async function asDesktopApp(page: Page, options: Options = {}) {
  await page.addInitScript((options) => {
    const fake: Fake = { calls: [], updateAvailable: false, upstreamAhead: false, relaunchPending: false, checkFails: false, ...options };
    Object.assign(window, {
      __fake: fake,
      __TAURI__: {
        core: {
          invoke: async (command: string) => {
            fake.calls.push(command);
            if (command === "check_for_updates" && fake.checkFails) throw new Error("Command check_for_updates not found");
            if (command === "check_for_updates") fake.updateAvailable = fake.upstreamAhead;
            if (command === "update_available" || command === "check_for_updates") return fake.updateAvailable;
            return command === "relaunch_pending" ? fake.relaunchPending : null;
          },
        },
      },
    });
  }, options);
}

const calls = (page: Page) => page.evaluate(() => (window as unknown as { __fake: Fake }).__fake.calls);

test("the browser shows neither Update nor Restart", async ({ page }) => {
  await page.goto("/");
  const banner = page.getByRole("banner");
  await expect(banner.getByRole("button", { name: /Theme/ })).toBeVisible();
  await expect(banner.getByRole("button", { name: /^(Update|Restart)$/ })).toHaveCount(0);
});

test("the desktop app hides Restart until a rebuilt app is waiting", async ({ page }) => {
  await asDesktopApp(page);
  await page.goto("/");
  const banner = page.getByRole("banner");
  await expect(banner.getByRole("button", { name: "Update" })).toBeVisible();
  await expect(banner.getByRole("button", { name: "Restart" })).toHaveCount(0);
});

test("the desktop app offers Restart when a rebuilt app is waiting", async ({ page }) => {
  await asDesktopApp(page, { relaunchPending: true });
  await page.goto("/");
  await page.getByRole("banner").getByRole("button", { name: "Restart" }).click();
  await expect.poll(() => calls(page)).toContain("relaunch");
});

test("Update checks for updates when none is known, and updates once one is found", async ({ page }) => {
  await asDesktopApp(page, { upstreamAhead: true });
  await page.goto("/");
  await page.getByRole("banner").getByRole("button", { name: "Update" }).click();
  await expect.poll(() => calls(page)).toEqual(expect.arrayContaining(["check_for_updates", "update"]));
});

test("Update says so when the checkout is up to date", async ({ page }) => {
  await asDesktopApp(page);
  await page.goto("/");
  const banner = page.getByRole("banner");
  await banner.getByRole("button", { name: "Update" }).click();
  await expect(banner.getByRole("status")).toHaveText("Up to date");
  expect(await calls(page)).not.toContain("update");
});

test("Update still updates when the check fails", async ({ page }) => {
  await asDesktopApp(page, { checkFails: true });
  await page.goto("/");
  await page.getByRole("banner").getByRole("button", { name: "Update" }).click();
  await expect.poll(() => calls(page)).toContain("update");
});

test("the desktop app offers Update when its upstream has new commits", async ({ page }) => {
  await asDesktopApp(page, { updateAvailable: true });
  await page.goto("/");
  await page.getByRole("banner").getByRole("button", { name: "Update" }).click();
  await expect.poll(() => calls(page)).toContain("update");
  expect(await calls(page)).not.toContain("check_for_updates");
});

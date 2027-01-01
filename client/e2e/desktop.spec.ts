import { expect, test, type Page, type Route } from "@playwright/test";
import type { DesktopState } from "../src/ui/desktop";
import type { CheckOutcome } from "../src/ui/DesktopUpdate";

type Fake = DesktopState & { calls: string[]; upstreamAhead: boolean; checkFails: boolean; saveFails: boolean; hold: Promise<void> };
type Options = Partial<Omit<Fake, "calls">>;

/** Stands in for the desktop app's control endpoint, which `vite preview` proxies at /desktop. */
async function asDesktopApp(page: Page, options: Options = {}) {
  const fake: Fake = {
    calls: [],
    updateAvailable: false,
    relaunchPending: false,
    busy: null,
    upstreamAhead: false,
    checkFails: false,
    saveFails: false,
    channel: "stable",
    version: { name: "v0.1.0 + 12 commits", released: false },
    hold: Promise.resolve(),
    ...options,
  };
  const json = (route: Route, body: unknown) => route.fulfill({ contentType: "application/json", body: JSON.stringify(body) });
  await page.route("**/desktop/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace("/desktop/", "");
    const { updateAvailable, restoresFrom, relaunchPending, busy, channel, version } = fake;
    if (request.method() === "GET") return json(route, { updateAvailable, restoresFrom, relaunchPending, busy, channel, version });
    fake.calls.push(path);
    if (request.headers()["x-desktop-control"] !== "1") return route.fulfill({ status: 403 });
    if (path === "check") {
      await fake.hold;
      const outcome: CheckOutcome = fake.checkFails ? "failed" : fake.upstreamAhead ? "available" : "current";
      fake.updateAvailable = outcome === "available";
      return json(route, { outcome });
    }
    if (path.startsWith("channel/")) {
      if (fake.saveFails) return route.fulfill({ status: 500 });
      fake.channel = path === "channel/latest" ? "latest" : "stable";
      fake.updateAvailable = fake.channel === "latest" && fake.upstreamAhead;
      return json(route, { updateAvailable: fake.updateAvailable, relaunchPending, busy, channel: fake.channel, version });
    }
    if (path === "update") fake.busy = "Pulling the latest sources and building them";
    return route.fulfill({ status: 202 });
  });
  return fake;
}

const restartSection = (page: Page) => page.getByRole("region", { name: "Restart" });
const restarting = (page: Page) => restartSection(page).getByRole("button", { name: "Restarting…" });

async function openRestart(page: Page) {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  return restartSection(page).getByRole("button", { name: "Restart" });
}

test("the browser without the desktop app shows neither Update nor Restart", async ({ page }) => {
  await page.goto("/");
  const banner = page.getByRole("banner");
  await expect(banner.getByRole("button", { name: /Theme/ })).toBeVisible();
  await expect(banner.getByRole("button", { name: /^(Update|Restart)$/ })).toHaveCount(0);
});

test("Restart restarts the stack when no rebuilt app is waiting", async ({ page }) => {
  const fake = await asDesktopApp(page);
  const restart = await openRestart(page);
  await restart.click();
  await expect.poll(() => fake.calls).toContain("restart");
  expect(fake.calls).not.toContain("relaunch");
  await expect(restarting(page)).toHaveAttribute("aria-busy", "true");
});

test("Restart relaunches the app when a rebuilt app is waiting", async ({ page }) => {
  const fake = await asDesktopApp(page, { relaunchPending: true });
  const restart = await openRestart(page);
  await restart.click();
  await expect.poll(() => fake.calls).toContain("relaunch");
  await expect(restarting(page)).toHaveAttribute("aria-busy", "true");
});

test("a phone restarts from the settings, and the header has no Restart", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  const fake = await asDesktopApp(page);
  await page.goto("/");
  const banner = page.getByRole("banner");
  await expect(banner.getByRole("button", { name: "Update" })).toBeVisible();
  await expect(banner.getByRole("button", { name: "Restart" })).toHaveCount(0);
  await banner.getByRole("button", { name: "Settings" }).click();
  await restartSection(page).getByRole("button", { name: "Restart" }).click();
  await expect.poll(() => fake.calls).toContain("restart");
});

test("Restart is there for an app built before the channels", async ({ page }) => {
  await asDesktopApp(page, { channel: undefined, relaunchPending: true });
  await expect(await openRestart(page)).toBeVisible();
  await expect(page.getByRole("region", { name: "Updates" })).toHaveCount(0);
});

test("a restart holds Update, and the client reloads once it is over, also after leaving the settings", async ({ page }) => {
  const fake = await asDesktopApp(page);
  await (await openRestart(page)).click();
  await expect(restarting(page)).toBeVisible();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  await expect(restartSection(page)).toHaveCount(0);
  await expect(page.getByRole("banner").getByRole("button", { name: "Update" })).toHaveAttribute("aria-disabled", "true");
  const polled = page.waitForResponse("**/desktop/state");
  fake.busy = "Restarting";
  await polled;
  const reloaded = page.waitForEvent("load");
  fake.busy = null;
  await reloaded;
});

test("Update checks for updates when none is known, and updates once one is found", async ({ page }) => {
  const fake = await asDesktopApp(page, { upstreamAhead: true });
  await page.goto("/");
  const update = page.getByRole("banner").getByRole("button", { name: "Update" });
  await update.click();
  await expect.poll(() => fake.calls).toContain("check");
  expect(fake.calls).not.toContain("update");
  await expect(update).toHaveAttribute("title", /Get the newest release/);
  await update.click();
  await expect.poll(() => fake.calls).toContain("update");
});

test("a check says what it found", async ({ page }) => {
  await asDesktopApp(page);
  await page.goto("/");
  await page.getByRole("banner").getByRole("button", { name: "Update" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Up to date" })).toBeAttached();
});

test("a failed check says so", async ({ page }) => {
  await asDesktopApp(page, { checkFails: true });
  await page.goto("/");
  const update = page.getByRole("banner").getByRole("button", { name: "Update" });
  await update.click();
  await expect(page.getByRole("status").filter({ hasText: "Check failed" })).toBeAttached();
  await expect(update).toHaveAttribute("title", /log says why/);
});

test("the outline runs only while a check runs", async ({ page }) => {
  let release = () => {};
  const hold = new Promise<void>((resolve) => (release = resolve));
  await asDesktopApp(page, { hold });
  await page.goto("/");
  const update = page.getByRole("banner").getByRole("button", { name: "Update" });
  await expect(update.locator(".progress-edge")).toHaveCount(0);
  await update.click();
  await expect(update.locator(".progress-edge")).toHaveCount(1);
  await expect(update).toHaveAttribute("aria-busy", "true");
  release();
  await expect(update.locator(".progress-edge")).toHaveCount(0);
});

test("Update runs the update and shows the outline while the app is busy", async ({ page }) => {
  const fake = await asDesktopApp(page, { updateAvailable: true });
  await page.goto("/");
  const update = page.getByRole("banner").getByRole("button", { name: "Update" });
  await update.click();
  await expect.poll(() => fake.calls).toContain("update");
  expect(fake.calls).not.toContain("check");
  const updating = page.getByRole("banner").getByRole("button", { name: "Updating…" });
  await expect(updating.locator(".progress-edge")).toHaveCount(1);
  await expect(updating).toHaveAttribute("title", /Pulling the latest sources/);
});

test("the client reloads once an update it started is over", async ({ page }) => {
  const fake = await asDesktopApp(page, { updateAvailable: true });
  await page.goto("/");
  await page.getByRole("banner").getByRole("button", { name: "Update" }).click();
  await expect.poll(() => fake.calls).toContain("update");
  await expect(page.getByRole("banner").getByRole("button", { name: "Updating…" })).toHaveAttribute("aria-busy", "true");
  const reloaded = page.waitForEvent("load");
  fake.busy = null;
  fake.updateAvailable = false;
  await reloaded;
});

test("Settings switches the update channel, and the Update button follows at once", async ({ page }) => {
  const fake = await asDesktopApp(page, { upstreamAhead: true });
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  const updates = page.getByRole("region", { name: "Updates" });
  const stable = updates.getByRole("button", { name: "Stable", exact: true });
  const latest = updates.getByRole("button", { name: "Latest", exact: true });
  await expect(stable).toHaveAttribute("aria-pressed", "true");
  await expect(updates).toContainText("v0.1.0 + 12 commits");
  await expect(updates.getByRole("status")).toHaveText("You'll move to Stable at the next release.");

  await latest.click();
  await expect(latest).toHaveAttribute("aria-pressed", "true");
  await expect(updates.getByRole("status")).toBeEmpty();
  expect(fake.calls).toEqual(["channel/latest"]);
  const update = page.getByRole("banner").getByRole("button", { name: "Update" });
  await expect(update).toHaveAttribute("title", /Get the newest changes/);

  await stable.click();
  await expect(stable).toHaveAttribute("aria-pressed", "true");
  await expect(update).toHaveAttribute("title", "Check for updates now");
});

test("Update asks first when it puts the data from before a test drive back", async ({ page }) => {
  const fake = await asDesktopApp(page, { updateAvailable: true, restoresFrom: 1_798_821_600 });
  await page.goto("/");
  const update = page.getByRole("banner").getByRole("button", { name: "Update" });
  await update.click();
  const dialog = page.getByRole("dialog", { name: "Put your data back?" });
  await expect(dialog).toContainText("1 January");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toHaveCount(0);
  expect(fake.calls).toEqual([]);

  await update.click();
  await dialog.getByRole("button", { name: "Update" }).click();
  await expect.poll(() => fake.calls).toEqual(["update"]);
});

test("a channel that could not be saved says so and keeps the old one", async ({ page }) => {
  await asDesktopApp(page, { saveFails: true });
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  const updates = page.getByRole("region", { name: "Updates" });
  await updates.getByRole("button", { name: "Latest", exact: true }).click();
  await expect(updates.getByRole("alert")).toContainText("try again");
  await expect(updates.getByRole("button", { name: "Stable", exact: true })).toHaveAttribute("aria-pressed", "true");
});

test("Settings has no Updates or Restart without the desktop app", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("article", { name: "Settings" }).getByRole("form", { name: "Settings", exact: true })).toBeVisible();
  await expect(page.getByRole("region", { name: "Updates" })).toHaveCount(0);
  await expect(restartSection(page)).toHaveCount(0);
});

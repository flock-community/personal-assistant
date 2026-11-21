import { expect, test, type Page, type Route } from "@playwright/test";
import type { CheckOutcome, DesktopState } from "../src/ui/DesktopUpdate";

type Fake = DesktopState & { calls: string[]; upstreamAhead: boolean; checkFails: boolean; hold: Promise<void> };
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
    hold: Promise.resolve(),
    ...options,
  };
  const json = (route: Route, body: unknown) => route.fulfill({ contentType: "application/json", body: JSON.stringify(body) });
  await page.route("**/desktop/*", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace("/desktop/", "");
    if (request.method() === "GET") return json(route, { updateAvailable: fake.updateAvailable, relaunchPending: fake.relaunchPending, busy: fake.busy });
    fake.calls.push(path);
    if (request.headers()["x-desktop-control"] !== "1") return route.fulfill({ status: 403 });
    if (path === "check") {
      await fake.hold;
      const outcome: CheckOutcome = fake.checkFails ? "failed" : fake.upstreamAhead ? "available" : "current";
      fake.updateAvailable = outcome === "available";
      return json(route, { outcome });
    }
    if (path === "update") fake.busy = "Pulling the latest sources and building them";
    return route.fulfill({ status: 202 });
  });
  return fake;
}

test("the browser without the desktop app shows neither Update nor Restart", async ({ page }) => {
  await page.goto("/");
  const banner = page.getByRole("banner");
  await expect(banner.getByRole("button", { name: /Theme/ })).toBeVisible();
  await expect(banner.getByRole("button", { name: /^(Update|Restart)$/ })).toHaveCount(0);
});

test("Restart restarts the stack when no rebuilt app is waiting", async ({ page }) => {
  const fake = await asDesktopApp(page);
  await page.goto("/");
  const restart = page.getByRole("banner").getByRole("button", { name: "Restart" });
  await restart.click();
  await expect.poll(() => fake.calls).toContain("restart");
  expect(fake.calls).not.toContain("relaunch");
  await expect(restart).toHaveAttribute("aria-busy", "true");
});

test("Restart relaunches the app when a rebuilt app is waiting", async ({ page }) => {
  const fake = await asDesktopApp(page, { relaunchPending: true });
  await page.goto("/");
  const restart = page.getByRole("banner").getByRole("button", { name: "Restart" });
  await restart.click();
  await expect.poll(() => fake.calls).toContain("relaunch");
  await expect(restart).toHaveAttribute("aria-busy", "true");
});

test("Update checks for updates when none is known, and updates once one is found", async ({ page }) => {
  const fake = await asDesktopApp(page, { upstreamAhead: true });
  await page.goto("/");
  const update = page.getByRole("banner").getByRole("button", { name: "Update" });
  await update.click();
  await expect.poll(() => fake.calls).toContain("check");
  expect(fake.calls).not.toContain("update");
  await expect(update).toHaveAttribute("title", /Pull the latest sources/);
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

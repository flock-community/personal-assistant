import { expect, test } from "@playwright/test";

const statusView = new URL("../../desktop/ui/index.html", import.meta.url).href;
const clientCss = ["page", "panel", "ink", "accent", "reactor"];

/** What the client hands the desktop app's `set_theme`, and the colours the client shows. */
type Sent = { theme: string; look: { scheme: string; colors: Record<string, string> } };
type Tauri = { __TAURI__: { core: { invoke: (command: string, args?: unknown) => Promise<unknown> } } };

// The app is built apart from the client, so after an update the client can have a theme the app does not know.
for (const known of [true, false]) {
  test(`the desktop status view takes the colours of a theme the app ${known ? "knows" : "does not know"}`, async ({ page }) => {
    await page.addInitScript(() => {
      localStorage.setItem("theme", "gilded");
      const calls: unknown[] = [];
      Object.assign(window, { calls, __TAURI__: { core: { invoke: async (_: string, args: unknown) => void calls.push(args) } } });
    });
    await page.goto("/");
    await expect.poll(() => page.evaluate(() => (window as unknown as { calls: unknown[] }).calls.length)).toBeGreaterThan(0);
    const sent = await page.evaluate(() => (window as unknown as { calls: Sent[] }).calls.at(-1)!);
    const theme = known ? sent.theme : "a-later-theme";

    const view = await page.context().newPage();
    await view.addInitScript(
      (status) => {
        (window as unknown as Tauri).__TAURI__ = { core: { invoke: async (command) => (command === "status" ? status : null) } };
      },
      { ...sent, theme, phase: "running", detail: "", assistant_up: false, log_path: "", quit_question: true, log: [] },
    );
    await view.goto(statusView);
    await expect(view.locator("html")).toHaveAttribute("data-theme", theme);
    for (const name of clientCss) {
      const color = (target: typeof page, property: string) =>
        target.evaluate((property) => getComputedStyle(document.documentElement).getPropertyValue(property).trim(), property);
      expect(await color(view, `--${name}`), name).toBe(await color(page, `--color-${name}`));
    }
    expect(await view.evaluate(() => getComputedStyle(document.documentElement).colorScheme)).toBe("light");
  });
}

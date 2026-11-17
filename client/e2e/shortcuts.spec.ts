import { expect, test, type Page } from "@playwright/test";
import type { MenuCommand } from "../src/ui/shortcuts";

/** What the desktop app's Chat menu does for its items (desktop/src-tauri/src/main.rs). */
async function menu(page: Page, command: MenuCommand) {
  await page.evaluate((detail) => window.dispatchEvent(new CustomEvent("pa:shortcut", { detail })), command);
}

async function send(page: Page, text: string) {
  await page.getByPlaceholder("Say the thing").fill(text);
  await page.getByRole("button", { name: "Send" }).click();
}

const mod = process.platform === "darwin" ? "Meta" : "Control";

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/0");
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/1500");
});

test("the palette opens from the menu, runs the chosen action, and closes on ⌘K or Esc", async ({ page }) => {
  await menu(page, "palette");
  const palette = page.getByRole("dialog", { name: "Command palette" });
  await expect(palette.getByRole("option", { name: /Mail/ })).toBeVisible();

  await palette.getByRole("combobox").fill("note");
  await expect(palette.getByRole("option")).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expect(palette).toHaveCount(0);
  await expect(page.getByRole("article", { name: "Notebook" })).toBeVisible();

  await menu(page, "palette");
  await expect(palette).toBeVisible();
  await menu(page, "palette");
  await expect(palette).toHaveCount(0);

  await menu(page, "palette");
  await page.keyboard.press("Escape");
  await expect(palette).toHaveCount(0);
});

test("the Calendar and Settings items open their pages", async ({ page }) => {
  await menu(page, "calendar");
  await expect(page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Calendar" })).toHaveAttribute("aria-pressed", "true");
  await menu(page, "settings");
  await expect(page.getByRole("banner").getByRole("button", { name: "Settings" })).toHaveAttribute("aria-pressed", "true");
});

test("New Chat starts a Session, and Mod+1…9 and Mod+Shift+[ ] move between them", async ({ page }) => {
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  await send(page, "Help me choose a bike");
  await expect(page.getByText("Stored.")).toHaveCount(1);
  await menu(page, "new-chat");
  await expect(page.getByRole("main").getByText("Help me choose a bike")).toHaveCount(0);
  await send(page, "Plan the garden");
  await expect(page.getByText("Stored.")).toHaveCount(1);
  await expect(sessions.locator("[aria-current=true]")).toContainText("Plan the garden");

  await page.keyboard.press(`${mod}+Shift+BracketRight`);
  await expect(sessions.locator("[aria-current=true]")).toContainText("Help me choose a bike");
  await page.keyboard.press(`${mod}+Shift+BracketLeft`);
  await expect(sessions.locator("[aria-current=true]")).toContainText("Plan the garden");
  await page.keyboard.press(`${mod}+Digit2`);
  await expect(sessions.locator("[aria-current=true]")).toContainText("Help me choose a bike");
});

test("holding Mod shows the shortcuts in the desktop app only, until it is released", async ({ page }) => {
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  const hint = sessions.locator("kbd", { hasText: /N$/ }).first();

  await page.keyboard.down(mod);
  await page.waitForTimeout(400);
  await expect(hint).toHaveCount(0);
  await page.keyboard.up(mod);

  await page.evaluate(() => (document.documentElement.dataset.desktop = ""));
  await page.keyboard.down(mod);
  await expect(hint).toBeVisible();
  await page.keyboard.press("Shift");
  await expect(hint).toHaveCount(0);
  await page.keyboard.up(mod);
});

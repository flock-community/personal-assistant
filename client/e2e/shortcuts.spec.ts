import { expect, test, type Page } from "@playwright/test";
import type { MenuCommand } from "../src/ui/shortcuts";

/** What the desktop app's Chat menu does for its items (desktop/src-tauri/src/main.rs). */
async function menu(page: Page, command: MenuCommand) {
  await page.evaluate((detail) => window.dispatchEvent(new CustomEvent("pa:shortcut", { detail })), command);
}

async function send(page: Page, text: string) {
  await page.getByPlaceholder(/^Message/).fill(text);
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

test("in the browser the keys themselves open the palette and close it again", async ({ page }) => {
  await page.goto("/");
  await page.getByPlaceholder(/^Message/).click();
  const palette = page.getByRole("dialog", { name: "Command palette" });
  await page.keyboard.press("ControlOrMeta+k");
  await expect(palette).toBeVisible();
  await page.keyboard.press("ControlOrMeta+k");
  await expect(palette).toHaveCount(0);
});

test("the Calendar and Settings items open their pages", async ({ page }) => {
  await menu(page, "calendar");
  await expect(page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Calendar" })).toHaveAttribute("aria-current", "page");
  await menu(page, "settings");
  await expect(page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" })).toHaveAttribute("aria-current", "page");
});

test("the Settings row opens the settings, and a second click goes back to the chat", async ({ page }) => {
  const row = page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" });
  const settings = page.getByRole("article", { name: "Settings" });

  await row.click();
  await expect(settings).toBeVisible();
  await expect(page).toHaveURL(/#\/settings$/);

  await row.click();
  await expect(settings).toHaveCount(0);
  await expect(page.getByPlaceholder(/^Message/)).toBeVisible();
  await expect(page).not.toHaveURL(/#/);
  await expect(row).not.toHaveAttribute("aria-current", "page");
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
  const hint = sessions.locator("kbd.shortcut-hint", { hasText: /N$/ }).first();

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

test("in the browser the page reads the menu's keys itself, and ⇧⌘T opens Tasks", async ({ page }) => {
  const palette = page.getByRole("dialog", { name: "Command palette" });
  await expect(page.getByPlaceholder(/^Message/)).toBeVisible();
  await page.keyboard.press(`${mod}+KeyK`);
  await expect(palette).toBeVisible();
  await page.keyboard.press(`${mod}+KeyK`);
  await expect(palette).toHaveCount(0);

  await page.keyboard.press(`${mod}+Shift+KeyM`);
  await expect(page.getByRole("banner").getByRole("heading", { level: 1 })).toHaveText("Mail");
  await page.keyboard.press(`${mod}+Shift+KeyT`);
  await expect(page.getByRole("article", { name: "Tasks" })).toBeVisible();
  await expect(page).toHaveURL(/#\/tasks$/);
  await page.keyboard.press(`${mod}+Comma`);
  await expect(page.getByRole("article", { name: "Settings" })).toBeVisible();
  await expect(page).toHaveURL(/#\/settings$/);
});

test("the desktop app leaves the menu's keys to the menu", async ({ page }) => {
  await page.evaluate(() => (document.documentElement.dataset.desktop = ""));
  await page.keyboard.press(`${mod}+KeyK`);
  await page.waitForTimeout(200);
  await expect(page.getByRole("dialog", { name: "Command palette" })).toHaveCount(0);
  // Tasks is not on the menu: the page reads ⇧⌘T in the desktop app too.
  await page.keyboard.press(`${mod}+Shift+KeyT`);
  await expect(page.getByRole("article", { name: "Tasks" })).toBeVisible();
});

test("the view rows show their keys, open their view once, and the Session row leads back to the chat", async ({ page }) => {
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  await expect(sessions.getByRole("button", { name: "Tasks" }).locator("kbd")).toBeVisible();
  const heading = page.getByRole("banner").getByRole("heading", { level: 1 });
  await expect(heading).toHaveText("New session");

  await sessions.getByRole("button", { name: "Calendar" }).click();
  await expect(sessions.getByRole("button", { name: "Calendar" })).toHaveAttribute("aria-current", "page");
  await expect(heading).toHaveText("Calendar");
  await sessions.getByRole("button", { name: "Calendar" }).click();
  await expect(heading).toHaveText("Calendar");
  await expect(page.locator(".app")).toHaveAttribute("data-view-open", "true");

  await sessions.locator("[aria-current=true]").getByRole("button").first().click();
  await expect(heading).toHaveText("New session");
  await expect(page.locator(".app")).not.toHaveAttribute("data-view-open");
});

test("the palette ranks labels that start with the query first, moves with Home and End, and gives the focus back", async ({ page }) => {
  const search = page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Search" });
  await search.click();
  const palette = page.getByRole("dialog", { name: "Command palette" });
  const box = palette.getByRole("combobox");
  await expect(box).toHaveAttribute("aria-keyshortcuts", /\+K$/);
  await box.fill("se");
  await expect(palette.getByRole("option").first()).toHaveText(/^Settings/);
  await page.keyboard.press("End");
  await expect(palette.getByRole("option").last()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Home");
  await expect(palette.getByRole("option").first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Escape");
  await expect(palette).toHaveCount(0);
  await expect(search).toBeFocused();
});

test("a view's address opens it on load", async ({ page }) => {
  // A load of its own, not a hash change on the page of beforeEach.
  await page.goto("about:blank");
  await page.goto("/#/calendar");
  await expect(page.getByRole("banner").getByRole("heading", { level: 1 })).toHaveText("Calendar");
  await page.goto("about:blank");
  await page.goto("/#/privacy");
  await expect(page.getByRole("banner").getByRole("heading", { level: 1 })).toHaveText("Privacy");
  for (const [hash, name] of [["#/mail", "Mail"], ["#/notebook", "Notebook"], ["#/erase", "Erase"]] as const) {
    await page.goto("about:blank");
    await page.goto(`/${hash}`);
    await expect(page.getByRole("banner").getByRole("heading", { level: 1 })).toHaveText(name);
    await expect(page).toHaveURL(new RegExp(`${hash}$`));
  }
});

test("in the browser G, then a letter, opens a view, / goes to the composer from the chat only, and keys typed in a field stay text", async ({ page }) => {
  const composer = page.getByRole("form", { name: "Composer" }).getByRole("textbox");
  await expect(composer).toBeVisible();
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  await expect(sessions.getByRole("button", { name: "Tasks" }).locator("kbd")).toHaveText("G T");
  await expect(sessions.getByRole("button", { name: "New session" }).locator("kbd")).toHaveCount(0);

  await composer.fill("");
  await composer.press("g");
  await composer.press("t");
  await expect(composer).toHaveValue("gt");
  await expect(page.getByRole("article", { name: "Tasks" })).toHaveCount(0);

  await composer.blur();
  await page.keyboard.press("g");
  await page.keyboard.press("t");
  await expect(page.getByRole("article", { name: "Tasks" })).toBeVisible();
  // Again: the keys go to the view, not away from it.
  await page.keyboard.press("g");
  await page.keyboard.press("t");
  await expect(page.getByRole("article", { name: "Tasks" })).toBeVisible();

  // Inside a view "/" is the view's: Tasks has none, so it stays.
  await page.keyboard.press("/");
  await expect(page.getByRole("article", { name: "Tasks" })).toBeVisible();

  await sessions.locator("[aria-current=true]").getByRole("button").first().click();
  await expect(page.getByRole("article", { name: "Tasks" })).toHaveCount(0);
  await composer.blur();
  await page.keyboard.press("/");
  await expect(composer).toBeFocused();
  await expect(composer).toHaveValue("gt");
});

test("/ in Mail goes to the Mail search and Mail stays open", async ({ page }) => {
  // The cold open puts the focus in the composer, where G is text.
  await page.getByRole("form", { name: "Composer" }).getByRole("textbox").blur();
  await page.keyboard.press("g");
  await page.keyboard.press("m");
  const heading = page.getByRole("banner").getByRole("heading", { level: 1 });
  await expect(heading).toHaveText("Mail");
  await page.keyboard.press("/");
  await expect(page.getByRole("searchbox", { name: "Search mail" })).toBeFocused();
  await expect(heading).toHaveText("Mail");
});

test("G T in Mail opens Tasks, and Mail's own keys skip the keys of the sequence", async ({ page }) => {
  await page.getByRole("form", { name: "Composer" }).getByRole("textbox").blur();
  await page.keyboard.press("g");
  await page.keyboard.press("m");
  const mail = page.getByRole("region", { name: "Mail" });
  await expect(mail.getByRole("button", { name: /Viewing on Thursday/ })).toBeVisible();
  await page.keyboard.press("g");
  await page.keyboard.press("t");
  await expect(page.getByRole("article", { name: "Tasks" })).toBeVisible();
  await expect(page.getByRole("banner").getByRole("heading", { level: 1 })).toHaveText("Tasks");
});

test("a view takes the focus when it opens, and the skip link goes to it", async ({ page }) => {
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  await sessions.getByRole("button", { name: "Tasks" }).click();
  const tasks = page.getByRole("article", { name: "Tasks" });
  await expect(tasks).toBeFocused();

  await page.keyboard.press("g");
  await page.keyboard.press("n");
  await expect(page.getByRole("article", { name: "Notebook" })).toBeFocused();

  const skip = page.getByRole("link", { name: "Skip to content" });
  await expect(skip).not.toBeInViewport();
  await skip.focus();
  await expect(skip).toBeInViewport();
  await page.keyboard.press("Enter");
  await expect(page.locator("#main")).toBeFocused();
});

test("the palette marks the theme in use Current, as itself and not dimmed, and shows each view's keys", async ({ page }) => {
  await expect(page.getByRole("form", { name: "Composer" })).toBeVisible();
  await page.keyboard.press(`${mod}+KeyK`);
  const palette = page.getByRole("dialog", { name: "Command palette" });
  const jarvis = palette.getByRole("option", { name: /^Theme: Jarvis/ });
  await expect(jarvis).toContainText("Current");
  await expect(jarvis).toHaveAttribute("aria-disabled", "true");
  await expect(jarvis).toHaveCSS("opacity", "1");
  await expect(palette.getByRole("option", { name: /^Audit/ })).toContainText("G A");
  await expect(palette.getByRole("option", { name: /^Privacy/ })).toContainText("G P");

  // The row in use is never the active one, so Enter always runs something; Home, End and the arrows skip it.
  const box = palette.getByRole("combobox");
  await box.fill("theme");
  const selected = palette.getByRole("option", { selected: true });
  await expect(jarvis).toHaveAttribute("aria-selected", "false");
  await expect(selected).toHaveCount(1);
  await expect(selected).not.toHaveAttribute("aria-disabled", "true");
  for (const key of ["Home", "ArrowUp", "End", "ArrowDown", "Home"]) {
    await page.keyboard.press(key);
    await expect(selected).not.toHaveAttribute("aria-disabled", "true");
  }
  await page.keyboard.press("Enter");
  await expect(palette).toHaveCount(0);
});

test("the palette says so when no command matches", async ({ page }) => {
  await expect(page.getByRole("form", { name: "Composer" })).toBeVisible();
  await page.keyboard.press(`${mod}+KeyK`);
  const palette = page.getByRole("dialog", { name: "Command palette" });
  await palette.getByRole("combobox").fill("zzqx");
  await expect(palette.getByRole("option")).toHaveCount(0);
  await expect(palette.getByRole("status")).toHaveText("No matching commands");
  await palette.getByRole("combobox").fill("mail");
  await expect(palette.getByRole("status")).toHaveText("");
});

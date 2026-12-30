import { expect, test, type Page } from "@playwright/test";

const mod = process.platform === "darwin" ? "Meta" : "Control";

async function send(page: Page, text: string) {
  await page.getByPlaceholder(/^Message/).fill(text);
  await page.getByRole("button", { name: "Send" }).click();
}

function modeSwitch(page: Page) {
  return page.getByRole("button", { name: /^Mode: .*Change mode$/ });
}

async function switchEveryModeOn(page: Page) {
  const catalog = await (await page.request.get("/modes")).json();
  const modes = catalog.modes.map(({ builtIn: _builtIn, ...mode }: { builtIn: unknown }) => ({ ...mode, retired: false }));
  await page.request.put("/modes", { data: { ...catalog, modes } });
}

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/modes-reset");
  await switchEveryModeOn(page);
  await page.request.post("/__dev/backend/reply-delay/0");
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/1500");
  await page.request.post("/__dev/backend/modes-reset");
});

async function openModeSettings(page: Page) {
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  const modes = page.getByRole("form", { name: "Modes" });
  await expect(modes.getByRole("list", { name: "Modes" }).getByRole("listitem")).toHaveCount(6);
  return modes;
}

test("the prompt symbol opens the mode menu, and the message is sent in the chosen mode", async ({ page }) => {
  await expect(page.getByRole("button", { name: "Braindump" })).toHaveCount(0);
  await expect(modeSwitch(page)).toHaveAccessibleName("Mode: Sparring. Change mode");

  await modeSwitch(page).click();
  const menu = page.getByRole("menu", { name: "Mode" });
  await expect(menu.getByRole("menuitemradio")).toHaveCount(6);
  await expect(menu.getByRole("menuitemradio", { name: /Sparring/ })).toHaveAttribute("aria-checked", "true");
  await menu.getByRole("menuitemradio", { name: /Plan/ }).click();
  await expect(menu).toBeHidden();
  await expect(modeSwitch(page)).toHaveAccessibleName("Mode: Plan. Change mode");
  await expect(page.getByPlaceholder(/^Message/)).toBeFocused();

  const posted = page.waitForRequest((request) => request.url().endsWith("/messages") && request.method() === "POST");
  await send(page, "Move house by June");
  expect((await posted).postDataJSON().messages[0].mode).toBe("PLAN");

  await expect(page.locator('[data-message-mode="PLAN"]')).toContainText("Plan");
  // The session keeps the mode for the next message.
  await expect(modeSwitch(page)).toHaveAccessibleName("Mode: Plan. Change mode");
});

test("a slash command alone switches the mode without sending a message", async ({ page }) => {
  await send(page, "Hello there");
  await expect(page.getByText("Hello there")).toBeVisible();

  await send(page, "/dump");
  await expect(page.getByPlaceholder(/^Message/)).toHaveValue("");
  await expect(modeSwitch(page)).toHaveAccessibleName("Mode: Braindump. Change mode");
  await expect(page.getByText("/dump")).toHaveCount(0);

  await send(page, "passport, dentist, tyres");
  await expect(page.locator('[data-message-mode="BRAINDUMP"]')).toHaveCount(1);
  // The first message, in Sparring like a new session, names no mode.
  await expect(page.locator("[data-message-mode]")).toHaveCount(1);
});

test("the keyboard opens the menu from the field, arrow keys and Enter pick, Esc closes", async ({ page }) => {
  const field = page.getByPlaceholder(/^Message/);
  await field.focus();
  await page.keyboard.press(`${mod}+Period`);
  const menu = page.getByRole("menu", { name: "Mode" });
  await expect(menu.getByRole("menuitemradio", { name: /Sparring/ })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitemradio", { name: /Answer/ })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(modeSwitch(page)).toHaveAccessibleName("Mode: Answer. Change mode");

  await field.focus();
  await page.keyboard.press(`${mod}+Period`);
  await expect(menu).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();
  await expect(field).toBeFocused();
  await expect(modeSwitch(page)).toHaveAccessibleName("Mode: Answer. Change mode");
});

test("a session keeps its mode when the user returns to it, and a new session starts in sparring", async ({ page }) => {
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  await send(page, "/reflect");
  await send(page, "Rough day at work");
  await expect(page.locator('[data-message-mode="REFLECT"]')).toBeVisible();
  await expect(page.getByText("Stored.")).toHaveCount(1);

  await sessions.getByRole("button", { name: "New session", exact: true }).click();
  await expect(modeSwitch(page)).toHaveAccessibleName("Mode: Sparring. Change mode");

  await sessions.getByRole("button", { name: /^Rough day at work/ }).click();
  await expect(page.getByRole("main").getByText("Rough day at work")).toBeVisible();
  await expect(modeSwitch(page)).toHaveAccessibleName("Mode: Reflect. Change mode");
});

test("the user edits a mode's prompt and name in the settings, and the menu follows", async ({ page }) => {
  const modes = await openModeSettings(page);
  await modes.getByRole("button", { name: /^Braindump \// }).click();
  const braindump = modes.getByRole("group", { name: "Braindump settings" });
  await braindump.getByLabel("Prompt").fill("You file what the user says under short headings.");
  // The group is named after the Mode, so the name goes last.
  await braindump.getByLabel("Name").fill("Inbox");
  await expect(modes.getByText("Changed")).toBeVisible();

  const saved = page.waitForRequest((request) => request.url().endsWith("/modes") && request.method() === "PUT");
  await modes.getByRole("button", { name: "Save modes" }).click();
  const body = (await saved).postDataJSON();
  expect(body.modes[1]).toMatchObject({ id: "BRAINDUMP", name: "Inbox", prompt: "You file what the user says under short headings." });
  await expect(modes.getByRole("status")).toHaveText("Saved. The Modes apply from the next reply.");

  await page.getByRole("navigation", { name: "Sessions" }).locator("[aria-current=true]").getByRole("button").first().click();
  await modeSwitch(page).click();
  await expect(page.getByRole("menu", { name: "Mode" }).getByRole("menuitemradio", { name: /Inbox/ })).toBeVisible();
  await page.keyboard.press("Escape");

  await openModeSettings(page);
  await page.getByRole("button", { name: /^Inbox \// }).click();
  await page.getByRole("group", { name: "Inbox settings" }).getByRole("button", { name: "Reset to default" }).click();
  await expect(page.getByRole("group", { name: "Braindump settings" }).getByLabel("Name")).toHaveValue("Braindump");
});

test("the user adds a mode of their own and sends in it with its command", async ({ page }) => {
  const modes = await openModeSettings(page);
  await modes.getByRole("button", { name: "Add mode" }).click();
  const added = modes.getByRole("group", { name: "Mode 7 settings" });
  await expect(modes.getByRole("button", { name: "Save modes" })).toBeDisabled();
  await added.getByLabel("Symbol").fill("!");
  await added.getByLabel("Command").fill("coach");
  await added.getByLabel("Prompt").fill("You coach: cheer the user on and name one next step.");
  await added.getByLabel("Name").fill("Coach");
  await modes.getByRole("button", { name: "Save modes" }).click();
  await expect(modes.getByRole("status")).toHaveText("Saved. The Modes apply from the next reply.");
  await expect(modes.getByText("Added")).toBeVisible();

  await page.getByRole("navigation", { name: "Sessions" }).locator("[aria-current=true]").getByRole("button").first().click();
  await send(page, "/coach");
  await expect(modeSwitch(page)).toHaveAccessibleName("Mode: Coach. Change mode");
  const posted = page.waitForRequest((request) => request.url().endsWith("/messages") && request.method() === "POST");
  await send(page, "Ran 5k today");
  const mode = (await posted).postDataJSON().messages[0].mode;
  expect(mode).toMatch(/^[0-9a-f-]+$/);
  await expect(page.locator(`[data-message-mode="${mode}"]`)).toContainText("Coach");
});

test("a fresh assistant offers Sparring and Braindump, and ticking a built-in mode puts it in the menu", async ({ page }) => {
  await page.request.post("/__dev/backend/modes-reset");
  await page.reload();
  await modeSwitch(page).click();
  const menu = page.getByRole("menu", { name: "Mode" });
  await expect(menu.getByRole("menuitemradio")).toHaveCount(2);
  await page.keyboard.press("Escape");

  const modes = await openModeSettings(page);
  await expect(modes.getByRole("checkbox", { name: "Plan in the menu" })).not.toBeChecked();
  await modes.getByRole("checkbox", { name: "Plan in the menu" }).check();
  await modes.getByRole("button", { name: "Save modes" }).click();
  await expect(modes.getByRole("status")).toHaveText("Saved. The Modes apply from the next reply.");

  await page.getByRole("navigation", { name: "Sessions" }).locator("[aria-current=true]").getByRole("button").first().click();
  await modeSwitch(page).click();
  await expect(menu.getByRole("menuitemradio")).toHaveCount(3);
  await expect(menu.getByRole("menuitemradio", { name: /Plan/ })).toBeVisible();
});

test("an unticked mode leaves the menu, an unticked default passes to a ticked mode, and new sessions start in the chosen default", async ({ page }) => {
  const modes = await openModeSettings(page);
  const sparring = modes.getByRole("checkbox", { name: "Sparring in the menu" });
  await sparring.uncheck();
  await expect(modes.getByLabel("New sessions start in")).not.toHaveValue("SPARRING");
  await sparring.check();

  await modes.getByLabel("New sessions start in").selectOption("ANSWER");
  await modes.getByRole("checkbox", { name: "Plan in the menu" }).uncheck();
  await expect(modes.getByText("Off", { exact: true })).toBeVisible();
  await modes.getByRole("button", { name: "Save modes" }).click();
  await expect(modes.getByRole("status")).toHaveText("Saved. The Modes apply from the next reply.");

  await page.getByRole("navigation", { name: "Sessions" }).locator("[aria-current=true]").getByRole("button").first().click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "New session", exact: true }).first().click();
  await expect(modeSwitch(page)).toHaveAccessibleName("Mode: Answer. Change mode");
  await modeSwitch(page).click();
  const menu = page.getByRole("menu", { name: "Mode" });
  await expect(menu.getByRole("menuitemradio")).toHaveCount(5);
  await expect(menu.getByRole("menuitemradio", { name: /Plan/ })).toHaveCount(0);
  await page.keyboard.press("Escape");

  // /plan is no longer a command, so it is sent as words.
  await send(page, "/plan");
  await expect(page.getByRole("main").getByText("/plan")).toBeVisible();
});

test("a refusal from the backend is named next to its field and nothing is saved", async ({ page }) => {
  const modes = await openModeSettings(page);
  await page.route("**/modes", (route) =>
    route.request().method() === "PUT"
      ? route.fulfill({ status: 400, body: JSON.stringify({ code: "invalid-fields", description: "modes[3].prompt" }) })
      : route.continue(),
  );
  await modes.getByRole("button", { name: /^Plan \// }).click();
  await modes.getByRole("group", { name: "Plan settings" }).getByLabel("Prompt").fill("You plan, at great length.");
  await modes.getByRole("button", { name: "Save modes" }).click();

  await expect(modes.getByRole("group", { name: "Plan settings" }).getByRole("alert")).toContainText("does not fit in the assistant's standing instructions");
  await expect(modes.getByRole("alert").last()).toContainText("Not saved. Plan:");
  expect((await (await page.request.get("/modes")).json()).modes[3].prompt).toBe("You plan: turn the goal into short, ordered steps.");
});

test("the mode menu closes on a press outside, also when its switch never took focus (WebKit)", async ({ page }) => {
  await modeSwitch(page).evaluate((element) => element.dispatchEvent(new MouseEvent("click", { bubbles: true })));
  const menu = page.getByRole("menu", { name: "Mode" });
  await expect(menu).toBeVisible();
  await page.mouse.click(700, 200);
  await expect(menu).toBeHidden();
});

test("Escape from a menu opened with the switch takes the focus back to the switch", async ({ page }) => {
  await modeSwitch(page).click();
  const menu = page.getByRole("menu", { name: "Mode" });
  await expect(menu).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();
  await expect(modeSwitch(page)).toBeFocused();
});

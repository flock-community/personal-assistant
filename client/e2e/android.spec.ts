import { expect, test, type Page } from "@playwright/test";
import contract from "../src/ui/android-bridge/contract.json" with { type: "json" };
import { readFileSync } from "node:fs";

// The client inside the Android app (ADR 0044), against a bridge that takes the messages of the contract the app's own
// tests check (src/ui/android-bridge).

test.use({ viewport: { width: 1280, height: 900 } });

const phoneSettings = JSON.parse(readFileSync(new URL("../src/ui/android-bridge/phone-settings.json", import.meta.url), "utf8"));

type Call = { method: string; args: unknown[] };

/**
 * Puts the fake bridge on window before the client's first script, as the app's WebView does: an object the client
 * posts messages to. It answers as the app does for the calls that change what This phone shows.
 */
async function asAndroidApp(page: Page, settings: Record<string, unknown> = phoneSettings, listed: string[] = contract.calls, shared?: string) {
  await page.addInitScript(
    ({ global, version, listed, settings, shared }) => {
      const state = { settings, shared, calls: [] as { method: string; args: unknown[] }[] };
      (window as unknown as { __android: typeof state }).__android = state;
      const bridge = {
        onmessage: null as ((event: { data: string }) => void) | null,
        postMessage(message: string) {
          const { call, args } = JSON.parse(message) as { call: string; args: unknown[] };
          state.calls.push({ method: call, args });
          const post = (answer: object) => setTimeout(() => bridge.onmessage?.({ data: JSON.stringify(answer) }), 0);
          if (call === "hello") post({ hello: { version, calls: listed }, phone: state.settings, shared: state.shared });
          if (call === "takeShared") ((state.shared = undefined), post({ phone: state.settings }));
          if (call === "setTranscription") ((state.settings.transcription = args[0]), post({ phone: state.settings }));
          if (call === "setLanguage") ((state.settings.language = args[0]), post({ phone: state.settings }));
          if (call === "setAddress" && !String(args[0]).startsWith("https://")) post({ addressRefused: "Enter an https address." });
          if (call === "dismissVoiceNotes") ((state.settings.storedIn = []), post({ phone: state.settings }));
        },
      };
      (window as unknown as Record<string, unknown>)[global] = bridge;
    },
    { global: contract.global, version: contract.version, listed, settings, shared },
  );
}

/** Puts the bridge of an app up to 0.1.3 on window: methods that answer at once. */
async function asLegacyAndroidApp(page: Page) {
  await page.addInitScript(
    ({ global, methods, settings }) => {
      const state = { settings, calls: [] as { method: string; args: unknown[] }[] };
      (window as unknown as { __android: typeof state }).__android = state;
      const bridge: Record<string, (...args: unknown[]) => unknown> = {};
      for (const method of methods) {
        bridge[method] = (...args: unknown[]) => {
          state.calls.push({ method, args });
          if (method === "phoneSettings") return JSON.stringify(state.settings);
          return method === "setAddress" ? "" : undefined;
        };
      }
      (window as unknown as Record<string, unknown>)[global] = bridge;
    },
    { global: contract.global, methods: contract.legacy.methods, settings: phoneSettings },
  );
}

async function calls(page: Page): Promise<Call[]> {
  return page.evaluate(() => (window as unknown as { __android: { calls: Call[] } }).__android.calls);
}

async function called(page: Page, method: string): Promise<unknown[][]> {
  return (await calls(page)).filter((call) => call.method === method).map((call) => call.args);
}

const errors = new WeakMap<Page, Error[]>();

test.beforeEach(async ({ page }) => {
  const seen: Error[] = [];
  errors.set(page, seen);
  page.on("pageerror", (error) => seen.push(error));
});

test.afterEach(async ({ page }) => {
  expect(errors.get(page)?.map((error) => error.message) ?? []).toEqual([]);
});

test("in a browser the client shows none of the app's controls", async ({ page }) => {
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  // The last: the session list also holds an item named New session.
  await expect(sessions.getByRole("button", { name: "New session", exact: true }).last()).toBeVisible();
  await expect(sessions.getByRole("button", { name: "New session from a voice note" })).toHaveCount(0);

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("region", { name: "This phone" })).toHaveCount(0);
});

test("the microphone next to New session records a voice note in the app", async ({ page }) => {
  await asAndroidApp(page);
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  const microphone = sessions.getByRole("button", { name: "New session from a voice note" });
  await expect(microphone).toBeVisible();
  // Next to New session: the button just before it is New session.
  await expect(microphone.locator("xpath=preceding-sibling::button[1]")).toHaveAccessibleName("New session");

  // A new session's cold open shows the reactor: the app is told where, so its own reactor stays in place.
  await microphone.click();
  const [[place]] = (await called(page, "recordVoiceNote")) as [[{ top: number; size: number } | null]];
  const box = await page.locator(".cold-reactor").boundingBox();
  expect(place).toEqual({ top: box?.y, size: box?.width });
});

test("the client's look reaches the app, at start and when the theme changes", async ({ page }) => {
  await asAndroidApp(page);
  await page.goto("/");
  type Look = { theme: string; colors: Record<string, string> };
  const looks = async () => (await called(page, "setLook")).map(([look]) => look as Look);
  // The dev build runs effects twice (StrictMode): what counts is which themes the app was told, in order.
  const told = async () => [...new Set((await looks()).map((look) => look.theme))];
  await expect.poll(told).toEqual(["jarvis"]);
  // Every colour of the contract, as the page computed it: Jarvis's page is the near-black navy of app.css.
  const jarvis = (await looks())[0];
  expect(Object.keys(jarvis?.colors ?? {})).toEqual(contract.lookColors);
  expect(jarvis?.colors.page).toBe("#03070dff");

  await page.getByRole("banner").getByRole("button", { name: /^Theme/ }).click();
  await page.getByRole("group", { name: "Theme" }).getByRole("button", { name: "Gilded", exact: true }).click();
  await expect.poll(told).toEqual(["jarvis", "gilded"]);
  const gilded = (await looks()).at(-1);
  expect(gilded?.colors.page).toBe("#f4f5f7ff");
  expect(Object.keys(gilded?.colors ?? {})).toEqual(contract.lookColors);
});

test("the assistant's name reaches the app, at start and when it is renamed", async ({ page }) => {
  await asAndroidApp(page);
  await page.goto("/");
  const told = async () => [...new Set((await called(page, "setAssistantName")).map(([name]) => name))];
  await expect.poll(told).toEqual(["Milo"]);

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  const assistant = page.getByRole("article", { name: "Settings" }).getByRole("region", { name: "Assistant" });
  await assistant.getByLabel("Assistant name").fill("Sam");
  await assistant.getByRole("button", { name: "Rename" }).click();
  await expect.poll(told).toEqual(["Milo", "Sam"]);
  await page.request.put("/assistant/name", { data: { name: "Milo" } });
});

test("This phone shows the app's settings and changes them through the app", async ({ page }) => {
  await asAndroidApp(page, { ...phoneSettings, transcription: "laptop" });
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  const phone = page.getByRole("region", { name: "This phone" });

  await expect(phone.getByLabel("Address of the assistant")).toHaveValue("https://laptop.tailnet.ts.net");
  await expect(phone).toContainText("2 voice notes are waiting on this phone.");
  await expect(phone).toContainText("1 voice note needs you on the Voice notes tab.");
  await expect(phone.getByRole("group", { name: "Language" })).toHaveCount(0);
  await expect.poll(() => called(page, "checkSpeechPack")).not.toEqual([]);

  // The app saves the choice and fires its event; the section reads the settings again.
  await phone.getByRole("button", { name: "On this phone" }).click();
  await expect.poll(() => called(page, "setTranscription")).toEqual([["phone"]]);
  const language = phone.getByRole("group", { name: "Language" });
  await expect(language.getByRole("button", { name: "English" })).toHaveAttribute("aria-pressed", "true");
  await language.getByRole("button", { name: "Nederlands" }).click();
  await expect.poll(() => called(page, "setLanguage")).toEqual([["nl-NL"]]);
  await expect(language.getByRole("button", { name: "Nederlands" })).toHaveAttribute("aria-pressed", "true");

  await phone.getByRole("button", { name: "Download" }).click();
  await expect.poll(() => called(page, "downloadSpeechPack")).toEqual([[]]);

  await phone.getByRole("button", { name: "Voice notes" }).click();
  await phone.getByRole("button", { name: "Reload" }).click();
  await expect.poll(() => called(page, "reload")).toEqual([[]]);

  // No cold open on the Settings page: the app keeps its reactor where it was.
  await expect.poll(() => called(page, "openVoiceNotes")).toEqual([[null]]);
});

test("This phone shows why the app refused an address", async ({ page }) => {
  await asAndroidApp(page);
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  const phone = page.getByRole("region", { name: "This phone" });
  const address = phone.getByLabel("Address of the assistant");

  await address.fill("laptop.tailnet.ts.net");
  await phone.getByRole("button", { name: "Connect" }).click();
  await expect(phone.getByRole("alert")).toHaveText("Enter an https address.");

  // The reason goes when the user types again, and does not come back for an address the app takes.
  await address.fill("https://desk.tailnet.ts.net");
  await expect(phone.getByRole("alert")).toHaveCount(0);
  await phone.getByRole("button", { name: "Connect" }).click();
  await expect(phone.getByRole("alert")).toHaveCount(0);
  await expect.poll(() => called(page, "setAddress")).toEqual([["laptop.tailnet.ts.net"], ["https://desk.tailnet.ts.net"]]);
});

test("in the app the client keeps its captures in app storage, without the browser's warning", async ({ page }) => {
  await asAndroidApp(page);
  await page.goto("/");
  await page.getByPlaceholder(/^Message/).fill("remember the milk");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.getByText("remember the milk")).toBeVisible();
  await expect(page.getByText(/may clear pending messages/)).toHaveCount(0);
});

test("the client makes no call the app did not list", async ({ page }) => {
  // An app that lacks a call the client has: here, the look.
  await asAndroidApp(page, phoneSettings, contract.calls.filter((call) => call !== "setLook"));
  await page.goto("/");
  await expect.poll(() => called(page, "setAssistantName")).not.toEqual([]);
  await page.getByRole("banner").getByRole("button", { name: /^Theme/ }).click();
  await page.getByRole("group", { name: "Theme" }).getByRole("button", { name: "Gilded", exact: true }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "gilded");
  // Only what the client sent before the app said which calls it has.
  expect((await called(page, "setLook")).every(([look]) => (look as { theme: string }).theme === "jarvis")).toBe(true);
});

test("an app from before the message bridge still records and shows its settings, and is asked to be updated", async ({ page }) => {
  await asLegacyAndroidApp(page);
  await page.goto("/");
  await expect.poll(() => called(page, "setTheme")).toContainEqual(["jarvis"]);

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "New session from a voice note" }).click();
  await expect.poll(() => called(page, "recordVoiceNote")).toEqual([[]]);

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  const phone = page.getByRole("region", { name: "This phone" });
  await expect(phone.getByLabel("Address of the assistant")).toHaveValue("https://laptop.tailnet.ts.net");
  await expect(phone).toContainText("Update the app");
});

test("the client offers the Session a voice note was stored in, and marks the microphone when one needs the user", async ({ page }) => {
  // A Session the backend holds, as the one it mints for a voice note: sent from the client, as any other test's.
  await page.goto("/");
  const stored = page.waitForResponse((response) => response.request().method() === "POST" && response.url().endsWith("/messages"));
  await page.getByPlaceholder(/^Message/).fill("call the plumber");
  await page.getByRole("button", { name: "Send" }).click();
  const { sessionId } = (await (await stored).json()) as { sessionId: string };
  // The user then went on in another Session, which is the one the client shows when the app is opened: the client
  // makes no offer of the Session that is already on screen.
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  await sessions.getByRole("button", { name: "New session", exact: true }).first().click();
  const other = page.waitForResponse((response) => response.request().method() === "POST" && response.url().endsWith("/messages"));
  await page.getByPlaceholder(/^Message/).fill("something else");
  await page.getByRole("button", { name: "Send" }).click();
  await other;
  await asAndroidApp(page, { ...phoneSettings, refused: 1, untranscribed: 1, storedIn: [sessionId] });
  await page.goto("/");

  await expect(page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "New session from a voice note" })).toContainText("2 need you");

  await expect(page.getByText("Your voice note is in a new Session.")).toBeVisible();
  await page.getByRole("button", { name: "Open that Session" }).click();
  await expect(page.locator("main").getByText("call the plumber")).toBeVisible();
  // The app forgets the Session once the client showed it, and the offer goes.
  await expect.poll(() => called(page, "dismissVoiceNotes")).toEqual([[]]);
  await expect(page.getByText("Your voice note is in a new Session.")).toHaveCount(0);
});

test("the offer of a voice note's Session can be dismissed, and no voice note that only waits marks the microphone", async ({ page }) => {
  await asAndroidApp(page, { ...phoneSettings, waiting: 3, refused: 0, untranscribed: 0, storedIn: ["0120e451-e735-4902-af59-5721e1c280a4"] });
  await page.goto("/");
  await expect(page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "New session from a voice note" })).not.toContainText("you");

  await page.getByRole("button", { name: "Dismiss" }).click();
  await expect(page.getByText("Your voice note is in a new Session.")).toHaveCount(0);
  await expect.poll(() => called(page, "dismissVoiceNotes")).toEqual([[]]);
});

test("text another app shared to the app is in the composer, for the user to send", async ({ page }) => {
  await asAndroidApp(page, phoneSettings, contract.calls, "An article worth a thought\nhttps://example.com/article");
  await page.goto("/");

  await expect(page.getByPlaceholder(/^Message/)).toHaveValue("An article worth a thought\nhttps://example.com/article");
  // The app is told once, and forgets the text; nothing was sent for the user.
  await expect.poll(() => called(page, "takeShared")).toEqual([[]]);
  await expect(page.getByText("https://example.com/article")).toHaveCount(1);

  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.locator("main").getByText("An article worth a thought")).toBeVisible();
  await expect(page.getByPlaceholder(/^Message/)).toHaveValue("");
});

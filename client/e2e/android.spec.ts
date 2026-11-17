import { expect, test, type Page } from "@playwright/test";
import contract from "../src/ui/android-bridge/contract.json" with { type: "json" };
import { readFileSync } from "node:fs";

// The client inside the Android app (ADR 0044), against a bridge with exactly the methods of the contract the app's
// own tests check (src/ui/android-bridge). A call to a method the app does not have is a page error, and fails.

test.use({ viewport: { width: 1280, height: 900 } });

const phoneSettings = JSON.parse(readFileSync(new URL("../src/ui/android-bridge/phone-settings.json", import.meta.url), "utf8"));

type Call = { method: string; args: unknown[] };

/** Puts the fake bridge on window before the client's first script, as the app's WebView does. */
async function asAndroidApp(page: Page, settings: Record<string, unknown> = phoneSettings) {
  await page.addInitScript(
    ({ global, changedEvent, methods, settings }) => {
      const state = { settings, calls: [] as { method: string; args: unknown[] }[] };
      (window as unknown as { __android: typeof state }).__android = state;
      const changed = () => window.dispatchEvent(new Event(changedEvent));
      const bridge: Record<string, (...args: unknown[]) => unknown> = {};
      for (const method of methods) {
        bridge[method] = (...args: unknown[]) => {
          state.calls.push({ method, args });
          // What the app does for the calls that change what This phone shows.
          if (method === "phoneSettings") return JSON.stringify(state.settings);
          if (method === "setTranscription") ((state.settings.transcription = args[0]), changed());
          if (method === "setLanguage") ((state.settings.language = args[0]), changed());
          if (method === "setAddress") {
            if (!String(args[0]).startsWith("https://")) return "Enter an https address.";
            state.settings.address = args[0];
            return "";
          }
          return undefined;
        };
      }
      (window as unknown as Record<string, unknown>)[global] = bridge;
    },
    { global: contract.global, changedEvent: contract.changedEvent, methods: contract.methods, settings },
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
  // A method the client calls that the contract lacks throws "is not a function" here.
  expect(errors.get(page)?.map((error) => error.message) ?? []).toEqual([]);
});

test("in a browser the client shows none of the app's controls", async ({ page }) => {
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  // The last: the session list also holds an item named New session.
  await expect(sessions.getByRole("button", { name: "New session", exact: true }).last()).toBeVisible();
  await expect(sessions.getByRole("button", { name: "New session from a voice note" })).toHaveCount(0);

  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("region", { name: "This phone" })).toHaveCount(0);
});

test("the microphone next to New session records a voice note in the app", async ({ page }) => {
  await asAndroidApp(page);
  await page.goto("/");
  const sessions = page.getByRole("navigation", { name: "Sessions" });
  const microphone = sessions.getByRole("button", { name: "New session from a voice note" });
  await expect(microphone).toBeVisible();
  // Next to New session: the button just before it is New session.
  await expect(microphone.locator("xpath=preceding-sibling::button[1]")).toHaveText("New session");

  await microphone.click();
  await expect.poll(() => called(page, "recordVoiceNote")).toEqual([[]]);
});

test("the client's theme reaches the app, at start and when it changes", async ({ page }) => {
  await asAndroidApp(page);
  await page.goto("/");
  // The dev build runs effects twice (StrictMode): what counts is which themes the app was told, in order.
  const told = async () => [...new Set((await called(page, "setTheme")).map(([theme]) => theme))];
  await expect.poll(told).toEqual(["jarvis"]);

  await page.getByRole("banner").getByRole("button", { name: /^Theme/ }).click();
  await page.getByRole("group", { name: "Theme" }).getByRole("button", { name: "Gilded", exact: true }).click();
  await expect.poll(told).toEqual(["jarvis", "gilded"]);
  await expect.poll(async () => (await called(page, "setTheme")).at(-1)).toEqual(["gilded"]);
});

test("the assistant's name reaches the app, at start and when it is renamed", async ({ page }) => {
  await asAndroidApp(page);
  await page.goto("/");
  const told = async () => [...new Set((await called(page, "setAssistantName")).map(([name]) => name))];
  await expect.poll(told).toEqual(["Milo"]);

  await page.getByRole("banner").getByRole("button", { name: "Settings" }).click();
  const assistant = page.getByRole("article", { name: "Settings" }).getByRole("region", { name: "Assistant" });
  await assistant.getByLabel("Assistant name").fill("Sam");
  await assistant.getByRole("button", { name: "Rename" }).click();
  await expect.poll(told).toEqual(["Milo", "Sam"]);
  await page.request.put("/assistant/name", { data: { name: "Milo" } });
});

test("This phone shows the app's settings and changes them through the app", async ({ page }) => {
  await asAndroidApp(page, { ...phoneSettings, transcription: "laptop" });
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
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
  await expect.poll(() => called(page, "openVoiceNotes")).toEqual([[]]);
});

test("This phone shows why the app refused an address", async ({ page }) => {
  await asAndroidApp(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const phone = page.getByRole("region", { name: "This phone" });
  const address = phone.getByLabel("Address of the assistant");

  await address.fill("laptop.tailnet.ts.net");
  await phone.getByRole("button", { name: "Connect" }).click();
  await expect(phone.getByRole("alert")).toHaveText("Enter an https address.");

  await address.fill("https://desk.tailnet.ts.net");
  await phone.getByRole("button", { name: "Connect" }).click();
  await expect(phone.getByRole("alert")).toHaveCount(0);
  await expect.poll(() => called(page, "setAddress")).toEqual([["laptop.tailnet.ts.net"], ["https://desk.tailnet.ts.net"]]);
});

test("in the app the client keeps its captures in app storage, without the browser's warning", async ({ page }) => {
  await asAndroidApp(page);
  await page.goto("/");
  await page.getByPlaceholder("Say the thing").fill("remember the milk");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.getByText("remember the milk")).toBeVisible();
  await expect(page.getByText(/may clear pending messages/)).toHaveCount(0);
});

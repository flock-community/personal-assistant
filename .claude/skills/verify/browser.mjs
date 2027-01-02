// The client that app.sh runs, in a headless browser, with the errors of the page printed. In a throwaway script:
//   import { open } from "<checkout>/.claude/skills/verify/browser.mjs";
//   const { page, close } = await open();                                   // open({ width: 390, height: 844 }) for a phone
//   await page.getByRole("button", { name: /^Tasks/ }).click();
//   await page.screenshot({ path: "/tmp/tasks.png" });
//   await close();
import { existsSync } from "node:fs";
import { createRequire } from "node:module";

const { chromium } = createRequire(new URL("../../../client/package.json", import.meta.url))("@playwright/test");

export async function open({ width = 1200, height = 800, theme, url = `http://127.0.0.1:${process.env.VERIFY_CLIENT_PORT ?? 5399}/` } = {}) {
  // A cloud container has a Chromium, of another version than the one this Playwright asks for.
  const preinstalled = "/opt/pw-browsers/chromium";
  const browser = await chromium.launch(existsSync(preinstalled) ? { executablePath: preinstalled } : {});
  // Without the service worker, so a rebuilt client is not answered from an old cache.
  const context = await browser.newContext({ viewport: { width, height }, serviceWorkers: "block" });
  if (theme) await context.addInitScript((name) => localStorage.setItem("theme", name), theme);
  const page = await context.newPage();
  page.setDefaultTimeout(5000);
  page.on("console", (message) => message.type() === "error" && console.log("console:", message.text(), message.location().url));
  page.on("pageerror", (error) => console.log("PAGE ERROR:", error.message));
  await page.goto(url);
  // Any key skips the start-up panel.
  await page.waitForTimeout(600);
  await page.keyboard.press("Shift");
  return { page, context, close: () => browser.close() };
}

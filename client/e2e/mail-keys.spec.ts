import { expect, test } from "@playwright/test";

// A key that arrives after React committed a Mail render, and before that render's effects ran, must still be
// handled (PER-198). The page holds its main thread right after the mail is on screen, the key is pressed during the
// hold, and the browser then dispatches the key before the effects. The boot readout is up (no reduced motion): its
// own key listener sets state, which makes React run the pending effects in the middle of the keydown dispatch.
test("Escape pressed while the opened mail renders closes the mail", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  await page.addInitScript(() => {
    let held = false;
    new MutationObserver(() => {
      if (held || !document.querySelector('article[aria-label="Message"] h2')) return;
      held = true;
      // A synchronous request: nothing runs in the page until the test answers it.
      const hold = new XMLHttpRequest();
      hold.open("GET", "/__hold", false);
      hold.send();
    }).observe(document, { childList: true, subtree: true });
  });
  let pressed: Promise<void> | undefined;
  await page.route("**/__hold", async (route) => {
    // Not awaited: the press resolves only when the page is free again.
    pressed = page.keyboard.press("Escape");
    await new Promise((resolve) => setTimeout(resolve, 300));
    await route.fulfill({ status: 200, body: "" });
  });

  await page.goto("/#/mail/m2");

  await expect.poll(() => pressed !== undefined).toBe(true);
  await pressed;
  await expect(page).toHaveURL(/#\/mail$/);
  await expect(page.locator('article[aria-label="Message"]')).toContainText("Select a mail to read it.");
});

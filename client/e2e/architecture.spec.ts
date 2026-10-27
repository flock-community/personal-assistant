import { expect, test } from "@playwright/test";

// The Sessions panel is beside the transcript from md up.
test.use({ viewport: { width: 1280, height: 800 } });

test("the Architecture toggle opens the live miniature, which lights each arrow while its step runs", async ({ page }) => {
  await page.goto("/");
  const panel = page.getByRole("navigation", { name: "Sessions" });
  const toggle = panel.getByRole("button", { name: "Architecture" });
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(panel.getByRole("region", { name: "Live architecture" })).toHaveCount(0);

  await toggle.click();
  const mini = panel.getByRole("region", { name: "Live architecture" });
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(mini.locator("[data-feed]")).toHaveText("Live");
  await expect(mini.locator("[data-node]")).toHaveCount(9);
  await expect(mini.locator('[data-edge="model"]')).toHaveAttribute("data-light", "off");

  await page.getByPlaceholder("Say the thing").fill("Watch the arrows light up");
  await page.getByRole("button", { name: "Send" }).click();

  // The fake's model call lasts as long as its reply delay.
  await expect(mini.locator('[data-edge="model"]')).toHaveAttribute("data-light", "hot");
  await expect(mini.locator('[data-node="model"]')).toHaveAttribute("data-lit", "true");
  await expect(mini.locator('[data-edge="model"]')).toHaveAttribute("data-light", "off", { timeout: 5_000 });
  await expect(mini.locator("[data-last-step]")).toHaveAttribute("data-last-step", /facts\.write|turn/);
});

test("the miniature stays open after a reload, and plays the sample turn when no backend streams its steps", async ({ page }) => {
  await page.route("**/telemetry", (route) => route.abort());
  await page.goto("/");
  const panel = page.getByRole("navigation", { name: "Sessions" });
  await panel.getByRole("button", { name: "Architecture" }).click();
  await page.reload();

  const mini = panel.getByRole("region", { name: "Live architecture" });
  await expect(panel.getByRole("button", { name: "Architecture" })).toHaveAttribute("aria-expanded", "true");
  await expect(mini.locator("[data-feed]")).toHaveText(/Sample turn/);
  await expect(mini.locator('[data-edge="model"]')).toHaveAttribute("data-light", "hot", { timeout: 5_000 });

  await panel.getByRole("button", { name: "Architecture" }).click();
  await expect(mini).toHaveCount(0);
});

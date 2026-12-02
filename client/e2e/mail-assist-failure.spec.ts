import { expect, test } from "@playwright/test";

// PER-151: a summary that failed before the mail opened shows its failure with a Retry, and the Retry writes it.

test.use({ viewport: { width: 1600, height: 1000 } });
test.afterEach(async ({ page }) => {
  await page.request.delete("/harness");
});

test("a summary the prefetch gave up on shows why, and Retry writes it", async ({ page }) => {
  await page.request.put("/harness", { data: { mailAssist: { prefetch: true } } });
  await page.request.post("/__dev/backend/mail-summary-failed/m3");
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  await mail.getByRole("list", { name: "Messages" }).getByRole("button", { name: /Re: Book club/ }).click();
  const message = mail.getByRole("article", { name: "Message" });

  await expect(message.getByRole("status").filter({ hasText: "The summary failed" })).toHaveText(
    /^The summary failed: the model did not answer\. After 3 failed tries the assistant stopped trying this mail on its own\. It tries again on or after \d+ \w+ \d{4}\.$/,
  );
  await expect(message.getByRole("alert")).toHaveCount(0);
  await message.getByRole("button", { name: "Retry" }).click();

  await expect(message.getByRole("region", { name: "Summary" })).toContainText("A canned summary from the fake backend.");
  await expect(message.getByText("The summary failed")).toHaveCount(0);
});

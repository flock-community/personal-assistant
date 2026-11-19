import { expect, test, type Page } from "@playwright/test";

const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
  "base64",
);

async function dropFile(page: Page, name: string, type: string, text: string) {
  const transfer = await page.evaluateHandle(
    ({ name, type, text }) => {
      const data = new DataTransfer();
      data.items.add(new File([text], name, { type }));
      return data;
    },
    { name, type, text },
  );
  const composer = page.getByRole("form", { name: "Composer" });
  await composer.dispatchEvent("dragover", { dataTransfer: transfer });
  await composer.dispatchEvent("drop", { dataTransfer: transfer });
}

test("an image picked with the paperclip is sent with the message and shown in the transcript", async ({ page }) => {
  await page.goto("/");
  await page.locator('input[type="file"]').setInputFiles({ name: "dot.png", mimeType: "image/png", buffer: PNG });

  const waiting = page.getByRole("list", { name: "Files to send" });
  await expect(waiting.getByText("dot.png")).toBeVisible();
  await page.getByPlaceholder("Say the thing").fill("what is this?");
  await expect(waiting.getByText("Uploading…")).toHaveCount(0);
  await page.getByRole("button", { name: "Send" }).click();

  await expect(waiting).toHaveCount(0);
  const sent = page.getByRole("list", { name: "Attachments" });
  await expect(sent.getByRole("img", { name: "dot.png" })).toBeVisible();
  await expect(page.getByText("Stored.").first()).toBeVisible({ timeout: 20_000 });
  await expect(sent.getByRole("img", { name: "dot.png" })).toHaveAttribute("src", /^\/attachments\//);
});

test("a dropped file is sent without text and offered as a download", async ({ page }) => {
  await page.goto("/");
  await dropFile(page, "notes.md", "text/markdown", "# Plan");

  await expect(page.getByRole("list", { name: "Files to send" }).getByText("notes.md")).toBeVisible();
  await expect(page.getByRole("list", { name: "Files to send" }).getByText("Uploading…")).toHaveCount(0);
  await page.getByRole("button", { name: "Send" }).click();

  const download = page.getByRole("list", { name: "Attachments" }).getByRole("link", { name: /notes\.md/ });
  await expect(download).toBeVisible();
  await expect(download).toHaveAttribute("download", "notes.md");
});

test("a file can be taken out before sending", async ({ page }) => {
  await page.goto("/");
  await dropFile(page, "a.txt", "text/plain", "a");

  await page.getByRole("button", { name: "Remove a.txt" }).click();

  await expect(page.getByRole("list", { name: "Files to send" })).toHaveCount(0);
});

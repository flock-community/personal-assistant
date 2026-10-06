import { expect, test } from "@playwright/test";

// The backend answers these paths itself; the test reads them to check what the UI cannot show.
const backend = "http://127.0.0.1:18080";

test("a question about mail asks for an Approval in the UI, and the allowed Lookup runs against the fake Gmail and is disclosed", async ({ page, request }) => {
  // The streamed text shows first; the stored reply, which carries the Disclosure, waits for the cat's trip unless motion is reduced.
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await page.getByPlaceholder("Say the thing").fill("Any mail about the invoice?");
  await page.getByRole("button", { name: "Send" }).click();

  // The model asked for gmail_search_messages: nothing is sent until the user answers.
  const card = page.getByRole("region", { name: "Approval request" });
  await expect(card).toBeVisible({ timeout: 30_000 });
  await expect(card).toContainText("gmail");
  await expect(card).toContainText("search_messages");
  await expect(card.getByLabel("Arguments sent")).toHaveText('{\n  "query": "invoice"\n}');
  expect((await (await request.get(`${backend}/disclosures`)).json()).length).toBe(0);

  await card.getByRole("button", { name: "Allow once" }).click();

  await expect(page.getByText("The mail is about invoice INV-0001.")).toBeVisible({ timeout: 30_000 });
  const disclosures = page.getByRole("list", { name: "Disclosures", exact: true });
  await expect(disclosures).toContainText("search_messages");
  await expect(disclosures).toContainText("Allowed once");
  await expect(disclosures).toContainText('"query": "invoice"');

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Privacy Status" }).click();
  const privacy = page.getByRole("article", { name: "Privacy Status" });
  await expect(privacy.getByRole("list", { name: "All Disclosures" })).toContainText("gmail · search_messages");

  // The exact bytes sent are what the UI cannot show: the card indents them.
  const recorded = await (await request.get(`${backend}/disclosures`)).json();
  expect(recorded).toHaveLength(1);
  expect(recorded[0]).toMatchObject({ connector: "gmail", tool: "search_messages", arguments: '{"query":"invoice"}', choice: "ONCE" });
});

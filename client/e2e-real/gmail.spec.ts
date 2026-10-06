import { expect, test } from "@playwright/test";

// The backend answers these paths itself; Vite proxies only the ones the client uses today.
const backend = "http://127.0.0.1:18080";

test("a question about mail asks for an Approval, and the allowed Lookup runs against the fake Gmail and is disclosed", async ({ page, request }) => {
  await page.goto("/");
  await page.getByPlaceholder("Say the thing").fill("Any mail about the invoice?");
  await page.getByRole("button", { name: "Send" }).click();

  // The model asked for gmail_search_messages: nothing is sent until the user answers.
  await expect.poll(async () => (await (await request.get(`${backend}/approvals/pending`)).json()).length, { timeout: 15_000 }).toBe(1);
  const [approval] = await (await request.get(`${backend}/approvals/pending`)).json();
  expect(approval.connector).toBe("gmail");
  expect(approval.tool).toBe("search_messages");
  expect(approval.arguments).toBe('{"query":"invoice"}');
  expect((await (await request.get(`${backend}/disclosures`)).json()).length).toBe(0);

  const answered = await request.post(`${backend}/approvals/${approval.approvalId}/answer`, { data: { choice: "ONCE" } });
  expect(answered.status()).toBe(200);

  await expect(page.getByText("The mail is about invoice INV-0001.")).toBeVisible({ timeout: 30_000 });
  const disclosures = await (await request.get(`${backend}/disclosures`)).json();
  expect(disclosures).toHaveLength(1);
  expect(disclosures[0]).toMatchObject({ connector: "gmail", tool: "search_messages", arguments: '{"query":"invoice"}', choice: "ONCE" });
});

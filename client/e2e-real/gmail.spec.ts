import { type APIRequestContext, expect, test } from "@playwright/test";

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

const fakeGmail = "http://127.0.0.1:18081";

const modifications = async (request: APIRequestContext) => (await request.get(`${fakeGmail}/__test/modifications`)).json();

const nextPending = async (request: APIRequestContext) => {
  await expect.poll(async () => (await (await request.get(`${backend}/approvals/pending`)).json()).length, { timeout: 30_000 }).toBe(1);
  return (await (await request.get(`${backend}/approvals/pending`)).json())[0];
};

test("labelling mail is an Outward Act: no always, asked again after a SESSION grant while mail is in context, one label call in all", async ({ page, request }) => {
  await page.goto("/");
  const say = async (text: string) => {
    await page.getByPlaceholder("Say the thing").fill(text);
    await page.getByRole("button", { name: "Send" }).click();
  };

  await say("Label the invoice mail as Paid");
  const search = await nextPending(request);
  expect(search.tool).toBe("search_messages");
  await request.post(`${backend}/approvals/${search.approvalId}/answer`, { data: { choice: "ONCE" } });

  const label = await nextPending(request);
  expect(label).toMatchObject({ connector: "gmail", tool: "modify_labels", kind: "OUTWARD_ACT", arguments: '{"add":["Paid"],"message_id":"m-invoice"}' });
  expect(label.offered).toEqual(["ONCE", "SESSION", "DENY"]);
  expect(await modifications(request)).toHaveLength(0);
  const always = await request.post(`${backend}/approvals/${label.approvalId}/answer`, { data: { choice: "ALWAYS" } });
  expect(always.status()).toBe(400);
  expect(await modifications(request)).toHaveLength(0);

  const allowed = await request.post(`${backend}/approvals/${label.approvalId}/answer`, { data: { choice: "SESSION" } });
  expect(allowed.status()).toBe(200);
  await expect(page.getByText("The invoice mail is labelled Paid.")).toBeVisible({ timeout: 30_000 });
  expect(await modifications(request)).toEqual([{ addLabelIds: ["Label_1"], removeLabelIds: [] }]);
  const disclosures = await (await request.get(`${backend}/disclosures`)).json();
  expect(disclosures.filter((d: { tool: string }) => d.tool === "modify_labels")).toHaveLength(1);

  // Mail is in the Context now, so the SESSION grant does not cover the next label call.
  await say("Label the invoice mail as Paid again");
  const secondSearch = await nextPending(request);
  expect(secondSearch.tool).toBe("search_messages");
  await request.post(`${backend}/approvals/${secondSearch.approvalId}/answer`, { data: { choice: "ONCE" } });
  const secondLabel = await nextPending(request);
  expect(secondLabel.tool).toBe("modify_labels");
  await request.post(`${backend}/approvals/${secondLabel.approvalId}/answer`, { data: { choice: "DENY" } });

  await expect.poll(async () => (await (await request.get(`${backend}/approvals/pending`)).json()).length).toBe(0);
  expect(await modifications(request)).toHaveLength(1);
});

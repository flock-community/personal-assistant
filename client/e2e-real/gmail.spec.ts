import { type APIRequestContext, expect, test } from "@playwright/test";

// The backend answers these paths itself; the test reads them to check what the UI cannot show.
const backend = "http://127.0.0.1:18080";

test("a question about mail asks for an Approval in the UI, and the allowed Lookup runs against the fake Gmail and is disclosed", async ({ page, request }) => {
  // The stored reply shows as soon as it lands; reduced motion avoids any animation that could delay visibility.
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

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Privacy Status" }).click();
  const privacy = page.getByRole("article", { name: "Privacy Status" });
  await expect(privacy.getByRole("list", { name: "All Disclosures" })).toContainText("gmail · search_messages");

  // The exact bytes sent are what the UI cannot show: the card indents them.
  const recorded = await (await request.get(`${backend}/disclosures`)).json();
  expect(recorded).toHaveLength(1);
  expect(recorded[0]).toMatchObject({ connector: "gmail", tool: "search_messages", arguments: '{"query":"invoice"}', choice: "ONCE" });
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
  const labelCard = page.locator("[data-approval-card]").filter({ hasText: "modify_labels" }).last();
  await expect(labelCard).toContainText("Outward Act");
  for (const name of ["Allow once", "Allow for this Session", "Deny"]) await expect(labelCard.getByRole("button", { name })).toBeVisible();
  await expect(labelCard.getByRole("button", { name: "Always allow" })).toHaveCount(0);
  const always = await request.post(`${backend}/approvals/${label.approvalId}/answer`, { data: { choice: "ALWAYS" } });
  expect(always.status()).toBe(400);
  expect(await modifications(request)).toHaveLength(0);

  await labelCard.getByRole("button", { name: "Allow for this Session" }).click();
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
  const secondCard = page.locator("[data-approval-card]").filter({ hasText: "modify_labels" }).last();
  await secondCard.getByRole("button", { name: "Deny" }).click();
  await secondCard.getByRole("button", { name: "Send denial" }).click();

  await expect.poll(async () => (await (await request.get(`${backend}/approvals/pending`)).json()).length).toBe(0);
  expect(await modifications(request)).toHaveLength(1);
});

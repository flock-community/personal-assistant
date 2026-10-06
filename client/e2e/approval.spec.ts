import { expect, test, type Page } from "@playwright/test";

const MAILBOX_LOOKUP = {
  connector: "Mailbox",
  tool: "search_messages",
  kind: "LOOKUP",
  arguments: JSON.stringify({ query: "from:bakery newer_than:7d", maxResults: 5 }),
  offered: ["ONCE", "SESSION", "ALWAYS", "DENY"],
};

async function send(page: Page, text: string) {
  await page.getByPlaceholder("Say the thing").fill(text);
  await page.getByRole("button", { name: "Send" }).click();
}

/** The next reply the fake backend would write is this request instead. Arrives through the poll or the stream. */
async function askForApproval(page: Page, text = "Any mail from the bakery?") {
  await page.request.post("/__dev/backend/approval-next", { data: MAILBOX_LOOKUP });
  await send(page, text);
  const card = page.getByRole("region", { name: "Approval request" });
  await expect(card).toBeVisible({ timeout: 10_000 });
  return card;
}

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/0");
  await page.request.post("/__dev/backend/approvals-reset");
  await page.emulateMedia({ reducedMotion: "reduce" });
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/1500");
  await page.request.post("/__dev/backend/approvals-reset");
});

test("the card names the Connector, the tool and the arguments in full, and offers what the tool offers", async ({ page }) => {
  await page.goto("/");
  const card = await askForApproval(page);

  await expect(card).toContainText("Mailbox");
  await expect(card).toContainText("search_messages");
  await expect(card).toContainText("Lookup");
  await expect(card.getByLabel("Arguments sent")).toHaveText(/"maxResults": 5/);
  await expect(card.getByLabel("Arguments sent")).toHaveText(/"query": "from:bakery newer_than:7d"/);
  for (const name of ["Allow once", "Allow for this Session", "Always allow", "Deny"]) {
    await expect(card.getByRole("button", { name })).toBeVisible();
  }
  // No reply is being written while the turn waits for the answer.
  await expect(page.getByText("Assistant is replying")).toHaveCount(0);
});

test("approve once: the reply streams after the answer and the call is disclosed under it", async ({ page }) => {
  await page.goto("/");
  const card = await askForApproval(page);

  await card.getByRole("button", { name: "Allow once" }).click();

  await expect(card.getByText("Allowed once.")).toBeVisible();
  await expect(page.getByText("Found two matching messages.")).toBeVisible({ timeout: 10_000 });
  const sent = page.getByRole("list", { name: "Sent to Connectors" });
  await expect(sent).toContainText("Sent to Mailbox · search_messages");
  await expect(sent).toContainText("Allow once");
  await expect(sent).toContainText('"query": "from:bakery newer_than:7d"');
  await page.getByRole("button", { name: "Sent 1 call to Connectors" }).click();
  await expect(sent).toBeHidden();
});

test("deny with a reason sends the reason and the assistant carries on", async ({ page }) => {
  await page.goto("/");
  const card = await askForApproval(page);

  await card.getByRole("button", { name: "Deny" }).click();
  await card.getByLabel(/Reason/).fill("Too broad a search");
  const answered = page.waitForRequest((request) => /\/approvals\/[^/]+\/answer$/.test(request.url()));
  await card.getByRole("button", { name: "Send denial" }).click();

  expect((await answered).postDataJSON()).toEqual({ choice: "DENY", reason: "Too broad a search" });
  await expect(card.getByText("Denied. Reason: Too broad a search")).toBeVisible();
  await expect(page.getByText("Understood, I did not look.")).toBeVisible({ timeout: 10_000 });
  await expect(page.getByRole("list", { name: "Sent to Connectors" })).toHaveCount(0);
});

test("an always Approval is listed in Privacy Status and revoking it removes it", async ({ page }) => {
  await page.goto("/");
  const card = await askForApproval(page);
  await card.getByRole("button", { name: "Always allow" }).click();
  await expect(page.getByText("Found two matching messages.")).toBeVisible({ timeout: 10_000 });

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Privacy Status" }).click();
  const privacy = page.getByRole("article", { name: "Privacy Status" });
  await expect(privacy.getByRole("list", { name: "Always allowed" })).toContainText("Mailbox · search_messages");
  await expect(privacy.getByRole("list", { name: "Disclosures" })).toContainText("Sent to Mailbox · search_messages");

  await privacy.getByRole("button", { name: "Revoke Mailbox search_messages" }).click();

  await expect(privacy.getByText("No tool is allowed without asking.")).toBeVisible();
  expect(await (await page.request.get("/approvals/standing")).json()).toEqual([]);
});

test("the prompt is restored after the app is reopened", async ({ page }) => {
  await page.goto("/");
  await askForApproval(page);

  await page.reload();

  await expect(page.getByText("A request is waiting for your answer in another Session.")).toBeVisible();
  await page.getByRole("button", { name: "Open that Session" }).click();
  const card = page.getByRole("region", { name: "Approval request" });
  await expect(card.getByLabel("Arguments sent")).toContainText("from:bakery newer_than:7d");
  await card.getByRole("button", { name: "Allow once" }).click();
  await expect(page.getByText("Found two matching messages.")).toBeVisible({ timeout: 10_000 });
});

test("an answer recorded elsewhere is shown instead of the second answer", async ({ page }) => {
  // Keeps the device's pending list stale, as one that has not polled since the other device answered.
  let stale: unknown[] | undefined;
  await page.route(/\/approvals\/pending$/, async (route) => {
    const current = (await (await route.fetch()).json()) as unknown[];
    if (current.length > 0) stale ??= current;
    await route.fulfill({ json: stale ?? current });
  });
  await page.goto("/");
  const card = await askForApproval(page);
  const [pending] = (await page.request.get("/approvals/pending").then((r) => r.json())) as { approvalId: string }[];
  await page.request.post(`/approvals/${pending!.approvalId}/answer`, { data: { choice: "DENY", reason: "answered on my laptop" } });

  await card.getByRole("button", { name: "Allow once" }).click();

  await expect(card.getByText("Already answered. Denied. Reason: answered on my laptop")).toBeVisible();
});

test("a withdrawn request says so", async ({ page }) => {
  await page.route(/\/approvals\/[^/]+\/answer$/, (route) =>
    route.fulfill({ status: 409, json: { approvalId: "ap-1", status: "WITHDRAWN" } }),
  );
  await page.goto("/");
  const card = await askForApproval(page);

  await card.getByRole("button", { name: "Allow once" }).click();

  await expect(card.getByText(/Withdrawn\. A new Message from you ended the request/)).toBeVisible();
});

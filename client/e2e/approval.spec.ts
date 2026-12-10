import { expect, test, type Page, type WebSocketRoute } from "@playwright/test";

const MAILBOX_LOOKUP = {
  connector: "Mailbox",
  tool: "search_messages",
  kind: "LOOKUP",
  arguments: JSON.stringify({ query: "from:bakery newer_than:7d", maxResults: 5 }),
  offered: ["ONCE", "SESSION", "ALWAYS", "DENY"],
};

let streamSocket: WebSocketRoute | undefined;

async function send(page: Page, text: string) {
  await page.getByPlaceholder(/^Message/).fill(text);
  await page.getByRole("button", { name: "Send" }).click();
}

/** The next reply the fake backend would write is this request instead, or these as one group (ADR 0070). Arrives
 * through the poll or the stream. */
async function askForApproval(page: Page, text = "Any mail from the bakery?", template: object | object[] = MAILBOX_LOOKUP) {
  await page.request.post("/__dev/backend/approval-next", { data: template });
  await send(page, text);
  // The fake backend has no socket: the test plays the stream and pushes APPROVAL_NEEDED once the request exists.
  await expect.poll(async () => (await (await page.request.get("/approvals/pending")).json()).length, { timeout: 10_000 }).toBeGreaterThan(0);
  for (const approval of (await (await page.request.get("/approvals/pending")).json()) as { sessionId: string }[]) {
    streamSocket?.send(
      JSON.stringify({
        kind: "APPROVAL_NEEDED",
        sessionId: approval.sessionId,
        answers: [],
        text: "",
        stats: { promptTokens: 0, completionTokens: 0, window: 0, tokensPerSecond: 0 },
        approval,
      }),
    );
  }
  const card = page.getByRole("region", { name: "Approval request" });
  await expect(card).toBeVisible({ timeout: 10_000 });
  return card;
}

const taskWrite = (tool: string, args: object, diff: string) => ({
  connector: "tasks",
  tool,
  kind: "OUTWARD_ACT",
  arguments: JSON.stringify(args),
  diff,
  offered: ["ONCE", "DENY"],
});

const PLAN = [
  taskWrite("create_project", { title: "House" }, "+ Create project 'House'"),
  taskWrite("create_task", { project: "House", title: "Paint the hall" }, "+ Create task 'Paint the hall' in project 'House'"),
  taskWrite("create_task", { project: "House", title: "Wire money" }, "+ Create task 'Wire money' in project 'House'"),
];

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/0");
  await page.request.post("/__dev/backend/approvals-reset");
  await page.request.post("/__dev/backend/tasks-reset");
  await page.emulateMedia({ reducedMotion: "reduce" });
  streamSocket = undefined;
  await page.routeWebSocket(/\/sessions\/[^/]+\/stream$/, (socket) => {
    streamSocket = socket;
  });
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
  const sent = page.getByRole("list", { name: "Disclosures", exact: true });
  await expect(sent).toContainText("Sent to Mailbox · search_messages");
  await expect(sent).toContainText("Allowed once");
  await expect(sent).toContainText('"query": "from:bakery newer_than:7d"');
  await page.getByRole("button", { name: "1 Disclosure" }).click();
  await expect(sent).toBeHidden();
});

test("the Session row says replying as soon as the user allows, before the answer is taken", async ({ page }) => {
  await page.goto("/");
  const card = await askForApproval(page);
  const row = page.getByRole("navigation", { name: "Sessions" }).locator("li[aria-current=true]");
  await expect(row).toContainText("approval");
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route(/\/approvals\/[^/]+\/answer$/, async (route) => {
    await held;
    await route.continue();
  });

  await card.getByRole("button", { name: "Allow once" }).click();

  await expect(row).toContainText("replying");
  release();
  await expect(card.getByText("Allowed once.")).toBeVisible();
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
  await expect(page.getByRole("list", { name: "Disclosures", exact: true })).toHaveCount(0);
});

test("an always Approval is listed in Privacy and revoking it removes it", async ({ page }) => {
  await page.goto("/");
  const card = await askForApproval(page);
  await card.getByRole("button", { name: "Always allow" }).click();
  await expect(page.getByText("Found two matching messages.")).toBeVisible({ timeout: 10_000 });

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Privacy", exact: true }).click();
  const privacy = page.getByRole("article", { name: "Privacy" });
  await expect(privacy.getByRole("list", { name: "Always allowed" })).toContainText("Mailbox · search_messages");
  await expect(privacy.getByRole("list", { name: "All Disclosures" })).toContainText("Sent to Mailbox · search_messages");

  await privacy.getByRole("button", { name: "Revoke Mailbox search_messages" }).click();

  await expect(privacy.getByText("No tool is allowed without asking.")).toBeVisible();
  expect(await (await page.request.get("/approvals/standing")).json()).toEqual([]);
});

test("the prompt is restored after the app is reopened", async ({ page }) => {
  await page.goto("/");
  await askForApproval(page);

  await page.reload();

  // The client opens the Session the user was in, and the request waits there as before.
  const card = page.getByRole("region", { name: "Approval request" });
  await expect(card.getByLabel("Arguments sent")).toContainText("from:bakery newer_than:7d");
  await expect(page.getByText("A request is waiting for your answer in another Session.")).toHaveCount(0);
});

test("a request that waits in another Session is one step away", async ({ page }) => {
  await page.goto("/");
  await askForApproval(page);

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "New session", exact: true }).first().click();

  await expect(page.getByRole("region", { name: "Approval request" })).toHaveCount(0);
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

test("a new Message withdraws the waiting request and removes its buttons", async ({ page }) => {
  await page.goto("/");
  const card = await askForApproval(page);

  await send(page, "Never mind");

  await expect(card.getByText(/Withdrawn\. A new Message from you ended the request/)).toBeVisible();
  await expect(card.getByRole("button")).toHaveCount(0);
  await expect(card.getByText("Approval answered")).toBeVisible();
});

test("a card that left the pending list says it is no longer waiting", async ({ page }) => {
  await page.goto("/");
  const card = await askForApproval(page);
  const [pending] = (await page.request.get("/approvals/pending").then((r) => r.json())) as { approvalId: string }[];
  await page.request.post(`/approvals/${pending!.approvalId}/answer`, { data: { choice: "DENY" } });

  for (const state of ["hidden", "visible"]) {
    await page.evaluate((value) => {
      Object.defineProperty(document, "visibilityState", { value, configurable: true });
      document.dispatchEvent(new Event("visibilitychange"));
    }, state);
  }

  await expect(card.getByText("No longer waiting. It was answered or withdrawn.")).toBeVisible();
});

test("erasing a Disclosure asks first, then removes it", async ({ page }) => {
  await page.goto("/");
  const card = await askForApproval(page);
  await card.getByRole("button", { name: "Allow once" }).click();
  await expect(page.getByText("Found two matching messages.")).toBeVisible({ timeout: 10_000 });
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Privacy", exact: true }).click();
  const privacy = page.getByRole("article", { name: "Privacy" });

  await privacy.getByRole("button", { name: "Erase Disclosure" }).click();
  await privacy.getByRole("group", { name: "Confirm erase" }).getByRole("button", { name: "Cancel" }).click();
  await expect(privacy.getByRole("list", { name: "All Disclosures" })).toBeVisible();

  await privacy.getByRole("button", { name: "Erase Disclosure" }).click();
  await privacy.getByRole("group", { name: "Confirm erase" }).getByRole("button", { name: "Erase", exact: true }).click();

  await expect(privacy.getByText("Nothing has left this machine.")).toBeVisible();
  expect(await (await page.request.get("/disclosures")).json()).toEqual([]);
});

test("the task writes of one turn are one card: one is denied by itself, the others are allowed with one answer", async ({ page }) => {
  await page.goto("/");
  const card = await askForApproval(page, "Make a plan from my House note", PLAN);

  await expect(page.getByRole("region", { name: "Approval request" })).toHaveCount(1);
  await expect(card).toContainText("3 changes");
  const changes = card.getByRole("list", { name: "Changes" }).getByRole("listitem");
  await expect(changes).toHaveCount(3);
  await expect(changes.nth(2)).toContainText("+ Create task 'Wire money' in project 'House'");
  await expect(changes.nth(2).getByLabel("Arguments sent")).toHaveText(/"title": "Wire money"/);

  await changes.nth(2).getByRole("button", { name: "Deny this one" }).click();
  await expect(changes.nth(2).getByText("Denied.")).toBeVisible();
  await card.getByRole("button", { name: "Allow the other 2" }).click();

  await expect(changes.nth(0).getByText("Allowed once.")).toBeVisible();
  await expect(changes.nth(1).getByText("Allowed once.")).toBeVisible();
  await expect(page.getByText("Done: I made the 2 changes you allowed.")).toBeVisible({ timeout: 10_000 });
  await expect(page.getByRole("list", { name: "Disclosures", exact: true })).toHaveCount(0);

  await page.getByRole("button", { name: "Tasks" }).click();
  await page.getByRole("tab", { name: "All tasks" }).click();
  await expect(page.getByRole("listitem").filter({ hasText: "Paint the hall" }).first()).toBeVisible();
  await expect(page.getByText("Wire money")).toHaveCount(0);
});

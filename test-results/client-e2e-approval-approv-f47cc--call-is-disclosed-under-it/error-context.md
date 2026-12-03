# Instructions

- Following Playwright test failed.
- Explain why, be concise, respect Playwright best practices.
- Provide a snippet of code with the fix, if possible.

# Test info

- Name: client/e2e/approval.spec.ts >> approve once: the reply streams after the answer and the call is disclosed under it
- Location: client/e2e/approval.spec.ts:89:1

# Error details

```
TypeError: apiRequestContext.post: Invalid URL
```

```
TypeError: apiRequestContext.post: Invalid URL
```

# Test source

```ts
  1   | import { expect, test, type Page, type WebSocketRoute } from "@playwright/test";
  2   | 
  3   | const MAILBOX_LOOKUP = {
  4   |   connector: "Mailbox",
  5   |   tool: "search_messages",
  6   |   kind: "LOOKUP",
  7   |   arguments: JSON.stringify({ query: "from:bakery newer_than:7d", maxResults: 5 }),
  8   |   offered: ["ONCE", "SESSION", "ALWAYS", "DENY"],
  9   | };
  10  | 
  11  | let streamSocket: WebSocketRoute | undefined;
  12  | 
  13  | async function send(page: Page, text: string) {
  14  |   await page.getByPlaceholder("Say the thing").fill(text);
  15  |   await page.getByRole("button", { name: "Send" }).click();
  16  | }
  17  | 
  18  | /** The next reply the fake backend would write is this request instead, or these as one group (ADR 0070). Arrives
  19  |  * through the poll or the stream. */
  20  | async function askForApproval(page: Page, text = "Any mail from the bakery?", template: object | object[] = MAILBOX_LOOKUP) {
  21  |   await page.request.post("/__dev/backend/approval-next", { data: template });
  22  |   await send(page, text);
  23  |   // The fake backend has no socket: the test plays the stream and pushes APPROVAL_NEEDED once the request exists.
  24  |   await expect.poll(async () => (await (await page.request.get("/approvals/pending")).json()).length, { timeout: 10_000 }).toBeGreaterThan(0);
  25  |   for (const approval of (await (await page.request.get("/approvals/pending")).json()) as { sessionId: string }[]) {
  26  |     streamSocket?.send(
  27  |       JSON.stringify({
  28  |         kind: "APPROVAL_NEEDED",
  29  |         sessionId: approval.sessionId,
  30  |         answers: [],
  31  |         text: "",
  32  |         stats: { promptTokens: 0, completionTokens: 0, window: 0, tokensPerSecond: 0 },
  33  |         approval,
  34  |       }),
  35  |     );
  36  |   }
  37  |   const card = page.getByRole("region", { name: "Approval request" });
  38  |   await expect(card).toBeVisible({ timeout: 10_000 });
  39  |   return card;
  40  | }
  41  | 
  42  | const taskWrite = (tool: string, args: object, diff: string) => ({
  43  |   connector: "tasks",
  44  |   tool,
  45  |   kind: "OUTWARD_ACT",
  46  |   arguments: JSON.stringify(args),
  47  |   diff,
  48  |   offered: ["ONCE", "DENY"],
  49  | });
  50  | 
  51  | const PLAN = [
  52  |   taskWrite("create_project", { title: "House" }, "+ Create project 'House'"),
  53  |   taskWrite("create_task", { project: "House", title: "Paint the hall" }, "+ Create task 'Paint the hall' in project 'House'"),
  54  |   taskWrite("create_task", { project: "House", title: "Wire money" }, "+ Create task 'Wire money' in project 'House'"),
  55  | ];
  56  | 
  57  | test.beforeEach(async ({ page }) => {
  58  |   await page.request.post("/__dev/backend/reply-delay/0");
  59  |   await page.request.post("/__dev/backend/approvals-reset");
  60  |   await page.request.post("/__dev/backend/tasks-reset");
  61  |   await page.emulateMedia({ reducedMotion: "reduce" });
  62  |   streamSocket = undefined;
  63  |   await page.routeWebSocket(/\/sessions\/[^/]+\/stream$/, (socket) => {
  64  |     streamSocket = socket;
  65  |   });
  66  | });
  67  | 
  68  | test.afterEach(async ({ page }) => {
> 69  |   await page.request.post("/__dev/backend/reply-delay/1500");
      |                      ^ TypeError: apiRequestContext.post: Invalid URL
  70  |   await page.request.post("/__dev/backend/approvals-reset");
  71  | });
  72  | 
  73  | test("the card names the Connector, the tool and the arguments in full, and offers what the tool offers", async ({ page }) => {
  74  |   await page.goto("/");
  75  |   const card = await askForApproval(page);
  76  | 
  77  |   await expect(card).toContainText("Mailbox");
  78  |   await expect(card).toContainText("search_messages");
  79  |   await expect(card).toContainText("Lookup");
  80  |   await expect(card.getByLabel("Arguments sent")).toHaveText(/"maxResults": 5/);
  81  |   await expect(card.getByLabel("Arguments sent")).toHaveText(/"query": "from:bakery newer_than:7d"/);
  82  |   for (const name of ["Allow once", "Allow for this Session", "Always allow", "Deny"]) {
  83  |     await expect(card.getByRole("button", { name })).toBeVisible();
  84  |   }
  85  |   // No reply is being written while the turn waits for the answer.
  86  |   await expect(page.getByText("Assistant is replying")).toHaveCount(0);
  87  | });
  88  | 
  89  | test("approve once: the reply streams after the answer and the call is disclosed under it", async ({ page }) => {
  90  |   await page.goto("/");
  91  |   const card = await askForApproval(page);
  92  | 
  93  |   await card.getByRole("button", { name: "Allow once" }).click();
  94  | 
  95  |   await expect(card.getByText("Allowed once.")).toBeVisible();
  96  |   await expect(page.getByText("Found two matching messages.")).toBeVisible({ timeout: 10_000 });
  97  |   const sent = page.getByRole("list", { name: "Disclosures", exact: true });
  98  |   await expect(sent).toContainText("Sent to Mailbox · search_messages");
  99  |   await expect(sent).toContainText("Allowed once");
  100 |   await expect(sent).toContainText('"query": "from:bakery newer_than:7d"');
  101 |   await page.getByRole("button", { name: "1 Disclosure" }).click();
  102 |   await expect(sent).toBeHidden();
  103 | });
  104 | 
  105 | test("deny with a reason sends the reason and the assistant carries on", async ({ page }) => {
  106 |   await page.goto("/");
  107 |   const card = await askForApproval(page);
  108 | 
  109 |   await card.getByRole("button", { name: "Deny" }).click();
  110 |   await card.getByLabel(/Reason/).fill("Too broad a search");
  111 |   const answered = page.waitForRequest((request) => /\/approvals\/[^/]+\/answer$/.test(request.url()));
  112 |   await card.getByRole("button", { name: "Send denial" }).click();
  113 | 
  114 |   expect((await answered).postDataJSON()).toEqual({ choice: "DENY", reason: "Too broad a search" });
  115 |   await expect(card.getByText("Denied. Reason: Too broad a search")).toBeVisible();
  116 |   await expect(page.getByText("Understood, I did not look.")).toBeVisible({ timeout: 10_000 });
  117 |   await expect(page.getByRole("list", { name: "Disclosures", exact: true })).toHaveCount(0);
  118 | });
  119 | 
  120 | test("an always Approval is listed in Privacy Status and revoking it removes it", async ({ page }) => {
  121 |   await page.goto("/");
  122 |   const card = await askForApproval(page);
  123 |   await card.getByRole("button", { name: "Always allow" }).click();
  124 |   await expect(page.getByText("Found two matching messages.")).toBeVisible({ timeout: 10_000 });
  125 | 
  126 |   await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  127 |   await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Privacy Status" }).click();
  128 |   const privacy = page.getByRole("article", { name: "Privacy Status" });
  129 |   await expect(privacy.getByRole("list", { name: "Always allowed" })).toContainText("Mailbox · search_messages");
  130 |   await expect(privacy.getByRole("list", { name: "All Disclosures" })).toContainText("Sent to Mailbox · search_messages");
  131 | 
  132 |   await privacy.getByRole("button", { name: "Revoke Mailbox search_messages" }).click();
  133 | 
  134 |   await expect(privacy.getByText("No tool is allowed without asking.")).toBeVisible();
  135 |   expect(await (await page.request.get("/approvals/standing")).json()).toEqual([]);
  136 | });
  137 | 
  138 | test("the prompt is restored after the app is reopened", async ({ page }) => {
  139 |   await page.goto("/");
  140 |   await askForApproval(page);
  141 | 
  142 |   await page.reload();
  143 | 
  144 |   // The client opens the Session the user was in, and the request waits there as before.
  145 |   const card = page.getByRole("region", { name: "Approval request" });
  146 |   await expect(card.getByLabel("Arguments sent")).toContainText("from:bakery newer_than:7d");
  147 |   await expect(page.getByText("A request is waiting for your answer in another Session.")).toHaveCount(0);
  148 | });
  149 | 
  150 | test("a request that waits in another Session is one step away", async ({ page }) => {
  151 |   await page.goto("/");
  152 |   await askForApproval(page);
  153 | 
  154 |   await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "New session", exact: true }).first().click();
  155 | 
  156 |   await expect(page.getByRole("region", { name: "Approval request" })).toHaveCount(0);
  157 |   await expect(page.getByText("A request is waiting for your answer in another Session.")).toBeVisible();
  158 |   await page.getByRole("button", { name: "Open that Session" }).click();
  159 |   const card = page.getByRole("region", { name: "Approval request" });
  160 |   await expect(card.getByLabel("Arguments sent")).toContainText("from:bakery newer_than:7d");
  161 |   await card.getByRole("button", { name: "Allow once" }).click();
  162 |   await expect(page.getByText("Found two matching messages.")).toBeVisible({ timeout: 10_000 });
  163 | });
  164 | 
  165 | test("an answer recorded elsewhere is shown instead of the second answer", async ({ page }) => {
  166 |   // Keeps the device's pending list stale, as one that has not polled since the other device answered.
  167 |   let stale: unknown[] | undefined;
  168 |   await page.route(/\/approvals\/pending$/, async (route) => {
  169 |     const current = (await (await route.fetch()).json()) as unknown[];
```
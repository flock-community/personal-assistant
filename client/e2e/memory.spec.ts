import { expect, test, type Page, type WebSocketRoute } from "@playwright/test";

// ADR 0052: a model server with no memory for the model.
test.use({ viewport: { width: 1280, height: 800 } });

const QWEN = "Qwen3.8-27B-4bit";
const GEMMA = "gemma-4-26b-a4b-it-4bit";
const SHORTFALL = { model: QWEN, modelGb: 15, ceilingGb: 14.64, fits: [GEMMA], sizeUnknown: [], at: "2026-11-06T13:44:25Z" };

let streamSocket: WebSocketRoute | undefined;

async function send(page: Page, text: string) {
  await page.getByPlaceholder(/^Message/).fill(text);
  await page.getByRole("button", { name: "Send" }).click();
}

/** The fake fails the next reply for memory; it has no socket, so the test plays the FAILED event. */
async function failForMemory(page: Page, text = "What did I plan for Friday?") {
  await page.request.post("/__dev/backend/fail-next", { data: SHORTFALL });
  await send(page, text);
  await expect.poll(async () => (await (await page.request.get("/models/health")).json()).shortfall, { timeout: 10_000 }).toBeTruthy();
  const [listed] = (await (await page.request.get("/sessions")).json()) as { sessionId: string }[];
  const session = (await (await page.request.get(`/sessions/${listed!.sessionId}`)).json()) as { messages: { messageId: string }[] };
  streamSocket?.send(
    JSON.stringify({
      kind: "FAILED",
      sessionId: listed!.sessionId,
      answers: session.messages.map((m) => m.messageId),
      text: "",
      stats: { promptTokens: 0, completionTokens: 0, window: 0, tokensPerSecond: 0 },
      failure: "OUT_OF_MEMORY",
      shortfall: SHORTFALL,
    }),
  );
  const alert = page.getByRole("region", { name: "Reply failed" });
  await expect(alert).toBeVisible({ timeout: 10_000 });
  return alert;
}

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/0");
  await page.request.post("/__dev/backend/memory-reset");
  await page.emulateMedia({ reducedMotion: "reduce" });
  streamSocket = undefined;
  await page.routeWebSocket(/\/sessions\/[^/]+\/stream$/, (socket) => {
    streamSocket = socket;
  });
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/1500");
  await page.request.post("/__dev/backend/memory-reset");
  await page.request.put("/models/current", { data: { name: QWEN } });
});

test("a reply refused for memory says what did not fit, and Retry brings the reply", async ({ page }) => {
  await page.goto("/");
  const alert = await failForMemory(page);

  await expect(alert).toContainText(`Not enough memory for ${QWEN} — needs 15.0 GB, 14.6 GB free.`);
  await expect(alert).toContainText("Close other apps to free memory");
  await expect(alert.getByRole("button", { name: `Switch to ${GEMMA}` })).toBeVisible();
  // The failed reply is not shown as one still being written.
  await expect(page.getByText("Assistant is replying")).toHaveCount(0);

  await alert.getByRole("button", { name: "Retry" }).click();

  await expect(alert).toBeHidden();
  await expect(page.getByText("Stored.")).toBeVisible({ timeout: 10_000 });
});

test("switching to a model that fits retries the reply on it", async ({ page }) => {
  await page.goto("/");
  const alert = await failForMemory(page);

  await alert.getByRole("button", { name: `Switch to ${GEMMA}` }).click();

  await expect(page.getByText("Stored.")).toBeVisible({ timeout: 10_000 });
  expect(await (await page.request.get("/models")).json()).toMatchObject({ current: GEMMA });
});

test("a reply lost before the page loaded shows as failed, not as Thinking", async ({ page }) => {
  await page.goto("/");
  await failForMemory(page);
  const [listed] = (await (await page.request.get("/sessions")).json()) as { sessionId: string }[];
  const session = (await (await page.request.get(`/sessions/${listed!.sessionId}`)).json()) as { messages: { messageId: string }[] };
  // What the backend tells a client that connects after the reply was lost.
  await page.routeWebSocket(/\/sessions\/[^/]+\/stream$/, (socket) => {
    socket.send(
      JSON.stringify({
        kind: "FAILED",
        sessionId: listed!.sessionId,
        answers: session.messages.map((m) => m.messageId),
        text: "",
        stats: { promptTokens: 0, completionTokens: 0, window: 0, tokensPerSecond: 0 },
        failure: "OTHER",
      }),
    );
  });
  await page.reload();

  const alert = page.getByRole("region", { name: "Reply failed" });
  await expect(alert).toBeVisible({ timeout: 10_000 });
  await expect(page.locator("[data-reply-indicator]")).toHaveCount(0);

  await alert.getByRole("button", { name: "Retry" }).click();
  await expect(page.getByText("Stored.")).toBeVisible({ timeout: 10_000 });
});

test("the header light shows while memory is short and clears once a reply is written", async ({ page }) => {
  await page.goto("/");
  await failForMemory(page);

  const light = page.getByRole("button", { name: /^Model out of memory/ });
  await expect(light).toBeVisible();
  await light.click();
  await expect(page.getByRole("region", { name: "Model memory" })).toContainText("needs 15.0 GB, 14.6 GB free");
  // Focus stays on the light: Escape there closes the panel, and a click opens it again.
  await page.keyboard.press("Escape");
  await expect(page.getByRole("region", { name: "Model memory" })).toHaveCount(0);
  await expect(light).toHaveAttribute("aria-expanded", "false");
  await light.click();
  // A press on the panel's text (to select it) keeps it open.
  await page.getByRole("region", { name: "Model memory" }).click();
  await expect(light).toHaveAttribute("aria-expanded", "true");

  await page.getByRole("region", { name: "Reply failed" }).getByRole("button", { name: "Retry" }).click();
  await expect(page.getByText("Stored.")).toBeVisible({ timeout: 10_000 });
  // The light follows GET /models/health: done refreshes it at once, the poll otherwise.
  streamSocket?.send(
    JSON.stringify({
      kind: "DONE",
      sessionId: ((await (await page.request.get("/sessions")).json()) as { sessionId: string }[])[0]!.sessionId,
      answers: [],
      text: "Stored.",
      stats: { promptTokens: 0, completionTokens: 0, window: 0, tokensPerSecond: 0 },
    }),
  );
  await expect(light).toBeHidden({ timeout: 20_000 });
});

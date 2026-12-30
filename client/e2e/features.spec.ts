import { expect, test, type Page } from "@playwright/test";

// The Features page (ADR 0069) against the fake backend, which keeps Voice notes and a Todoist task Extension in memory.
test.use({ viewport: { width: 1280, height: 800 } });

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/features-reset");
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/features-reset");
  await page.request.delete("/harness");
});

async function openFeatures(page: Page) {
  await page.goto("/");
  const button = page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Features/ });
  await button.click();
  await expect(button).toHaveAttribute("aria-current", "page");
  return page.getByRole("article", { name: "Features" });
}

/** A task Extension that is set up and on, as GET /features answers it; `patch` changes it. */
function todoist(patch: object = {}) {
  return {
    id: "todoist",
    name: "Todoist",
    summary:
      "Keeps the tasks of the Todoist projects you choose here as Linked Tasks.",
    group: "CONNECTORS",
    overview: "The tasks of the Todoist projects you choose show up in Tasks.",
    screenshots: [],
    surfaces: ["Linked projects and tasks from Todoist in Tasks"],
    requires: [],
    waitingFor: [],
    reach: [
      {
        kind: "Reads",
        text: "Your Todoist projects and all their tasks and sub-tasks, on every Sync.",
      },
      {
        kind: "Changes",
        text: "A task you complete or reopen here is completed or reopened at Todoist.",
      },
    ],
    crosses: true,
    appliesAtRestart: false,
    stage: "READY",
    on: true,
    confirmed: true,
    waitsForRestart: false,
    busy: false,
    status: "Last Sync",
    statusAt: "2026-11-19T08:00:00Z",
    fields: [
      {
        key: "token",
        label: "API token",
        kind: "SECRET",
        values: [],
        options: [],
        secretSource: "STORED",
        locked: "Turn Todoist off first.",
      },
      {
        key: "projects",
        label: "Projects to keep",
        kind: "MULTI",
        values: ["a"],
        options: [
          { value: "*", label: "All projects, also new ones" },
          { value: "a", label: "Shopping List" },
          { value: "b", label: "Inbox" },
        ],
      },
      {
        key: "interval",
        label: "Minutes between two Syncs",
        kind: "NUMBER",
        value: "5",
        values: [],
        options: [],
        min: 1,
        max: 1440,
        unit: "minutes",
      },
    ],
    actions: [
      {
        id: "sync",
        label: "Sync now",
        place: "SETTINGS",
        primary: false,
        enabled: true,
      },
      {
        id: "forget",
        label: "Forget setup",
        place: "REMOVE",
        primary: false,
        enabled: true,
        confirm: "Forget the setup of Todoist?",
      },
    ],
    ...patch,
  };
}

/** Answers every /features request with `current`, after `onRequest` saw it. */
async function serve(
  page: Page,
  current: () => object,
  onRequest: (method: string, path: string, body: unknown) => object | void,
) {
  await page.route(
    (url) => /^\/features(\/|$)/.test(url.pathname),
    async (route) => {
      const request = route.request();
      const path = new URL(request.url()).pathname;
      const answer = onRequest(request.method(), path, request.postDataJSON());
      if (answer) await route.fulfill(answer);
      else
        await route.fulfill({
          json: path === "/features" ? [current()] : current(),
        });
    },
  );
}

test("the Sessions rail opens the Features page: Voice notes is installed and Todoist is offered to set up", async ({
  page,
}) => {
  const features = await openFeatures(page);

  const installed = features.getByRole("navigation", {
    name: "Installed Features",
  });
  await expect(
    installed.getByRole("switch", { name: "Voice notes" }),
  ).toBeChecked();
  await expect(installed.getByText("Todoist")).toHaveCount(0);

  await features.getByRole("tab", { name: /^Available/ }).click();
  await expect(
    features
      .getByRole("navigation", { name: "Available Features" })
      .getByRole("button", { name: "Set up Todoist" }),
  ).toBeVisible();

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Settings" }).click();
  await expect(features).toHaveCount(0);
});

test("a token is stored, never shown again, and Forget setup removes it", async ({
  page,
}) => {
  const features = await openFeatures(page);
  await features.getByRole("tab", { name: /^Available/ }).click();
  await features.getByRole("button", { name: "Set up Todoist" }).click();

  const detail = features.getByRole("region", { name: "Todoist" });
  const field = detail.getByLabel("API token");
  await expect(field).toHaveAttribute("type", "password");
  await expect(field).toHaveAttribute("autocomplete", "new-password");
  await field.fill("secret-value");
  await detail.getByRole("button", { name: "Store" }).click();

  await expect(detail.getByText("Stored", { exact: true })).toBeVisible();
  await expect(detail.getByLabel("API token")).toHaveValue("");
  await expect(page.getByText("secret-value")).toHaveCount(0);
  await expect(
    features
      .getByRole("navigation", { name: "Installed Features" })
      .getByRole("switch", { name: "Todoist" }),
  ).not.toBeChecked();

  await detail.getByRole("tab", { name: "Privacy" }).click();
  await detail.getByRole("button", { name: "Forget setup" }).click();
  const dialog = page.getByRole("dialog", { name: "Forget setup" });
  await expect(dialog).toContainText("Forget the setup of Todoist?");
  await dialog.getByRole("button", { name: "Forget setup" }).click();

  await expect(
    features
      .getByRole("navigation", { name: "Installed Features" })
      .getByText("Todoist"),
  ).toHaveCount(0);
});

test("turning Todoist on first shows what it reaches; Cancel sends nothing and Turn on switches it on", async ({
  page,
}) => {
  await page.request.put("/features/todoist/secrets/token", {
    data: { value: "t" },
  });
  const features = await openFeatures(page);
  const requests: string[] = [];
  page.on("request", (request) => {
    if (
      request.method() === "POST" &&
      new URL(request.url()).pathname.startsWith("/features/")
    )
      requests.push(new URL(request.url()).pathname);
  });

  const toggle = features.getByRole("switch", { name: "Todoist" });
  await toggle.click();
  const dialog = page.getByRole("dialog", { name: "Turn on Todoist" });
  await expect(dialog).toContainText(
    "Your Todoist projects and all their tasks and sub-tasks",
  );
  await expect(dialog).toContainText(
    "Only you can answer this; the assistant cannot.",
  );
  await dialog.getByRole("button", { name: "Cancel" }).click();
  expect(requests).toEqual([]);
  await expect(toggle).not.toBeChecked();

  await toggle.click();
  await dialog.getByRole("button", { name: "Turn on" }).click();

  await expect(toggle).toBeChecked();
  expect(requests).toEqual(["/features/todoist/switch"]);
});

test("the user chooses a project and the interval; only what changed is saved", async ({
  page,
}) => {
  let current = todoist();
  const saved: unknown[] = [];
  await serve(
    page,
    () => current,
    (method, _, body) => {
      if (method === "PUT") {
        saved.push(body);
        current = todoist({
          fields: current.fields.map((field) =>
            field.key === "interval" ? { ...field, value: "10" } : field,
          ),
        });
      }
    },
  );
  const features = await openFeatures(page);
  const detail = features.getByRole("region", { name: "Todoist" });
  await expect(detail.getByRole("status").first()).toContainText("Last Sync: ");
  await detail.getByRole("tab", { name: "Settings" }).click();

  await detail.getByLabel("Minutes between two Syncs").fill("0");
  await expect(detail.getByText("At least 1.")).toBeVisible();
  await expect(
    detail.getByRole("button", { name: "Save", exact: true }),
  ).toBeDisabled();
  await detail.getByLabel("Minutes between two Syncs").fill("10");
  await detail.getByRole("button", { name: "Save", exact: true }).click();

  await expect
    .poll(() => saved)
    .toEqual([{ values: [{ key: "interval", value: "10", values: [] }] }]);
  await expect(detail.getByLabel("Minutes between two Syncs")).toHaveValue(
    "10",
  );
});

test("an address, an email and a token are saved as one form, and a refused address keeps what was typed", async ({
  page,
}) => {
  const field = (key: string, label: string, kind: string, value?: string) => ({
    key,
    label,
    kind,
    value,
    values: [],
    options: [],
  });
  const form = (site?: string, email?: string) => [
    field("site", "Site address", "TEXT", site),
    field("email", "Account email", "TEXT", email),
    field("token", "API token", "PASSWORD"),
  ];
  let current = todoist({ stage: "NOT_SET_UP", on: false, confirmed: false, fields: form(), actions: [] });
  const saved: unknown[] = [];
  await serve(
    page,
    () => current,
    (method, _, body) => {
      if (method !== "PUT") return;
      saved.push(body);
      if (saved.length === 1)
        return {
          status: 400,
          json: { code: "invalid-fields", description: "site: The address must start with https://." },
        };
      current = todoist({ on: false, confirmed: false, fields: form("https://acme.example", "me@acme.example"), actions: [] });
    },
  );
  const features = await openFeatures(page);
  await features.getByRole("tab", { name: /^Available/ }).click();
  await features.getByRole("button", { name: "Set up Todoist" }).click();
  const detail = features.getByRole("region", { name: "Todoist" });
  await expect(detail.getByLabel("API token")).toHaveAttribute("type", "password");

  await detail.getByLabel("Site address").fill("http://acme.example");
  await detail.getByLabel("Account email").fill("me@acme.example");
  await detail.getByLabel("API token").fill("secret-value");
  await detail.getByRole("button", { name: "Save", exact: true }).click();
  await expect(detail.getByText("The address must start with https://.")).toBeVisible();
  await expect(detail.getByLabel("API token")).toHaveValue("secret-value");
  await detail.getByLabel("Site address").fill("https://acme.example/jira");
  await detail.getByRole("button", { name: "Save", exact: true }).click();

  await expect
    .poll(() => saved[1])
    .toEqual({
      values: [
        { key: "site", value: "https://acme.example/jira", values: [] },
        { key: "email", value: "me@acme.example", values: [] },
        { key: "token", value: "secret-value", values: [] },
      ],
    });
  await expect(detail.getByLabel("Site address")).toHaveValue("https://acme.example");
  await expect(detail.getByLabel("API token")).toHaveValue("");
});

test("stopping keeping a project asks what happens to its tasks, and the answer is saved with the change", async ({
  page,
}) => {
  const saved: unknown[] = [];
  await serve(
    page,
    () => todoist(),
    (method, _, body) => {
      if (method !== "PUT") return;
      saved.push(body);
      if (saved.length === 1) {
        return {
          status: 409,
          json: {
            code: "question",
            description:
              "You stop keeping Shopping List. Todoist keeps everything. What happens to their tasks here?",
            question: {
              key: "unkept",
              text: "You stop keeping Shopping List. Todoist keeps everything. What happens to their tasks here?",
              options: [
                { value: "keep", label: "Keep the tasks here, not linked" },
                {
                  value: "remove",
                  label: "Remove the tasks and the project here",
                },
              ],
            },
          },
        };
      }
    },
  );
  const features = await openFeatures(page);
  const detail = features.getByRole("region", { name: "Todoist" });
  await detail.getByRole("tab", { name: "Settings" }).click();

  await detail.getByRole("checkbox", { name: "Shopping List" }).uncheck();
  await detail.getByRole("button", { name: "Save", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Todoist" });
  await expect(dialog).toContainText(
    "You stop keeping Shopping List. Todoist keeps everything.",
  );
  await dialog
    .getByRole("button", { name: "Keep the tasks here, not linked" })
    .click();

  await expect
    .poll(() => saved)
    .toEqual([
      { values: [{ key: "projects", values: [] }] },
      {
        values: [
          { key: "projects", values: [] },
          { key: "unkept", value: "keep", values: [] },
        ],
      },
    ]);
});

test("a Feature on under an earlier reach asks to be confirmed again, and confirming sends the confirmation", async ({
  page,
}) => {
  let current = todoist({
    confirmed: false,
    problem:
      "What Todoist changes has grown since you turned it on. Until you confirm it again, changes you make to Todoist tasks here wait and are not sent.",
  });
  const switches: unknown[] = [];
  await serve(
    page,
    () => current,
    (method, path, body) => {
      if (method === "POST" && path === "/features/todoist/switch") {
        switches.push(body);
        current = todoist();
      }
    },
  );
  const features = await openFeatures(page);
  const detail = features.getByRole("region", { name: "Todoist" });

  await expect(detail).toContainText(
    "changes you make to Todoist tasks here wait and are not sent",
  );
  await detail
    .getByRole("button", { name: "Confirm what Todoist reaches" })
    .click();
  const dialog = page.getByRole("dialog", { name: "Confirm Todoist" });
  expect(switches).toEqual([]);
  await dialog.getByRole("button", { name: "Confirm", exact: true }).click();

  await expect(detail).not.toContainText("wait and are not sent");
  expect(switches).toEqual([{ on: true, confirmed: true }]);
});

test("Voice notes: another model is chosen and saved, and a downloaded model is removed after a confirmation", async ({
  page,
}) => {
  const features = await openFeatures(page);
  await features
    .getByRole("navigation", { name: "Installed Features" })
    .getByRole("button", { name: /^Voice notes/ })
    .click();
  const detail = features.getByRole("region", { name: "Voice notes" });
  await detail.getByRole("tab", { name: "Settings" }).click();

  await detail.getByRole("radio", { name: /^Small/ }).click();
  await detail.getByRole("button", { name: "Save", exact: true }).click();
  await expect(detail.getByRole("radio", { name: /^Small/ })).toHaveAttribute(
    "aria-checked",
    "true",
  );
  expect((await (await page.request.get("/transcription")).json()).model).toBe(
    "small",
  );

  await detail.getByRole("tab", { name: "Privacy" }).click();
  await detail.getByRole("button", { name: "Remove Large v3 turbo" }).click();
  await page
    .getByRole("dialog", { name: "Remove Large v3 turbo" })
    .getByRole("button", { name: "Remove Large v3 turbo" })
    .click();

  await expect(
    detail.getByRole("button", { name: "Remove Large v3 turbo" }),
  ).toHaveCount(0);
});

test("every optional part is on the page: Gmail waits for its secrets, the rest is installed", async ({
  page,
}) => {
  const features = await openFeatures(page);
  const installed = features.getByRole("navigation", {
    name: "Installed Features",
  });
  for (const name of ["Web search", "Voice notes", "Mail assist", "Scheduled tasks", "Calendar"]) {
    await expect(
      installed.getByRole("switch", { name, exact: true }),
    ).toBeVisible();
  }

  await features.getByRole("tab", { name: /^Available/ }).click();
  const available = features.getByRole("navigation", {
    name: "Available Features",
  });
  for (const name of ["Gmail", "Todoist", "Vault"]) {
    await expect(
      available.getByRole("button", { name: `Set up ${name}` }),
    ).toBeVisible();
  }
  await available.getByRole("button", { name: "Set up Gmail" }).click();
  const gmail = features.getByRole("region", { name: "Gmail" });
  await expect(
    gmail.getByText(
      "Comes from GMAIL_CLIENT_ID in the environment of the backend.",
      { exact: false },
    ),
  ).toBeVisible();
});

test("Mail assist waits for Gmail, and its settings save to the Harness Settings", async ({
  page,
}) => {
  const features = await openFeatures(page);
  await features
    .getByRole("navigation", { name: "Installed Features" })
    .getByRole("button", { name: /^Mail assist/ })
    .click();
  const detail = features.getByRole("region", { name: "Mail assist" });
  await expect(detail).toContainText("Gmail");

  await detail.getByRole("tab", { name: "Settings", exact: true }).click();
  await detail.getByRole("switch", { name: "Prefetch", exact: true }).click();
  await detail.getByRole("button", { name: "Save", exact: true }).click();

  await expect
    .poll(
      async () =>
        (await (await page.request.get("/harness")).json()).settings.mailAssist
          .prefetch,
    )
    .toBe(true);
});

test("the Vault is set up by choosing a folder, and turning it off keeps the folder", async ({
  page,
}) => {
  const features = await openFeatures(page);
  await features.getByRole("tab", { name: /^Available/ }).click();
  await features.getByRole("button", { name: "Set up Vault" }).click();
  const detail = features.getByRole("region", { name: "Vault" });

  await detail.getByLabel("Folder", { exact: true }).fill("/home/me/notes");
  await detail.getByRole("button", { name: "Save", exact: true }).click();

  const toggle = features
    .getByRole("navigation", { name: "Installed Features" })
    .getByRole("switch", { name: "Vault" });
  await expect(toggle).toBeChecked();
  await toggle.click();
  await expect(toggle).not.toBeChecked();
  await expect(detail.getByLabel("Folder", { exact: true })).toHaveValue(
    "/home/me/notes",
  );
});

test("Mail while it is off sends the user to Gmail on the Features page, where its setup is", async ({ page }) => {
  await page.route(
    (url) => url.pathname === "/mail",
    (route) => route.fulfill({ json: { configured: false, messages: [], capped: false } }),
  );
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("article", { name: "Mail" });
  await expect(mail).toContainText("Mail is off. Connect Gmail, or add a mail account at another service, in Features.");

  await mail.getByRole("button", { name: "Open Gmail in Features" }).click();
  const gmail = page.getByRole("article", { name: "Features" }).getByRole("region", { name: "Gmail" });
  await expect(gmail).toContainText("press Connect Gmail");

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  await mail.getByRole("button", { name: "Open other mail accounts in Features" }).click();
  await expect(page.getByRole("region", { name: "Other mail accounts" })).toBeVisible();
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test("a Feature opens as a view of its own, and Features goes back to the list", async ({ page }) => {
    await page.goto("/#/features");
    const features = page.getByRole("article", { name: "Features" });
    const list = features.getByRole("navigation", { name: "Installed Features" });
    await expect(list).toBeVisible();
    await expect(features.getByRole("region", { name: "Voice notes" })).toHaveCount(0);
    // No row reads as pressed while no Feature is shown.
    await expect(list.locator('[aria-pressed="true"]')).toHaveCount(0);

    await list.getByRole("button", { name: /^Voice notes/ }).click();
    await expect(features.getByRole("region", { name: "Voice notes" })).toBeVisible();
    await expect(list).toBeHidden();

    await features.getByRole("button", { name: "All Features" }).click();
    await expect(list.getByRole("button", { name: /^Voice notes/ })).toBeFocused();
    await expect(features.getByRole("region", { name: "Voice notes" })).toHaveCount(0);
  });

  test.describe("with touch", () => {
    test.use({ hasTouch: true, isMobile: true });

    test("a tap on a row's switch toggles it and stays on the list; a tap beside it opens the Feature", async ({ page }) => {
      await page.goto("/#/features");
      const features = page.getByRole("article", { name: "Features" });
      const list = features.getByRole("navigation", { name: "Installed Features" });
      const toggle = list.getByRole("switch", { name: "Voice notes", exact: true });
      const was = await toggle.isChecked();
      const box = (await toggle.boundingBox())!;
      expect(box.height).toBeGreaterThanOrEqual(44);

      await toggle.tap();
      await expect(toggle).toBeChecked({ checked: !was });
      await expect(list).toBeVisible();
      await expect(features.getByRole("region", { name: "Voice notes" })).toHaveCount(0);

      await list.getByRole("button", { name: /^Voice notes/ }).tap();
      await expect(features.getByRole("region", { name: "Voice notes" })).toBeVisible();
    });
  });
});

test("Privacy says when it could not check which Features can send data, and Retry reads them again", async ({ page }) => {
  let fail = true;
  await page.route(/\/features$/, (route) =>
    fail && route.request().method() === "GET" ? route.fulfill({ status: 500, body: "" }) : route.fallback(),
  );
  await page.goto("/#/privacy");
  const sending = page.getByRole("region", { name: "Can send data off this machine" });
  await expect(sending.getByRole("alert")).toHaveText("Couldn't check which Features can send data.");

  fail = false;
  await sending.getByRole("button", { name: "Retry" }).click();
  await expect(sending.getByRole("alert")).toHaveCount(0);
});

test("the Installed and Available tabs sit in the view's head, and each panel is named by its tab", async ({ page }) => {
  const features = await openFeatures(page);
  const tabs = features.getByRole("tablist", { name: "Which Features" });
  await expect(features.locator(".view-head").getByRole("tablist", { name: "Which Features" })).toBeVisible();
  await expect(features.getByRole("tabpanel", { name: /^Installed/ })).toBeVisible();
  await tabs.getByRole("tab", { name: /^Available/ }).click();
  await expect(features.getByRole("tabpanel", { name: /^Available/ })).toBeVisible();
});

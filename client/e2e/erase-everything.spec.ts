import { expect, test } from "@playwright/test";

// ADR 0041. The fake backend's store is shared by every spec: put back the people and Approvals it seeds.
test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/people-reset");
  await page.request.post("/__dev/backend/approvals-reset");
});

test("Erase everything waits for the typed word, then leaves no Session or person behind", async ({ page }) => {
  await page.goto("/");
  await page.getByPlaceholder(/^Message/).fill("Mary moved to Lisbon");
  await page.getByRole("button", { name: "Send" }).click();
  await expect.poll(async () => (await (await page.request.get("/sessions")).json()).length, { timeout: 10_000 }).toBeGreaterThan(0);
  const [before] = (await (await page.request.get("/sessions")).json()) as { sessionId: string }[];

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  // Privacy links to it; Erase holds it.
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Privacy", exact: true }).click();
  await page.getByRole("article", { name: "Privacy" }).getByRole("button", { name: "Erase", exact: true }).click();
  await expect(page.getByRole("banner").getByRole("heading", { level: 1 })).toHaveText("Erase");
  const section = page.getByRole("region", { name: "Erase everything" });
  const button = section.getByRole("button", { name: "Erase everything" });
  const field = section.getByLabel("Type ERASE to confirm.");
  await expect(section.getByRole("list", { name: "Kept" })).toContainText("The Calendars, without their Events");
  await expect(button).toBeDisabled();
  await field.fill("erase");
  await expect(button).toBeDisabled();

  await field.fill("ERASE");
  await button.click();

  await expect(section.getByRole("status")).toContainText("The assistant starts again as for a new user.");
  await expect(field).toHaveValue("");
  expect((await page.request.get(`/sessions/${before!.sessionId}`)).status()).toBe(404);
  expect(await (await page.request.get("/relations")).json()).toEqual([]);
  await expect(page.getByText("Mary moved to Lisbon")).toHaveCount(0);
});

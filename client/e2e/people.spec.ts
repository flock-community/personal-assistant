import { expect, test } from "@playwright/test";

// ADR 0033: the fake backend holds Al and Alice, linked by "Al is Alice."
test.use({ viewport: { width: 1280, height: 800 } });

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/people-reset");
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/people-reset");
});

test("People renames, unlinks and erases a person, each after a confirmation", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Erase", exact: true }).click();
  const people = page.getByRole("article", { name: "People" });
  const list = people.getByRole("list", { name: "People" });
  await expect(list.getByText("1 Fact · Same person as Alice")).toBeVisible();
  await expect(list.getByText("2 Facts · Same person as Al")).toBeVisible();

  await list.getByRole("button", { name: "Rename" }).first().click();
  await people.getByRole("form", { name: "Rename Al" }).getByLabel("New name").fill("Albert");
  await people.getByRole("button", { name: "Save" }).click();
  await expect(people.getByRole("status")).toHaveText("Renamed Al to Albert.");

  await people.getByRole("list", { name: "Links of Albert" }).getByRole("button", { name: "Undo link" }).click();
  const unlink = people.getByRole("group", { name: "Confirm undo of the link to Alice" });
  await expect(unlink).toContainText("Al is Alice.");
  await unlink.getByRole("button", { name: "Undo link" }).click();
  await expect(people.getByRole("status")).toHaveText("Albert and Alice are two people again.");
  await expect(list.getByText(/Same person as/)).toHaveCount(0);

  await list.getByRole("button", { name: "Erase" }).last().click();
  const confirm = people.getByRole("group", { name: "Confirm erase of Alice" });
  await expect(confirm).toContainText("Alice lives in Lisbon.");
  await expect(confirm).toContainText("Alice works at a bakery.");
  await confirm.getByRole("button", { name: "Erase Alice" }).click();
  await expect(people.getByRole("status")).toContainText("Erased Alice and 2 facts.");
  await expect(list.getByText("Alice")).toHaveCount(0);
});

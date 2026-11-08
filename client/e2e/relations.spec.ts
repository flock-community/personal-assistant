import { expect, test } from "@playwright/test";

const RELATIONS = [
  { relationId: "r1", name: "Alice", facts: 1, links: [{ factId: "l1", name: "Alise" }] },
  { relationId: "r2", name: "Alise", facts: 2, links: [{ factId: "l1", name: "Alice" }] },
  { relationId: "r3", name: "Bobb", facts: 1, links: [] },
];

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/relations", { data: RELATIONS });
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Erase" }).click();
});

test("a misheard name is renamed, a name another Relation has is refused", async ({ page }) => {
  const relations = page.getByRole("article", { name: "Relations" });
  const bobb = relations.getByRole("listitem", { name: "Bobb" });
  await expect(bobb.getByText("1 Fact")).toBeVisible();

  await bobb.getByRole("button", { name: "Rename" }).click();
  await bobb.getByRole("textbox", { name: "New name" }).fill("alice");
  await bobb.getByRole("button", { name: "Save" }).click();
  await expect(relations.getByRole("alert")).toContainText("already a Relation");

  await bobb.getByRole("textbox", { name: "New name" }).fill("Bob");
  await bobb.getByRole("button", { name: "Save" }).click();

  await expect(relations.getByRole("listitem", { name: "Bob", exact: true })).toBeVisible();
  expect((await (await page.request.get("/relations")).json()).map((r: { name: string }) => r.name)).toContain("Bob");
});

test("a link is undone, and a Relation is erased only after the confirmation", async ({ page }) => {
  const relations = page.getByRole("article", { name: "Relations" });
  const alise = relations.getByRole("listitem", { name: "Alise", exact: true });

  await alise.getByRole("button", { name: "Undo link" }).click();
  await alise.getByRole("group", { name: "Confirm erase" }).getByRole("button", { name: "Erase", exact: true }).click();
  await expect(relations.getByText("Same person as")).toHaveCount(0);

  await alise.getByRole("button", { name: "Erase Alise" }).click();
  const confirm = alise.getByRole("group", { name: "Confirm erase" });
  await expect(confirm).toContainText("This destroys 2 Facts about Alise.");
  await confirm.getByRole("button", { name: "Cancel" }).click();
  await expect(alise).toBeVisible();

  await alise.getByRole("button", { name: "Erase Alise" }).click();
  await alise.getByRole("group", { name: "Confirm erase" }).getByRole("button", { name: "Erase", exact: true }).click();

  await expect(relations.getByRole("listitem", { name: "Alise", exact: true })).toHaveCount(0);
  const left = (await (await page.request.get("/relations")).json()) as { name: string; links: unknown[] }[];
  expect(left.map((r) => [r.name, r.links.length])).toEqual([["Alice", 0], ["Bobb", 0]]);
});

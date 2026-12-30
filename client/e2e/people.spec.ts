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

  await list.getByRole("button", { name: "Actions for Al", exact: true }).click();
  await list.getByRole("group", { name: "Actions for Al", exact: true }).getByRole("button", { name: "Rename" }).click();
  await people.getByRole("form", { name: "Rename Al" }).getByLabel("New name").fill("Albert");
  await people.getByRole("button", { name: "Save" }).click();
  await expect(people.getByRole("status")).toHaveText("Renamed Al to Albert.");

  await people.getByRole("list", { name: "Links of Albert" }).getByRole("button", { name: "Undo link" }).click();
  const unlink = people.getByRole("group", { name: "Confirm undo of the link to Alice" });
  await expect(unlink).toContainText("Al is Alice.");
  await unlink.getByRole("button", { name: "Undo link" }).click();
  await expect(people.getByRole("status")).toHaveText("Albert and Alice are two people again.");
  await expect(list.getByText(/Same person as/)).toHaveCount(0);

  await list.getByRole("button", { name: "Actions for Alice" }).click();
  await list.getByRole("group", { name: "Actions for Alice" }).getByRole("button", { name: "Erase" }).click();
  const confirm = people.getByRole("group", { name: "Confirm erase of Alice" });
  await expect(confirm.getByRole("button", { name: "Cancel" })).toBeFocused();
  await expect(confirm).toContainText("Alice lives in Lisbon.");
  await expect(confirm).toContainText("Alice works at a bakery.");
  await confirm.getByRole("button", { name: "Erase Alice" }).click();
  await expect(people.getByRole("status")).toContainText("Erased Alice and 2 facts.");
  await expect(list.getByText("Alice")).toHaveCount(0);
});

test("a person's rare actions sit behind one ⋯ button whose list is not cut off by the row, and Escape gives the focus back", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/#/erase");
  const list = page.getByRole("article", { name: "People" }).getByRole("list", { name: "People" });
  const more = list.getByRole("button", { name: "Actions for Alice" });
  await expect(list.getByRole("button", { name: "Rename" })).toHaveCount(0);
  // The name keeps its width on a phone: the ⋯ button is the row's only control.
  const name = await list.getByRole("listitem").filter({ has: page.getByRole("button", { name: "Actions for Alice" }) }).locator("span").first().boundingBox();
  expect(name!.width).toBeGreaterThan(150);

  await more.click();
  await expect(more).toHaveAttribute("aria-expanded", "true");
  const options = list.getByRole("group", { name: "Actions for Alice" }).getByRole("button");
  await expect(options).toHaveText(["Rename", "Add address", "Erase"]);
  // Each option is the element hit at its own centre, so the row's clip-path does not hide it.
  for (const option of await options.all()) {
    const box = (await option.boundingBox())!;
    const hit = await page.evaluate(([x, y]: [number, number]) => document.elementFromPoint(x, y)?.closest("button")?.textContent, [box.x + box.width / 2, box.y + box.height / 2] as [number, number]);
    expect(hit).toBe(await option.textContent());
    expect(box.x + box.width).toBeLessThanOrEqual(390);
  }
  await page.keyboard.press("ArrowDown");
  await expect(options.first()).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(options).toHaveCount(0);
  await expect(more).toBeFocused();
});

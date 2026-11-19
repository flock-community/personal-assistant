import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Origin } from "./TasksView";

describe("the origin line of a row", () => {
  it("says a change to a Linked Task is not sent to Todoist yet while it waits", () => {
    const waiting = renderToStaticMarkup(<Origin of={{ linked: "todoist" }} repeats="every day" pending />);
    const sent = renderToStaticMarkup(<Origin of={{ linked: "todoist" }} repeats="every day" pending={false} />);

    expect(waiting).toContain("from Todoist. Repeats: every day. not sent to Todoist yet");
    expect(sent).not.toContain("not sent to Todoist yet");
  });

  it("says nothing for a task that is not linked", () => {
    expect(renderToStaticMarkup(<Origin of={{ linked: null }} pending />)).toBe("");
  });
});

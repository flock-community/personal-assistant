import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { DraftForm, NoticeNote, Origin, ReplacedNote, submittedDraft } from "./TasksView";

describe("the origin line of a row", () => {
  it("says a change to a Linked Task is not sent to Todoist yet while it waits", () => {
    const waiting = renderToStaticMarkup(<Origin of={{ linked: "todoist" }} repeats="every day" pending />);
    const sent = renderToStaticMarkup(<Origin of={{ linked: "todoist" }} repeats="every day" pending={false} />);

    expect(waiting).toContain("from Todoist. Repeats: every day. not sent to Todoist yet");
    expect(sent).not.toContain("not sent to Todoist yet");
  });

  it("says a Task that is not linked and whose create waits is not sent to Todoist yet, and one that stays here only says so", () => {
    expect(renderToStaticMarkup(<Origin of={{ linked: null }} pending />)).toContain("not sent to Todoist yet");
    expect(renderToStaticMarkup(<Origin of={{ linked: null }} pending />)).not.toContain("only here");
    expect(renderToStaticMarkup(<Origin of={{ linked: null }} unsent />)).toContain("only here, not in Todoist");
    expect(renderToStaticMarkup(<Origin of={{ linked: null }} unsent />)).not.toContain("not sent to Todoist yet");
  });

  it("says nothing for a task that is not linked, not pending and not in a linked project", () => {
    expect(renderToStaticMarkup(<Origin of={{ linked: null }} />)).toBe("");
  });
});

describe("the note that a Sync replaced the user's change", () => {
  it("names what was replaced and offers to dismiss it, and says nothing when nothing was", () => {
    const replaced = { title: "Mine", description: null, due: "" };
    const shown = renderToStaticMarkup(<ReplacedNote item={{ linked: "todoist", replaced }} busy={false} onDismiss={() => {}} />);

    expect(shown).toContain('A change here was not kept: Todoist&#x27;s value stands. Yours was: title &quot;Mine&quot;; no due day.');
    expect(shown).toContain(">Dismiss</button>");
    expect(renderToStaticMarkup(<ReplacedNote item={{ linked: "todoist", replaced: null }} busy={false} onDismiss={() => {}} />)).toBe("");
    expect(renderToStaticMarkup(<ReplacedNote item={{ linked: "todoist", replaced: {} }} busy={false} onDismiss={() => {}} />)).toBe("");
  });
});

describe("the note about a delete that was not carried out", () => {
  it("is shown with a Dismiss button and says nothing without a notice", () => {
    const shown = renderToStaticMarkup(<NoticeNote item={{ linked: "todoist", notice: "delete-failed" }} busy={false} onDismiss={() => {}} />);

    expect(shown).toContain("The delete was not carried out");
    expect(shown).toContain(">Dismiss</button>");
    expect(renderToStaticMarkup(<NoticeNote item={{ linked: "todoist", notice: null }} busy={false} onDismiss={() => {}} />)).toBe("");
  });
});

describe("the edit form of a linked item", () => {
  const initial = { title: "Water", description: "", due: "2026-11-20" };
  const form = (dueLocked: boolean) => renderToStaticMarkup(<DraftForm label="Edit Water" busy={false} initial={initial} dated dueLocked={dueLocked} onSubmit={async () => true} onClose={() => {}} />);

  it("shows the due day of a task that repeats and says where to change it", () => {
    const locked = form(true);

    expect(locked).toMatch(/<input[^>]*aria-label="Due date"[^>]*disabled/);
    expect(locked).toContain("Change the due day in Todoist.");
  });

  it("lets the user change the due day of one that does not repeat", () => {
    const open = form(false);

    expect(open).not.toMatch(/<input[^>]*aria-label="Due date"[^>]*disabled/);
    expect(open).not.toContain("Change the due day in Todoist.");
  });
});

describe("what the edit form submits", () => {
  it("sends the values it was opened with as the base, next to the values it holds", () => {
    const initial = { title: "Water", description: "daily", due: "2026-11-20" };

    const draft = submittedDraft({ title: " Water well ", description: "daily", projectId: "", due: "2026-11-20" }, initial);

    expect(draft).toEqual({ title: "Water well", description: "daily", projectId: undefined, due: "2026-11-20", base: { title: "Water", description: "daily", due: "2026-11-20" } });
  });

  it("sends no base for a new item and an absent due day as undefined", () => {
    expect(submittedDraft({ title: "New", description: "", projectId: "p1", due: "" }).base).toBeUndefined();
    expect(submittedDraft({ title: "x", description: "", projectId: "", due: "" }, { title: "x", description: "", due: null }).base).toEqual({ title: "x", description: "", due: undefined });
  });
});

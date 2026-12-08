import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { DraftForm, Entry, NoticeNote, Origin, ReplacedNote, submittedDraft } from "./TasksView";

const names = { acme: "Acme" };

describe("the origin line of a row", () => {
  it("says a change to a Linked Task is not sent to Acme yet while it waits", () => {
    const waiting = renderToStaticMarkup(<Origin of={{ linked: "acme" }} names={names} repeats="every day" pending="Acme" />);
    const sent = renderToStaticMarkup(<Origin of={{ linked: "acme" }} names={names} repeats="every day" />);

    expect(waiting).toContain("from Acme. Repeats: every day. not sent to Acme yet");
    expect(sent).not.toContain("not sent to Acme yet");
  });

  it("says a Task that is not linked and whose create waits is not sent to Acme yet, and one that stays here only says so", () => {
    expect(renderToStaticMarkup(<Origin of={{ linked: null }} names={names} pending="Acme" />)).toContain("not sent to Acme yet");
    expect(renderToStaticMarkup(<Origin of={{ linked: null }} names={names} pending="Acme" />)).not.toContain("only here");
    expect(renderToStaticMarkup(<Origin of={{ linked: null }} names={names} unsent="Acme" />)).toContain("only here, not in Acme");
    expect(renderToStaticMarkup(<Origin of={{ linked: null }} names={names} unsent="Acme" />)).not.toContain("not sent to Acme yet");
  });

  it("shows the id of a Connector no Extension is listed under", () => {
    expect(renderToStaticMarkup(<Origin of={{ linked: "other" }} names={names} />)).toContain("from other");
  });

  it("says nothing for a task that is not linked, not pending and not in a linked project", () => {
    expect(renderToStaticMarkup(<Origin of={{ linked: null }} names={names} />)).toBe("");
  });
});

describe("the note that a Sync replaced the user's change", () => {
  it("names what was replaced and offers to dismiss it, and says nothing when nothing was", () => {
    const replaced = { title: "Mine", description: null, due: "" };
    const shown = renderToStaticMarkup(<ReplacedNote names={names} item={{ linked: "acme", replaced }} busy={false} onDismiss={() => {}} />);

    expect(shown).toContain('A change here was not kept: Acme&#x27;s value stands. Yours was: title &quot;Mine&quot;; no due day.');
    expect(shown).toContain(">Dismiss</button>");
    expect(renderToStaticMarkup(<ReplacedNote names={names} item={{ linked: "acme", replaced: null }} busy={false} onDismiss={() => {}} />)).toBe("");
    expect(renderToStaticMarkup(<ReplacedNote names={names} item={{ linked: "acme", replaced: {} }} busy={false} onDismiss={() => {}} />)).toBe("");
  });
});

describe("the note about a delete that was not carried out", () => {
  it("is shown with a Dismiss button and says nothing without a notice", () => {
    const shown = renderToStaticMarkup(<NoticeNote names={names} item={{ linked: "acme", notice: "delete-failed" }} busy={false} onDismiss={() => {}} />);

    expect(shown).toContain("The delete was not carried out");
    expect(shown).toContain(">Dismiss</button>");
    expect(renderToStaticMarkup(<NoticeNote names={names} item={{ linked: "acme", notice: null }} busy={false} onDismiss={() => {}} />)).toBe("");
  });
});

describe("the edit form of a linked item", () => {
  const initial = { title: "Water", description: "", due: "2026-11-20" };
  const form = (dueLocked: string | undefined) => renderToStaticMarkup(<DraftForm label="Edit Water" busy={false} initial={initial} dated dueLocked={dueLocked} onSubmit={async () => true} onClose={() => {}} />);

  it("shows the due day of a task that repeats and says where to change it", () => {
    const locked = form("Acme");

    expect(locked).toMatch(/<input[^>]*aria-label="Due date"[^>]*disabled/);
    expect(locked).toContain("Change the due day in Acme.");
  });

  it("lets the user change the due day of one that does not repeat", () => {
    const open = form(undefined);

    expect(open).not.toMatch(/<input[^>]*aria-label="Due date"[^>]*disabled/);
    expect(open).not.toContain("Change the due day in Acme.");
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

describe("the description of a Task a Mail Inbox Run made", () => {
  const shown = (description: string) => renderToStaticMarkup(<Entry title="Pay" description={description} />);

  it("is a link to the mail, also for an id that needs URL-encoding", () => {
    expect(shown("#/mail/18c2f")).toContain('<a href="#/mail/18c2f"');
    expect(shown("#/mail/a b/c")).toContain('<a href="#/mail/a%20b%2Fc"');
    expect(shown("#/mail/18c2f")).toContain(">Open the mail</a>");
  });

  it("is text for any other description", () => {
    expect(shown("See #/mail/m1 for it")).not.toContain("<a ");
    expect(shown("Call back")).toContain("Call back");
  });
});

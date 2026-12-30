import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { RelatedPages, RelationSummary } from "../capture/port";
import { RelatedPagesBody, peopleFor, type RelatedPagesActions } from "./RelatedPages";

const actions: RelatedPagesActions = {
  onRelated: () => Promise.reject(new Error("not called")),
  onPeople: () => Promise.resolve([]),
  onLink: () => Promise.resolve(),
};
const body = (related: RelatedPages, mailId = "m1") =>
  renderToStaticMarkup(<RelatedPagesBody mailId={mailId} related={related} senderName="Anna de Vries" actions={actions} onLinked={() => undefined} />);
const person = (name: string): RelationSummary => ({ relationId: `r-${name}`, name, facts: 1, links: [], addresses: [] });

describe("RelatedPagesBody", () => {
  it("names the person who holds the sender's address and links each page to the Notebook view with its reason", () => {
    const html = body({
      sender: { address: "anna@example.com", relationId: "r-1", name: "Anna", unconfirmed: false },
      pages: [
        { title: "Anna · Anne", kind: "relation", reason: "SENDER" },
        { title: "House hunting", kind: "thread", reason: "TOPIC" },
      ],
    });

    expect(html).toContain('From <span class="font-semibold">Anna</span>');
    expect(html).toContain('<a href="#/notebook/relation/Anna%20%C2%B7%20Anne" class="hud-link related-link">Anna · Anne</a>');
    expect(html).toContain("· about the sender");
    expect(html).toContain('<a href="#/notebook/thread/House%20hunting" class="hud-link related-link">House hunting</a>');
    expect(html).toContain("· same topic");
    expect(html).not.toContain("Link the sender");
  });

  it("offers to link an unknown sender to a person, and says when no page is about the mail", () => {
    const html = body({ sender: { address: "anna@example.com", unconfirmed: false }, pages: [] });

    expect(html).toContain(">Link the sender to a person</button>");
    expect(html).toContain("No Notebook page is about this mail.");
    expect(html).not.toContain("From ");
  });

  it("offers no link for a sender without an address", () => {
    expect(body({ sender: { unconfirmed: false }, pages: [] })).not.toContain("Link the sender");
  });

  it("says, behind an (i), why a sender Gmail did not confirm is matched to no person", () => {
    const html = body({ sender: { unconfirmed: true }, pages: [] });

    expect(html).toMatch(/<button type="button" aria-expanded="false" aria-controls="[^"]+" aria-label="Why no person is shown" class="hud-dot">/);
    expect(html).toContain(
      "A sender is matched to a person only when Gmail confirms the sender’s domain (DMARC). Gmail did not confirm the sender of this mail.",
    );
    expect(html).not.toContain("Link the sender");
    expect(html).not.toContain("From ");
  });

  it("does not say that Gmail checked the sender of a mail of another account", () => {
    const html = body({ sender: { unconfirmed: true }, pages: [] }, "mail-work_1-a");

    expect(html).toContain("The sender check is done for Gmail only, so a sender in this account is matched to no person.");
    expect(html).not.toContain("Gmail did not confirm");
  });

  it("shows no (i) for a mail without a sender address, or with a confirmed one", () => {
    expect(body({ sender: { unconfirmed: false }, pages: [] })).not.toContain("hud-dot");
    expect(body({ sender: { address: "anna@example.com", unconfirmed: false }, pages: [] })).not.toContain("hud-dot");
  });
});

describe("peopleFor", () => {
  it("puts the people whose name the display name holds first, then the rest by name", () => {
    const ordered = peopleFor("Anna de Vries", [person("Bob"), person("Vries"), person("Al"), person("Anna")]);

    expect(ordered.map((p) => p.name)).toEqual(["Anna", "Vries", "Al", "Bob"]);
  });
});

import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Utterance } from "./Transcript";

describe("Utterance", () => {
  const message = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "hi", role: "user", status: "answered" } as const;

  it("marks a message whose reply the user stopped as interrupted, quietly in its meta line", () => {
    expect(renderToStaticMarkup(<Utterance message={message} interrupted />)).toMatch(/text-muted[^>]*>Stored · [^<]*<span data-interrupted="true"> · Interrupted<\/span><\/span>/);
    expect(renderToStaticMarkup(<Utterance message={message} />)).not.toContain("Interrupted");
  });
});

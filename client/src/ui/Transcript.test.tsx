import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { copyText, Utterance } from "./Transcript";

describe("Utterance", () => {
  const message = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "hi", role: "user", status: "answered" } as const;

  it("marks a message whose reply the user stopped as interrupted, quietly in its meta line", () => {
    expect(renderToStaticMarkup(<Utterance message={message} interrupted />)).toMatch(/text-muted[^>]*>Sent · [^<]*<span data-interrupted="true"> · Interrupted<\/span><\/span>/);
    expect(renderToStaticMarkup(<Utterance message={message} />)).not.toContain("Interrupted");
  });
});

describe("copyText", () => {
  it("says Copied once the clipboard took the text", async () => {
    const written: string[] = [];
    expect(await copyText("hi", { writeText: async (text) => void written.push(text) })).toBe("Copied");
    expect(written).toEqual(["hi"]);
  });

  it("says Couldn't copy when there is no clipboard, or the clipboard refuses", async () => {
    expect(await copyText("hi", undefined)).toBe("Couldn't copy");
    expect(await copyText("hi", { writeText: () => Promise.reject(new DOMException("denied", "NotAllowedError")) })).toBe("Couldn't copy");
  });
});

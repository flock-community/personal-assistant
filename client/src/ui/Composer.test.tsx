import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { builtInModes } from "../../dev/fake-backend";
import { Composer, sendBlocked, takeOffered } from "./Composer";

describe("Composer", () => {
  const props = { onCapture: async () => true, mode: "SPARRING", catalog: builtInModes(), onModeChange: () => {}, autoFocus: false, onHasTextChange: () => {} };

  it("turns Send into a Stop button, a plain button with a label, while a reply is under way", () => {
    const replying = renderToStaticMarkup(<Composer {...props} replying onCancel={() => {}} />);
    expect(replying).toMatch(/<button type="button" aria-label="Stop the reply"[^>]*class="stop-button/);
    expect(replying).not.toContain('aria-label="Send"');

    const idle = renderToStaticMarkup(<Composer {...props} replying={false} onCancel={() => {}} />);
    expect(idle).toMatch(/<button type="submit"[^>]*aria-label="Send"/);
    expect(idle).not.toContain("Stop the reply");
  });
});

describe("takeOffered", () => {
  it("fills an empty field with the offered text", () => {
    expect(takeOffered("", "https://example.com/article")).toBe("https://example.com/article");
    expect(takeOffered("  \n", "a thought")).toBe("a thought");
  });

  it("keeps what the user typed, and puts the offered text on a line after it", () => {
    expect(takeOffered("read this later  ", "https://example.com/article")).toBe("read this later\nhttps://example.com/article");
  });
});

describe("sendBlocked", () => {
  it("waits for files still uploading and for refused ones to be removed, not for ones the backend could not get", () => {
    expect(sendBlocked(["stored", "uploading"])).toMatch(/finish uploading/);
    expect(sendBlocked(["refused", "uploading"])).toMatch(/refused/);
    expect(sendBlocked(["stored", "local"])).toBeUndefined();
  });
});

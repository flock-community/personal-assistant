import { describe, expect, it } from "vitest";
import { sendBlocked, takeOffered } from "./Composer";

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
